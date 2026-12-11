use super::*;
use crate::dashboard::{Card, notes};

impl Gfx {
    /// A 1 px outline just inside a card's edge, under the current transform.
    pub(super) fn card_outline(&self, c: &Card, o: Origin, rgb: (f32, f32, f32), alpha: f32) {
        self.outline_with(c, o, rgb, alpha, self.r_card());
    }

    /// A text button with no surface until the pointer is on it, for what is rarely wanted (Clear).
    pub(super) fn ghost_button(&self, o: Origin, c: &Card, label: &str, hot: f32, a: f32) {
        let scale = o.scale;
        if hot > 0.0 {
            self.fill_round(o.at(c.x, c.y), (c.w * scale, c.h * scale), ds::R_CONTROL * scale, ds::SURFACE_SEL, a * hot);
        }
        self.text_at(&utf16(label), &self.fonts.side_text, Self::mix3(ds::TEXT_3, ds::TEXT, hot), a, o.at(c.x + c.w / 2.0, c.y + c.h / 2.0 + 4.5), Align::Center);
    }

    /// The same outline with a corner radius of `radius` DIPs, to sit on a smaller shape.
    pub(super) fn outline_with(&self, c: &Card, o: Origin, rgb: (f32, f32, f32), alpha: f32, radius: f32) {
        let scale = o.scale;
        self.color(rgb, alpha);
        let radius = radius * scale;
        let rim = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: o.at(c.x, 0.0).0 + 0.5, top: o.at(0.0, c.y).1 + 0.5, right: o.at(c.x + c.w, 0.0).0 - 0.5, bottom: o.at(0.0, c.y + c.h).1 - 0.5 },
            radiusX: radius,
            radiusY: radius,
        };
        unsafe { self.ctx.DrawRoundedRectangle(&rim, &self.brush, scale.max(1.0), None::<&ID2D1StrokeStyle>) };
    }

    /// The note row on the dashboard: the saved note, or the field it is being edited in.
    pub(super) fn notes_widget(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = notes();
        self.begin_card(&c, o, a, pose);
        let (accent, fonts) = (self.look.accent, &self.fonts);
        let scale = o.scale;
        let editing = scene.typing.filter(|_| !crate::window::searching() && !crate::window::launching());
        self.glyph(icons_data::NOTE, o.at(c.x + 24.0, c.y + c.h / 2.0), 16.0 * scale, Ink::new(if editing.is_some() { ds::TEXT } else { ds::TEXT_2 }, a));

        let (left, ink_y) = (c.x + 48.0, c.y + c.h / 2.0 + 4.5);
        match editing {
            Some(edit) => {
                self.card_outline(&c, o, accent, a);
                let before = self.measure(&utf16(&edit.before_caret()), &fonts.date) / scale;
                let room = c.w - 48.0 - 22.0;
                let shift = (before - room + 2.0).max(0.0);
                let clip = D2D_RECT_F { left: o.at(left, 0.0).0, top: o.at(0.0, c.y).1, right: o.at(c.x + c.w - 16.0, 0.0).0, bottom: o.at(0.0, c.y + c.h).1 };
                unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED) };
                if edit.is_empty() {
                    self.text_at(&utf16("Type a note"), &fonts.date, ds::TEXT_3, a, o.at(left, ink_y), Align::Left);
                } else {
                    self.text_at(&utf16(&edit.text()), &fonts.date, ds::TEXT, a, o.at(left - shift, ink_y), Align::Left);
                }
                let blink = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() / 530).is_multiple_of(2);
                if blink {
                    self.fill_round(o.at(left + before - shift, c.y + 16.0), (1.0 * scale, (c.h - 32.0) * scale), 0.0, ds::TEXT, a);
                }
                unsafe { self.ctx.PopAxisAlignedClip() };
            }
            None => match scene.notes.first() {
                Some(note) => {
                    let fitted = self.fit_text(note, &fonts.date, c.w - 48.0 - 22.0, scale);
                    self.text_at(&fitted, &fonts.date, ds::TEXT, a, o.at(left, ink_y), Align::Left);
                }
                None => self.text_at(&utf16("Write a note"), &fonts.date, ds::TEXT_3, a, o.at(left, ink_y), Align::Left),
            },
        }
        self.clear_pose();
    }
}
