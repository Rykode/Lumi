use super::*;
use super::super::icons_data::Icon;
use crate::calendar::{self, Status};
use crate::dashboard::{CAL_CELL, cal_grid_x, cal_next, cal_open, cal_paste, cal_prev, cal_refresh, cal_today};
use crate::ics::Moment;

/// Dark ink for text on the accent colour.
const ON_ACCENT: (f32, f32, f32) = (0.04, 0.05, 0.08);

impl Gfx {
    /// The Calendar page: a month grid you can move through and pick days in, and on the right
    /// the agenda from the linked Google Calendar, starting at the picked day.
    pub(super) fn calendar_page(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::clip_card();
        self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let scale = o.scale;
        let clock = scene.clock;
        let snap = scene.calendar;
        let status = snap.map(|s| &s.status);
        let events = snap.filter(|s| s.status == Status::Ready || !s.events.is_empty()).map(|s| s.events.as_slice()).unwrap_or(&[]);
        let (view_year, view_month) = calendar::view();
        let today = (clock.year, clock.month, clock.day_of_month);
        let picked = calendar::picked();
        let on_today = calendar::view() == (today.0, today.1) && picked.is_none_or(|p| p == today);

        // Header: month, arrows, Refresh and Today.
        let title = format!("{} {}", calendar::month_name(view_month), view_year);
        self.text_at(&utf16(&title), &fonts.greeting, muted, a, o.at(c.x + 18.0, c.y + 26.5), Align::Left);
        let round = |card: &crate::dashboard::Card, icon: Icon, rgb: (f32, f32, f32), size: f32| {
            let centre = (card.x + card.w / 2.0, card.y + card.h / 2.0);
            self.fill_round(o.at(card.x, card.y), (card.w * scale, card.h * scale), card.w.min(card.h) / 2.0 * scale, look.track, a * 0.7);
            self.glyph(icon, o.at(centre.0, centre.1), size * scale, Ink::new(rgb, a));
        };
        round(&cal_prev(), icons_data::CARET_LEFT, white, 12.0);
        round(&cal_next(), icons_data::CARET_RIGHT, white, 12.0);
        if !matches!(status, None | Some(Status::NoLink)) {
            round(&cal_refresh(), icons_data::REFRESH, if matches!(status, Some(Status::Loading)) { accent } else { white }, 13.0);
        }
        let pill = cal_today();
        self.fill_round(o.at(pill.x, pill.y), (pill.w * scale, pill.h * scale), pill.h / 2.0 * scale, look.track, a * 0.7);
        self.text_at(&utf16("Today"), &fonts.side_text, if on_today { muted } else { accent }, a, o.at(pill.x + pill.w / 2.0, pill.y + pill.h / 2.0 + 4.5), Align::Center);

        // The grid.
        let x0 = cal_grid_x();
        for (i, initial) in clock.initials.iter().enumerate().take(7) {
            self.text_at(&utf16(initial), &fonts.label, muted, a * 0.7, o.at(x0 + CAL_CELL.0 * i as f32 + 13.0, c.y + 56.0), Align::Center);
        }
        let first = calendar::weekday(view_year, view_month, 1);
        for day in 1..=calendar::days_in_month(view_year, view_month) {
            let slot = first + day as usize - 1;
            let (col, row) = (slot % 7, slot / 7);
            let (cx, top) = (x0 + CAL_CELL.0 * col as f32 + 13.0, c.y + 66.0 + CAL_CELL.1 * row as f32);
            let is_today = (view_year, view_month, day) == today;
            let is_picked = picked == Some((view_year, view_month, day)) || (picked.is_none() && is_today);
            // The chosen day is a cookie in the accent colour; today, when another is chosen, a faint one.
            if is_picked {
                self.cookie(o.at(cx, top + 10.5), 12.5 * scale, 8.0, 0.09, 0.0, accent, a * 0.95);
            } else if is_today {
                self.cookie(o.at(cx, top + 10.5), 12.5 * scale, 8.0, 0.09, 0.0, accent, a * 0.25);
            }
            let ink = if is_picked { ON_ACCENT } else if is_today { white } else { muted };
            self.text_at(&utf16(&day.to_string()), &fonts.label, ink, a, o.at(cx, top + 15.0), Align::Center);
            if !calendar::on_day(events, Moment::new(view_year, view_month, day, 0, 0)).is_empty() {
                self.disc(o.at(cx, top + 18.5), 1.6 * scale, if is_picked { ON_ACCENT } else { accent }, a);
            }
        }

        // The agenda, from the picked day (or today).
        let tones = Tones::of(accent);
        let scaled = |c: (f32, f32, f32), k: f32| (c.0 * k, c.1 * k, c.2 * k);
        let left = c.x + 232.0;
        let width = c.x + c.w - 16.0 - left;
        let middle = left + width / 2.0;
        let centred = |first: &str, second: &str, third: &str| {
            self.text_at(&utf16(first), &fonts.date, white, a, o.at(middle, c.y + 92.0), Align::Center);
            self.text_at(&utf16(second), &fonts.label, muted, a, o.at(middle, c.y + 114.0), Align::Center);
            self.text_at(&utf16(third), &fonts.label, muted, a, o.at(middle, c.y + 132.0), Align::Center);
        };
        let connect = matches!(status, None | Some(Status::NoLink) | Some(Status::Failed(_)));
        let start = picked.unwrap_or(today);
        let start = Moment::new(start.0, start.1, start.2, 0, 0);
        let now = Moment::new(clock.year, clock.month, clock.day_of_month, 0, 0);
        match status {
            None | Some(Status::NoLink) => {
                self.text_at(&utf16("Connect Google Calendar"), &fonts.date, white, a, o.at(left, c.y + 62.0), Align::Left);
                let steps = [
                    ("1", "Open Google Calendar, then Settings"),
                    ("2", "Pick your calendar on the left"),
                    ("3", "Copy its secret address in iCal format"),
                    ("4", "Press Paste link below"),
                ];
                for (i, (number, line)) in steps.into_iter().enumerate() {
                    let y = c.y + 86.0 + 17.0 * i as f32;
                    self.text_at(&utf16(number), &fonts.label, accent, a, o.at(left, y), Align::Left);
                    self.text_at(&utf16(line), &fonts.label, muted, a, o.at(left + 16.0, y), Align::Left);
                }
            }
            Some(Status::Loading) if events.is_empty() => centred("Reading your calendar\u{2026}", "", ""),
            Some(Status::Failed(_)) if events.is_empty() => centred("Could not read the calendar", "The link may be wrong or revoked", "Copy a fresh secret address, then Paste link"),
            _ if calendar::on_range(events, start, calendar::AHEAD_DAYS) == 0 => {
                let day = if start == now { "Nothing coming up".to_string() } else { format!("Nothing on from {}", calendar::day_label(now, start)) };
                centred(&day, "No events in the next two weeks", "");
            }
            _ => {
                let mut y = c.y + 56.0;
                // What is next, when looking at today.
                let moment_now = Moment::now();
                if start == now
                    && let Some((event, minutes)) = calendar::next_up(events, moment_now)
                {
                    let name = if event.title.is_empty() { "Untitled" } else { &event.title };
                    let when = calendar::until_text(minutes);
                    let room = width - self.measure(&utf16(&when), &fonts.side_text) / scale - 12.0;
                    let fitted = self.fit_text(&format!("Next: {name}"), &fonts.side_text, room, scale);
                    self.text_at(&fitted, &fonts.side_text, accent, a, o.at(left, y), Align::Left);
                    self.text_at(&utf16(&when), &fonts.side_text, accent, a, o.at(left + width, y), Align::Right);
                    y += 22.0;
                }
                let arrive = self.arrival(scene, layout::Page::Calendar);
                let mut shown = 0usize;
                'days: for offset in 0..calendar::AHEAD_DAYS {
                    let day = start.add_days(offset);
                    let list = calendar::on_day(events, day);
                    if list.is_empty() {
                        continue;
                    }
                    if y > c.y + c.h - 30.0 {
                        break;
                    }
                    // The day is a small pill of its own, in the accent tone when it is today.
                    let label = utf16(&calendar::day_label(now, day));
                    let label_w = self.measure(&label, &fonts.greeting) / scale;
                    let (heading_fill, heading_ink) = if day == now { (tones.primary_lit, accent) } else { (tones.secondary_lit, muted) };
                    self.fill_round(o.at(left - 6.0, y - 12.0), ((label_w + 16.0) * scale, 16.0 * scale), 8.0 * scale, heading_fill, a);
                    self.text_at(&label, &fonts.greeting, heading_ink, a, o.at(left + 2.0, y), Align::Left);
                    y += 24.0;
                    for e in list {
                        if y > c.y + c.h - 12.0 {
                            break 'days;
                        }
                        // Each line comes in a little after the one above.
                        let a = a * Self::stagger(arrive, shown);
                        shown += 1;
                        // Each event is a pill: a darker chip with the time at its left, the title, and how long it lasts.
                        // Timed events are in the accent's tone and all-day ones in the other.
                        let (pill, chip, chip_ink) = if e.all_day { (tones.tertiary, scaled(tones.tertiary, 0.6), tones.on_tertiary) } else { (tones.primary, scaled(tones.primary, 0.62), accent) };
                        self.fill_round(o.at(left - 6.0, y - 13.0), ((width + 8.0) * scale, 20.0 * scale), 10.0 * scale, pill, a);
                        self.fill_round(o.at(left - 4.0, y - 11.0), (52.0 * scale, 16.0 * scale), 8.0 * scale, chip, a);
                        let time = if e.all_day { "All day".to_string() } else { format!("{:02}:{:02}", e.start.hour, e.start.minute) };
                        self.text_at(&utf16(&time), &fonts.side_num, chip_ink, a, o.at(left + 22.0, y - 0.5), Align::Center);
                        let length = if e.all_day { String::new() } else { calendar::duration_text(e.start.minutes_until(e.end)) };
                        self.text_at(&utf16(&length), &fonts.side_text, tones.quiet, a * 0.8, o.at(left + width - 4.0, y), Align::Right);
                        let title = if e.title.is_empty() { "Untitled" } else { &e.title };
                        let room = width - 62.0 - if length.is_empty() { 0.0 } else { 52.0 };
                        let fitted = self.fit_text(title, &fonts.label, room, scale);
                        self.text_at(&fitted, &fonts.label, white, a, o.at(left + 54.0, y), Align::Left);
                        y += 24.0;
                    }
                    y += 6.0;
                }
            }
        }
        if connect {
            let button = |card: &crate::dashboard::Card, label: &str, fill: (f32, f32, f32), ink: (f32, f32, f32)| {
                self.fill_round(o.at(card.x, card.y), (card.w * scale, card.h * scale), card.h / 2.0 * scale, fill, a);
                self.text_at(&utf16(label), &fonts.side_text, ink, a, o.at(card.x + card.w / 2.0, card.y + card.h / 2.0 + 4.5), Align::Center);
            };
            button(&cal_open(), "Open Google Calendar", look.track, white);
            button(&cal_paste(), "Paste link", accent, ON_ACCENT);
            let (note, tone) = match calendar::note() {
                Some(text) => (text, accent),
                None => ("The address is private and stays on this PC", muted),
            };
            let note = self.fit_text(note, &fonts.label, width, scale);
            self.text_at(&note, &fonts.label, tone, a * 0.9, o.at(left, c.y + 196.0), Align::Left);
        }
        self.clear_pose();
    }
}
