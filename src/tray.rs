//! The notification-area icon and its menu: settings, pin, hide, quit.

use std::cell::Cell;

use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

pub const WM_TRAY: u32 = WM_APP + 4;
const ICON_ID: u32 = 1;
const SIZE: usize = 32;

thread_local! {
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

/// What the menu asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    Settings,
    Pin,
    Hide,
    Quit,
}

const ITEM_SETTINGS: usize = 1;
const ITEM_PIN: usize = 2;
const ITEM_HIDE: usize = 3;
const ITEM_QUIT: usize = 4;

/// The icon: a dark notch hanging from the top with a blue clock bar in it, as BGRA, premultiplied.
fn icon_pixels() -> Vec<u8> {
    let mut px = vec![0u8; SIZE * SIZE * 4];
    let s = SIZE as f32;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            // The body: a rounded slab, flat on top, with a big radius at the bottom corners.
            let (l, r, b, radius) = (2.0, s - 2.0, s - 8.0, 9.0);
            let inside_body = fx >= l && fx <= r && fy <= b && {
                let cx = fx.clamp(l + radius, r - radius);
                let cy = fy.min(b - radius).max(0.0);
                fy <= b - radius || ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt() <= radius
            };
            // The accent bar and a small dot beside it.
            let bar = (9.0..=s - 9.0).contains(&fx) && (11.0..=15.5).contains(&fy);
            let color: Option<(u8, u8, u8)> = if inside_body {
                Some(if bar { (255, 176, 128) } else { (22, 20, 18) })
            } else {
                None
            };
            if let Some((blue, green, red)) = color {
                let i = (y * SIZE + x) * 4;
                px[i..i + 4].copy_from_slice(&[blue, green, red, 255]);
            }
        }
    }
    px
}

/// Lumi's icon from the program's own resources, at `size` pixels square.
pub fn app_icon(size: i32) -> Option<HICON> {
    use windows::Win32::{System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::{IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW}};
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        // The icon is resource number 1 (see build.rs): a resource number goes where a name would.
        #[allow(clippy::manual_dangling_ptr)]
        let id = PCWSTR(1usize as *const u16);
        let image = LoadImageW(Some(module.into()), id, IMAGE_ICON, size, size, LR_DEFAULTCOLOR).ok()?;
        Some(HICON(image.0))
    }
}

fn make_icon() -> Option<HICON> {
    let mut bits = icon_pixels();
    unsafe {
        let color = CreateBitmap(SIZE as i32, SIZE as i32, 1, 32, Some(bits.as_mut_ptr() as *const _));
        let mask = CreateBitmap(SIZE as i32, SIZE as i32, 1, 1, None);
        let info = ICONINFO { fIcon: TRUE, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon
    }
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        ..Default::default()
    };
    let tip: Vec<u16> = "Lumi".encode_utf16().collect();
    nid.szTip[..tip.len()].copy_from_slice(&tip);
    nid
}

/// Adds the icon. Called again when Explorer restarts and the tray is rebuilt.
pub fn add(hwnd: HWND) {
    let small = unsafe { windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_CXSMICON) };
    let Some(icon) = app_icon(small).or_else(make_icon) else {
        return;
    };
    let mut nid = data(hwnd);
    nid.hIcon = icon;
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        // The tray keeps its own copy.
        let _ = DestroyIcon(icon);
    }
}

pub fn remove(hwnd: HWND) {
    let nid = data(hwnd);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

/// The message Explorer sends to every window when it restarts.
pub fn taskbar_created() -> u32 {
    TASKBAR_CREATED.with(|c| {
        if c.get() == 0 {
            c.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
        }
        c.get()
    })
}

/// Shows the menu at the pointer and returns what was chosen.
pub fn menu(hwnd: HWND, pinned: bool, hidden: bool) -> Option<Command> {
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        let add = |id: usize, text: &str| {
            let text = HSTRING::from(text);
            let _ = AppendMenuW(menu, MF_STRING, id, &text);
        };
        add(ITEM_SETTINGS, "Settings");
        add(ITEM_PIN, if pinned { "Unpin" } else { "Pin open" });
        add(ITEM_HIDE, if hidden { "Show notch" } else { "Hide notch" });
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        add(ITEM_QUIT, "Quit Lumi");

        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // The menu only closes when clicking elsewhere if its owner is in front.
        let _ = SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, at.x, at.y, None, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        match chosen.0 as usize {
            ITEM_SETTINGS => Some(Command::Settings),
            ITEM_PIN => Some(Command::Pin),
            ITEM_HIDE => Some(Command::Hide),
            ITEM_QUIT => Some(Command::Quit),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_a_notch_with_a_bar_and_transparent_corners() {
        let px = icon_pixels();
        assert_eq!(px.len(), SIZE * SIZE * 4);
        let alpha = |x: usize, y: usize| px[(y * SIZE + x) * 4 + 3];
        assert_eq!(alpha(0, 0), 0, "outside the body");
        assert_eq!(alpha(SIZE - 1, SIZE - 1), 0);
        assert_eq!(alpha(SIZE / 2, 5), 255, "the body, flat at the top");
        assert_eq!(alpha(3, SIZE - 9), 0, "the bottom corner is rounded away");
        let bar = (SIZE / 2 + 13 * SIZE) * 4;
        assert!(px[bar] > 200, "the bar is the blue accent");
    }

    #[test]
    fn the_icon_can_be_made() {
        let icon = make_icon().expect("an icon");
        unsafe {
            let _ = DestroyIcon(icon);
        }
    }
}
