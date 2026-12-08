use std::cell::Cell;
use std::ffi::c_void;

use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*},
    },
    core::*,
};

use crate::weather;

const ID_OK: usize = 1;
const ID_CANCEL: usize = 2;
const ID_EDIT: isize = 100;
const EM_SETSEL: u32 = 0x00B1;
const EM_LIMITTEXT: u32 = 0x00C5;

thread_local! {
    static DIALOG: Cell<HWND> = Cell::new(HWND::default());
    static EDIT: Cell<HWND> = Cell::new(HWND::default());
    static FONT: Cell<HFONT> = Cell::new(HFONT::default());
}

/// Shows the dialog, or brings it forward if it is already open.
pub fn open() {
    let existing = DIALOG.get();
    unsafe {
        if !existing.0.is_null() && IsWindow(Some(existing)).as_bool() {
            let _ = SetForegroundWindow(existing);
            return;
        }
        let _ = create();
    }
}

/// Lets Tab, Enter and Escape work in the dialog. Returns true if it took the message.
pub fn handles(msg: &MSG) -> bool {
    let dialog = DIALOG.get();
    !dialog.0.is_null() && unsafe { IsDialogMessageW(dialog, msg).as_bool() }
}

unsafe fn create() -> Result<()> {
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class_name = w!("LumiCityDialog");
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

        let style = WS_CAPTION | WS_SYSMENU;
        let mut frame = RECT { left: 0, top: 0, right: (340.0 * s) as i32, bottom: (128.0 * s) as i32 };
        AdjustWindowRectExForDpi(&mut frame, style, false, WINDOW_EX_STYLE(0), dpi)?;
        let (w, h) = (frame.right - frame.left, frame.bottom - frame.top);
        let x = info.rcWork.left + ((info.rcWork.right - info.rcWork.left) - w) / 2;
        // Below the open island with its tallest dock (the calendar), which is topmost and reaches about 490 DIPs down.
        let y = info.rcWork.top + (crate::island::CANVAS_H * s) as i32;

        let dialog = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!("Set city"),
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
        DIALOG.set(dialog);
        // Tests build the dialog without showing it, so they never steal focus.
        #[cfg(not(test))]
        {
            let _ = ShowWindow(dialog, SW_SHOW);
            let _ = SetForegroundWindow(dialog);
            let _ = SetFocus(Some(EDIT.get()));
        }
        Ok(())
    }
}

unsafe fn build(dialog: HWND) -> Result<()> {
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None)?.into();
        let dpi = GetDpiForWindow(dialog);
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

        let child = |class: PCWSTR, text: PCWSTR, style: WINDOW_STYLE, rect: (f32, f32, f32, f32), id: isize| {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                text,
                WS_CHILD | WS_VISIBLE | style,
                px(rect.0),
                px(rect.1),
                px(rect.2),
                px(rect.3),
                Some(dialog),
                Some(HMENU(id as *mut c_void)),
                Some(hinstance),
                None,
            )
        };

        let label = child(w!("STATIC"), w!("City to show weather for"), WINDOW_STYLE(0), (14.0, 14.0, 312.0, 18.0), 0)?;
        let edit = child(
            w!("EDIT"),
            w!(""),
            WS_TABSTOP | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            (14.0, 38.0, 312.0, 24.0),
            ID_EDIT,
        )?;
        let ok = child(
            w!("BUTTON"),
            w!("Save"),
            WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
            (160.0, 84.0, 80.0, 28.0),
            ID_OK as isize,
        )?;
        let cancel = child(
            w!("BUTTON"),
            w!("Cancel"),
            WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
            (246.0, 84.0, 80.0, 28.0),
            ID_CANCEL as isize,
        )?;
        for control in [label, edit, ok, cancel] {
            SendMessageW(control, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
        }

        EDIT.set(edit);
        SendMessageW(edit, EM_LIMITTEXT, Some(WPARAM(80)), None);
        if let Some(current) = weather::city() {
            // SetWindowText ignores EM_LIMITTEXT, so cut a long hand-edited name here.
            let mut name = String::new();
            for c in current.chars() {
                if name.encode_utf16().count() + c.len_utf16() > 80 {
                    break;
                }
                name.push(c);
            }
            let _ = SetWindowTextW(edit, &HSTRING::from(name));
        }
        SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        Ok(())
    }
}

fn save() {
    let edit = EDIT.get();
    let mut buf = [0u16; 256];
    let n = unsafe { GetWindowTextW(edit, &mut buf) }.max(0) as usize;
    weather::set_city(&String::from_utf16_lossy(&buf[..n]));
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
            WM_COMMAND => {
                match wparam.0 & 0xffff {
                    ID_OK => {
                        save();
                        let _ = DestroyWindow(hwnd);
                    }
                    ID_CANCEL => {
                        let _ = DestroyWindow(hwnd);
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            // The default handler would focus the frame; keep typing going to the edit box.
            WM_SETFOCUS => {
                let _ = SetFocus(Some(EDIT.get()));
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = DeleteObject(FONT.get().into());
                FONT.set(HFONT::default());
                DIALOG.set(HWND::default());
                EDIT.set(HWND::default());
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_and_press(button: usize, text: &str) {
        open();
        let dialog = DIALOG.get();
        assert!(!dialog.0.is_null(), "dialog was not created");
        unsafe {
            SetWindowTextW(EDIT.get(), &HSTRING::from(text)).unwrap();
            SendMessageW(dialog, WM_COMMAND, Some(WPARAM(button)), Some(LPARAM(0)));
        }
        assert!(DIALOG.get().0.is_null(), "dialog should be closed");
    }

    /// One test, because it points APPDATA at a scratch folder.
    #[test]
    fn save_cancel_and_clear() {
        let _guard = crate::appdata_lock();
        let dir = std::env::temp_dir().join(format!("lumi-dialog-test-{}", std::process::id()));
        unsafe { std::env::set_var("APPDATA", &dir) };
        let file = dir.join("Lumi").join("city.txt");

        type_and_press(ID_OK, "  Lisbon 
");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "Lisbon
");

        type_and_press(ID_CANCEL, "Elsewhere");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "Lisbon
");

        type_and_press(ID_OK, "   ");
        assert!(!file.exists(), "an empty name clears the city");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
