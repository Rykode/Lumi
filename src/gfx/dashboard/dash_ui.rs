use super::*;
use crate::dashboard::RowTool;
use crate::ics::Moment;

impl Gfx {
    /// The two small cards beside the note: the next event, and the alerts. Each opens its page.
    pub(super) fn dash_cards(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let (fonts, scale) = (&self.fonts, o.scale);
        let calendar = layout::dash_calendar();
        let alerts = layout::dash_alerts();
        for (card, target, icon) in [(calendar, layout::Target::RowTool(RowTool::Copy, 5), icons_data::CALENDAR), (alerts, layout::Target::RowTool(RowTool::Pin, 5), icons_data::BELL)] {
            self.begin_card(&card, o, a, pose);
            let hot = Self::hover_of(scene, target);
            if hot > 0.0 {
                self.fill_round(o.at(card.x, card.y), (card.w * scale, card.h * scale), self.r_card() * scale, ds::SURFACE_UP, a * hot * 0.7);
            }
            let ink = Self::mix3(ds::TEXT_2, ds::TEXT, hot);
            self.glyph(icon, o.at(card.x + 22.0, card.y + card.h / 2.0), 16.0 * scale, Ink::new(ink, a));
        }

        let room = calendar.w - 44.0 - 10.0;
        let (title, sub) = match scene.calendar {
            Some(snap) => match crate::calendar::next_up(&snap.events, Moment::now()) {
                Some((event, minutes)) => (event.title.clone(), crate::calendar::until_text(minutes)),
                None if matches!(snap.status, crate::calendar::Status::NoLink) => ("Calendar".to_string(), "Connect it".to_string()),
                None => ("No events".to_string(), "Nothing soon".to_string()),
            },
            None => ("Calendar".to_string(), "Open".to_string()),
        };
        let x = calendar.x + 40.0;
        let name = self.fit_text(&title, &fonts.label, room, scale);
        self.text_at(&name, &fonts.label, ds::TEXT, a, o.at(x, calendar.y + 24.0), Align::Left);
        self.text_at(&utf16(&sub), &fonts.side_text, ds::TEXT_3, a, o.at(x, calendar.y + 42.0), Align::Left);

        let count = crate::history::count();
        let newest = crate::history::newest().map(|e| e.notice.app);
        let (title, sub) = (
            if count == 0 { "No alerts".to_string() } else { format!("{count} alert{}", if count == 1 { "" } else { "s" }) },
            if crate::quiet::snoozed() { "Snoozed".to_string() } else { newest.map_or_else(|| "Nothing new".to_string(), |app| format!("Latest from {app}")) },
        );
        let x = alerts.x + 40.0;
        self.text_at(&self.fit_text(&title, &fonts.label, room, scale), &fonts.label, ds::TEXT, a, o.at(x, alerts.y + 24.0), Align::Left);
        self.text_at(&self.fit_text(&sub, &fonts.side_text, room, scale), &fonts.side_text, ds::TEXT_3, a, o.at(x, alerts.y + 42.0), Align::Left);
        self.clear_pose();
    }
}
