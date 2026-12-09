//! The closed island on the other screens. These windows only show what the main one shows; pointing
//! at one brings the island over to that screen until it is put away again.

use std::cell::Cell;

use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::*,
};

use crate::gfx::{Gfx, Look, Scene};
use crate::island::{self, CANVAS_H, CANVAS_W};

thread_local! {
    /// The mirror the pointer last moved over.
    pub static HOVERED: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}

struct Mirror {
    hwnd: HWND,
    monitor: HMONITOR,
    gfx: Gfx,
    size: (u32, u32, f32),
}

#[derive(Default)]
pub struct Mirrors {
    list: Vec<Mirror>,
    look: Option<Look>,
}

extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_MOUSEMOVE {
        HOVERED.set(hwnd);
    }
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn create() -> Result<HWND> {
    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class_name = w!("LumiMirror");
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: hinstance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class_name,
            ..Default::default()
        };
        // Fails harmlessly once the class exists.
        RegisterClassExW(&class);
        CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class_name, w!("Lumi mirror"), WS_POPUP, 0, 0, 100, 100, None, None, Some(hinstance), None)
    }
}

impl Mirrors {
    pub fn set_look(&mut self, look: Look) {
        for m in &mut self.list {
            m.gfx.set_look(look);
        }
        self.look = Some(look);
    }

    /// The screen (as the index `monitors` gives) that the mirror `hwnd` is on.
    pub fn monitor_of(&self, hwnd: HWND) -> Option<HMONITOR> {
        self.list.iter().find(|m| m.hwnd == hwnd).map(|m| m.monitor)
    }

    /// Keeps one mirror on each screen but `skip`: shown when `visible`, hidden otherwise, none when
    /// `screens` is empty.
    pub fn sync(&mut self, screens: &[HMONITOR], skip: HMONITOR, visible: bool, top_margin: f32) {
        let wanted: Vec<HMONITOR> = screens.iter().copied().filter(|&m| m != skip).collect();
        self.list.retain(|m| {
            let keep = wanted.contains(&m.monitor);
            if !keep {
                unsafe {
                    let _ = DestroyWindow(m.hwnd);
                }
            }
            keep
        });
        for &monitor in &wanted {
            if !self.list.iter().any(|m| m.monitor == monitor) {
                let Ok(hwnd) = create() else { continue };
                let Ok(gfx) = Gfx::new(Some(hwnd), 8, 8, 1.0) else {
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                    continue;
                };
                self.list.push(Mirror { hwnd, monitor, gfx, size: (0, 0, 0.0) });
            }
        }
        for m in &mut self.list {
            unsafe {
                let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let (mut dx, mut dy) = (96u32, 96u32);
                if !GetMonitorInfoW(m.monitor, &mut info).as_bool() || GetDpiForMonitor(m.monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_err() {
                    continue;
                }
                let scale = dx as f32 / 96.0;
                let (w, h) = ((CANVAS_W * scale).round() as i32, (CANVAS_H * scale).round() as i32);
                let x = info.rcMonitor.left + ((info.rcMonitor.right - info.rcMonitor.left) - w) / 2;
                let y = info.rcMonitor.top + (top_margin * scale).round() as i32;
                let _ = SetWindowPos(m.hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE);
                let size = (w as u32, h as u32, scale);
                if size != m.size && m.gfx.resize(size.0, size.1, scale).is_ok() {
                    m.size = size;
                }
                if let Some(look) = self.look {
                    m.gfx.set_look(look);
                }
                let _ = ShowWindow(m.hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
    }

    pub fn any(&self) -> bool {
        !self.list.is_empty()
    }

    /// Draws what the main window shows on every mirror, at that screen's scale.
    pub fn draw(&self, scene: &Scene) {
        for m in &self.list {
            if m.size.2 <= 0.0 || !unsafe { IsWindowVisible(m.hwnd).as_bool() } {
                continue;
            }
            let scale = m.size.2;
            let shape = scene.island.outline(scale, 2.0 + island::WAVE_ROOM * scene.island.look.wave.max(1.0) * scale);
            crate::window::apply_region(m.hwnd, &[shape]);
            let _ = m.gfx.draw(scene, scale);
        }
    }
}
