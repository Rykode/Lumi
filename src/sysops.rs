//! Things the search row does to the PC and its windows: snap the window you were in, set the volume, switch Wi-Fi
//! and Bluetooth, end a program, empty the temp folder, tell your address. They start with a word an app could be
//! called, so their rows go under the apps. The ones that lose something or cut a connection ask for a second
//! Enter first.

use std::path::Path;
use std::time::{Duration, Instant};

use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::{
        Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
        Gdi::{GetMonitorInfoW, MONITORINFO, MONITOR_DEFAULTTONEAREST, MonitorFromWindow},
    },
    UI::WindowsAndMessaging::{GetWindowRect, IsIconic, IsWindowVisible, IsZoomed, SW_MAXIMIZE, SW_RESTORE, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow},
};

use crate::instant::row;
use crate::launcher::catalog::Entry;

// ---- Snapping the window you were in ----------------------------------------------------------

/// Where a layout puts a window in the monitor's work area: fractions of its width and height.
type Fractions = (f32, f32, f32, f32);

const LAYOUTS: &[(&str, &[&str], Fractions)] = &[
    ("left", &["l", "lefthalf"], (0.0, 0.0, 0.5, 1.0)),
    ("right", &["r", "righthalf"], (0.5, 0.0, 0.5, 1.0)),
    ("top", &["t", "up"], (0.0, 0.0, 1.0, 0.5)),
    ("bottom", &["b", "down"], (0.0, 0.5, 1.0, 0.5)),
    ("max", &["maximize", "full", "fullscreen"], (0.0, 0.0, 1.0, 1.0)),
    ("center", &["centre", "middle"], (0.2, 0.1, 0.6, 0.8)),
    ("topleft", &["tl"], (0.0, 0.0, 0.5, 0.5)),
    ("topright", &["tr"], (0.5, 0.0, 0.5, 0.5)),
    ("bottomleft", &["bl"], (0.0, 0.5, 0.5, 0.5)),
    ("bottomright", &["br"], (0.5, 0.5, 0.5, 0.5)),
    ("leftthird", &["l3", "third1"], (0.0, 0.0, 1.0 / 3.0, 1.0)),
    ("middlethird", &["m3", "third2"], (1.0 / 3.0, 0.0, 1.0 / 3.0, 1.0)),
    ("rightthird", &["r3", "third3"], (2.0 / 3.0, 0.0, 1.0 / 3.0, 1.0)),
    ("restore", &["normal", "unmax"], (0.0, 0.0, 0.0, 0.0)),
];

/// The rectangle (left, top, width, height) of a layout in a work area.
fn place(layout: Fractions, work: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let (l, t, r, b) = work;
    let (w, h) = ((r - l) as f32, (b - t) as f32);
    let x0 = l + (layout.0 * w).round() as i32;
    let y0 = t + (layout.1 * h).round() as i32;
    let x1 = l + ((layout.0 + layout.2) * w).round() as i32;
    let y1 = t + ((layout.1 + layout.3) * h).round() as i32;
    (x0, y0, x1 - x0, y1 - y0)
}

fn layout_rows(rest: &str) -> Vec<Entry> {
    let wanted = rest.trim().to_lowercase().replace(' ', "");
    let mut found: Vec<&(&str, &[&str], Fractions)> = LAYOUTS.iter().filter(|(name, aliases, _)| wanted.is_empty() || name.starts_with(&wanted) || aliases.contains(&wanted.as_str())).collect();
    // An exact name or alias leads.
    found.sort_by_key(|(name, aliases, _)| !(*name == wanted || aliases.contains(&wanted.as_str())));
    found.into_iter().take(crate::dashboard::LAUNCH_ROWS).map(|(name, _, _)| row("snap", format!("Snap the window {}", describe(name)), name, "Enter moves it")).collect()
}

fn describe(name: &str) -> &'static str {
    match name {
        "left" => "to the left half",
        "right" => "to the right half",
        "top" => "to the top half",
        "bottom" => "to the bottom half",
        "max" => "to full size",
        "center" => "to the middle",
        "topleft" => "to the top left",
        "topright" => "to the top right",
        "bottomleft" => "to the bottom left",
        "bottomright" => "to the bottom right",
        "leftthird" => "to the left third",
        "middlethird" => "to the middle third",
        "rightthird" => "to the right third",
        _ => "back to its own size",
    }
}

