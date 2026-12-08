//! When the notch is on screen: hidden by hand from the tray, or hidden over a full-screen app,
//! with a peek when the pointer goes to the top edge.

use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, MonitorFromWindow},
    UI::WindowsAndMessaging::{
        GWL_STYLE, GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowLongW, GetWindowRect, IsIconic, IsWindowVisible, WS_CAPTION,
    },
};

#[derive(Default, Debug)]
pub struct Visibility {
    /// Hidden from the tray menu.
    pub manual: bool,
    /// A full-screen app is in front (and hiding over those is switched on).
    pub fullscreen: bool,
    /// The pointer went to the top edge, so the notch is shown over the full-screen app.
    pub peek: bool,
}

impl Visibility {
    pub fn shown(&self) -> bool {
        !self.manual && (!self.fullscreen || self.peek)
    }

    /// A new full-screen state. Leaving full screen ends a peek.
    pub fn set_fullscreen(&mut self, on: bool) {
        self.fullscreen = on;
        if !on {
            self.peek = false;
        }
    }
}

type Edges = (i32, i32, i32, i32);

/// Whether a window with these edges covers its whole monitor, taskbar included.
fn covers(window: Edges, monitor: Edges) -> bool {
    window.0 <= monitor.0 && window.1 <= monitor.1 && window.2 >= monitor.2 && window.3 >= monitor.3
}

/// A caption means an ordinary window, even a maximised one on a screen whose taskbar hides itself.
fn is_full_screen(window: Edges, monitor: Edges, has_caption: bool) -> bool {
    !has_caption && covers(window, monitor)
}

/// Windows that fill the screen without being an app in front of it.
fn is_shell(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "XamlExplorerHostIslandWindow")
}

/// Whether a full-screen app is in front on the primary monitor, where the notch lives.
pub fn full_screen_app_in_front(own: &[HWND]) -> bool {
    unsafe {
        let front = GetForegroundWindow();
        if front.0.is_null() || own.contains(&front) || !IsWindowVisible(front).as_bool() || IsIconic(front).as_bool() {
            return false;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(front, &mut class).max(0) as usize;
        if is_shell(&String::from_utf16_lossy(&class[..n])) {
            return false;
        }
        let primary = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        if MonitorFromWindow(front, MONITOR_DEFAULTTONULL) != primary {
            return false;
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut rect = RECT::default();
        if !GetMonitorInfoW(primary, &mut info).as_bool() || GetWindowRect(front, &mut rect).is_err() {
            return false;
        }
        let caption = GetWindowLongW(front, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        let m = info.rcMonitor;
        is_full_screen((rect.left, rect.top, rect.right, rect.bottom), (m.left, m.top, m.right, m.bottom), caption)
    }
}

/// The pointer is at the top edge, near the middle of the screen, where the notch would be.
pub fn at_the_top(cursor: (i32, i32), monitor: Edges, scale: f32) -> bool {
    let middle = (monitor.0 + monitor.2) / 2;
    cursor.1 <= monitor.1 + 1 && (cursor.0 - middle).abs() <= (160.0 * scale) as i32
}

/// While peeking, the notch stays until the pointer is well clear of it.
pub fn still_near(cursor: (i32, i32), monitor: Edges, scale: f32, bottom: f32) -> bool {
    let middle = (monitor.0 + monitor.2) / 2;
    cursor.1 <= monitor.1 + ((bottom + 24.0) * scale) as i32 && (cursor.0 - middle).abs() <= (360.0 * scale) as i32
}

/// The pointer and the primary monitor's edges, for the two checks above.
pub fn pointer_and_monitor() -> Option<((i32, i32), Edges)> {
    unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p).ok()?;
        let primary = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(primary, &mut info).as_bool().then_some(())?;
        let m = info.rcMonitor;
        Some(((p.x, p.y), (m.left, m.top, m.right, m.bottom)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Edges = (0, 0, 1920, 1080);

    #[test]
    fn only_a_captionless_window_over_the_whole_screen_is_full_screen() {
        assert!(is_full_screen(SCREEN, SCREEN, false));
        assert!(is_full_screen((-8, -8, 1928, 1088), SCREEN, false), "a window a little bigger than the screen");
        assert!(!is_full_screen((0, 0, 1920, 1040), SCREEN, false), "maximised above the taskbar");
        assert!(!is_full_screen(SCREEN, SCREEN, true), "maximised with the taskbar hidden still has its caption");
        assert!(!is_full_screen((100, 100, 900, 700), SCREEN, false));
    }

    #[test]
    fn the_desktop_and_taskbar_are_not_apps() {
        assert!(is_shell("Progman") && is_shell("WorkerW") && is_shell("Shell_TrayWnd"));
        assert!(!is_shell("Chrome_WidgetWin_1"));
    }

    #[test]
    fn the_notch_shows_unless_hidden_or_covered_and_a_peek_brings_it_back() {
        let mut v = Visibility::default();
        assert!(v.shown());
        v.set_fullscreen(true);
        assert!(!v.shown());
        v.peek = true;
        assert!(v.shown());
        v.set_fullscreen(false);
        assert!(!v.peek, "leaving full screen ends the peek");
        v.manual = true;
        assert!(!v.shown());
        v.set_fullscreen(true);
        v.peek = true;
        assert!(!v.shown(), "hidden from the tray stays hidden even when peeking");
    }

    #[test]
    fn the_top_edge_near_the_middle_peeks_and_moving_away_lets_go() {
        assert!(at_the_top((960, 0), SCREEN, 1.0));
        assert!(at_the_top((1000, 1), SCREEN, 1.0));
        assert!(!at_the_top((960, 6), SCREEN, 1.0), "not at the edge");
        assert!(!at_the_top((200, 0), SCREEN, 1.0), "not near the notch");
        assert!(still_near((960, 120), SCREEN, 1.0, 270.0));
        assert!(!still_near((960, 400), SCREEN, 1.0, 270.0));
        assert!(!still_near((100, 50), SCREEN, 1.0, 270.0));
    }
}
