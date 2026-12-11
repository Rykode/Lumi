use super::*;
use crate::dashboard::{RowTool, SHELF_ROWS, shelf_row};
use super::clipboard::IconMove;

impl Gfx {
    /// The phone link: the code to scan, where it points, whether a phone is there, and the buttons to turn it
    /// off and on and to pair again.
    fn phone_panel(&self, scene: &Scene, o: Origin, a: f32, c: &layout::Card) {
        let (fonts, scale, accent) = (&self.fonts, o.scale, self.look.accent);
        let (running, url) = (crate::phone::running(), crate::phone::pairing_url());
        let side = 138.0;
        let (qx, qy) = (c.x + 24.0, c.y + 54.0);
        match url.as_deref().and_then(crate::qr::encode) {
            Some(matrix) => {
                // The code needs a light margin to be read, so it sits on a white card.
                self.fill_round(o.at(qx, qy), (side * scale, side * scale), 8.0 * scale, (1.0, 1.0, 1.0), a);
                let n = matrix.len();
                let cell = (side - 16.0) / n as f32;
                for (y, row) in matrix.iter().enumerate() {
                    for (x, dark) in row.iter().enumerate() {
                        if *dark {
                            self.fill_round(o.at(qx + 8.0 + x as f32 * cell, qy + 8.0 + y as f32 * cell), (cell * scale + 0.6, cell * scale + 0.6), 0.0, (0.0, 0.0, 0.0), a);
                        }
                    }
                }
            }
            None => {
                self.fill_round(o.at(qx, qy), (side * scale, side * scale), 8.0 * scale, ds::SURFACE_UP, a);
                let why = if running { "No network address" } else { "Link is off" };
                self.text_at(&utf16(why), &fonts.label, ds::TEXT_3, a, o.at(qx + side / 2.0, qy + side / 2.0 + 4.5), Align::Center);
            }
        }
        let text_x = c.x + 190.0 + 6.0;
        self.text_at(&utf16("Send files and text to your phone"), &fonts.date, ds::TEXT, a, o.at(text_x, c.y + 66.0), Align::Left);
        let lines: Vec<String> = if running {
            let seen = match crate::phone::seen_ago() {
                Some(s) if s < 6 => "Your phone is connected".to_string(),
                Some(s) => format!("Phone last seen {} ago", crate::chats::clock_text(s).trim_start_matches("0:")),
                None => "Waiting for your phone".to_string(),
            };
            vec!["Scan the code with the phone's camera.".to_string(), "Both need the same Wi-Fi.".to_string(), seen, "Drop files or text on this page to send them.".to_string()]
        } else {
            vec!["Off. Turning it on opens a port on your".to_string(), "local network, for your own devices only,".to_string(), "and a phone needs the code to get in.".to_string(), "Windows asks once: allow private networks.".to_string()]
        };
        for (i, line) in lines.iter().enumerate() {
            let ink = if running && i == 2 { accent } else { ds::TEXT_2 };
            self.text_at(&utf16(line), &fonts.label, ink, a, o.at(text_x, c.y + 92.0 + i as f32 * 21.0), Align::Left);
        }
        for (card, label, tool) in [(layout::phone_toggle(), if running { "Turn off" } else { "Turn on" }, RowTool::Reveal), (layout::phone_new_code(), "New code", RowTool::Delete)] {
            if tool == RowTool::Delete && !running {
                continue;
            }
            let t = layout::Target::RowTool(tool, 5);
            let hot = Self::hover_of(scene, t);
            self.fill_round(o.at(card.x, card.y), (card.w * scale, card.h * scale), ds::R_CONTROL * scale, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
            self.text_at(&utf16(label), &fonts.side_text, Self::mix3(ds::TEXT_2, ds::TEXT, hot), a, o.at(card.x + card.w / 2.0, card.y + card.h / 2.0 + 4.5), Align::Center);
        }
    }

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
        let panel = crate::window::phone_panel();
        let hint = if panel {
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
        let phone = layout::phone_button();
        let hot = Self::hover_of(scene, layout::Target::RowTool(RowTool::Copy, 5));
        let live = crate::phone::running();
        self.fill_round(o.at(phone.x, phone.y), (phone.w * scale, phone.h * scale), ds::R_CONTROL * scale, Self::mix3(if panel { ds::SURFACE_SEL } else { ds::SURFACE_UP }, ds::SURFACE_SEL, hot), a);
        self.text_at(&utf16("Phone"), &fonts.side_text, if live { accent } else { Self::mix3(ds::TEXT_2, ds::TEXT, hot.max(if panel { 1.0 } else { 0.0 })) }, a, o.at(phone.x + phone.w / 2.0, phone.y + phone.h / 2.0 + 4.5), Align::Center);
        let right = if panel { c.x + c.w - 16.0 } else { phone.x - 12.0 };
        self.text_at(&utf16(&hint), &fonts.label, if scene.dropping || copied { ds::TEXT } else { ds::TEXT_3 }, a, o.at(right, c.y + 26.5), Align::Right);
        if !scene.shelf.is_empty() && !panel {
            let hot = Self::hover_of(scene, layout::Target::ClipClear);
            self.fill_round(o.at(clear.x, clear.y), (clear.w * scale, clear.h * scale), ds::R_CONTROL * scale, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
            self.text_at(&utf16("Clear"), &fonts.side_text, Self::mix3(ds::TEXT_2, ds::TEXT, hot), a, o.at(clear.x + clear.w / 2.0, clear.y + clear.h / 2.0 + 4.5), Align::Center);
        }

        if panel {
            self.phone_panel(scene, o, a, &c);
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
