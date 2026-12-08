use super::*;
use crate::calendar::{self, Status};
use crate::ics::Moment;

impl Gfx {
    /// The Calendar page: this month on the left with a dot under days that have events, and the
    /// next days' agenda from the linked Google Calendar on the right.
    pub(super) fn calendar_page(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::CLIP_CARD;
        self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let clock = scene.clock;
        let snap = scene.calendar;
        let events = snap.filter(|s| s.status == Status::Ready || !s.events.is_empty()).map(|s| s.events.as_slice()).unwrap_or(&[]);

        // The month.
        let title = format!("{} {}", String::from_utf16_lossy(&clock.month_name), clock.year);
        self.text_at(&utf16(&title), &fonts.greeting, muted, a, o.at(c.x + 16.0, c.y + 27.0), Align::Left);
        let x0 = c.x + 16.0;
        for (i, initial) in clock.initials.iter().enumerate().take(7) {
            self.text_at(&utf16(initial), &fonts.label, muted, a * 0.7, o.at(x0 + 26.0 * i as f32 + 13.0, c.y + 56.0), Align::Center);
        }
        let first = calendar::weekday(clock.year, clock.month, 1);
        for day in 1..=calendar::days_in_month(clock.year, clock.month) {
            let slot = first + day as usize - 1;
            let (col, row) = (slot % 7, slot / 7);
            let (cx, top) = (x0 + 26.0 * col as f32 + 13.0, c.y + 66.0 + 23.0 * row as f32);
            let today = day == clock.day_of_month;
            if today {
                self.fill_round(o.at(cx - 11.0, top), (22.0 * o.scale, 20.0 * o.scale), 10.0 * o.scale, accent, a * 0.22);
            }
            self.text_at(&utf16(&day.to_string()), &fonts.label, if today { white } else { muted }, a, o.at(cx, top + 14.5), Align::Center);
            if !calendar::on_day(events, Moment::new(clock.year, clock.month, day, 0, 0)).is_empty() {
                self.disc(o.at(cx, top + 19.0), 1.6 * o.scale, accent, a);
            }
        }

        // The agenda.
        let left = c.x + 232.0;
        let width = c.x + c.w - 16.0 - left;
        let middle = left + width / 2.0;
        let centred = |first: &str, second: &str, third: &str| {
            self.text_at(&utf16(first), &fonts.date, white, a, o.at(middle, c.y + 92.0), Align::Center);
            self.text_at(&utf16(second), &fonts.label, muted, a, o.at(middle, c.y + 114.0), Align::Center);
            self.text_at(&utf16(third), &fonts.label, muted, a, o.at(middle, c.y + 132.0), Align::Center);
        };
        let connect = matches!(snap.map(|s| &s.status), None | Some(Status::NoLink) | Some(Status::Failed(_)));
        match snap.map(|s| &s.status) {
            None | Some(Status::NoLink) => {
                self.text_at(&utf16("Connect Google Calendar"), &fonts.date, white, a, o.at(left, c.y + 30.0), Align::Left);
                let steps = [
                    ("1", "Open Google Calendar on the web,"),
                    ("", "then Settings (the gear)"),
                    ("2", "Pick your calendar on the left"),
                    ("3", "Under Integrate calendar, copy the"),
                    ("", "Secret address in iCal format"),
                    ("4", "Come back here and press Paste link"),
                ];
                for (i, (number, line)) in steps.into_iter().enumerate() {
                    let y = c.y + 54.0 + 16.5 * i as f32;
                    self.text_at(&utf16(number), &fonts.label, accent, a, o.at(left, y), Align::Left);
                    self.text_at(&utf16(line), &fonts.label, muted, a, o.at(left + 16.0, y), Align::Left);
                }
            }
            Some(Status::Loading) if events.is_empty() => centred("Reading your calendar\u{2026}", "", ""),
            Some(Status::Failed(_)) if events.is_empty() => centred("Could not read the calendar", "The link may be wrong or revoked.", "Copy a fresh secret address, then Paste link"),
            _ if events.is_empty() => centred("Nothing coming up", "No events in the next two weeks", ""),
            _ => {
                let today = Moment::new(clock.year, clock.month, clock.day_of_month, 0, 0);
                let mut y = c.y + 30.0;
                'days: for offset in 0..calendar::AHEAD_DAYS {
                    let day = today.add_days(offset);
                    let list = calendar::on_day(events, day);
                    if list.is_empty() {
                        continue;
                    }
                    if y > c.y + c.h - 30.0 {
                        break;
                    }
                    self.text_at(&utf16(&calendar::day_label(today, day)), &fonts.side_text, if offset == 0 { accent } else { muted }, a, o.at(left, y), Align::Left);
                    y += 20.0;
                    for e in list {
                        if y > c.y + c.h - 12.0 {
                            break 'days;
                        }
                        let time = if e.all_day { "All day".to_string() } else { format!("{:02}:{:02}", e.start.hour, e.start.minute) };
                        self.text_at(&utf16(&time), &fonts.side_num, muted, a, o.at(left, y), Align::Left);
                        let title = if e.title.is_empty() { "Untitled" } else { &e.title };
                        let fitted = self.fit_text(title, &fonts.label, width - 56.0, o.scale);
                        self.text_at(&fitted, &fonts.label, white, a, o.at(left + 56.0, y), Align::Left);
                        y += 19.0;
                    }
                    y += 6.0;
                }
            }
        }
        if connect {
            let button = |card: &Card, label: &str, fill: (f32, f32, f32), ink: (f32, f32, f32)| {
                self.fill_round(o.at(card.x, card.y), (card.w * o.scale, card.h * o.scale), card.h / 2.0 * o.scale, fill, a);
                self.text_at(&utf16(label), &fonts.side_text, ink, a, o.at(card.x + card.w / 2.0, card.y + card.h / 2.0 + 4.5), Align::Center);
            };
            button(&layout::CAL_OPEN, "Open Google Calendar", look.track, white);
            button(&layout::CAL_PASTE, "Paste link", accent, (0.04, 0.05, 0.08));
            let (note, tone) = match crate::calendar::note() {
                Some(text) => (text, accent),
                None => ("The address is private and stays on this PC", muted),
            };
            let note = self.fit_text(note, &fonts.label, width, o.scale);
            self.text_at(&note, &fonts.label, tone, a * 0.9, o.at(left, c.y + 196.0), Align::Left);
        }
        self.clear_pose();
    }
}