/// The names a layout goes by, for plugins to check against.
pub fn layout_names() -> Vec<&'static str> {
    LAYOUTS.iter().map(|l| l.0).collect()
}

/// Moves the window in front now (for a button on the island, which does not take the focus). Whether it could.
pub fn snap_foreground(name: &str) -> bool {
    snap_window(unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }, name)
}

/// Moves the window that had the keyboard before the search row took it. Whether it could.
fn snap(name: &str) -> bool {
    let hwnd = crate::window::window_before();
    snap_window(hwnd, name)
}

fn snap_window(hwnd: HWND, name: &str) -> bool {
    let Some((_, _, layout)) = LAYOUTS.iter().find(|(n, _, _)| *n == name) else { return false };
    if hwnd.0.is_null() || unsafe { !IsWindowVisible(hwnd).as_bool() } {
        return false;
    }
    unsafe {
        if name == "max" {
            return ShowWindow(hwnd, SW_MAXIMIZE).as_bool() || IsZoomed(hwnd).as_bool();
        }
        // A maximized or minimized window is brought back first, or it ignores where it is put.
        if IsZoomed(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        if name == "restore" {
            return true;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return false;
        }
        let w = info.rcWork;
        let (x, y, width, height) = place(*layout, (w.left, w.top, w.right, w.bottom));
        // The visible frame is inside the window's own rectangle by the invisible borders; they are given back.
        let (mut own, mut seen) = (RECT::default(), RECT::default());
        if GetWindowRect(hwnd, &mut own).is_err() {
            return false;
        }
        let have = DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut seen as *mut RECT).cast(), size_of::<RECT>() as u32).is_ok();
        let (dl, dt, dr, db) = if have { (seen.left - own.left, seen.top - own.top, own.right - seen.right, own.bottom - seen.bottom) } else { (0, 0, 0, 0) };
        SetWindowPos(hwnd, None, x - dl, y - dt, width + dl + dr, height + dt + db, SWP_NOZORDER | SWP_NOACTIVATE).is_ok()
    }
}

// ---- Volume, address, radios ------------------------------------------------------------------

fn volume_rows(rest: &str) -> Vec<Entry> {
    match rest.trim().trim_end_matches('%').parse::<u32>() {
        Ok(n) if n <= 100 => vec![row("volume", format!("Set the volume to {n}%"), &n.to_string(), "Enter sets it")],
        _ => Vec::new(),
    }
}

fn address_rows() -> Vec<Entry> {
    match crate::phone::lan_address() {
        Some(ip) => vec![row("calc", ip.to_string(), &ip.to_string(), "Your address on this network \u{b7} Enter copies")],
        None => Vec::new(),
    }
}

fn radio_rows(rest: &str, name: &str, key: &str) -> Vec<Entry> {
    let on = match rest.trim().to_lowercase().as_str() {
        "on" => vec![true],
        "off" => vec![false],
        "" => vec![false, true],
        _ => return Vec::new(),
    };
    on.into_iter().map(|on| row("radio", format!("Turn {name} {}", if on { "on" } else { "off" }), &format!("{key}\u{2}{}", u8::from(on)), if on { "Enter does it" } else { "Press Enter twice" })).collect()
}

fn set_radio(kind: &str, on: bool) -> bool {
    use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
    let want = if kind == "wifi" { RadioKind::WiFi } else { RadioKind::Bluetooth };
    let Ok(op) = Radio::RequestAccessAsync() else { return false };
    if op.join().ok() != Some(RadioAccessStatus::Allowed) {
        return false;
    }
    let Ok(list) = Radio::GetRadiosAsync().and_then(|o| o.join()) else { return false };
    let mut done = false;
    for radio in list {
        if radio.Kind().ok() == Some(want) {
            let state = if on { RadioState::On } else { RadioState::Off };
            done |= radio.SetStateAsync(state).and_then(|o| o.join()).is_ok_and(|s| s == RadioAccessStatus::Allowed);
        }
    }
    done
}

// ---- Ending a program -------------------------------------------------------------------------

