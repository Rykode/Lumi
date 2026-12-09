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
        let accent = look.accent;
        let scale = o.scale;
        self.text_at(&utf16("Files"), &fonts.greeting, ds::TEXT, a, o.at(c.x + 16.0, c.y + 26.5), Align::Left);
        let copied = crate::clipboard::just_copied();
        let hint = if scene.dropping {
            "Drop to park".to_string()
        } else if copied {
            "Path copied".to_string()
        } else if scene.shelf.is_empty() {
            String::new()
        } else {
            format!("{} parked", scene.shelf.len())
        };
        let clear = layout::clip_clear();
        let right = if scene.shelf.is_empty() { c.x + c.w - 16.0 } else { clear.x - 12.0 };
        self.text_at(&utf16(&hint), &fonts.label, if scene.dropping || copied { ds::TEXT } else { ds::TEXT_3 }, a, o.at(right, c.y + 26.5), Align::Right);
        if !scene.shelf.is_empty() {
            let hot = Self::hover_of(scene, layout::Target::ClipClear);
            self.fill_round(o.at(clear.x, clear.y), (clear.w * scale, clear.h * scale), ds::R_CONTROL * scale, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
            self.text_at(&utf16("Clear"), &fonts.side_text, Self::mix3(ds::TEXT_2, ds::TEXT, hot), a, o.at(clear.x + clear.w / 2.0, clear.y + clear.h / 2.0 + 4.5), Align::Center);
        }

        if scene.dropping {
            self.card_outline(&c, o, accent, a);
        }
        if scene.shelf.is_empty() {
            let middle = c.x + c.w / 2.0;
            self.glyph(icons_data::FOLDER, o.at(middle, c.y + 92.0), 24.0 * scale, Ink::new(ds::TEXT_3, a));
            self.text_at(&utf16("Drop files or folders here"), &fonts.date, ds::TEXT, a, o.at(middle, c.y + 128.0), Align::Center);
            self.text_at(&utf16("They stay until you drag them out"), &fonts.label, ds::TEXT_2, a, o.at(middle, c.y + 148.0), Align::Center);
            self.clear_pose();
            return;
        }
        let first = crate::shelf::scroll();
        let arrive = self.arrival(scene, layout::Page::Files);
        let shown = scene.shelf.len().saturating_sub(first).min(SHELF_ROWS);
        for (i, path) in scene.shelf.iter().skip(first).take(SHELF_ROWS).enumerate() {
            let row = shelf_row(i);
            let came = Self::stagger(arrive, i);
            let a = a * came;
            let hover = Self::hover_of(scene, layout::Target::ClipRow(i));
            self.set_matrix(then(pose_matrix(o.at(row.x + row.w / 2.0, row.y + row.h / 2.0), Pose { scale: 1.0, dy: (1.0 - came) * 8.0 * scale }), m));
            if hover > 0.0 {
                self.fill_round(o.at(row.x, row.y), (row.w * scale, row.h * scale), ds::R_CONTROL * scale, ds::SURFACE_UP, a * hover);
            }
            if i + 1 < shown {
                self.fill_round(o.at(row.x + 8.0, row.y + row.h + 1.5), ((row.w - 16.0) * scale, 1.0), 0.0, ds::HAIRLINE, a);
            }
            let centre = row.y + row.h / 2.0;
            let icon = if path.is_dir() { icons_data::FOLDER } else { icons_data::FILE };
            self.glyph(icon, o.at(row.x + 24.0, centre), 16.0 * scale, Ink::new(ds::TEXT_2, a));
            let (name, parent) = crate::shelf::names(path);
            let ink_y = centre + 4.5;
            let fitted = self.fit_text(&name, &fonts.label, 170.0, scale);
            self.text_at(&fitted, &fonts.label, ds::TEXT, a, o.at(row.x + 44.0, ink_y), Align::Left);
            let place = self.fit_text(&parent, &fonts.side_text, 104.0, scale);
            self.text_at(&place, &fonts.side_text, ds::TEXT_3, a, o.at(row.x + row.w - 110.0, ink_y), Align::Right);
            // Show in folder, copy the path, and take off the shelf.
            let ink = Self::mix3(ds::TEXT_3, ds::TEXT_2, hover);
            let button = |dx: f32, icon: Option<Icon>| {
                let at = o.at(row.x + row.w + dx, centre);
                match icon {
                    Some(icon) => self.glyph(icon, at, 16.0 * scale, Ink::new(ink, a)),
                    None => {
                        for (sx, sy) in [(1.0, 1.0), (1.0, -1.0)] {
                            self.stroke_path(&[(at.0 - 3.5 * scale * sx, at.1 - 3.5 * scale * sy), (at.0 + 3.5 * scale * sx, at.1 + 3.5 * scale * sy)], 1.25 * scale, ink, a);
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
            self.fill_round(o.at(x, top), (2.0 * scale, track * scale), scale, ds::SURFACE_SEL, a);
            self.fill_round(o.at(x, top + (track - track * share) * along), (2.0 * scale, track * share * scale), scale, ds::TEXT_3, a);
        }
        self.clear_pose();
    }
}
