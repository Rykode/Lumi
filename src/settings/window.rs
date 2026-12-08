//! The settings window: a borderless window drawn by Direct2D in the island's own look, with its
//! own title bar (drag, minimise, close) and no maximise or resizing. Changes apply as you click.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

use super::ui::{Control, Layout, Motion, View, W};
use super::startup;
use crate::gfx::{Gfx, SettingsScene};
use crate::island::Style;

const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER: usize = 1;

struct Ui {
    gfx: Gfx,
    layout: Layout,
    view: View,
    motion: Motion,
    scale: f32,
    last: Instant,
    tracking: bool,
}

thread_local! {
    static WINDOW: Cell<HWND> = Cell::new(HWND::default());
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

fn with_ui<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|ui| ui.try_borrow_mut().ok().and_then(|mut ui| ui.as_mut().map(f)))
}

/// Shows the window, or brings it forward (and back from the taskbar) if it is already open.
pub fn open() {
    let existing = WINDOW.get();
    unsafe {
        if !existing.0.is_null() && IsWindow(Some(existing)).as_bool() {
            if IsIconic(existing).as_bool() {
                let _ = ShowWindow(existing, SW_RESTORE);
            }
            let _ = SetForegroundWindow(existing);
            return;
        }
        let _ = create();
    }
}

fn dpi_scale() -> Result<(f32, RECT)> {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(monitor, &mut info).ok()?;
        let (mut dpi, mut _y) = (96u32, 96u32);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut _y)?;
        Ok((dpi as f32 / 96.0, info.rcWork))
    }
}

fn pixels(layout: &Layout, scale: f32) -> (i32, i32) {
    ((W * scale).round() as i32, (layout.height * scale).round() as i32)
}

unsafe fn create() -> Result<()> {
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class_name = w!("LumiSettingsWindow");
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: hinstance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class_name,
            ..Default::default()
        };
        // Fails harmlessly with "already exists" on later opens.
        RegisterClassExW(&class);

        let (scale, work) = dpi_scale()?;
        let layout = Layout::new();
        let (w, h) = pixels(&layout, scale);
        let x = work.left + ((work.right - work.left) - w) / 2;
        let y = work.top + ((work.bottom - work.top) - h).max(0) / 2;

        // Drawn through DirectComposition, so it has no bitmap of its own; the corners are transparent.
        let window = CreateWindowExW(
            WS_EX_APPWINDOW | WS_EX_NOREDIRECTIONBITMAP,
            class_name,
            w!("Lumi settings"),
            WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(hinstance),
            None,
        )?;
        let view = View {
            settings: super::get(),
            startup: startup::enabled(),
            city: crate::weather::city(),
            hover: None,
            pressed: None,
        };
        let gfx = match Gfx::new(Some(window), w as u32, h as u32, scale) {
            Ok(gfx) => gfx,
            Err(e) => {
                let _ = DestroyWindow(window);
                return Err(e);
            }
        };
        let motion = Motion::new(&view);
        UI.with(|ui| *ui.borrow_mut() = Some(Ui { gfx, layout, view, motion, scale, last: Instant::now(), tracking: false }));
        WINDOW.set(window);
        draw(window);
        // Tests build the window without showing it, so they never steal focus.
        #[cfg(not(test))]
        {
            let _ = ShowWindow(window, SW_SHOW);
            let _ = SetForegroundWindow(window);
        }
        Ok(())
    }
}

/// Draws a frame, and runs the animation timer for as long as something is moving.
fn draw(hwnd: HWND) {
    let moving = with_ui(|ui| {
        ui.view.settings = super::get();
        ui.motion.aim(&ui.view);
        let now = Instant::now();
        let dt = (now - ui.last).as_secs_f32().min(0.05);
        ui.last = now;
        if ui.motion.animating() {
            ui.motion.step(dt);
        }
        let scene = SettingsScene { layout: &ui.layout, view: &ui.view, motion: &ui.motion };
        let _ = ui.gfx.draw_settings(&scene, ui.scale);
        ui.motion.animating()
    });
    unsafe {
        match moving {
            Some(true) => {
                SetTimer(Some(hwnd), TIMER, 16, None);
            }
            _ => {
                let _ = KillTimer(Some(hwnd), TIMER);
            }
        }
    }
}

