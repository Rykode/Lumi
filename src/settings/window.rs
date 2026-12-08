//! The settings window: an ordinary window with a title bar, minimise and close, but no
//! maximise and no resizing. Changes apply as soon as they are made.

use std::cell::Cell;
use std::ffi::c_void;

use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::*,
};

use super::{Settings, startup};
use crate::island::Style;

const BM_GETCHECK: u32 = 0x00F0;
const BM_SETCHECK: u32 = 0x00F1;

const ID_NOTCH: usize = 101;
const ID_PILL: usize = 102;
const ID_CELSIUS: usize = 111;
const ID_FAHRENHEIT: usize = 112;
const ID_FLANKS: usize = 121;
const ID_MUSIC: usize = 122;
const ID_CLIPBOARD: usize = 131;
const ID_CLEAR: usize = 132;
const ID_CITY: usize = 141;
const ID_STARTUP: usize = 151;
const ID_QUIT: usize = 190;
const ID_CITY_TEXT: isize = 142;

/// Client size in DIPs.
const CLIENT: (f32, f32) = (360.0, 432.0);

thread_local! {
    static WINDOW: Cell<HWND> = Cell::new(HWND::default());
    static FONT: Cell<HFONT> = Cell::new(HFONT::default());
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

/// Lets Tab, arrows and Space work in the window. Returns true if it took the message.
pub fn handles(msg: &MSG) -> bool {
    let window = WINDOW.get();
    !window.0.is_null() && unsafe { IsDialogMessageW(window, msg).as_bool() }
}

unsafe fn create() -> Result<()> {
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class_name = w!("LumiSettings");
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: hinstance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut c_void),
            lpszClassName: class_name,
            ..Default::default()
        };
        // Fails harmlessly with "already exists" on later opens.
        RegisterClassExW(&class);

        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(monitor, &mut info).ok()?;
        let (mut dpi, mut _dpi_y) = (96u32, 96u32);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut _dpi_y)?;
        let s = dpi as f32 / 96.0;

        // No WS_MAXIMIZEBOX and no WS_THICKFRAME: it can be moved, minimised and closed only.
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut frame = RECT { left: 0, top: 0, right: (CLIENT.0 * s) as i32, bottom: (CLIENT.1 * s) as i32 };
        AdjustWindowRectExForDpi(&mut frame, style, false, WS_EX_APPWINDOW, dpi)?;
        let (w, h) = (frame.right - frame.left, frame.bottom - frame.top);
        let x = info.rcWork.left + ((info.rcWork.right - info.rcWork.left) - w) / 2;
        let y = info.rcWork.top + ((info.rcWork.bottom - info.rcWork.top) - h) / 2;

        let window = CreateWindowExW(
            WS_EX_APPWINDOW,
            class_name,
            w!("Lumi settings"),
            style,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(hinstance),
            None,
        )?;
        WINDOW.set(window);
        // Tests build the window without showing it, so they never steal focus.
        #[cfg(not(test))]
        {
            let _ = ShowWindow(window, SW_SHOW);
            let _ = SetForegroundWindow(window);
        }
        Ok(())
    }
}

fn city_text() -> HSTRING {
    match crate::weather::city() {
        Some(city) => HSTRING::from(format!("City: {city}")),
        None => HSTRING::from("City: not set"),
    }
}

fn set_check(window: HWND, id: usize, on: bool) {
    unsafe {
        if let Ok(control) = GetDlgItem(Some(window), id as i32) {
            SendMessageW(control, BM_SETCHECK, Some(WPARAM(on as usize)), None);
        }
    }
}

fn is_checked(control: HWND) -> bool {
    unsafe { SendMessageW(control, BM_GETCHECK, None, None).0 == 1 }
}

