//! Draws the list of choices at the pointer (`picker.rs`): a rounded tonal surface with a soft shadow,
//! a pill under the row the pointer is on, and a scalloped mark that carries a tick for what is chosen.

use super::*;
use crate::picker::{self, Mark, PAD, SHADOW, Scene as PickerScene, W};

const BODY: (f32, f32, f32) = (0.045, 0.05, 0.068);

fn mix(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> (f32, f32, f32) {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

impl Gfx {
    pub fn draw_picker(&self, scene: &PickerScene, scale: f32) -> Result<()> {
        self.render_picker(scene, scale)?;
        unsafe { self.swap.Present(1, DXGI_PRESENT(0)).ok() }
    }

    pub fn render_picker(&self, scene: &PickerScene, scale: f32) -> Result<()> {
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let tones = Tones::of(accent);
        let p = |v: f32| v * scale;
        let at = |x: f32, y: f32| (p(x), p(y));
        let (spots, height) = picker::rows(scene.items);

        unsafe {
            self.ctx.BeginDraw();
            self.ctx.Clear(Some(&TRANSPARENT));
        }
        let m = SHADOW * scale;
        self.origin.set((m, m));
        // It opens by growing from its top left corner.
        let s = 0.9 + 0.1 * scene.open;
        self.set_matrix(pose_matrix((0.0, 0.0), Pose { scale: s, dy: 0.0 }));

        for k in (1..=11).rev() {
            let g = k as f32 * 2.0;
            self.fill_round(at(-g, -g + 4.0), at(W + 2.0 * g, height + 2.0 * g), p(18.0 + g), (0.0, 0.0, 0.0), 0.035);
        }
        self.fill_round((0.0, 0.0), at(W, height), p(18.0), BODY, 1.0);
        self.color(look.track, 0.7);
        let rim = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: 0.5, top: 0.5, right: p(W) - 0.5, bottom: p(height) - 0.5 }, radiusX: p(18.0), radiusY: p(18.0) };
        unsafe { self.ctx.DrawRoundedRectangle(&rim, &self.brush, 1.0, None::<&ID2D1StrokeStyle>) };

        self.text_at(&utf16(scene.title), &fonts.side_text, muted, 1.0, at(PAD + 12.0, PAD + 24.0), Align::Left);

        for (i, (item, &(top, h))) in scene.items.iter().zip(&spots).enumerate() {
            if item.rule {
                self.fill_round(at(PAD + 12.0, top + h / 2.0 - 0.5), at(W - 2.0 * PAD - 24.0, 1.0), 0.5, look.track, 0.9);
                continue;
            }
            let lit = item.enabled && scene.hover == Some(i);
            if lit {
                self.fill_round(at(PAD, top + 1.0), at(W - 2.0 * PAD, h - 2.0), p((h - 2.0) / 2.0), tones.secondary_lit, 1.0);
            }
            let cy = top + h / 2.0;
            let mark = at(PAD + 24.0, cy);
            match item.mark {
                Mark::None => {}
                Mark::Check => {
                    self.shape_of(Shape::Cookie, mark, p(11.0), 0.0, tones.primary_lit, 1.0);
                    let c = mark;
                    self.stroke_path(&[(c.0 - p(3.6), c.1 + p(0.2)), (c.0 - p(1.0), c.1 + p(2.9)), (c.0 + p(3.9), c.1 - p(2.8))], p(1.9), accent, 1.0);
                }
                Mark::Plus => {
                    self.shape_of(Shape::Cookie, mark, p(11.0), 0.0, tones.secondary_lit, 1.0);
                    let c = mark;
                    self.stroke_path(&[(c.0 - p(4.0), c.1), (c.0 + p(4.0), c.1)], p(1.9), accent, 1.0);
                    self.stroke_path(&[(c.0, c.1 - p(4.0)), (c.0, c.1 + p(4.0))], p(1.9), accent, 1.0);
                }
            }
            let ink = if !item.enabled { mix(muted, BODY, 0.2) } else if lit { white } else { tones.quiet };
            let text = self.fit_text(&item.label, &fonts.label, W - 2.0 * PAD - 52.0 - 12.0, scale);
            self.text_at(&text, &fonts.label, ink, 1.0, at(PAD + 44.0, cy + 5.0), Align::Left);
        }
        self.clear_pose();
        unsafe {
            self.ctx.EndDraw(None, None)
        }
    }
}
