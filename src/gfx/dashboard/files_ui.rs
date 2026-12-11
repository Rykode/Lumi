use super::*;
use crate::dashboard::{RowTool, SHELF_ROWS, shelf_row};
use super::clipboard::IconMove;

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
        self.files_switch(scene, o, a, 0);
        let hint = if scene.dropping && crate::phone::running() {
            String::new()
        } else if scene.dropping {
            "Drop to park".to_string()
        } else if copied {
            "Path copied".to_string()
        } else if scene.shelf.is_empty() {
            String::new()
        } else {
            format!("{} parked", scene.shelf.len())
        };
        let clear = layout::clip_clear();
        self.text_at(&utf16(&hint), &fonts.label, if scene.dropping || copied { ds::TEXT } else { ds::TEXT_3 }, a, o.at(clear.x - 8.0, c.y + 26.5), Align::Right);
        if !scene.shelf.is_empty() && !(scene.dropping && crate::phone::running()) {
            let hot = Self::hover_of(scene, layout::Target::ClipClear);
            self.fill_round(o.at(clear.x, clear.y), (clear.w * scale, clear.h * scale), ds::R_CONTROL * scale, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
            self.text_at(&utf16("Clear"), &fonts.side_text, Self::mix3(ds::TEXT_2, ds::TEXT, hot), a, o.at(clear.x + clear.w / 2.0, clear.y + clear.h / 2.0 + 4.5), Align::Center);
        }

        if scene.dropping && crate::phone::running() {
            // A phone is connected: the drop lands on the half the pointer is over.
            let right = crate::dragdrop::over_right_half();
            let (top, height) = (c.y + 46.0, c.h - 58.0);
            let half = (c.w - 32.0) / 2.0;
            for (k, (title, line, icon)) in [("Park here", "Keep it on the Files page", icons_data::FOLDER), ("Send to phone", "It waits on the phone's page", icons_data::PHONE)].into_iter().enumerate() {
                let panel = layout::Card { x: c.x + 12.0 + k as f32 * (half + 8.0), y: top, w: half, h: height };
                let on = (k == 1) == right;
                self.fill_round(o.at(panel.x, panel.y), (panel.w * scale, panel.h * scale), ds::R_ROW * scale, if on { ds::SURFACE_SEL } else { ds::SURFACE_UP }, a);
                if on {
                    self.outline_with(&panel, o, accent, a, ds::R_ROW);
                }
                let middle = panel.x + panel.w / 2.0;
                let ink = if on { ds::TEXT } else { ds::TEXT_2 };
                self.glyph(icon, o.at(middle, panel.y + 40.0), 24.0 * scale, Ink::new(ink, a));
                self.text_at(&utf16(title), &fonts.date, ink, a, o.at(middle, panel.y + 78.0), Align::Center);
                self.text_at(&utf16(line), &fonts.label, ds::TEXT_3, a, o.at(middle, panel.y + 98.0), Align::Center);
            }
            self.clear_pose();
            return;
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
            let tools = |t: RowTool| Self::hover_of(scene, layout::Target::RowTool(t, i));
            let hover = Self::hover_of(scene, layout::Target::ClipRow(i)).max(tools(RowTool::Reveal)).max(tools(RowTool::Copy)).max(tools(RowTool::Delete));
            self.set_matrix(then(pose_matrix(o.at(row.x + row.w / 2.0, row.y + row.h / 2.0), Pose { scale: 1.0, dy: (1.0 - came) * 8.0 * scale }), m));
            if hover > 0.0 {
                self.fill_round(o.at(row.x, row.y), (row.w * scale, row.h * scale), ds::R_ROW * scale, ds::SURFACE_UP, a * hover);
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
            let rest = Self::mix3(ds::TEXT_3, ds::TEXT_2, hover);
            let (reveal, copy) = (layout::Target::RowTool(RowTool::Reveal, i), layout::Target::RowTool(RowTool::Copy, i));
            self.tool_glyph(scene, reveal, icons_data::FOLDER_OPEN, o.at(row.x + row.w - 82.0, centre), 16.0 * scale, rest, a, IconMove::Still);
            self.tool_glyph(scene, copy, icons_data::COPY, o.at(row.x + row.w - 52.0, centre), 16.0 * scale, rest, a, IconMove::Still);
            // The cross turns a quarter as the pointer comes on it.
            let cross = layout::Target::RowTool(RowTool::Delete, i);
            let (level, grow) = (Self::hover_of(scene, cross), scene.motion.bubbles.scale(cross));
            let at = o.at(row.x + row.w - 22.0, centre);
            let (sin, cos) = (level * std::f32::consts::FRAC_PI_2).sin_cos();
            let arm = 3.5 * scale * grow;
            let ink = Self::mix3(rest, ds::TEXT, level);
            for (sx, sy) in [(1.0, 1.0), (1.0, -1.0)] {
                let (dx, dy) = (arm * sx, arm * sy);
                let (rx, ry) = (dx * cos - dy * sin, dx * sin + dy * cos);
                self.stroke_path(&[(at.0 - rx, at.1 - ry), (at.0 + rx, at.1 + ry)], 1.25 * scale, ink, a);
            }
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