/// Programs that are never ended from here: the system's own, the shell and Lumi.
const PROTECTED: &[&str] = &["system", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe", "svchost.exe", "dwm.exe", "explorer.exe", "fontdrvhost.exe", "registry", "memory compression", "lumi.exe", "lumi_live.exe", "taskhostw.exe", "sihost.exe", "ctfmon.exe"];

/// The running programs whose name starts with `prefix`: the name with how many there are.
fn programs(prefix: &str) -> Vec<(String, usize)> {
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    let mut counts: Vec<(String, usize)> = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return counts };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut entry).is_ok();
        while ok {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
            if name.starts_with(prefix) && !PROTECTED.contains(&name.as_str()) {
                match counts.iter_mut().find(|(n, _)| *n == name) {
                    Some(c) => c.1 += 1,
                    None => counts.push((name, 1)),
                }
            }
            ok = Process32NextW(snap, &mut entry).is_ok();
        }
        let _ = windows::Win32::Foundation::CloseHandle(snap);
    }
    counts.sort_by(|a, b| a.0.cmp(&b.0));
    counts
}

fn kill_rows(rest: &str) -> Vec<Entry> {
    let prefix = rest.trim().to_lowercase();
    if prefix.len() < 2 {
        return Vec::new();
    }
    programs(&prefix)
        .into_iter()
        .take(crate::dashboard::LAUNCH_ROWS)
        .map(|(name, n)| row("kill", format!("End {name}{}", if n > 1 { format!(" ({n} running)") } else { String::new() }), &name, "Press Enter twice"))
        .collect()
}

/// Ends every program called `name` that is not protected. How many were ended.
fn end_program(name: &str) -> usize {
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    let name = name.to_lowercase();
    if PROTECTED.contains(&name.as_str()) {
        return 0;
    }
    let mut ended = 0;
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return 0 };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut entry).is_ok();
        while ok {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase() == name
                && let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, entry.th32ProcessID)
            {
                if TerminateProcess(handle, 1).is_ok() {
                    ended += 1;
                }
                let _ = windows::Win32::Foundation::CloseHandle(handle);
            }
            ok = Process32NextW(snap, &mut entry).is_ok();
        }
        let _ = windows::Win32::Foundation::CloseHandle(snap);
    }
    ended
}

// ---- The temp folder --------------------------------------------------------------------------

/// The newest change to anything in `path`, looking through its folders, or None when the look ran past
/// `deadline` or could not be made (then it is left alone).
fn newest_touch(path: &Path, deadline: Instant) -> Option<std::time::SystemTime> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    let mut newest = meta.modified().ok()?;
    if meta.is_dir() && !meta.file_type().is_symlink() {
        for item in std::fs::read_dir(path).ok()?.flatten() {
            if Instant::now() > deadline {
                return None;
            }
            newest = newest.max(newest_touch(&item.path(), deadline)?);
        }
    }
    Some(newest)
}

/// Removes what is in `dir` and has not been touched, anywhere inside it, for `older_than`, except the names in
/// `keep`, for as long as `budget` allows. Gives the number of items removed and the bytes they held.
fn empty_dir(dir: &Path, older_than: Duration, keep: &[&str], budget: Duration) -> (usize, u64) {
    let deadline = Instant::now() + budget;
    let (mut count, mut bytes) = (0, 0);
    let Ok(read) = std::fs::read_dir(dir) else { return (0, 0) };
    for item in read.flatten() {
        if Instant::now() > deadline {
            break;
        }
        let name = item.file_name().to_string_lossy().to_lowercase();
        if keep.iter().any(|k| name.starts_with(k)) {
            continue;
        }
        let path = item.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        if newest_touch(&path, deadline).and_then(|t| t.elapsed().ok()).is_none_or(|age| age < older_than) {
            continue;
        }
        let size = if meta.is_dir() { folder_size(&path) } else { meta.len() };
        let gone = if meta.is_dir() && !meta.file_type().is_symlink() { std::fs::remove_dir_all(&path).is_ok() } else { std::fs::remove_file(&path).is_ok() };
        if gone {
            count += 1;
            bytes += size;
        }
    }
    (count, bytes)
}

fn folder_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir).map_or(0, |r| r.flatten().map(|e| e.metadata().map_or(0, |m| if m.is_dir() { folder_size(&e.path()) } else { m.len() })).sum())
}

/// Empties the temp folder on a thread of its own, and says how it went when it is done. What Lumi keeps there (the
/// phone's files) stays, and so does anything with a change in the last day.
fn empty_temp() {
    std::thread::spawn(|| {
        let (count, bytes) = empty_dir(&std::env::temp_dir(), Duration::from_secs(24 * 3600), &["lumi"], Duration::from_secs(60));
        crate::instant::say_later("Temp folder", &format!("{count} items, {} freed", crate::downloads::bytes_text(bytes)));
    });
}