unsafe fn build(window: HWND) -> Result<()> {
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None)?.into();
        let dpi = GetDpiForWindow(window);
        let s = dpi as f32 / 96.0;
        let px = |v: f32| (v * s).round() as i32;

        let mut metrics = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
        SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS.0,
            metrics.cbSize,
            Some(&mut metrics as *mut _ as *mut c_void),
            0,
            dpi,
        )?;
        let font = CreateFontIndirectW(&metrics.lfMessageFont);
        FONT.set(font);

        let mut made: Vec<HWND> = Vec::new();
        let mut child = |class: PCWSTR, text: &HSTRING, style: u32, rect: (f32, f32, f32, f32), id: usize| -> Result<()> {
            let control = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                text,
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                px(rect.0),
                px(rect.1),
                px(rect.2),
                px(rect.3),
                Some(window),
                Some(HMENU(id as *mut c_void)),
                Some(hinstance),
                None,
            )?;
            made.push(control);
            Ok(())
        };
        let group = |text: &str, y: f32, h: f32| (HSTRING::from(text), (10.0, y, 340.0, h));
        let (tab, first) = (WS_TABSTOP.0, WS_GROUP.0 | WS_TABSTOP.0);
        let (radio, check, push) = (BS_AUTORADIOBUTTON as u32, BS_AUTOCHECKBOX as u32, BS_PUSHBUTTON as u32);

        for (text, y, h) in [("Style", 8.0, 52.0), ("Temperature", 66.0, 52.0), ("Closed notch", 124.0, 78.0), ("Clipboard", 210.0, 52.0), ("Weather", 270.0, 52.0), ("General", 330.0, 52.0)] {
            let (text, rect) = group(text, y, h);
            child(w!("BUTTON"), &text, BS_GROUPBOX as u32, rect, 0)?;
        }
        child(w!("BUTTON"), &HSTRING::from("Notch"), first | radio, (24.0, 28.0, 120.0, 22.0), ID_NOTCH)?;
        child(w!("BUTTON"), &HSTRING::from("Floating pill"), radio, (160.0, 28.0, 170.0, 22.0), ID_PILL)?;
        child(w!("BUTTON"), &HSTRING::from("Celsius (\u{b0}C)"), first | radio, (24.0, 86.0, 120.0, 22.0), ID_CELSIUS)?;
        child(w!("BUTTON"), &HSTRING::from("Fahrenheit (\u{b0}F)"), radio, (160.0, 86.0, 170.0, 22.0), ID_FAHRENHEIT)?;
        child(w!("BUTTON"), &HSTRING::from("Date and weather beside the time"), first | check, (24.0, 144.0, 310.0, 22.0), ID_FLANKS)?;
        child(w!("BUTTON"), &HSTRING::from("Music cover and bars while playing"), tab | check, (24.0, 170.0, 310.0, 22.0), ID_MUSIC)?;
        child(w!("BUTTON"), &HSTRING::from("Keep clipboard history"), tab | check, (24.0, 230.0, 190.0, 22.0), ID_CLIPBOARD)?;
        child(w!("BUTTON"), &HSTRING::from("Clear history"), tab | push, (226.0, 228.0, 112.0, 26.0), ID_CLEAR)?;
        child(w!("STATIC"), &city_text(), 0x0C /* SS_LEFTNOWORDWRAP */, (24.0, 292.0, 190.0, 20.0), ID_CITY_TEXT as usize)?;
        child(w!("BUTTON"), &HSTRING::from("Change city..."), tab | push, (226.0, 288.0, 112.0, 26.0), ID_CITY)?;
        child(w!("BUTTON"), &HSTRING::from("Start Lumi with Windows"), tab | check, (24.0, 350.0, 310.0, 22.0), ID_STARTUP)?;
        child(w!("BUTTON"), &HSTRING::from("Quit Lumi"), tab | push, (10.0, 396.0, 110.0, 28.0), ID_QUIT)?;

        for control in made {
            SendMessageW(control, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
        }

        let Settings { style, fahrenheit, flanks, music, clipboard } = super::get();
        set_check(window, ID_NOTCH, style == Style::Notch);
        set_check(window, ID_PILL, style == Style::Pill);
        set_check(window, ID_CELSIUS, !fahrenheit);
        set_check(window, ID_FAHRENHEIT, fahrenheit);
        set_check(window, ID_FLANKS, flanks);
        set_check(window, ID_MUSIC, music);
        set_check(window, ID_CLIPBOARD, clipboard);
        set_check(window, ID_STARTUP, startup::enabled());
        Ok(())
    }
}

