use super::*;
use crate::dashboard::notes;

impl Gfx {
    /// The note row on the dashboard: the saved note, or the field it is being edited in.
    pub(super) fn notes_widget(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = notes();
        self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let scale = o.scale;
        let editing = scene.typing.filter(|_| !crate::window::searching());
        self.glyph(icons_data::NOTE, o.at(c.x + 26.0, c.y + c.h / 2.0), 16.0 * scale, Ink::new(if editing.is_some() { accent } else { muted }, a));

        let (left, ink_y) = (c.x + 48.0, c.y + c.h / 2.0 + 4.5);
        match editing {
            Some(edit) => {
                self.color(accent, a * 0.7);
                let radius = self.r_card() * scale;
                let rim = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: o.at(c.x, 0.0).0 + 0.5, top: o.at(0.0, c.y).1 + 0.5, right: o.at(c.x + c.w, 0.0).0 - 0.5, bottom: o.at(0.0, c.y + c.h).1 - 0.5 }, radiusX: radius, radiusY: radius };
                unsafe { self.ctx.DrawRoundedRectangle(&rim, &self.brush, scale.max(1.0), None::<&ID2D1StrokeStyle>) };
                let before = self.measure(&utf16(&edit.before_caret()), &fonts.date) / scale;
                let room = c.w - 48.0 - 22.0;
                let shift = (before - room + 2.0).max(0.0);
                let clip = D2D_RECT_F { left: o.at(left, 0.0).0, top: o.at(0.0, c.y).1, right: o.at(c.x + c.w - 16.0, 0.0).0, bottom: o.at(0.0, c.y + c.h).1 };
                unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED) };
                if edit.is_empty() {
                    self.text_at(&utf16("Type a note, then Enter"), &fonts.date, muted, a * 0.7, o.at(left, ink_y), Align::Left);
                } else {
                    self.text_at(&utf16(&edit.text()), &fonts.date, white, a, o.at(left - shift, ink_y), Align::Left);
                }
                let blink = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() / 530).is_multiple_of(2);
                if blink {
                    self.fill_round(o.at(left + before - shift, c.y + 12.0), (1.5 * scale, (c.h - 24.0) * scale), 0.0, white, a);
                }
                unsafe { self.ctx.PopAxisAlignedClip() };
            }
            None => match scene.notes.first() {
                Some(note) => {
                    let fitted = self.fit_text(note, &fonts.date, c.w - 48.0 - 22.0, scale);
                    self.text_at(&fitted, &fonts.date, white, a, o.at(left, ink_y), Align::Left);
                }
                None => self.text_at(&utf16("Click to write a note"), &fonts.date, muted, a * 0.8, o.at(left, ink_y), Align::Left),
            },
        }
        self.clear_pose();
    }
}
