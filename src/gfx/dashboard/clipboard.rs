use super::*;
use super::super::lucide;
use crate::clipboard;
use crate::dashboard::{Floating, Page, Target};

const ROW: (f32, f32, f32) = (0.105, 0.12, 0.155);

impl Gfx {
    fn disc(&self, (x, y): (f32, f32), radius: f32, rgb: (f32, f32, f32), alpha: f32) {
        self.color(rgb, alpha);
        let e = D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: radius, radiusY: radius };
        unsafe { self.ctx.FillEllipse(&e, &self.brush) };
    }

    /// The round buttons beside the open notch: one per page, and settings.
    pub(super) fn floating_buttons(&self, scene: &Scene, o: Origin) {
        let a = scene.island.floating();
        if a <= 0.0 {
            return;
        }
        for f in Floating::ALL {
            let (cx, cy, r) = f.spot();
            let active = f == Floating::Page(scene.island.page);
            let bubble = scene.motion.bubbles.scale(Target::Floating(f));
            let (center, radius) = (o.at(cx, cy), r * o.scale);
            self.set_matrix(pose_matrix(center, Pose { scale: ((0.6 + 0.4 * a) * bubble).max(0.2), dy: 0.0 }));

            // The page buttons sit on the notch itself; the gear floats beside it.
            let inside = cx.abs() < 260.0;
            let (fill, ink) = match (active, inside) {
                (true, _) => (CARD_ACTIVE, self.look.accent),
                (false, true) => (CARD, self.look.suffix),
                (false, false) => ((0.0, 0.0, 0.0), self.look.suffix),
            };
            self.disc(center, radius, fill, a);
            if !inside {
                // A faint rim keeps the black disc visible on a dark wallpaper.
                self.color(TRACK, a * 0.7);
                let rim = D2D1_ELLIPSE { point: Vector2 { x: center.0, y: center.1 }, radiusX: radius - 0.5, radiusY: radius - 0.5 };
                unsafe { self.ctx.DrawEllipse(&rim, &self.brush, o.scale, None::<&ID2D1StrokeStyle>) };
            }

            // The icons are drawn for a 17 DIP button.
            let size = r * o.scale * 1.25;
            let glyph = match f {
                Floating::Page(Page::Dashboard) => lucide::LAYOUT_GRID,
                Floating::Page(Page::Clipboard) => lucide::CLIPBOARD_LIST,
                Floating::Settings => lucide::SETTINGS,
            };
            self.lucide(glyph, center, size, Ink::line(ink, a));
        }
        self.clear_pose();
    }

    pub(super) fn clipboard_page(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::CLIP_CARD;
        let m = self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let left = c.x + 18.0;

        self.text_at(&utf16("Clipboard"), &fonts.greeting, muted, a, o.at(left, c.y + 27.0), Align::Left);
        let clips = scene.clips;
        if clipboard::just_copied() {
            self.text_at(&utf16("Copied"), &fonts.greeting, accent, a, o.at(left + 72.0, c.y + 27.0), Align::Left);
        } else if !clips.is_empty() {
            let count = if clips.len() > layout::CLIP_ROWS {
                format!("newest {} of {}", layout::CLIP_ROWS, clips.len())
            } else {
                format!("{} saved", clips.len())
            };
            self.text_at(&utf16(&count), &fonts.label, muted, a * 0.7, o.at(left + 72.0, c.y + 27.0), Align::Left);
        }

        if clips.is_empty() {
            let middle = c.x + c.w / 2.0;
            self.text_at(&utf16("Nothing copied yet"), &fonts.date, white, a, o.at(middle, c.y + 112.0), Align::Center);
            self.text_at(&utf16("Text you copy shows up here"), &fonts.label, muted, a, o.at(middle, c.y + 134.0), Align::Center);
            self.clear_pose();
            return;
        }

        // Each part swells about its own centre, on top of the card's pose.
        let place = |card: &Card, bubble: f32| {
            let at = o.at(card.x + card.w / 2.0, card.y + card.h / 2.0);
            self.set_matrix(then(pose_matrix(at, Pose { scale: bubble.max(0.2), dy: 0.0 }), m));
        };

        let button = layout::CLIP_CLEAR;
        place(&button, scene.motion.bubbles.scale(Target::ClipClear));
        let size = (button.w * o.scale, button.h * o.scale);
        self.fill_round(o.at(button.x, button.y), size, button.h / 2.0 * o.scale, TRACK, a * 0.8);
        self.text_at(&utf16("Clear"), &fonts.side_text, white, a, o.at(button.x + button.w / 2.0, button.y + 17.5), Align::Center);

        for (i, clip) in clips.iter().take(layout::CLIP_ROWS).enumerate() {
            let row = layout::clip_row(i);
            let bubble = scene.motion.bubbles.scale(Target::ClipRow(i));
            place(&row, bubble);
            // Brighter while the pointer is on it.
            let lit = ((bubble - 1.0) / 0.012).clamp(0.0, 1.0);
            let rgb = (ROW.0 + 0.04 * lit, ROW.1 + 0.045 * lit, ROW.2 + 0.055 * lit);
            self.fill_round(o.at(row.x, row.y), (row.w * o.scale, row.h * o.scale), 8.0 * o.scale, rgb, a);

            let age = utf16(&clipboard::ago(clip.at.elapsed().as_secs()));
            self.text_at(&age, &fonts.label, muted, a, o.at(row.x + row.w - 12.0, row.y + 17.5), Align::Right);
            let text = self.cached_fit(3 + i, &clipboard::preview(&clip.text), &fonts.label, row.w - 24.0 - 44.0, o.scale);
            self.text_at(&text, &fonts.label, white, a, o.at(row.x + 12.0, row.y + 17.5), Align::Left);
        }
        self.clear_pose();
    }
}
