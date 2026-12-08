use std::cell::{Cell, RefCell};

use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

use crate::clock::ms_until_next_minute;
use crate::island::{CANVAS_H, CANVAS_W, Island, Style};
use crate::dashboard::{self, Control};
use crate::media::{self, Command, WM_MEDIA};
use crate::weather::WM_WEATHER;

// Not exported by the windows crate's feature set; value from winuser.h.
const WM_MOUSELEAVE: u32 = 0x02A3;

// Shared by the window procedure and the main loop (same thread, short borrows).
thread_local! {
    pub static ISLAND: RefCell<Island> = RefCell::new(Island::new(Style::Notch));
    pub static RELAYOUT: Cell<bool> = const { Cell::new(false) };
    pub static CLOCK_TICK: Cell<bool> = const { Cell::new(false) };
    pub static WEATHER_TICK: Cell<bool> = const { Cell::new(false) };
    pub static STATS_TICK: Cell<bool> = const { Cell::new(false) };
    pub static MEDIA_TICK: Cell<bool> = const { Cell::new(false) };
    pub static WAVE_TICK: Cell<bool> = const { Cell::new(false) };
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    static TRACKING_LEAVE: Cell<bool> = const { Cell::new(false) };
}

const CLOCK_TIMER: usize = 1;
const STATS_TIMER: usize = 3;
const WAVE_TIMER: usize = 4;
const PBT_APMRESUMESUSPEND: usize = 7;
const PBT_APMRESUMEAUTOMATIC: usize = 18;

/// One-shot timer for the next minute change; the idle loop wakes on it.
pub fn arm_clock_timer(hwnd: HWND) {
    unsafe {
        let now = GetLocalTime();
        let wait = ms_until_next_minute(now.wSecond, now.wMilliseconds) + 30;
        SetTimer(Some(hwnd), CLOCK_TIMER, wait, None);
    }
}

/// Sent messages don't wake GetMessage, so post one.
fn wake(hwnd: HWND) {
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_APP, WPARAM(0), LPARAM(0));
    }
}

pub fn set_scale(scale: f32) {
    SCALE.set(scale);
}

/// A window pixel as DIPs from the notch's centre, if the body has grown past `card` (which is when it is drawn).
fn on_card(x: i32, y: i32, card: &dashboard::Card) -> Option<(f32, f32)> {
    let s = SCALE.get();
    let grown = with_island(|i| i.rect().3 - i.rect().1 >= card.y + card.h + 8.0);
    grown.then(|| (x as f32 / s - CANVAS_W / 2.0, y as f32 / s))
}

fn over_weather(x: i32, y: i32) -> bool {
    on_card(x, y, &dashboard::WEATHER).is_some_and(|(dx, dy)| dashboard::WEATHER.contains(dx, dy))
}

fn command_of(control: Control) -> Command {
    match control {
        Control::Previous => Command::Previous,
        Control::PlayPause => Command::PlayPause,
        Control::Next => Command::Next,
    }
}

/// The button under a window pixel, if the playing app accepts it.
fn control_at(x: i32, y: i32) -> Option<Control> {
    let control = on_card(x, y, &dashboard::MEDIA).and_then(|(dx, dy)| Control::at(dx, dy))?;
    media::enabled(command_of(control)).then_some(control)
}

/// A one-second timer for the dashboard's live numbers, running only while the notch is open.
pub fn set_stats_timer(hwnd: HWND, on: bool) {
    unsafe {
        if on {
            SetTimer(Some(hwnd), STATS_TIMER, 1000, None);
        } else {
            let _ = KillTimer(Some(hwnd), STATS_TIMER);
        }
    }
}

/// About 30 redraws a second for the moving progress wave, only while it is visible.
pub fn set_wave_timer(hwnd: HWND, on: bool) {
    unsafe {
        if on {
            SetTimer(Some(hwnd), WAVE_TIMER, 33, None);
        } else {
            let _ = KillTimer(Some(hwnd), WAVE_TIMER);
        }
    }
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
            // No GDI surface (DirectComposition draws), no taskbar entry, never takes focus.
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

/// Puts the canvas top-centre on the primary monitor. Returns (width_px, height_px, scale).
pub fn layout(hwnd: HWND, top_margin: f32) -> Result<(u32, u32, f32)> {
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
        let y = info.rcMonitor.top + (top_margin * scale).round() as i32;
        SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE)?;
        Ok((w as u32, h as u32, scale))
    }
}

/// Clips the window to the island outline, so clicks outside it reach the apps below.
pub fn apply_region(hwnd: HWND, outline: &[(f32, f32)]) {
    let points: Vec<POINT> =
        outline.iter().map(|&(x, y)| POINT { x: x.round() as i32, y: y.round() as i32 }).collect();
    unsafe {
        let rgn = CreatePolygonRgn(&points, WINDING);
        // A null region would remove the clip, so keep the old one.
        if rgn.is_invalid() {
            return;
        }
        // The system owns the region after a successful call.
        if SetWindowRgn(hwnd, Some(rgn), false) == 0 {
            let _ = DeleteObject(rgn.into());
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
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
            WM_LBUTTONUP => {
                let (x, y) = (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
                if let Some(control) = control_at(x, y) {
                    media::send(command_of(control));
                } else if over_weather(x, y) {
                    crate::city_dialog::open();
                } else {
                    with_island(|i| i.pinned = !i.pinned);
                }
                LRESULT(0)
            }
            WM_SETCURSOR => {
                let mut p = POINT::default();
                if GetCursorPos(&mut p).is_ok()
                    && ScreenToClient(hwnd, &mut p).as_bool()
                    && (over_weather(p.x, p.y) || control_at(p.x, p.y).is_some())
                    && let Ok(hand) = LoadCursorW(None, IDC_HAND)
                {
                    SetCursor(Some(hand));
                    return LRESULT(1);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            // No tray icon yet, so right click is the way out.
            WM_RBUTTONUP => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == WAVE_TIMER => {
                WAVE_TICK.set(true);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == STATS_TIMER => {
                STATS_TICK.set(true);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == CLOCK_TIMER => {
                CLOCK_TICK.set(true);
                arm_clock_timer(hwnd);
                LRESULT(0)
            }
            WM_MEDIA => {
                MEDIA_TICK.set(true);
                LRESULT(0)
            }
            WM_WEATHER => {
                WEATHER_TICK.set(true);
                LRESULT(0)
            }
            WM_TIMECHANGE => {
                CLOCK_TICK.set(true);
                arm_clock_timer(hwnd);
                wake(hwnd);
                crate::weather::refresh();
                LRESULT(0)
            }
            WM_POWERBROADCAST if wparam.0 == PBT_APMRESUMEAUTOMATIC || wparam.0 == PBT_APMRESUMESUSPEND => {
                CLOCK_TICK.set(true);
                arm_clock_timer(hwnd);
                wake(hwnd);
                crate::weather::refresh();
                LRESULT(1)
            }
            WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                RELAYOUT.set(true);
                CLOCK_TICK.set(true);
                wake(hwnd);
                // We position the window ourselves, so ignore the suggested rect.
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
