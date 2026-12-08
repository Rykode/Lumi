//! Apps that keep the notch out of sight until hovered while they are maximized: the list is kept
//! in `%APPDATA%\Lumi\hide_apps.txt` (one program file name per line), and chosen from a menu of
//! the apps that have a window open.

use std::cell::RefCell;

use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, MAX_PATH, POINT, RECT},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
            Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, MonitorFromWindow},
        },
        System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
        UI::WindowsAndMessaging::*,
    },
    core::*,
};

const MAX_LISTED: usize = 30;

fn path() -> Option<std::path::PathBuf> {
    Some(std::path::Path::new(&std::env::var_os("APPDATA")?).join("Lumi").join("hide_apps.txt"))
}

fn parse(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let name = line.trim_start_matches('\u{feff}').trim().to_lowercase();
        if !name.is_empty() && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

thread_local! {
    static SELECTED: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

fn with_selected<R>(f: impl FnOnce(&mut Vec<String>) -> R) -> R {
    SELECTED.with(|s| {
        let mut s = s.borrow_mut();
        let list = s.get_or_insert_with(|| path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| parse(&t)).unwrap_or_default());
        f(list)
    })
}

/// The chosen apps, as lower-case program file names like "chrome.exe".
pub fn selected() -> Vec<String> {
    with_selected(|s| s.clone())
}

pub fn contains(app: &str) -> bool {
    let app = app.to_lowercase();
    with_selected(|s| s.contains(&app))
}

/// Adds the app, or takes it out again if it was there.
pub fn toggle(app: &str) {
    let app = app.to_lowercase();
    with_selected(|s| {
        match s.iter().position(|a| *a == app) {
            Some(i) => {
                s.remove(i);
            }
            None => s.push(app),
        }
        if let Some(path) = path() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let scratch = path.with_extension("txt.tmp");
            if std::fs::write(&scratch, s.iter().map(|a| format!("{a}\n")).collect::<String>()).is_ok() {
                let _ = std::fs::rename(scratch, path);
            }
        }
    });
}

/// "chrome.exe" as "Chrome".
pub fn friendly(app: &str) -> String {
    let stem = app.strip_suffix(".exe").unwrap_or(app);
    let mut chars = stem.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// What the menu lists: every chosen app, and every running one, each once, by name.
/// The flag says whether it is chosen.
pub fn entries(chosen: &[String], running: &[String]) -> Vec<(String, bool)> {
    let mut all: Vec<(String, bool)> = chosen.iter().map(|a| (a.clone(), true)).collect();
    for app in running {
        if !all.iter().any(|(a, _)| a == app) {
            all.push((app.clone(), false));
        }
    }
    all.sort_by_key(|a| friendly(&a.0).to_lowercase());
    all.truncate(MAX_LISTED);
    all
}

/// This program's own file name, which is never offered.
fn own_exe() -> String {
    std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase())).unwrap_or_default()
}

/// The program file name of the process that owns `hwnd`, in lower case.
pub fn exe_of(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; MAX_PATH as usize * 2];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(process);
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        ok.then(|| full.rsplit(['\\', '/']).next().unwrap_or(&full).to_lowercase()).filter(|n| !n.is_empty())
    }
}

/// Whether the window is one a person would call an open app: shown, titled, not a tool or hidden window.
fn is_app_window(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || GetWindowTextLengthW(hwnd) == 0 {
            return false;
        }
        if GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.0.is_null()) {
            return false;
        }
        if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return false;
        }
        // Windows of suspended store apps are "shown" but cloaked.
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4);
        cloaked == 0
    }
}

/// The apps that have a window open right now.
pub fn running(own: &[HWND]) -> Vec<String> {
    struct Found<'a> {
        apps: Vec<String>,
        own: &'a [HWND],
    }
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let found = unsafe { &mut *(lparam.0 as *mut Found) };
        if !found.own.contains(&hwnd)
            && is_app_window(hwnd)
            && let Some(app) = exe_of(hwnd)
            && app != own_exe()
            && !found.apps.contains(&app)
        {
            found.apps.push(app);
        }
        BOOL(1)
    }
    let mut found = Found { apps: Vec::new(), own };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut found as *mut Found as isize));
    }
    found.apps
}

