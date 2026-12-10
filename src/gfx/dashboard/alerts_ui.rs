use super::super::design::ds;
use super::super::icons_data;
use super::*;
use crate::dashboard::{Page, RowTool, Target};
use crate::history;

impl Gfx {
    /// The Alerts page: the notifications that have come in, newest first, with a search field, Snooze and Clear.
    pub(super) fn alerts_page(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::clip_card();
        let m = self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (ds::TEXT, look.accent, ds::TEXT_2);
        let scale = o.scale;
        self.text_at(&utf16("Alerts"), &fonts.greeting, muted, a, o.at(c.x + 16.0, c.y + 26.5), Align::Left);

        let place = |card: &Card, bubble: f32| {
            let at = o.at(card.x + card.w / 2.0, card.y + card.h / 2.0);
            self.set_matrix(then(pose_matrix(at, Pose { scale: bubble.max(0.2), dy: 0.0 }), m));
        };

        self.alert_search_field(scene, o, a);

        let snooze = layout::alert_snooze();
        place(&snooze, scene.motion.bubbles.scale(Target::AlertSnooze));
        let hot = Self::hover_of(scene, Target::AlertSnooze);
        let snoozed = crate::quiet::snoozed();
        self.fill_round(o.at(snooze.x, snooze.y), (snooze.w * scale, snooze.h * scale), ds::R_CONTROL * scale, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
        let ink = if snoozed { accent } else { Self::mix3(muted, white, hot) };
        self.text_at(&utf16(if snoozed { "Snoozed" } else { "Snooze" }), &fonts.side_text, ink, a, o.at(snooze.x + snooze.w / 2.0, snooze.y + snooze.h / 2.0 + 4.5), Align::Center);

        let button = layout::alert_clear();
        place(&button, scene.motion.bubbles.scale(Target::ClipClear));
        let hot = Self::hover_of(scene, Target::ClipClear);
        self.fill_round(o.at(button.x, button.y), (button.w * scale, button.h * scale), ds::R_CONTROL * scale, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
        self.text_at(&utf16("Clear"), &fonts.side_text, Self::mix3(muted, white, hot), a, o.at(button.x + button.w / 2.0, button.y + button.h / 2.0 + 4.5), Align::Center);
        place(&c, 1.0);

        let shown = history::visible_rows();
        if shown == 0 {
            let middle = c.x + c.w / 2.0;
            let (head, tail) = if history::query().trim().is_empty() {
                ("No notifications yet", "What arrives shows up here until Lumi restarts")
            } else {
                ("No matches", "Nothing that arrived has that in it")
            };
            self.text_at(&utf16(head), &fonts.date, white, a, o.at(middle, c.y + 118.0), Align::Center);
            self.text_at(&utf16(tail), &fonts.label, muted, a, o.at(middle, c.y + 140.0), Align::Center);
            self.clear_pose();
            return;
        }

        let arrive = self.arrival(scene, Page::Alerts);
        for i in 0..shown {
            let Some(entry) = history::at(i) else {
                break;
            };
            let row = layout::alert_row(i);
            let came = Self::stagger(arrive, i);
            let a = a * came;
            let bubble = scene.motion.bubbles.scale(Target::ClipRow(i));
            let at = o.at(row.x + row.w / 2.0, row.y + row.h / 2.0);
            self.set_matrix(then(pose_matrix(at, Pose { scale: bubble.max(0.2), dy: (1.0 - came) * 6.0 * scale }), m));
            let lit = ((bubble - 1.0).abs() / 0.001).clamp(0.0, 1.0).max(Self::hover_of(scene, Target::RowTool(RowTool::Pin, i)));
            self.fill_round(o.at(row.x, row.y), (row.w * scale, row.h * scale), ds::R_ROW * scale, ds::SURFACE_UP, a * lit);

            let ink_y = row.y + row.h / 2.0 + 4.5;
            let age = utf16(&history::age_text(entry.at.elapsed().as_secs()));
            self.text_at(&age, &fonts.side_num, ds::TEXT_3, a, o.at(row.x + row.w - 14.0, ink_y), Align::Right);
            let app = self.fit_text(&entry.notice.app, &fonts.side_text, 76.0, scale);
            self.text_at(&app, &fonts.side_text, muted, a, o.at(row.x + 14.0, ink_y), Align::Left);
            let left = row.x + 14.0 + 88.0;
            let room = row.x + row.w - 14.0 - 44.0 - left;
            let title = self.cached_fit(3 + i, &entry.notice.title, &fonts.label, room * 0.6, scale);
            self.text_at(&title, &fonts.label, white, a, o.at(left, ink_y), Align::Left);
            if !entry.notice.body.is_empty() {
                let used = (self.measure(&title, &fonts.label) / scale + 10.0).min(room * 0.6 + 10.0);
                let body = self.fit_text(&entry.notice.body, &fonts.label, (room - used).max(24.0), scale);
                self.text_at(&body, &fonts.label, ds::TEXT_3, a, o.at(left + used, ink_y), Align::Left);
            }
        }
        if history::visible_count() > layout::CLIP_ROWS {
            self.clear_pose();
            place(&c, 1.0);
            let (top, bottom) = (layout::alert_row(0).y + 4.0, layout::alert_row(layout::CLIP_ROWS - 1).y + 32.0);
            let (track, share) = (bottom - top, layout::CLIP_ROWS as f32 / history::visible_count() as f32);
            let along = history::scroll() as f32 / (history::visible_count() - layout::CLIP_ROWS) as f32;
            let x = c.x + c.w - 5.5;
            self.fill_round(o.at(x, top), (2.0 * scale, track * scale), scale, ds::SURFACE_SEL, a);
            self.fill_round(o.at(x, top + (track - track * share) * along), (2.0 * scale, track * share * scale), scale, ds::TEXT_3, a);
        }
        self.clear_pose();
    }

    /// The search field between the title and the Snooze button.
    fn alert_search_field(&self, scene: &Scene, o: Origin, a: f32) {
        let (look, fonts) = (&self.look, &self.fonts);
        let (f, scale) = (layout::alert_search(), o.scale);
        let radius = ds::R_CONTROL * scale;
        let hot = Self::hover_of(scene, Target::AlertSearch);
        let typing = scene.typing.filter(|_| crate::window::alerting());
        self.fill_round(o.at(f.x, f.y), (f.w * scale, f.h * scale), radius, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
        let ink_y = f.y + f.h / 2.0 + 4.5;
        let query = history::query();
        self.glyph(icons_data::SEARCH, o.at(f.x + 16.0, f.y + f.h / 2.0), 14.0 * scale, Ink::new(if typing.is_some() { ds::TEXT } else { ds::TEXT_3 }, a));
        let left = f.x + 30.0;
        let clip = D2D_RECT_F { left: o.at(left, 0.0).0, top: o.at(0.0, f.y).1, right: o.at(f.x + f.w - 12.0, 0.0).0, bottom: o.at(0.0, f.y + f.h).1 };
        match typing {
            Some(edit) => {
                self.rim(o.at(f.x, f.y), (f.w * scale, f.h * scale), radius, look.accent, a);
                let before = self.measure(&utf16(&edit.before_caret()), &fonts.label) / scale;
                let shift = (before - (f.w - 46.0) + 2.0).max(0.0);
                unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED) };
                if edit.is_empty() {
                    self.text_at(&utf16("Search alerts"), &fonts.label, ds::TEXT_3, a, o.at(left, ink_y), Align::Left);
                } else {
                    self.text_at(&utf16(&edit.text()), &fonts.label, ds::TEXT, a, o.at(left - shift, ink_y), Align::Left);
                }
                let blink = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() / 530).is_multiple_of(2);
                if blink {
                    self.fill_round(o.at(left + before - shift, f.y + 7.0), (1.5 * scale, (f.h - 14.0) * scale), 0.0, ds::TEXT, a);
                }
                unsafe { self.ctx.PopAxisAlignedClip() };
            }
            None if query.trim().is_empty() => self.text_at(&utf16("Search alerts"), &fonts.label, ds::TEXT_3, a, o.at(left, ink_y), Align::Left),
            None => {
                let fitted = self.fit_text(&query, &fonts.label, f.w - 46.0, scale);
                self.text_at(&fitted, &fonts.label, ds::TEXT, a, o.at(left, ink_y), Align::Left);
            }
        }
    }
}