// ---- The rows, and what Enter does ------------------------------------------------------------

pub fn rows(text: &str) -> Vec<Entry> {
    let lower = text.trim().to_lowercase();
    let (word, rest) = lower.split_once(char::is_whitespace).map_or((lower.as_str(), ""), |(w, r)| (w, r.trim()));
    match word {
        // Without a word after them these are the start of an app's name (win, window, move): no rows yet.
        "snap" | "move" | "window" | "win" if !rest.is_empty() || text.ends_with(' ') => layout_rows(rest),
        "ocr" | "grab" | "scan" | "read" if rest.is_empty() || rest == "text" || rest == "screen" => vec![row("grab", "Read text from the screen".to_string(), "", "Drag a box over it \u{b7} Enter starts")],
        "vol" | "volume" => volume_rows(rest),
        "ip" => address_rows(),
        "my" if rest == "ip" => address_rows(),
        "wifi" | "wi-fi" => radio_rows(rest, "Wi-Fi", "wifi"),
        "bluetooth" | "bt" => radio_rows(rest, "Bluetooth", "bluetooth"),
        "kill" | "end" | "quit" => kill_rows(rest),
        "empty" if rest == "temp" || rest == "temp folder" => vec![row("temp", "Empty the temp folder".to_string(), "", "Files older than a day \u{b7} Press Enter twice")],
        "temp" if rest.is_empty() => vec![row("temp", "Empty the temp folder".to_string(), "", "Files older than a day \u{b7} Press Enter twice")],
        _ => Vec::new(),
    }
}

thread_local! {
    static PENDING: std::cell::RefCell<Option<(String, Instant)>> = const { std::cell::RefCell::new(None) };
}

/// Whether this is the second Enter on the same row within a few seconds.
pub(crate) fn confirmed(key: &str, at: Instant) -> bool {
    PENDING.with(|p| {
        let mut p = p.borrow_mut();
        if p.as_ref().is_some_and(|(k, when)| k == key && at.saturating_duration_since(*when) < Duration::from_secs(6)) {
            *p = None;
            true
        } else {
            *p = Some((key.to_string(), at));
            false
        }
    })
}