/// Whether a window is maximized, or covers its whole monitor.
fn fills_screen(hwnd: HWND) -> bool {
    unsafe {
        if IsZoomed(hwnd).as_bool() {
            return true;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut rect = RECT::default();
        !monitor.is_invalid() && GetMonitorInfoW(monitor, &mut info).as_bool() && GetWindowRect(hwnd, &mut rect).is_ok() && rect.left <= info.rcMonitor.left && rect.top <= info.rcMonitor.top && rect.right >= info.rcMonitor.right && rect.bottom >= info.rcMonitor.bottom
    }
}

/// The app whose maximized window is on show at the top of the primary screen, where the notch is,
/// whichever window has the focus. The spot looked at is a bit to the side of the notch, outside the
/// island's own window area, so Lumi itself is never what is found.
pub fn maximized_at_top(own: &[HWND]) -> Option<String> {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let r = info.rcMonitor;
        let spot = POINT { x: ((r.left + r.right) / 2 - 400).max(r.left + (r.right - r.left) / 4), y: r.top + 2 };
        let hit = WindowFromPoint(spot);
        if hit.0.is_null() {
            return None;
        }
        let top = GetAncestor(hit, GA_ROOT);
        let top = if top.0.is_null() { hit } else { top };
        if own.contains(&top) || !IsWindowVisible(top).as_bool() || IsIconic(top).as_bool() || !fills_screen(top) {
            return None;
        }
        exe_of(top).filter(|app| *app != own_exe())
    }
}

/// Whether a chosen app has its maximized window showing at the top of the screen.
pub fn hiding_front_app(own: &[HWND]) -> bool {
    maximized_at_top(own).is_some_and(|app| contains(&app))
}

/// Shows the list of apps at the pointer; picking one chooses it or lets it go. Returns whether the list changed.
pub fn choose(owner: HWND, own: &[HWND]) -> bool {
    let list = entries(&selected(), &running(own));
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return false;
        };
        for (i, (app, on)) in list.iter().enumerate() {
            let text = HSTRING::from(friendly(app));
            let _ = AppendMenuW(menu, if *on { MF_STRING | MF_CHECKED } else { MF_STRING }, i + 1, &text);
        }
        if list.is_empty() {
            let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, w!("No open apps found"));
        }
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let _ = SetForegroundWindow(owner);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, None, owner, None);
        let _ = PostMessageW(Some(owner), WM_NULL, windows::Win32::Foundation::WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        match (chosen.0 as usize).checked_sub(1).and_then(|i| list.get(i)) {
            Some((app, _)) => {
                toggle(app);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_lower_case_names_without_blanks_or_repeats() {
        assert_eq!(parse("\u{feff}Chrome.exe\n\n code.EXE \nchrome.exe\n"), ["chrome.exe", "code.exe"]);
    }

    /// Lists the apps with a window and the one in front: `cargo test live_apps -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_apps() {
        let apps = running(&[]);
        println!("running: {apps:?}");
        println!("maximized at the top: {:?}", maximized_at_top(&[]));
        assert!(apps.iter().any(|a| a.ends_with(".exe")));
    }

    #[test]
    fn names_read_friendly() {
        assert_eq!(friendly("chrome.exe"), "Chrome");
        assert_eq!(friendly("devenv.exe"), "Devenv");
        assert_eq!(friendly(""), "");
    }

    #[test]
    fn the_menu_lists_chosen_and_running_apps_once_each_by_name() {
        let chosen = vec!["zoom.exe".to_string(), "chrome.exe".to_string()];
        let running = vec!["code.exe".to_string(), "chrome.exe".to_string(), "explorer.exe".to_string()];
        let list = entries(&chosen, &running);
        assert_eq!(list.iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(), ["chrome.exe", "code.exe", "explorer.exe", "zoom.exe"]);
        assert_eq!(list.iter().map(|(_, on)| *on).collect::<Vec<_>>(), [true, false, false, true]);
        let many: Vec<String> = (0..80).map(|i| format!("app{i:02}.exe")).collect();
        assert_eq!(entries(&[], &many).len(), MAX_LISTED);
    }

    /// One test, because it points APPDATA at a scratch folder.
    #[test]
    fn choosing_is_saved_and_survives_a_restart() {
        let _guard = crate::appdata_lock();
        let root = std::env::temp_dir().join(format!("lumi-apps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        unsafe { std::env::set_var("APPDATA", &root) };
        let restart = || SELECTED.with(|s| *s.borrow_mut() = None);
        restart();
        assert!(!contains("chrome.exe"));
        toggle("Chrome.exe");
        toggle("code.exe");
        restart();
        assert_eq!(selected(), ["chrome.exe", "code.exe"]);
        assert!(contains("CHROME.EXE"));
        toggle("chrome.exe");
        restart();
        assert_eq!(selected(), ["code.exe"]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
