use super::*;
use crate::dashboard::{CLIP_ROWS, RowTool, clip_row};

impl Gfx {
    /// The Tasks page: a field to add one (a time at its end sets when it is due), then the tasks to tick off.
    pub(super) fn tasks_page(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::clip_card();
        let m = self.begin_card(&c, o, a, pose);
        let (look, fonts, scale, accent) = (&self.look, &self.fonts, o.scale, self.look.accent);
        self.text_at(&utf16("Tasks"), &fonts.greeting, ds::TEXT, a, o.at(c.x + 16.0, c.y + 26.5), Align::Left);

        let f = layout::task_field();
        let radius = ds::R_CONTROL * scale;
        let hot = Self::hover_of(scene, layout::Target::AlertSearch);
        let typing = scene.typing.filter(|_| crate::window::tasking());
        self.fill_round(o.at(f.x, f.y), (f.w * scale, f.h * scale), radius, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
        let ink_y = f.y + f.h / 2.0 + 4.5;
        self.glyph(icons_data::NOTE, o.at(f.x + 16.0, f.y + f.h / 2.0), 14.0 * scale, Ink::new(if typing.is_some() { ds::TEXT } else { ds::TEXT_3 }, a));
        let left = f.x + 30.0;
        match typing {
            Some(edit) => {
                self.rim(o.at(f.x, f.y), (f.w * scale, f.h * scale), radius, look.accent, a);
                let clip = D2D_RECT_F { left: o.at(left, 0.0).0, top: o.at(0.0, f.y).1, right: o.at(f.x + f.w - 12.0, 0.0).0, bottom: o.at(0.0, f.y + f.h).1 };
                let before = self.measure(&utf16(&edit.before_caret()), &fonts.label) / scale;
                let shift = (before - (f.w - 46.0) + 2.0).max(0.0);
                unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED) };
                if edit.is_empty() {
                    self.text_at(&utf16("Add a task, then a time: tomorrow 9am"), &fonts.label, ds::TEXT_3, a, o.at(left, ink_y), Align::Left);
                } else {
                    self.text_at(&utf16(&edit.text()), &fonts.label, ds::TEXT, a, o.at(left - shift, ink_y), Align::Left);
                }
                let blink = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() / 530).is_multiple_of(2);
                if blink {
                    self.fill_round(o.at(left + before - shift, f.y + 7.0), (1.5 * scale, (f.h - 14.0) * scale), 0.0, ds::TEXT, a);
                }
                unsafe { self.ctx.PopAxisAlignedClip() };
            }
            None => self.text_at(&utf16("Add a task"), &fonts.label, ds::TEXT_3, a, o.at(left, ink_y), Align::Left),
        }

        let list = crate::tasks::ordered();
        let done = crate::tasks::done_count();
        if done > 0 {
            let clear = layout::clip_clear();
            let hot = Self::hover_of(scene, layout::Target::ClipClear);
            self.fill_round(o.at(clear.x, clear.y), (clear.w * scale, clear.h * scale), ds::R_CONTROL * scale, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
            self.text_at(&utf16("Clear"), &fonts.side_text, Self::mix3(ds::TEXT_2, ds::TEXT, hot), a, o.at(clear.x + clear.w / 2.0, clear.y + clear.h / 2.0 + 4.5), Align::Center);
        }
        if list.is_empty() {
            let middle = c.x + c.w / 2.0;
            self.glyph(icons_data::CHECK_CIRCLE, o.at(middle, c.y + 100.0), 24.0 * scale, Ink::new(ds::TEXT_3, a));
            self.text_at(&utf16("Nothing to do"), &fonts.date, ds::TEXT, a, o.at(middle, c.y + 136.0), Align::Center);
            self.text_at(&utf16("Type one above and press Enter"), &fonts.label, ds::TEXT_2, a, o.at(middle, c.y + 156.0), Align::Center);
            self.clear_pose();
            return;
        }

        let (now, off) = (crate::schedule::now(), crate::instant::local_offset());
        let first = crate::tasks::first_row(list.len(), CLIP_ROWS);
        let shown = list.len().saturating_sub(first).min(CLIP_ROWS);
        let arrive = self.arrival(scene, layout::Page::Tasks);
        for (i, task) in list.iter().skip(first).take(CLIP_ROWS).enumerate() {
            let row = clip_row(i);
            let came = Self::stagger(arrive, i);
            let a = a * came;
            let tools = |t: RowTool| Self::hover_of(scene, layout::Target::RowTool(t, i));
            let hover = Self::hover_of(scene, layout::Target::ClipRow(i)).max(tools(RowTool::Delete));
            self.set_matrix(then(pose_matrix(o.at(row.x + row.w / 2.0, row.y + row.h / 2.0), Pose { scale: 1.0, dy: (1.0 - came) * 8.0 * scale }), m));
            if hover > 0.0 {
                self.fill_round(o.at(row.x, row.y), (row.w * scale, row.h * scale), ds::R_ROW * scale, ds::SURFACE_UP, a * hover);
            }
            if i + 1 < shown {
                self.fill_round(o.at(row.x + 8.0, row.y + row.h + 1.5), ((row.w - 16.0) * scale, 1.0), 0.0, ds::HAIRLINE, a);
            }
            let centre = row.y + row.h / 2.0;
            let ink_y = centre + 4.5;
            let overdue = !task.done && task.due.is_some_and(|d| d <= now);
            if task.done {
                self.glyph(icons_data::CHECK_CIRCLE, o.at(row.x + 24.0, centre), 18.0 * scale, Ink::new(accent, a));
            } else {
                self.rim(o.at(row.x + 15.5, centre - 8.5), (17.0 * scale, 17.0 * scale), 8.5 * scale, Self::mix3(ds::TEXT_3, ds::TEXT_2, hover), a);
            }
            let has_due = task.due.is_some();
            let room = if has_due { 230.0 } else { 330.0 };
            let name = self.fit_text(&task.text, &fonts.label, room, scale);
            let ink = if task.done { ds::TEXT_3 } else { ds::TEXT };
            self.text_at(&name, &fonts.label, ink, a, o.at(row.x + 44.0, ink_y), Align::Left);
            if task.done {
                let w = (self.measure(&name, &fonts.label) / scale).min(room);
                self.fill_round(o.at(row.x + 44.0, centre + 0.5), (w * scale, 1.0), 0.0, ds::TEXT_3, a);
            }
            if let Some(due) = task.due {
                let ink = if overdue { accent } else { ds::TEXT_3 };
                self.text_at(&utf16(&crate::tasks::due_text(due, now, off)), &fonts.side_num, ink, a, o.at(row.x + row.w - 50.0, ink_y), Align::Right);
            }
            let cross = layout::Target::RowTool(RowTool::Delete, i);
            let (level, grow) = (Self::hover_of(scene, cross), scene.motion.bubbles.scale(cross));
            let at = o.at(row.x + row.w - 22.0, centre);
            let (sin, cos) = (level * std::f32::consts::FRAC_PI_2).sin_cos();
            let arm = 3.5 * scale * grow;
            let rest = Self::mix3(ds::TEXT_3, ds::TEXT_2, hover);
            let ink = Self::mix3(rest, ds::TEXT, level);
            for (sx, sy) in [(1.0, 1.0), (1.0, -1.0)] {
                let (dx, dy) = (arm * sx, arm * sy);
                let (rx, ry) = (dx * cos - dy * sin, dx * sin + dy * cos);
                self.stroke_path(&[(at.0 - rx, at.1 - ry), (at.0 + rx, at.1 + ry)], 1.25 * scale, ink, a);
            }
        }
        if list.len() > CLIP_ROWS {
            self.clear_pose();
            let (top, bottom) = (clip_row(0).y + 4.0, clip_row(CLIP_ROWS - 1).y + 32.0);
            let (track, share) = (bottom - top, CLIP_ROWS as f32 / list.len() as f32);
            let along = first as f32 / (list.len() - CLIP_ROWS) as f32;
            let x = c.x + c.w - 5.5;
            self.fill_round(o.at(x, top), (2.0 * scale, track * scale), scale, ds::SURFACE_SEL, a);
            self.fill_round(o.at(x, top + (track - track * share) * along), (2.0 * scale, track * share * scale), scale, ds::TEXT_3, a);
        }
        self.clear_pose();
    }
}
