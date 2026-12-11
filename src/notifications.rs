//! Windows notifications, read as they arrive so the notch can show them. This only reads: the
//! notification still appears in Windows as usual.

use std::collections::{HashSet, VecDeque};
use std::sync::Mutex;
use std::time::Duration;

use windows::{
    UI::Notifications::{
        KnownNotificationBindings, UserNotification,
        Management::{UserNotificationListener, UserNotificationListenerAccessStatus},
        NotificationKinds,
    },
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, WPARAM},
        Storage::EnhancedStorage::PKEY_AppUserModel_ID,
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance, CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED, StructuredStorage::PropVariantToStringAlloc},
            Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
        },
        UI::{
            Shell::{AO_NONE, ApplicationActivationManager, IApplicationActivationManager, PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow}},
            WindowsAndMessaging::{
                AllowSetForegroundWindow, ASFW_ANY, EnumWindows, GWL_EXSTYLE, GetWindowLongW, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SW_RESTORE, SetForegroundWindow,
                ShowWindow, WM_APP, WS_EX_TOOLWINDOW,
            },
        },
    },
    core::{BOOL, PWSTR},
};

pub const WM_NOTICE: u32 = WM_APP + 7;

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub app: String,
    pub title: String,
    pub body: String,
    /// The toast's id in Windows' list, for taking it out of there.
    pub id: u32,
    /// The app's AppUserModelId, which finds its window or starts it.
    pub aumid: String,
}

static QUEUE: Mutex<VecDeque<Notice>> = Mutex::new(VecDeque::new());

/// A notification nobody has been shown yet, oldest first.
pub fn take() -> Option<Notice> {
    QUEUE.lock().ok().and_then(|mut q| q.pop_front())
}

/// Opens the app a notification came from: brings its window forward (restoring it when it is minimised),
/// or starts the app. It runs on its own thread, because starting an app can take a moment.
pub fn open_app(notice: &Notice) {
    let notice = notice.clone();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if let Some(window) = find_window(&notice) {
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            let _ = SetForegroundWindow(window);
        } else if !notice.aumid.is_empty()
            && let Ok(manager) = CoCreateInstance::<_, IApplicationActivationManager>(&ApplicationActivationManager, None, CLSCTX_ALL)
        {
            let _ = manager.ActivateApplication(&windows::core::HSTRING::from(notice.aumid.as_str()), windows::core::PCWSTR::null(), AO_NONE);
        }
    });
}

/// Takes a notification out of Windows' own list too.
pub fn remove_from_windows(id: u32) {
    std::thread::spawn(move || {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        if let Ok(listener) = UserNotificationListener::Current() {
            let _ = listener.RemoveNotification(id);
        }
    });
}

/// Lower case without spaces, for comparing an app's name with a program's file name.
fn squash(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Whether a program called `stem` is the app called `app` (one name holds the other, both long enough to mean it).
fn same_app(app: &str, stem: &str) -> bool {
    let (a, s) = (squash(app), squash(stem));
    a.len() >= 4 && s.len() >= 4 && (a == s || a.contains(&s) || s.contains(&a))
}

struct Search<'a> {
    notice: &'a Notice,
    by_id: Option<HWND>,
    by_name: Option<HWND>,
}

/// The window to bring forward: one whose AppUserModelId is the notification's, else the first window of
/// a program named like the app.
fn find_window(notice: &Notice) -> Option<HWND> {
    unsafe extern "system" fn each(window: HWND, lparam: LPARAM) -> BOOL {
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        unsafe {
            if !IsWindowVisible(window).as_bool() || GetWindowTextLengthW(window) == 0 || GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
                return true.into();
            }
            if !search.notice.aumid.is_empty() && window_aumid(window).as_deref() == Some(search.notice.aumid.as_str()) {
                search.by_id = Some(window);
                return false.into();
            }
            if search.by_name.is_none() && program_of(window).is_some_and(|stem| same_app(&search.notice.app, &stem)) {
                search.by_name = Some(window);
            }
        }
        true.into()
    }
    let mut search = Search { notice, by_id: None, by_name: None };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut search as *mut Search as isize));
    }
    search.by_id.or(search.by_name)
}

unsafe fn window_aumid(window: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(window).ok()?;
        let value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let text = PropVariantToStringAlloc(&value).ok()?;
        let out = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as *const _));
        out.filter(|s| !s.is_empty())
    }
}

/// The file name, without its extension, of the program that owns `window`.
unsafe fn program_of(window: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(process);
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        ok.then(|| std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned())).flatten()
    }
}

/// The first line of text is the title and the rest the message, without stray blanks.
fn split_texts(texts: &[String]) -> (String, String) {
    let mut lines = texts.iter().map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty());
    let title = lines.next().unwrap_or_default();
    (title, lines.collect::<Vec<_>>().join(" "))
}

