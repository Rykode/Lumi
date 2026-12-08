//! The Win32 side: a borderless, topmost, no-focus window with no GDI surface
//! (DirectComposition draws into it), plus the message handler.

use std::cell::{Cell, RefCell};

use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

use crate::island::{CANVAS_H, CANVAS_W, Island, TOP_MARGIN};

// Not exported by the windows crate's feature set; value from winuser.h.
const WM_MOUSELEAVE: u32 = 0x02A3;

// State shared between the window procedure and the main loop. Both run on the
// same thread, and each borrow is short, so RefCell/Cell are enough.
thread_local! {
    pub static ISLAND: RefCell<Island> = RefCell::new(Island::new());
    /// Set by the window procedure when the monitor layout or DPI changed.
    pub static RELAYOUT: Cell<bool> = const { Cell::new(false) };
    static TRACKING_LEAVE: Cell<bool> = const { Cell::new(false) };
}

pub fn with_island<R>(f: impl FnOnce(&mut Island) -> R) -> R {
    ISLAND.with(|i| f(&mut i.borrow_mut()))
}

pub fn create() -> Result<HWND> {
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class_name = w!("LumiIsland");
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(Error::from_thread());
        }
        CreateWindowExW(
            // NOREDIRECTIONBITMAP: no GDI surface, DirectComposition owns the pixels.
            // TOOLWINDOW: no taskbar button / Alt-Tab entry. NOACTIVATE: never steals focus.
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name,
            w!("Lumi"),
            WS_POPUP,
            0,
            0,
            100,
            100,
            None,
            None,
            Some(hinstance),
            None,
        )
    }
}

/// Place the canvas top-centre on the primary monitor and size it for that
/// monitor's DPI. Returns (width_px, height_px, scale).
pub fn layout(hwnd: HWND) -> Result<(u32, u32, f32)> {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(monitor, &mut info).ok()?;
        let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y)?;
        let scale = dpi_x as f32 / 96.0;

        let w = (CANVAS_W * scale).round() as i32;
        let h = (CANVAS_H * scale).round() as i32;
        let x = info.rcMonitor.left + ((info.rcMonitor.right - info.rcMonitor.left) - w) / 2;
        let y = info.rcMonitor.top + (TOP_MARGIN * scale).round() as i32;
        SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE)?;
        Ok((w as u32, h as u32, scale))
    }
}

/// Clip the window to the pill (plus a small margin for anti-aliasing). This is
/// what makes everything outside the pill click-through to the apps beneath,
/// including other processes.
pub fn apply_region(hwnd: HWND, rect: (f32, f32, f32, f32), radius: f32) {
    const PAD: i32 = 2;
    unsafe {
        let rgn = CreateRoundRectRgn(
            rect.0.floor() as i32 - PAD,
            rect.1.floor() as i32 - PAD,
            rect.2.ceil() as i32 + PAD + 1,
            rect.3.ceil() as i32 + PAD + 1,
            (radius * 2.0).ceil() as i32 + PAD * 2,
            (radius * 2.0).ceil() as i32 + PAD * 2,
        );
        // A null region would make SetWindowRgn *remove* the clip: keep the old one.
        if rgn.is_invalid() {
            return;
        }
        // On success the system owns the region; do not delete it.
        if SetWindowRgn(hwnd, Some(rgn), false) == 0 {
            let _ = DeleteObject(rgn.into());
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            // Clicking the island must not take focus from the app you're using.
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_MOUSEMOVE => {
                if !TRACKING_LEAVE.get() {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    if TrackMouseEvent(&mut tme).is_ok() {
                        TRACKING_LEAVE.set(true);
                    }
                }
                with_island(|i| i.hovered = true);
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                TRACKING_LEAVE.set(false);
                with_island(|i| i.hovered = false);
                LRESULT(0)
            }
            // Left click pins the island open / closed.
            WM_LBUTTONUP => {
                with_island(|i| i.pinned = !i.pinned);
                LRESULT(0)
            }
            // Right click quits (there is no taskbar button or tray icon yet).
            WM_RBUTTONUP => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                RELAYOUT.set(true);
                // These are *sent* messages, so GetMessage would not return for them.
                // Post a no-op to wake the idle loop so the relayout runs now.
                let _ = PostMessageW(Some(hwnd), WM_APP, WPARAM(0), LPARAM(0));
                // DPI messages carry a suggested rect, but we place ourselves.
                if msg == WM_DPICHANGED { LRESULT(0) } else { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WM_APP => LRESULT(0),
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