fn dip(lparam: LPARAM) -> (f32, f32) {
    let scale = with_ui(|ui| ui.scale).unwrap_or(1.0);
    ((lparam.0 as i16 as i32) as f32 / scale, ((lparam.0 >> 16) as i16 as i32) as f32 / scale)
}

fn control_at(lparam: LPARAM) -> Option<Control> {
    let (x, y) = dip(lparam);
    with_ui(|ui| ui.layout.hit(x, y)).flatten()
}

fn activate(hwnd: HWND, control: Control) {
    match control {
        Control::Notch => super::update(|s| s.style = Style::Notch),
        Control::Pill => super::update(|s| s.style = Style::Pill),
        Control::Celsius => super::update(|s| s.fahrenheit = false),
        Control::Fahrenheit => super::update(|s| s.fahrenheit = true),
        Control::Flanks => super::update(|s| s.flanks = !s.flanks),
        Control::Music => super::update(|s| s.music = !s.music),
        Control::Clipboard => super::update(|s| s.clipboard = !s.clipboard),
        Control::ClearHistory => {
            crate::clipboard::clear();
            crate::window::CLIP_TICK.set(true);
        }
        Control::City => crate::city_dialog::open(),
        Control::Startup => {
            // The switch shows what the registry really holds, so a refused write leaves it as it was.
            startup::set(!startup::enabled());
            let on = startup::enabled();
            with_ui(|ui| ui.view.startup = on);
        }
        Control::Minimize => unsafe {
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        },
        Control::Close => unsafe {
            let _ = DestroyWindow(hwnd);
        },
        Control::Quit => unsafe {
            let _ = DestroyWindow(hwnd);
            PostQuitMessage(0);
        },
    }
    draw(hwnd);
}

extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_NCHITTEST => {
                let mut p = POINT { x: lparam.0 as i16 as i32, y: (lparam.0 >> 16) as i16 as i32 };
                let _ = ScreenToClient(hwnd, &mut p);
                let scale = with_ui(|ui| ui.scale).unwrap_or(1.0);
                let drags = with_ui(|ui| ui.layout.drags(p.x as f32 / scale, p.y as f32 / scale)).unwrap_or(false);
                LRESULT(if drags { HTCAPTION as isize } else { HTCLIENT as isize })
            }
            WM_MOUSEMOVE => {
                let hover = control_at(lparam);
                let need_leave = with_ui(|ui| {
                    ui.view.hover = hover;
                    !std::mem::replace(&mut ui.tracking, true)
                });
                if need_leave == Some(true) {
                    let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut tme);
                }
                draw(hwnd);
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                with_ui(|ui| {
                    ui.view.hover = None;
                    ui.tracking = false;
                });
                draw(hwnd);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let hit = control_at(lparam);
                with_ui(|ui| ui.view.pressed = hit);
                if hit.is_some() {
                    SetCapture(hwnd);
                }
                draw(hwnd);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let pressed = with_ui(|ui| ui.view.pressed.take()).flatten();
                let _ = ReleaseCapture();
                // Only a release on the same control counts as a click.
                match pressed {
                    Some(control) if control_at(lparam) == Some(control) => activate(hwnd, control),
                    _ => draw(hwnd),
                }
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                with_ui(|ui| ui.view.pressed = None);
                LRESULT(0)
            }
            WM_SETCURSOR if (lparam.0 & 0xffff) as u32 == HTCLIENT => {
                let mut p = POINT::default();
                if GetCursorPos(&mut p).is_ok() && ScreenToClient(hwnd, &mut p).as_bool() {
                    let hit = with_ui(|ui| ui.layout.hit(p.x as f32 / ui.scale, p.y as f32 / ui.scale)).flatten();
                    if hit.is_some()
                        && let Ok(hand) = LoadCursorW(None, IDC_HAND)
                    {
                        SetCursor(Some(hand));
                        return LRESULT(1);
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER => {
                draw(hwnd);
                LRESULT(0)
            }
            WM_PAINT => {
                let _ = ValidateRect(Some(hwnd), None);
                draw(hwnd);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            // The city may have been changed in its own window, or the start-up entry from outside.
            WM_ACTIVATE if (wparam.0 & 0xffff) != 0 => {
                let (city, startup) = (crate::weather::city(), startup::enabled());
                with_ui(|ui| {
                    ui.view.city = city;
                    ui.view.startup = startup;
                });
                draw(hwnd);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_DPICHANGED => {
                let scale = (wparam.0 & 0xffff) as f32 / 96.0;
                let (w, h) = with_ui(|ui| pixels(&ui.layout, scale)).unwrap_or((0, 0));
                let suggested = *(lparam.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, suggested.left, suggested.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
                with_ui(|ui| {
                    ui.scale = scale;
                    let _ = ui.gfx.resize(w as u32, h as u32, scale);
                });
                draw(hwnd);
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = KillTimer(Some(hwnd), TIMER);
                // Take the drawing state out first, so nothing re-enters while it is dropped.
                let ui = UI.with(|ui| ui.try_borrow_mut().ok().and_then(|mut ui| ui.take()));
                drop(ui);
                WINDOW.set(HWND::default());
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A left click on the middle of `control`, as the window would receive it.
    fn click(control: Control) {
        let window = WINDOW.get();
        let (x, y, scale) = with_ui(|ui| {
            let (x, y) = ui.layout.rect_of(control).unwrap().centre();
            (x, y, ui.scale)
        })
        .unwrap();
        let at = LPARAM((((y * scale) as isize) << 16) | ((x * scale) as isize & 0xffff));
        unsafe {
            SendMessageW(window, WM_LBUTTONDOWN, Some(WPARAM(1)), Some(at));
            SendMessageW(window, WM_LBUTTONUP, Some(WPARAM(0)), Some(at));
        }
    }

    /// One test, because it points APPDATA at a scratch folder.
    #[test]
    fn the_window_edits_the_settings_and_can_be_closed() {
        let _guard = crate::appdata_lock();
        let dir = std::env::temp_dir().join(format!("lumi-settings-window-{}", std::process::id()));
        unsafe { std::env::set_var("APPDATA", &dir) };

        open();
        let window = WINDOW.get();
        assert!(!window.0.is_null(), "window was not created");
        unsafe {
            let style = GetWindowLongW(window, GWL_STYLE) as u32;
            assert_ne!(style & WS_MINIMIZEBOX.0, 0);
            assert_eq!(style & WS_MAXIMIZEBOX.0, 0, "no maximise");
            assert_eq!(style & WS_THICKFRAME.0, 0, "no resizing");
        }
        assert!(with_ui(|ui| ui.view.is_on(Control::Notch) && ui.view.is_on(Control::Celsius)).unwrap());

        click(Control::Pill);
        click(Control::Fahrenheit);
        click(Control::Flanks);
        click(Control::Clipboard);
        let s = super::super::get();
        assert_eq!(s.style, Style::Pill);
        assert!(s.fahrenheit && !s.flanks && !s.clipboard && s.music);
        assert_eq!(super::super::load(), s, "saved to the file");
        click(Control::Flanks);
        assert!(super::super::get().flanks, "a switch flips back");

        crate::clipboard::with_history(|h| h.push("keep me", Instant::now()));
        click(Control::ClearHistory);
        assert_eq!(crate::clipboard::count(), 0);

        click(Control::Close);
        assert!(WINDOW.get().0.is_null(), "window should be closed");
        assert!(UI.with(|ui| ui.borrow().is_none()), "its drawing state is gone");
        let _ = std::fs::remove_dir_all(&dir);
    }

}
