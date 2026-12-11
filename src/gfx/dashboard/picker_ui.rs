//! Draws the list of choices at the pointer (`picker.rs`): a small panel, a quiet row under the pointer,
//! a tick for what is chosen and a plus for what adds.

use super::design::ds;
use super::settings_ui::mix;
use super::*;
use crate::picker::{self, Mark, PAD, SHADOW, Scene as PickerScene, W};

impl Gfx {
    pub fn draw_picker(&self, scene: &PickerScene, scale: f32) -> Result<()> {
        self.render_picker(scene, scale)?;
        unsafe { self.swap.Present(1, DXGI_PRESENT(0)).ok() }
    }

    pub fn render_picker(&self, scene: &PickerScene, scale: f32) -> Result<()> {
        let (look, fonts) = (&self.look, &self.fonts);
        let p = |v: f32| v * scale;
        let at = |x: f32, y: f32| (p(x), p(y));
        let (spots, _) = picker::rows(scene.items);
        let (height, scroll) = (scene.visible, scene.scroll);

        unsafe {
            self.ctx.BeginDraw();
            self.ctx.Clear(Some(&TRANSPARENT));
        }
        let m = SHADOW * scale;
        self.origin.set((m, m));
        // It fades in and grows a little from its top left corner.
        let a = scene.open.clamp(0.0, 1.0);
        self.set_matrix(pose_matrix((0.0, 0.0), Pose { scale: 0.98 + 0.02 * a, dy: 0.0 }));
        self.window_frame(W, height, ds::R_CARD, scale, ds::SURFACE, a);

        self.text_at(&utf16(scene.title), &fonts.side_text, ds::TEXT_3, a, at(PAD + 12.0, PAD + 20.0), Align::Left);

        // The rows slide under the title and stop at the bottom edge.
        let clip_top = PAD + picker::TITLE_H;
        let clip = D2D_RECT_F { left: 0.0, top: p(clip_top), right: p(W), bottom: p(height - PAD) };
        unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        for (i, (item, &(top, h))) in scene.items.iter().zip(&spots).enumerate() {
            let top = top - scroll;
            if top + h < clip_top || top > height {
                continue;
            }
            if item.rule {
                self.fill_round(at(PAD + 12.0, top + h / 2.0), (p(W - 2.0 * PAD - 24.0), scale.max(1.0)), 0.0, ds::HAIRLINE, a);
                continue;
            }
            let lit = item.enabled && scene.hover == Some(i);
            if lit {
                self.fill_round(at(PAD, top + 2.0), at(W - 2.0 * PAD, h - 4.0), p(ds::R_ROW), ds::SURFACE_UP, a);
            }
            let cy = top + h / 2.0;
            let mark = at(PAD + 20.0, cy);
            match item.mark {
                Mark::None => {}
                Mark::Check => self.check_mark(mark, p(16.0), p(1.5), look.accent, a),
                Mark::Plus => self.plus_mark(mark, p(16.0), p(1.5), if lit { ds::TEXT } else { ds::TEXT_2 }, a),
            }
            let ink = if !item.enabled {
                ds::TEXT_3
            } else if lit || item.mark == Mark::Check {
                ds::TEXT
            } else {
                mix(ds::TEXT_2, ds::TEXT, 0.35)
            };
            let text = self.fit_text(&item.label, &fonts.date, W - 2.0 * PAD - 44.0 - 12.0, scale);
            self.text_at(&text, &fonts.date, ink, a, at(PAD + 44.0, cy + 4.5), Align::Left);
        }
        unsafe { self.ctx.PopAxisAlignedClip() };
        // A thin bar at the right edge when there is more than fits.
        let total = picker::rows(scene.items).1;
        if total > height + 0.5 {
            let track = height - clip_top - PAD;
            let (share, along) = (height / total, scroll / (total - height));
            self.fill_round(at(W - PAD - 3.0, clip_top + (track - track * share) * along), (p(2.0), p(track * share)), p(1.0), ds::TEXT_3, a);
        }
        self.clear_pose();
        unsafe { self.ctx.EndDraw(None, None) }
    }
}
