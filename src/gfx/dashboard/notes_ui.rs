use super::*;
use crate::dashboard::{NOTE_FIELD, NOTE_ROWS, note_row};

impl Gfx {
    /// The Notes page: a field to type a note into, and the newest notes under it. A note is
    /// copied by clicking it.
    pub(super) fn notes_page(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::CLIP_CARD;
        self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let scale = o.scale;
        self.text_at(&utf16("Quick notes"), &fonts.greeting, muted, a, o.at(c.x + 16.0, c.y + 27.0), Align::Left);
        let hint = if crate::clipboard::just_copied() { "Copied".to_string() } else if scene.notes.is_empty() { String::new() } else { format!("{} saved", scene.notes.len()) };
        self.text_at(&utf16(&hint), &fonts.label, if crate::clipboard::just_copied() { accent } else { muted }, a, o.at(c.x + c.w - 16.0, c.y + 27.0), Align::Right);

        // The field.
        let f = NOTE_FIELD;
        let radius = self.r_row() * scale;
        self.fill_round(o.at(f.x, f.y), (f.w * scale, f.h * scale), radius, look.card_active, a);
        let ink_y = f.y + f.h / 2.0 + 4.5;
        match scene.typing {
            Some(edit) => {
                self.color(accent, a * 0.7);
                let rim = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: o.at(f.x, 0.0).0 + 0.5, top: o.at(0.0, f.y).1 + 0.5, right: o.at(f.x + f.w, 0.0).0 - 0.5, bottom: o.at(0.0, f.y + f.h).1 - 0.5 }, radiusX: radius, radiusY: radius };
                unsafe { self.ctx.DrawRoundedRectangle(&rim, &self.brush, scale.max(1.0), None::<&ID2D1StrokeStyle>) };
                let inner = f.w - 28.0;
                let before = self.measure(&utf16(&edit.before_caret()), &fonts.date) / scale;
                let shift = (before - inner + 2.0).max(0.0);
                let clip = D2D_RECT_F { left: o.at(f.x + 8.0, 0.0).0, top: o.at(0.0, f.y).1, right: o.at(f.x + f.w - 8.0, 0.0).0, bottom: o.at(0.0, f.y + f.h).1 };
                unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED) };
                if edit.is_empty() {
                    self.text_at(&utf16("Type a note, then Enter"), &fonts.date, muted, a * 0.7, o.at(f.x + 14.0, ink_y), Align::Left);
                } else {
                    self.text_at(&utf16(&edit.text()), &fonts.date, white, a, o.at(f.x + 14.0 - shift, ink_y), Align::Left);
                }
                let blink = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() / 530).is_multiple_of(2);
                if blink {
                    self.fill_round(o.at(f.x + 14.0 + before - shift, f.y + 7.0), (1.5 * scale, (f.h - 14.0) * scale), 0.0, white, a);
                }
                unsafe { self.ctx.PopAxisAlignedClip() };
            }
            None => self.text_at(&utf16("Add a note"), &fonts.date, muted, a * 0.8, o.at(f.x + 14.0, ink_y), Align::Left),
        }

        // The newest notes.
        if scene.notes.is_empty() {
            self.text_at(&utf16("Nothing here yet"), &fonts.label, muted, a * 0.8, o.at(c.x + c.w / 2.0, c.y + 130.0), Align::Center);
        }
        for (i, note) in scene.notes.iter().take(NOTE_ROWS).enumerate() {
            let row = note_row(i);
            let swell = scene.motion.bubbles.scale(layout::Target::ClipRow(i));
            let lit = ((swell - 1.0) / 0.012).clamp(0.0, 1.0);
            let rgb = (look.card_active.0 + 0.03 * lit, look.card_active.1 + 0.03 * lit, look.card_active.2 + 0.035 * lit);
            self.fill_round(o.at(row.x, row.y), (row.w * scale, row.h * scale), self.r_row() * scale, rgb, a * 0.8);
            let fitted = self.fit_text(note, &fonts.label, row.w - 56.0, scale);
            self.text_at(&fitted, &fonts.label, white, a, o.at(row.x + 12.0, row.y + 16.5), Align::Left);
            self.glyph(icons_data::CLOSE, o.at(row.x + row.w - 16.0, row.y + row.h / 2.0), 10.0 * scale, Ink::new(muted, a * 0.8));
        }
        self.clear_pose();
    }
}