fn read(n: &UserNotification) -> Option<(u32, Notice)> {
    let id = n.Id().ok()?;
    let app = n.AppInfo().and_then(|a| a.DisplayInfo()).and_then(|d| d.DisplayName()).map(|s| s.to_string_lossy()).unwrap_or_default();
    let mut texts = Vec::new();
    if let Ok(bindings) = n.Notification().and_then(|x| x.Visual()).and_then(|v| v.Bindings()) {
        for b in bindings {
            if let Ok(elements) = b.GetTextElements() {
                texts.extend(elements.into_iter().map(|e| e.Text().map(|s| s.to_string_lossy()).unwrap_or_default()));
            }
        }
    }
    let aumid = n.AppInfo().and_then(|a| a.AppUserModelId()).map(|s| s.to_string_lossy()).unwrap_or_default();
    let (title, body) = split_texts(&texts);
    Some((id, Notice { app, title, body, id, aumid }))
}

/// Starts the reader: it looks twice a second (the change event is not available to an app like
/// this) and posts `WM_NOTICE` to `hwnd` for every new notification. What is already in the
/// Action Center when it starts is not shown.
pub fn start(hwnd: HWND) {
    let target = hwnd.0 as isize;
    std::thread::spawn(move || {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let Ok(listener) = UserNotificationListener::Current() else {
            return;
        };
        if listener.GetAccessStatus().ok() != Some(UserNotificationListenerAccessStatus::Allowed) {
            let allowed = listener.RequestAccessAsync().and_then(|op| op.join()).ok() == Some(UserNotificationListenerAccessStatus::Allowed);
            if !allowed {
                return;
            }
        }
        let _ = KnownNotificationBindings::ToastGeneric();
        let mut seen: HashSet<u32> = HashSet::new();
        let mut baseline = true;
        loop {
            if let Ok(list) = listener.GetNotificationsAsync(NotificationKinds::Toast).and_then(|op| op.join()) {
                let mut current = HashSet::new();
                for n in list {
                    let Some((id, notice)) = read(&n) else { continue };
                    current.insert(id);
                    if seen.insert(id) && !baseline && !(notice.title.is_empty() && notice.body.is_empty()) {
                        if let Ok(mut q) = QUEUE.lock() {
                            // When the island is busy and the queue is full, the oldest makes room for the newest.
                            if q.len() >= 20 {
                                q.pop_front();
                            }
                            q.push_back(notice);
                        }
                        unsafe {
                            let _ = PostMessageW(Some(HWND(target as *mut _)), WM_NOTICE, WPARAM(0), LPARAM(0));
                        }
                    }
                }
                // Ones that were dismissed can be forgotten, so the set does not grow forever.
                seen.retain(|id| current.contains(id));
                baseline = false;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_first_line_is_the_title_and_blanks_are_dropped() {
        assert_eq!(split_texts(&texts(&["  Sana  ", "\n\t\t\t", "Are you free\nat 3?", "   "])), ("Sana".to_string(), "Are you free at 3?".to_string()));
        assert_eq!(split_texts(&texts(&["Only a title"])), ("Only a title".to_string(), String::new()));
        assert_eq!(split_texts(&[]), (String::new(), String::new()));
    }

    /// Reads this PC's notification center, without showing any: `cargo test live_notifications -- --ignored --nocapture`.
    #[test]
    fn an_app_is_told_from_its_program_by_name() {
        assert!(same_app("GodotHub", "godothub"));
        assert!(same_app("Google Chrome", "chrome"));
        assert!(!same_app("Windows Security", "explorer"));
        assert!(!same_app("Zip", "zipper"), "names under four letters never match");
    }

    /// Prints the ids and text sizes of notifications that appear in the next ten seconds.
    #[test]
    #[ignore]
    fn watch_new_notifications() {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let listener = UserNotificationListener::Current().expect("listener");
        let mut seen = HashSet::new();
        for round in 0..20 {
            let list = listener.GetNotificationsAsync(NotificationKinds::Toast).and_then(|op| op.join()).expect("list");
            for n in list {
                if let Some((id, notice)) = read(&n) && seen.insert(id) && round > 0 {
                    println!("new {id}: {} title {} body {}", notice.app, notice.title.len(), notice.body.len());
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    #[test]
    #[ignore]
    fn live_notifications() {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let listener = UserNotificationListener::Current().expect("listener");
        println!("access: {:?}", listener.GetAccessStatus());
        let list = listener.GetNotificationsAsync(NotificationKinds::Toast).and_then(|op| op.join()).expect("list");
        let parsed = list.into_iter().filter_map(|n| read(&n).map(|(id, notice)| (id, notice.app, notice.aumid))).collect::<Vec<_>>();
        // Only the ids and the apps are printed, never the texts.
        for (id, app, aumid) in &parsed {
            println!("{id}: {app} = {aumid}");
        }
        println!("{} notifications read", parsed.len());
    }
}
