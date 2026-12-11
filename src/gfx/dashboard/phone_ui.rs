use super::*;
use super::clipboard::IconMove;
use crate::dashboard::{CLIP_ROWS, RowTool, clip_row};
use crate::downloads::bytes_text as size_text;
use crate::phone::{Out, Received};

impl Gfx {
    /// The four views of the Files tab in its header: what is parked, what came from the phone, what waits for it, and the
    /// code to pair. `active` is the one open (0 for the parked files).
    pub(super) fn files_switch(&self, scene: &Scene, o: Origin, a: f32, active: usize) {
        let (fonts, scale, accent) = (&self.fonts, o.scale, self.look.accent);
        for (v, label) in ["Parked", "Received", "Sent", "Pair"].into_iter().enumerate() {
            let card = layout::phone_view_button(v as u8);
            let target = match v {
                0 => layout::Target::RowTool(RowTool::Reveal, 4),
                1 => layout::Target::RowTool(RowTool::Copy, 5),
                2 => layout::Target::RowTool(RowTool::Pin, 5),
                _ => layout::Target::RowTool(RowTool::Reveal, 5),
            };
            let hot = Self::hover_of(scene, target);
            let on = if v == active { 1.0 } else { 0.0 };
            self.fill_round(o.at(card.x, card.y), (card.w * scale, card.h * scale), ds::R_CONTROL * scale, Self::mix3(Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, on), ds::SURFACE_SEL, hot), a);
            let ink = if v == 3 && crate::phone::running() && on == 0.0 { accent } else { Self::mix3(ds::TEXT_2, ds::TEXT, hot.max(on)) };
            self.text_at(&utf16(label), &fonts.side_text, ink, a, o.at(card.x + card.w / 2.0, card.y + card.h / 2.0 + 4.5), Align::Center);
        }
    }

    /// The Phone page: what the phone sent, what waits for it, and the code that pairs it.
    pub(super) fn phone_page(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::clip_card();
        let m = self.begin_card(&c, o, a, pose);
        let (fonts, scale, accent) = (&self.fonts, o.scale, self.look.accent);
        let view = crate::window::phone_view();
        self.text_at(&utf16("Files"), &fonts.greeting, ds::TEXT, a, o.at(c.x + 16.0, c.y + 26.5), Align::Left);
        self.files_switch(scene, o, a, view as usize + 1);

        if view == 2 {
            self.phone_pairing(scene, o, a, &c);
            self.clear_pose();
            return;
        }

        let received: Vec<Received> = if view == 0 { crate::phone::kept() } else { Vec::new() };
        let sent: Vec<Out> = if view == 1 { crate::phone::outgoing() } else { Vec::new() };
        let total = if view == 0 { received.len() } else { sent.len() };
        let first = crate::phone::first_row(total, CLIP_ROWS);
        let shown = total.saturating_sub(first).min(CLIP_ROWS);

        let copied = crate::clipboard::just_copied();
        let hint = if scene.dropping && crate::phone::running() {
            "Drop to send".to_string()
        } else if copied {
            "Copied".to_string()
        } else if total > 0 {
            format!("{total} {}", if view == 0 { "received" } else { "waiting" })
        } else {
            String::new()
        };
        let clear = layout::clip_clear();
        let right = if view == 0 && total > 0 { clear.x - 8.0 } else { c.x + c.w - 16.0 };
        self.text_at(&utf16(&hint), &fonts.label, if scene.dropping || copied { ds::TEXT } else { ds::TEXT_3 }, a, o.at(right, c.y + 26.5), Align::Right);
        if view == 0 && total > 0 {
            let hot = Self::hover_of(scene, layout::Target::RowTool(RowTool::Pin, 4));
            self.fill_round(o.at(clear.x, clear.y), (clear.w * scale, clear.h * scale), ds::R_CONTROL * scale, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
            self.text_at(&utf16("Clear"), &fonts.side_text, Self::mix3(ds::TEXT_2, ds::TEXT, hot), a, o.at(clear.x + clear.w / 2.0, clear.y + clear.h / 2.0 + 4.5), Align::Center);
        }
        if scene.dropping && crate::phone::running() {
            self.card_outline(&c, o, accent, a);
        }

        if total == 0 {
            let middle = c.x + c.w / 2.0;
            let (title, line) = match (view, crate::phone::running()) {
                (_, false) => ("The link is off", "Open Pair to turn it on and scan the code"),
                (0, true) => ("Nothing from your phone yet", "Texts and files you send from it land here"),
                _ => ("Nothing waiting for your phone", "Drop files or text here to send them"),
            };
            self.glyph(icons_data::PHONE, o.at(middle, c.y + 92.0), 24.0 * scale, Ink::new(ds::TEXT_3, a));
            self.text_at(&utf16(title), &fonts.date, ds::TEXT, a, o.at(middle, c.y + 128.0), Align::Center);
            self.text_at(&utf16(line), &fonts.label, ds::TEXT_2, a, o.at(middle, c.y + 148.0), Align::Center);
            self.clear_pose();
            return;
        }

        let arrive = self.arrival(scene, layout::Page::Phone);
        for i in 0..shown {
            let row = clip_row(i);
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
            let ink_y = centre + 4.5;
            let rest = Self::mix3(ds::TEXT_3, ds::TEXT_2, hover);
            let (is_file, name, detail) = if view == 0 {
                match &received[first + i] {
                    Received::File(path) => {
                        let (name, _) = crate::shelf::names(path);
                        (true, name, std::fs::metadata(path).map(|m| size_text(m.len())).unwrap_or_default())
                    }
                    Received::Text(text) => (false, text.lines().next().unwrap_or("").to_string(), String::new()),
                }
            } else {
                match &sent[first + i] {
                    Out::File { path, size } => (true, crate::shelf::names(path).0, size_text(*size)),
                    Out::Text(text) => (false, text.lines().next().unwrap_or("").to_string(), String::new()),
                }
            };
            let icon = if is_file { icons_data::FILE } else { icons_data::CLIPBOARD };
            self.glyph(icon, o.at(row.x + 24.0, centre), 16.0 * scale, Ink::new(ds::TEXT_2, a));
            let name_room = if view == 0 { if is_file { 150.0 } else { 224.0 } } else { 300.0 };
            let fitted = self.fit_text(&name, &fonts.label, name_room, scale);
            self.text_at(&fitted, &fonts.label, ds::TEXT, a, o.at(row.x + 44.0, ink_y), Align::Left);
            if !detail.is_empty() {
                let edge = if view == 0 { row.x + row.w - 110.0 } else { row.x + row.w - 50.0 };
                self.text_at(&utf16(&detail), &fonts.side_text, ds::TEXT_3, a, o.at(edge, ink_y), Align::Right);
            }
            if view == 0 {
                if is_file {
                    let reveal = layout::Target::RowTool(RowTool::Reveal, i);
                    self.tool_glyph(scene, reveal, icons_data::FOLDER_OPEN, o.at(row.x + row.w - 82.0, centre), 16.0 * scale, rest, a, IconMove::Still);
                }
                let copy = layout::Target::RowTool(RowTool::Copy, i);
                self.tool_glyph(scene, copy, icons_data::COPY, o.at(row.x + row.w - 52.0, centre), 16.0 * scale, rest, a, IconMove::Still);
            }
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
        if total > CLIP_ROWS {
            self.clear_pose();
            let (top, bottom) = (clip_row(0).y + 4.0, clip_row(CLIP_ROWS - 1).y + 32.0);
            let (track, share) = (bottom - top, CLIP_ROWS as f32 / total as f32);
            let along = first as f32 / (total - CLIP_ROWS) as f32;
            let x = c.x + c.w - 5.5;
            self.fill_round(o.at(x, top), (2.0 * scale, track * scale), scale, ds::SURFACE_SEL, a);
            self.fill_round(o.at(x, top + (track - track * share) * along), (2.0 * scale, track * share * scale), scale, ds::TEXT_3, a);
        }
        self.clear_pose();
    }

    /// The code to scan, where it points, whether a phone is there, and the buttons to turn the link off and
    /// on and to pair again.
    fn phone_pairing(&self, scene: &Scene, o: Origin, a: f32, c: &layout::Card) {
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
            vec!["Off. Turning it on opens a port on your".to_string(), "local network, for your own devices only,".to_string(), "and a phone needs the code to get in.".to_string(), "Windows asks for admin once, then never again.".to_string()]
        };
        for (i, line) in lines.iter().enumerate() {
            let ink = if running && i == 2 { accent } else { ds::TEXT_2 };
            self.text_at(&utf16(line), &fonts.label, ink, a, o.at(text_x, c.y + 92.0 + i as f32 * 21.0), Align::Left);
        }
        for (card, label, t) in [(layout::phone_toggle(), if running { "Turn off" } else { "Turn on" }, layout::Target::RowTool(RowTool::Delete, 5)), (layout::phone_new_code(), "New code", layout::Target::RowTool(RowTool::Copy, 4))] {
            if label == "New code" && !running {
                continue;
            }
            let hot = Self::hover_of(scene, t);
            self.fill_round(o.at(card.x, card.y), (card.w * scale, card.h * scale), ds::R_CONTROL * scale, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
            self.text_at(&utf16(label), &fonts.side_text, Self::mix3(ds::TEXT_2, ds::TEXT, hot), a, o.at(card.x + card.w / 2.0, card.y + card.h / 2.0 + 4.5), Align::Center);
        }
    }
}
