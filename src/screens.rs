//! The island on the other screens. With "Show on every screen" each of them has an island of its own, with
//! its own window, hover, open and pinned state, motion and scale; what they show (the time, the music, the
//! clipboard, the parked files...) is the same data the main island draws. Their state lives in `window.rs`,
//! which swaps it in while one of their messages is handled; the rest of what an island needs is kept here.

use windows::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

use crate::gfx::{Gfx, Look};
use crate::island::{Appearance, Island, Style};
use crate::motion::Motion;
use crate::window;

pub struct Screen {
    pub hwnd: HWND,
    pub monitor: HMONITOR,
    pub gfx: Gfx,
    pub motion: Motion,
    pub scale: f32,
    /// The window has to be drawn again (it was just made or moved).
    pub dirty: bool,
    /// Its graphics device failed and has not been made again yet.
    pub lost: bool,
}

#[derive(Default)]
pub struct Screens {
    pub list: Vec<Screen>,
    look: Option<Look>,
}

impl Screens {
    pub fn set_look(&mut self, look: Look) {
        for s in &mut self.list {
            s.gfx.set_look(look);
            s.dirty = true;
        }
        self.look = Some(look);
    }

    /// Keeps an island on each screen but `skip` (the main island's), or none when `enabled` is off.
    pub fn sync(&mut self, enabled: bool, skip: HMONITOR, style: Style, appearance: Appearance, clock_text: &[u16]) {
        let wanted: Vec<HMONITOR> = if enabled { window::monitors().into_iter().filter(|&m| m != skip).collect() } else { Vec::new() };
        let mut k = 0;
        while k < self.list.len() {
            if wanted.contains(&self.list[k].monitor) {
                k += 1;
            } else {
                let gone = self.list.remove(k);
                window::close_extra(gone.hwnd);
            }
        }
        for monitor in wanted {
            if self.list.iter().any(|s| s.monitor == monitor) {
                continue;
            }
            let Ok(hwnd) = window::create_extra() else { continue };
            let Ok(mut gfx) = Gfx::new(Some(hwnd), 8, 8, 1.0) else {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                continue;
            };
            if let Some(look) = self.look {
                gfx.set_look(look);
            }
            window::add_extra(hwnd, Island::with_look(style, appearance), 1.0);
            crate::dragdrop::accept(hwnd);
            let mut motion = Motion::new();
            motion.on_time(clock_text);
            self.list.push(Screen { hwnd, monitor, gfx, motion, scale: 1.0, dirty: true, lost: false });
        }
    }

    /// Puts each window on its screen, at that screen's scale and under the same gap as the main one.
    pub fn layout(&mut self, top_margin: f32) {
        for (k, s) in self.list.iter_mut().enumerate() {
            let Ok((w, h, scale)) = window::layout_on(s.hwnd, s.monitor, top_margin) else { continue };
            if s.gfx.resize(w, h, scale).is_ok() {
                s.scale = scale;
                window::with_extra(k, |_, own| *own = scale);
                s.dirty = true;
            }
        }
    }

    /// Makes the graphics of island `k` again, after a drawing error (the device was reset or removed).
    pub fn recover(&mut self, k: usize, top_margin: f32) -> bool {
        let Some(s) = self.list.get_mut(k) else { return false };
        // The old swap chain has to be gone before the window can have a new one.
        let Ok(placeholder) = Gfx::new(None, 8, 8, 1.0) else { return false };
        drop(std::mem::replace(&mut s.gfx, placeholder));
        let Ok((w, h, scale)) = window::layout_on(s.hwnd, s.monitor, top_margin) else { return false };
        let Ok(mut gfx) = Gfx::new(Some(s.hwnd), w, h, scale) else { return false };
        if let Some(look) = self.look {
            gfx.set_look(look);
        }
        s.gfx = gfx;
        s.scale = scale;
        s.lost = false;
        s.dirty = true;
        window::with_extra(k, |_, own| *own = scale);
        true
    }

    /// Shows each island but the ones hidden from the tray, and the one on the screen a full-screen app fills.
    pub fn apply_visibility(&self, manual: bool, full_screen: Option<HMONITOR>) {
        for s in &self.list {
            window::set_visible(s.hwnd, !manual && full_screen != Some(s.monitor));
        }
    }

    pub fn on_time(&mut self, text: &[u16]) {
        for s in &mut self.list {
            s.motion.on_time(text);
        }
    }

    /// Changes every island here: `f` gets the island and its number.
    pub fn each_island(&self, mut f: impl FnMut(&mut Island)) {
        for k in 0..self.list.len() {
            window::with_extra(k, |i, _| f(i));
        }
    }

    pub fn any_island(&self, f: impl Fn(&Island) -> bool) -> bool {
        (0..self.list.len()).any(|k| window::with_extra(k, |i, _| f(i)).unwrap_or(false))
    }

    pub fn animating(&self) -> bool {
        self.list.iter().any(|s| s.motion.animating()) || self.any_island(Island::animating)
    }
}
