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
        Foundation::{HWND, LPARAM, WPARAM},
        System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
        UI::WindowsAndMessaging::{PostMessageW, WM_APP},
    },
};

pub const WM_NOTICE: u32 = WM_APP + 7;

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub app: String,
    pub title: String,
    pub body: String,
}

static QUEUE: Mutex<VecDeque<Notice>> = Mutex::new(VecDeque::new());

/// A notification nobody has been shown yet, oldest first.
pub fn take() -> Option<Notice> {
    QUEUE.lock().ok().and_then(|mut q| q.pop_front())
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
    let (title, body) = split_texts(&texts);
    Some((id, Notice { app, title, body }))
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
                            q.push_back(notice);
                            q.truncate(20);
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
    #[ignore]
    fn live_notifications() {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let listener = UserNotificationListener::Current().expect("listener");
        println!("access: {:?}", listener.GetAccessStatus());
        let list = listener.GetNotificationsAsync(NotificationKinds::Toast).and_then(|op| op.join()).expect("list");
        let parsed = list.into_iter().filter_map(|n| read(&n)).count();
        println!("{parsed} notifications read");
    }
}