fn command(window: HWND, id: usize, control: HWND) {
    let on = is_checked(control);
    match id {
        ID_NOTCH => super::update(|s| s.style = Style::Notch),
        ID_PILL => super::update(|s| s.style = Style::Pill),
        ID_CELSIUS => super::update(|s| s.fahrenheit = false),
        ID_FAHRENHEIT => super::update(|s| s.fahrenheit = true),
        ID_FLANKS => super::update(|s| s.flanks = on),
        ID_MUSIC => super::update(|s| s.music = on),
        ID_CLIPBOARD => super::update(|s| s.clipboard = on),
        ID_CLEAR => {
            crate::clipboard::clear();
            crate::window::CLIP_TICK.set(true);
        }
        ID_CITY => crate::city_dialog::open(),
        ID_STARTUP => {
            // The box shows what the registry really holds, so a refused write un-ticks it.
            if !startup::set(on) {
                set_check(window, ID_STARTUP, startup::enabled());
            }
        }
        ID_QUIT => unsafe {
            let _ = DestroyWindow(window);
            PostQuitMessage(0);
        },
        _ => {}
    }
}

extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                if build(hwnd).is_err() {
                    return LRESULT(-1);
                }
                LRESULT(0)
            }
            // BN_CLICKED is 0 in the high word.
            WM_COMMAND if (wparam.0 >> 16) == 0 => {
                command(hwnd, wparam.0 & 0xffff, HWND(lparam.0 as *mut c_void));
                LRESULT(0)
            }
            // The city may have been changed in its own window since.
            WM_ACTIVATE if (wparam.0 & 0xffff) != 0 => {
                if let Ok(label) = GetDlgItem(Some(hwnd), ID_CITY_TEXT as i32) {
                    let _ = SetWindowTextW(label, &city_text());
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = DeleteObject(FONT.get().into());
                FONT.set(HFONT::default());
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

    const BM_CLICK: u32 = 0x00F5;

    fn click(id: usize) {
        let window = WINDOW.get();
        unsafe {
            let control = GetDlgItem(Some(window), id as i32).unwrap();
            SendMessageW(control, BM_CLICK, None, None);
        }
    }

    fn checked(id: usize) -> bool {
        unsafe { is_checked(GetDlgItem(Some(WINDOW.get()), id as i32).unwrap()) }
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
            assert_ne!(style & WS_SYSMENU.0, 0);
            assert_eq!(style & WS_MAXIMIZEBOX.0, 0, "no maximise");
            assert_eq!(style & WS_THICKFRAME.0, 0, "no resizing");
        }
        assert!(checked(ID_NOTCH) && checked(ID_CELSIUS) && checked(ID_FLANKS) && checked(ID_CLIPBOARD));

        click(ID_PILL);
        click(ID_FAHRENHEIT);
        click(ID_FLANKS);
        click(ID_CLIPBOARD);
        let s = super::super::get();
        assert_eq!(s.style, Style::Pill);
        assert!(s.fahrenheit && !s.flanks && !s.clipboard && s.music);
        assert_eq!(super::super::load(), s, "saved to the file");
        assert!(!checked(ID_NOTCH) && checked(ID_PILL), "radios move together");

        crate::clipboard::with_history(|h| h.push("keep me", std::time::Instant::now()));
        click(ID_CLEAR);
        assert_eq!(crate::clipboard::count(), 0);

        unsafe { SendMessageW(window, WM_CLOSE, None, None) };
        assert!(WINDOW.get().0.is_null(), "window should be closed");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