/// Does what a row asks. False when it only asked to be confirmed.
pub fn run(tag: &str, payload: &str, at: Instant) -> bool {
    use crate::instant::say;
    match tag {
        "snap" => {
            if !snap(payload) {
                say("Could not move that window", "It may belong to an app with more rights than Lumi", false);
            }
        }
        "volume" => {
            if let Ok(n) = payload.parse::<u32>() {
                crate::audio::set_volume("", true, n as f32 / 100.0);
                say("Volume", &format!("{n}%"), false);
            }
        }
        "grab" => crate::grab::start(),
        "radio" => {
            let (kind, on) = payload.split_once('\u{2}').unwrap_or((payload, "1"));
            let on = on == "1";
            if !on && !confirmed(&format!("radio{payload}"), at) {
                say("Sure?", "Press Enter again", false);
                return false;
            }
            let label = if kind == "wifi" { "Wi-Fi" } else { "Bluetooth" };
            let kind = kind.to_string();
            // Asking Windows can take a moment, so it is not done on the interface's thread.
            std::thread::spawn(move || {
                let _ = set_radio(&kind, on);
            });
            say(label, if on { "Turning on" } else { "Turning off" }, false);
        }
        "kill" => {
            if !confirmed(&format!("kill{payload}"), at) {
                say("Sure?", &format!("Press Enter again to end {payload}"), false);
                return false;
            }
            let n = end_program(payload);
            say(if n > 0 { "Ended" } else { "Could not end it" }, payload, false);
        }
        "temp" => {
            if !confirmed("temp", at) {
                say("Sure?", "Press Enter again", false);
                return false;
            }
            empty_temp();
            say("Temp folder", "Emptying it", false);
        }
        _ => {}
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_fill_the_work_area_by_fractions() {
        let work = (0, 0, 1920, 1040);
        assert_eq!(place(LAYOUTS[0].2, work), (0, 0, 960, 1040));
        assert_eq!(place(LAYOUTS[1].2, work), (960, 0, 960, 1040));
        assert_eq!(place(LAYOUTS[9].2, work), (960, 520, 960, 520));
        let thirds: Vec<(i32, i32, i32, i32)> = LAYOUTS[10..13].iter().map(|l| place(l.2, work)).collect();
        assert_eq!(thirds.iter().map(|t| t.2).sum::<i32>(), 1920, "the thirds add up");
        assert_eq!(thirds[1].0, thirds[0].0 + thirds[0].2);
        // On a monitor that starts to the right of another, and below the taskbar offset.
        assert_eq!(place(LAYOUTS[0].2, (1920, 40, 3840, 1080)), (1920, 40, 960, 1040));
    }

    #[test]
    fn rows_come_from_the_word_and_what_follows() {
        let titles = |t: &str| rows(t).into_iter().map(|r| r.name).collect::<Vec<_>>();
        assert_eq!(titles("snap left")[0], "Snap the window to the left half");
        assert_eq!(titles("snap tl"), ["Snap the window to the top left"]);
        assert!(titles("snap ").len() >= 6, "a space after it asks for the list");
        assert!(titles("snap").is_empty() && titles("win").is_empty());
        assert_eq!(titles("vol 30"), ["Set the volume to 30%"]);
        assert!(titles("vol 300").is_empty() && titles("vol x").is_empty());
        assert_eq!(titles("wifi off"), ["Turn Wi-Fi off"]);
        assert_eq!(titles("bluetooth"), ["Turn Bluetooth off", "Turn Bluetooth on"]);
        assert_eq!(titles("empty temp"), ["Empty the temp folder"]);
        assert!(titles("git").is_empty() && titles("snapchat").is_empty() && titles("kill").is_empty() && titles("empty").is_empty());
    }

    #[test]
    fn the_second_enter_on_the_same_row_confirms() {
        let t = Instant::now();
        assert!(!confirmed("a", t));
        assert!(confirmed("a", t));
        assert!(!confirmed("a", t), "it asks again after it was done");
        assert!(!confirmed("b", t) && !confirmed("a", t), "a different row starts over");
    }

    #[test]
    fn the_temp_folder_keeps_what_is_new_and_what_is_lumis() {
        let dir = std::env::temp_dir().join(format!("lumi_empty_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Lumi")).unwrap();
        std::fs::create_dir_all(dir.join("old_folder")).unwrap();
        std::fs::write(dir.join("old_folder").join("a.txt"), b"12345").unwrap();
        std::fs::write(dir.join("old.txt"), b"1234567890").unwrap();
        std::fs::write(dir.join("Lumi").join("phone.txt"), b"x").unwrap();
        // Nothing is a day old, so nothing goes.
        assert_eq!(empty_dir(&dir, Duration::from_secs(86_400), &["lumi"], Duration::from_secs(5)), (0, 0));
        // With no age limit everything but Lumi's goes.
        let (count, bytes) = empty_dir(&dir, Duration::ZERO, &["lumi"], Duration::from_secs(5));
        assert_eq!((count, bytes), (2, 15));
        assert!(dir.join("Lumi").join("phone.txt").exists() && !dir.join("old.txt").exists() && !dir.join("old_folder").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_is_as_new_as_the_newest_thing_in_it() {
        let dir = std::env::temp_dir().join(format!("lumi_newest_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a").join("b")).unwrap();
        let old = std::time::SystemTime::now() - Duration::from_secs(3 * 86_400);
        let deep = dir.join("a").join("b").join("log.txt");
        std::fs::write(&deep, b"x").unwrap();
        std::fs::File::options().write(true).open(&deep).unwrap().set_modified(old).unwrap();
        // The folders were just made, so they count as new; the file alone is old.
        assert!(newest_touch(&dir, Instant::now() + Duration::from_secs(5)).unwrap().elapsed().unwrap() < Duration::from_secs(3600));
        assert!(newest_touch(&deep, Instant::now() + Duration::from_secs(5)).unwrap().elapsed().unwrap() > Duration::from_secs(86_400));
        assert!(newest_touch(&dir, Instant::now() - Duration::from_secs(1)).is_none(), "out of time means leave it");
        assert_eq!(empty_dir(&dir, Duration::from_secs(86_400), &[], Duration::from_secs(5)), (0, 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn programs_are_listed_and_the_system_ones_are_not() {
        // The test program itself is running, and nothing protected is ever offered.
        let me = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().to_lowercase();
        assert!(programs(&me[..2.min(me.len())]).iter().any(|(n, _)| *n == me));
        assert!(programs("").iter().all(|(n, _)| !PROTECTED.contains(&n.as_str())));
        assert_eq!(end_program("explorer.exe"), 0);
        assert_eq!(end_program("lumi.exe"), 0);
    }
}
