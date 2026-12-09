//! Draws the installer window (`installer.rs`): a left panel with the logo, the screen's words and
//! buttons on the right, and a straight progress bar while the work goes on.

use super::design::ds;
use super::settings_ui::{DANGER, DANGER_INK, DANGER_UP, mix};
use super::*;
use crate::installer::{Btn, CONTENT_W, CONTENT_X, H, Look as ButtonLook, Model, SHADOW, Screen, W};
use crate::settings::ui::Rect;

pub struct SetupScene<'a> {
    pub model: &'a Model,
    pub hover: Option<Btn>,
    pub pressed: Option<Btn>,
    pub time: f32,
    /// How much the pointer is on the close button, from 0 to 1, easing in and out.
    pub close_level: f32,
}

impl Gfx {
    pub fn draw_setup(&self, scene: &SetupScene, scale: f32) -> Result<()> {
        self.render_setup(scene, scale)?;
        unsafe { self.swap.Present(1, DXGI_PRESENT(0)).ok() }
    }

    pub fn render_setup(&self, scene: &SetupScene, scale: f32) -> Result<()> {
        let SetupScene { model, hover, pressed, time, .. } = *scene;
        let (look, fonts) = (&self.look, &self.fonts);
        let accent = look.accent;
        let p = |v: f32| v * scale;
        let at = |x: f32, y: f32| (p(x), p(y));

        unsafe {
            self.ctx.BeginDraw();
            self.ctx.Clear(Some(&TRANSPARENT));
        }
        let m = SHADOW * scale;
        self.origin.set((m, m));
        // It settles in over the first fifth of a second.
        let open = (time / 0.2).min(1.0);
        let s = 0.98 + 0.02 * (1.0 - (1.0 - open).powi(3));
        let settle = pose_matrix(at(W / 2.0, H / 2.0), Pose { scale: s, dy: 0.0 });
        self.set_matrix(settle);
        self.window_frame(W, H, ds::R_PANEL, scale, ds::BG, 1.0);

        // The left panel: the logo, the name and the version.
        self.fill_round(at(16.0, 16.0), at(196.0, H - 32.0), p(ds::R_CARD), ds::SURFACE, 1.0);
        let logo = at(114.0, 124.0);
        self.fill_round((logo.0 - p(28.0), logo.1 - p(28.0)), at(56.0, 56.0), p(14.0), ds::SURFACE_SEL, 1.0);
        match model.screen {
            Screen::Done => self.check_mark(logo, p(32.0), p(2.0), accent, 1.0),
            Screen::Failed => self.cross_mark(logo, p(32.0), p(2.0), DANGER_INK, 1.0),
            _ => {
                // The notch: a black pill with one accent dot.
                self.fill_round((logo.0 - p(14.0), logo.1 - p(7.0)), at(28.0, 14.0), p(7.0), ds::BG, 1.0);
                self.dot((logo.0 + p(7.0), logo.1), p(2.5), accent, 1.0);
            }
        }
        self.text_at(&utf16("Lumi"), &fonts.display, ds::TEXT, 1.0, at(114.0, 196.0), Align::Center);
        self.text_at(&utf16(&format!("Version {}", model.mine)), &fonts.side_num, ds::TEXT_3, 1.0, at(114.0, 218.0), Align::Center);

        // The words.
        let (title, lines) = model.words();
        self.text_at(&utf16(&title), &fonts.display, ds::TEXT, 1.0, at(CONTENT_X, 92.0), Align::Left);
        for (i, line) in lines.iter().enumerate() {
            let fitted = self.fit_text(line, &fonts.date, CONTENT_W, scale);
            self.text_at(&fitted, &fonts.date, ds::TEXT_2, 1.0, at(CONTENT_X, 124.0 + 20.0 * i as f32), Align::Left);
        }

        if let Some((btn, label, on)) = model.toggle() {
            let r = model.toggle_rect();
            let lit = hover == Some(btn);
            self.fill_round(at(r.x, r.y), at(r.w, r.h), p(ds::R_CONTROL), if lit { ds::SURFACE_UP } else { ds::SURFACE }, 1.0);
            self.text_at(&utf16(label), &fonts.label, if lit { ds::TEXT } else { ds::TEXT_2 }, 1.0, at(r.x + 16.0, r.y + r.h / 2.0 + 4.0), Align::Left);
            let track = Rect { x: r.x + r.w - 16.0 - 36.0, y: r.y + (r.h - 20.0) / 2.0, w: 36.0, h: 20.0 };
            self.switch_track(&track, if on { 1.0 } else { 0.0 }, scale);
        }

        if model.screen == Screen::Working {
            let (x, y, w) = (CONTENT_X, 200.0, CONTENT_W);
            self.fill_round(at(x, y), at(w, 4.0), p(2.0), ds::SURFACE_SEL, 1.0);
            let filled = (w * model.progress.clamp(0.0, 1.0)).max(4.0);
            self.fill_round(at(x, y), at(filled, 4.0), p(2.0), accent, 1.0);
            self.text_at(&utf16(&format!("{}%", (model.progress * 100.0).round() as u32)), &fonts.side_num, ds::TEXT_2, 1.0, at(x + w, y + 24.0), Align::Right);
        }

        for (btn, label, kind, r) in model.buttons() {
            let lit = hover == Some(btn) || pressed == Some(btn);
            let down = pressed == Some(btn);
            let (fill, ink) = match (kind, lit) {
                (ButtonLook::Primary, false) => (ds::TEXT, ds::BG),
                (ButtonLook::Primary, true) => (mix(ds::TEXT, (1.0, 1.0, 1.0), 0.6), ds::BG),
                (ButtonLook::Quiet, false) => (ds::SURFACE_UP, ds::TEXT_2),
                (ButtonLook::Quiet, true) => (ds::SURFACE_SEL, ds::TEXT),
                (ButtonLook::Danger, false) => (DANGER, DANGER_INK),
                (ButtonLook::Danger, true) => (DANGER_UP, DANGER_INK),
            };
            let c = r.centre();
            self.set_matrix(then(pose_matrix(at(c.0, c.1), Pose { scale: if down { 0.97 } else { 1.0 }, dy: 0.0 }), settle));
            self.plain_button(&r, label, &fonts.date, fill, ink, scale);
        }
        self.set_matrix(settle);

        if let Some(r) = model.corner_rect() {
            let c = r.centre();
            let level = scene.close_level;
            if level > 0.0 {
                self.fill_round(at(r.x, r.y), at(r.w, r.h), p(ds::R_CONTROL), ds::SURFACE_UP, level);
            }
            // The cross turns a quarter as the pointer comes on it.
            self.cross_turned(at(c.0, c.1), p(16.0), p(1.5), mix(ds::TEXT_2, ds::TEXT, level), 1.0, level * std::f32::consts::FRAC_PI_2);
        }
        self.clear_pose();
        unsafe { self.ctx.EndDraw(None, None) }
    }
}
