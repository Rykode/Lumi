use super::*;
use crate::dashboard::{SHELF_ROWS, shelf_row};

impl Gfx {
    /// The Files page: parked files and folders in rows. Drop files here to park them, drag a row
    /// out to put it somewhere else, click one to open it.
    pub(super) fn files_page(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::CLIP_CARD;
        self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let scale = o.scale;
        self.text_at(&utf16("Files shelf"), &fonts.greeting, muted, a, o.at(c.x + 16.0, c.y + 27.0), Align::Left);
        let hint = if scene.dropping { "Drop to park".to_string() } else if scene.shelf.is_empty() { String::new() } else { "Drag a row out to move it".to_string() };
        self.text_at(&utf16(&hint), &fonts.label, if scene.dropping { accent } else { muted }, a, o.at(c.x + c.w - 16.0, c.y + 27.0), Align::Right);

        if scene.dropping {
            self.color(accent, a * 0.8);
            let rim = D2D_RECT_F { left: o.at(c.x + 6.0, 0.0).0, top: o.at(0.0, c.y + 6.0).1, right: o.at(c.x + c.w - 6.0, 0.0).0, bottom: o.at(0.0, c.y + c.h - 6.0).1 };
            let r = (self.r_card() * scale).max(2.0);
            unsafe { self.ctx.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rim, radiusX: r, radiusY: r }, &self.brush, 2.0 * scale.max(1.0), None::<&ID2D1StrokeStyle>) };
        }
        if scene.shelf.is_empty() {
            let middle = c.x + c.w / 2.0;
            self.glyph(icons_data::FOLDER, o.at(middle, c.y + 92.0), 30.0 * scale, Ink::new(muted, a * 0.5));
            self.text_at(&utf16("Drag files or folders here"), &fonts.date, white, a, o.at(middle, c.y + 132.0), Align::Center);
            self.text_at(&utf16("They stay until you drag them out again"), &fonts.label, muted, a, o.at(middle, c.y + 152.0), Align::Center);
            self.clear_pose();
            return;
        }
        for (i, path) in scene.shelf.iter().take(SHELF_ROWS).enumerate() {
            let row = shelf_row(i);
            let swell = scene.motion.bubbles.scale(layout::Target::ClipRow(i));
            let lit = ((swell - 1.0) / 0.012).clamp(0.0, 1.0);
            let rgb = (look.card_active.0 + 0.03 * lit, look.card_active.1 + 0.03 * lit, look.card_active.2 + 0.035 * lit);
            self.fill_round(o.at(row.x, row.y), (row.w * scale, row.h * scale), self.r_row() * scale, rgb, a * 0.85);
            let icon = if path.is_dir() { icons_data::FOLDER } else { icons_data::FILE };
            self.glyph(icon, o.at(row.x + 20.0, row.y + row.h / 2.0), 16.0 * scale, Ink::new(muted, a));
            let (name, parent) = crate::shelf::names(path);
            let fitted = self.fit_text(&name, &fonts.label, 210.0, scale);
            self.text_at(&fitted, &fonts.label, white, a, o.at(row.x + 38.0, row.y + 18.0), Align::Left);
            let place = self.fit_text(&parent, &fonts.side_text, 170.0, scale);
            self.text_at(&place, &fonts.side_text, muted, a * 0.8, o.at(row.x + row.w - 38.0, row.y + 18.0), Align::Right);
            self.glyph(icons_data::CLOSE, o.at(row.x + row.w - 16.0, row.y + row.h / 2.0), 10.0 * scale, Ink::new(muted, a * 0.8));
        }
        self.clear_pose();
    }
}
