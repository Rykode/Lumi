use super::*;
use super::super::icons_data::Icon;
use crate::dashboard::{SHELF_ROWS, shelf_row};

impl Gfx {
    /// The Files page: parked files and folders in rows. Drop files here to park them, drag a row
    /// out to put it somewhere else, click one to open it.
    pub(super) fn files_page(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::clip_card();
        let m = self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let scale = o.scale;
        self.text_at(&utf16("Files shelf"), &fonts.greeting, muted, a, o.at(c.x + 18.0, c.y + 26.5), Align::Left);
        let copied = crate::clipboard::just_copied();
        let hint = if scene.dropping {
            "Drop to park".to_string()
        } else if copied {
            "Path copied".to_string()
        } else if scene.shelf.is_empty() {
            String::new()
        } else {
            format!("{} parked \u{b7} drag a row out to move it", scene.shelf.len())
        };
        let clear = layout::clip_clear();
        let right = if scene.shelf.is_empty() { c.x + c.w - 18.0 } else { clear.x - 12.0 };
        self.text_at(&utf16(&hint), &fonts.label, if scene.dropping || copied { accent } else { muted }, a, o.at(right, c.y + 26.5), Align::Right);
        if !scene.shelf.is_empty() {
            self.fill_round(o.at(clear.x, clear.y), (clear.w * scale, clear.h * scale), clear.h / 2.0 * scale, look.track, a * 0.8);
            self.text_at(&utf16("Clear"), &fonts.side_text, white, a, o.at(clear.x + clear.w / 2.0, clear.y + clear.h / 2.0 + 4.5), Align::Center);
        }

        if scene.dropping {
            self.color(accent, a * 0.8);
            let rim = D2D_RECT_F { left: o.at(c.x + 6.0, 0.0).0, top: o.at(0.0, c.y + 6.0).1, right: o.at(c.x + c.w - 6.0, 0.0).0, bottom: o.at(0.0, c.y + c.h - 6.0).1 };
            let r = (self.r_card() * scale).max(2.0);
            unsafe { self.ctx.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rim, radiusX: r, radiusY: r }, &self.brush, 2.0 * scale.max(1.0), None::<&ID2D1StrokeStyle>) };
        }
        if scene.shelf.is_empty() {
            let middle = c.x + c.w / 2.0;
            self.glyph(icons_data::FOLDER, o.at(middle, c.y + 92.0), 32.0 * scale, Ink::new(muted, a * 0.5));
            self.text_at(&utf16("Drag files or folders here"), &fonts.date, white, a, o.at(middle, c.y + 132.0), Align::Center);
            self.text_at(&utf16("They stay until you drag them out again"), &fonts.label, muted, a, o.at(middle, c.y + 152.0), Align::Center);
            self.clear_pose();
            return;
        }
        let first = crate::shelf::scroll();
        let arrive = self.arrival(scene, layout::Page::Files);
        for (i, path) in scene.shelf.iter().skip(first).take(SHELF_ROWS).enumerate() {
            let row = shelf_row(i);
            let came = Self::stagger(arrive, i);
            let a = a * came;
            let swell = scene.motion.bubbles.scale(layout::Target::ClipRow(i));
            let lit = ((swell - 1.0) / 0.012).clamp(0.0, 1.0);
            let rgb = (look.card_active.0 + 0.03 * lit, look.card_active.1 + 0.03 * lit, look.card_active.2 + 0.035 * lit);
            let at = o.at(row.x + row.w / 2.0, row.y + row.h / 2.0);
            self.set_matrix(then(pose_matrix(at, Pose { scale: swell.max(0.2), dy: (1.0 - came) * 10.0 * scale }), m));
            self.fill_round(o.at(row.x, row.y), (row.w * scale, row.h * scale), self.r_row() * scale, rgb, a * 0.85);
            let centre = row.y + row.h / 2.0;
            let icon = if path.is_dir() { icons_data::FOLDER } else { icons_data::FILE };
            // The icon sits in a shape of its own: folders in a clover, files in a cookie.
            let tones = Tones::of(accent);
            let (shape, fill, ink) = if path.is_dir() { (Shape::Clover, tones.tertiary_lit, tones.on_tertiary) } else { (Shape::Cookie, tones.primary_lit, accent) };
            self.shape_of(shape, o.at(row.x + 24.0, centre), 15.0 * scale, 0.0, fill, a);
            self.glyph(icon, o.at(row.x + 24.0, centre), 16.0 * scale, Ink::new(ink, a * 0.95));
            let (name, parent) = crate::shelf::names(path);
            let ink_y = centre + 4.5;
            let fitted = self.fit_text(&name, &fonts.label, 170.0, scale);
            self.text_at(&fitted, &fonts.label, white, a, o.at(row.x + 46.0, ink_y), Align::Left);
            let place = self.fit_text(&parent, &fonts.side_text, 104.0, scale);
            self.text_at(&place, &fonts.side_text, muted, a * 0.7, o.at(row.x + row.w - 110.0, ink_y), Align::Right);
            // Show in folder, copy the path, and take off the shelf: small round buttons.
            let button = |dx: f32, icon: Option<Icon>| {
                let at = o.at(row.x + row.w + dx, centre);
                self.disc(at, 11.0 * scale, look.track, a * (0.5 + 0.3 * lit));
                match icon {
                    Some(icon) => self.glyph(icon, at, 14.0 * scale, Ink::new(muted, a)),
                    None => {
                        for (sx, sy) in [(1.0, 1.0), (1.0, -1.0)] {
                            self.stroke_path(&[(at.0 - 3.2 * scale * sx, at.1 - 3.2 * scale * sy), (at.0 + 3.2 * scale * sx, at.1 + 3.2 * scale * sy)], 1.6 * scale, muted, a);
                        }
                    }
                }
            };
            button(-82.0, Some(icons_data::FOLDER_OPEN));
            button(-52.0, Some(icons_data::COPY));
            button(-22.0, None);
        }
        if scene.shelf.len() > SHELF_ROWS {
            self.clear_pose();
            let (top, bottom) = (shelf_row(0).y + 4.0, shelf_row(SHELF_ROWS - 1).y + 32.0);
            let (track, share) = (bottom - top, SHELF_ROWS as f32 / scene.shelf.len() as f32);
            let along = first as f32 / (scene.shelf.len() - SHELF_ROWS) as f32;
            let x = c.x + c.w - 5.5;
            self.fill_round(o.at(x, top), (3.0 * scale, track * scale), 1.5 * scale, look.track, a * 0.5);
            self.fill_round(o.at(x, top + (track - track * share) * along), (3.0 * scale, track * share * scale), 1.5 * scale, muted, a * 0.8);
        }
        self.clear_pose();
    }
}
