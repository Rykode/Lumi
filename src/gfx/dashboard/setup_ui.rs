//! Draws the installer window (`installer.rs`): a left panel with the logo, the screen's words and
//! buttons on the right, and a wavy progress line while the work goes on.

use super::*;
use crate::installer::{Btn, CONTENT_W, CONTENT_X, H, Look as ButtonLook, Model, SHADOW, Screen, W};

const BODY: (f32, f32, f32) = (0.035, 0.04, 0.055);
const WELL: (f32, f32, f32) = (0.05, 0.056, 0.074);
const SWITCH_OFF: (f32, f32, f32) = (0.17, 0.19, 0.25);
const DANGER: (f32, f32, f32) = (0.17, 0.065, 0.085);
const DANGER_INK: (f32, f32, f32) = (1.0, 0.5, 0.55);

pub struct SetupScene<'a> {
    pub model: &'a Model,
    pub hover: Option<Btn>,
    pub pressed: Option<Btn>,
    pub time: f32,
}

fn mix(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> (f32, f32, f32) {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

impl Gfx {
    pub fn draw_setup(&self, scene: &SetupScene, scale: f32) -> Result<()> {
        self.render_setup(scene, scale)?;
        unsafe { self.swap.Present(1, DXGI_PRESENT(0)).ok() }
    }

    pub fn render_setup(&self, scene: &SetupScene, scale: f32) -> Result<()> {
        let SetupScene { model, hover, pressed, time } = *scene;
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let tones = Tones::of(accent);
        let p = |v: f32| v * scale;
        let at = |x: f32, y: f32| (p(x), p(y));
        let failed = model.screen == Screen::Failed;

        unsafe {
            self.ctx.BeginDraw();
            self.ctx.Clear(Some(&TRANSPARENT));
        }
        let m = SHADOW * scale;
        self.origin.set((m, m));
        // It settles in over the first fifth of a second.
        let open = (time / 0.22).min(1.0);
        let s = 0.96 + 0.04 * (1.0 - (1.0 - open).powi(3));
        self.set_matrix(pose_matrix(at(W / 2.0, H / 2.0), Pose { scale: s, dy: 0.0 }));

        for k in (1..=15).rev() {
            let g = k as f32 * 2.0;
            self.fill_round(at(-g, -g + 5.0), at(W + 2.0 * g, H + 2.0 * g), p(24.0 + g), (0.0, 0.0, 0.0), 0.045);
        }
        self.fill_round((0.0, 0.0), at(W, H), p(24.0), BODY, 1.0);
        self.color(look.track, 0.7);
        let rim = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: 0.5, top: 0.5, right: p(W) - 0.5, bottom: p(H) - 0.5 }, radiusX: p(24.0), radiusY: p(24.0) };
        unsafe { self.ctx.DrawRoundedRectangle(&rim, &self.brush, 1.0, None::<&ID2D1StrokeStyle>) };

        // The left panel: the logo, a flower with the notch on it, the name and the version.
        self.fill_round(at(16.0, 16.0), at(196.0, H - 32.0), p(18.0), WELL, 1.0);
        let logo = at(114.0, 124.0);
        let turn = if model.screen == Screen::Working { time * 0.6 } else { 0.0 };
        self.shape_of(Shape::Flower, logo, p(58.0), turn, if failed { DANGER } else { tones.primary_lit }, 1.0);
        let ink = if failed { DANGER_INK } else { accent };
        match model.screen {
            Screen::Done => self.stroke_path(&[(logo.0 - p(16.0), logo.1 + p(1.0)), (logo.0 - p(4.0), logo.1 + p(13.0)), (logo.0 + p(18.0), logo.1 - p(13.0))], p(7.0), ink, 1.0),
            Screen::Failed => {
                self.stroke_path(&[(logo.0 - p(13.0), logo.1 - p(13.0)), (logo.0 + p(13.0), logo.1 + p(13.0))], p(7.0), ink, 1.0);
                self.stroke_path(&[(logo.0 + p(13.0), logo.1 - p(13.0)), (logo.0 - p(13.0), logo.1 + p(13.0))], p(7.0), ink, 1.0);
            }
            _ => {
                self.fill_round((logo.0 - p(24.0), logo.1 - p(13.0)), at(48.0, 26.0), p(13.0), (0.0, 0.0, 0.0), 1.0);
                self.fill_round((logo.0 + p(7.0), logo.1 - p(5.0)), at(10.0, 10.0), p(5.0), accent, 1.0);
            }
        }
        self.text_at(&utf16("Lumi"), &fonts.display, white, 1.0, at(114.0, 226.0), Align::Center);
        self.text_at(&utf16(&format!("Version {}", model.mine)), &fonts.label, muted, 1.0, at(114.0, 254.0), Align::Center);

        // The words.
        let (title, lines) = model.words();
        self.text_at(&utf16(&title), &fonts.display, white, 1.0, at(CONTENT_X, 98.0), Align::Left);
        for (i, line) in lines.iter().enumerate() {
            self.text_at(&utf16(line), &fonts.label, muted, 1.0, at(CONTENT_X, 134.0 + 22.0 * i as f32), Align::Left);
        }

        if let Some((btn, label, on)) = model.toggle() {
            let r = model.toggle_rect();
            let lit = hover == Some(btn);
            self.fill_round(at(r.x, r.y), at(r.w, r.h), p(r.h / 2.0), if lit { tones.secondary_lit } else { tones.secondary }, 1.0);
            self.text_at(&utf16(label), &fonts.label, if lit { white } else { tones.quiet }, 1.0, at(r.x + 16.0, r.y + r.h / 2.0 + 5.0), Align::Left);
            let (tw, th) = (40.0, 24.0);
            let track = (r.x + r.w - tw - 10.0, r.y + (r.h - th) / 2.0);
            self.fill_round(at(track.0, track.1), at(tw, th), p(th / 2.0), if on { tones.primary_lit } else { SWITCH_OFF }, 1.0);
            let knob = (track.0 + if on { tw - th / 2.0 } else { th / 2.0 }, track.1 + th / 2.0);
            self.shape_of(Shape::Cookie, at(knob.0, knob.1), p(9.0), 0.0, if on { accent } else { muted }, 1.0);
        }

        if model.screen == Screen::Working {
            let (x, y, w) = (CONTENT_X, 206.0, CONTENT_W);
            self.fill_round(at(x, y - 1.5), at(w, 3.0), p(1.5), look.track, 1.0);
            let filled = (w * model.progress.clamp(0.0, 1.0)).max(6.0);
            let points: Vec<(f32, f32)> = (0..=48).map(|i| {
                let px = x + filled * i as f32 / 48.0;
                (p(px), p(y + 3.0 * (px / 9.0 - time * 5.0).sin() * (filled / 40.0).min(1.0)))
            }).collect();
            self.stroke_path(&points, p(5.0), accent, 1.0);
            self.text_at(&utf16(&format!("{}%", (model.progress * 100.0).round() as u32)), &fonts.side_num, white, 1.0, at(x + w, y + 36.0), Align::Right);
        }

        for (btn, label, kind, r) in model.buttons() {
            let lit = hover == Some(btn);
            let down = pressed == Some(btn);
            let (fill, ink) = match kind {
                ButtonLook::Primary => (if lit { mix(tones.primary_lit, accent, 0.25) } else { tones.primary_lit }, white),
                ButtonLook::Quiet => (if lit { tones.secondary_lit } else { tones.secondary }, tones.quiet),
                ButtonLook::Danger => (if lit { mix(DANGER, DANGER_INK, 0.18) } else { DANGER }, DANGER_INK),
            };
            let c = r.centre();
            self.set_matrix(pose_matrix(at(c.0, c.1), Pose { scale: if down { 0.95 } else if lit { 1.03 } else { 1.0 }, dy: 0.0 }));
            self.fill_round(at(r.x, r.y), at(r.w, r.h), p(r.h / 2.0), fill, 1.0);
            self.text_at(&utf16(label), &fonts.label, ink, 1.0, at(c.0, c.1 + 5.0), Align::Center);
        }
        self.set_matrix(pose_matrix(at(W / 2.0, H / 2.0), Pose { scale: s, dy: 0.0 }));

        if let Some(r) = model.corner_rect() {
            let c = r.centre();
            let lit = hover == Some(Btn::Close);
            if lit {
                self.disc(at(c.0, c.1), p(16.0), tones.secondary_lit, 1.0);
            }
            let ink = if lit { white } else { muted };
            self.stroke_path(&[at(c.0 - 5.0, c.1 - 5.0), at(c.0 + 5.0, c.1 + 5.0)], p(2.0), ink, 1.0);
            self.stroke_path(&[at(c.0 + 5.0, c.1 - 5.0), at(c.0 - 5.0, c.1 + 5.0)], p(2.0), ink, 1.0);
        }
        self.clear_pose();
        unsafe { self.ctx.EndDraw(None, None) }
    }
}
