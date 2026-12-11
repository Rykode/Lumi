//! Draws a live activity inside the closed notch.

use super::*;
use crate::live::Kind;
use super::design::ds;
use crate::privacy::Sensor;

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

thread_local! {
    /// 1 while the download bar ripples, easing to 0 when it is paused.
    static FLATTEN: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

// The sensor icons keep their colours: they are indicators, like the ones Windows shows.
const MIC: (f32, f32, f32) = (0.96, 0.62, 0.2);
const CAMERA: (f32, f32, f32) = (0.36, 0.8, 0.5);
const LOCATION: (f32, f32, f32) = (0.5, 0.68, 0.96);

fn sensor_look(sensor: Sensor) -> (icons_data::Icon, (f32, f32, f32)) {
    match sensor {
        Sensor::Microphone => (icons_data::MICROPHONE, MIC),
        Sensor::Camera => (icons_data::CAMERA, CAMERA),
        Sensor::Location => (icons_data::LOCATION, LOCATION),
    }
}

const TRACK_COLOUR: (f32, f32, f32) = ds::SURFACE_SEL;

impl Gfx {
    /// An activity's icon: a plain line icon in the ink it is given.
    fn chip_icon(&self, icon: icons_data::Icon, (x, y): (f32, f32), size: f32, ink: Ink) {
        self.glyph(icon, (x, y), size, ink);
    }

    /// The sensors in use, one small coloured icon each, starting at `at` (the left of the right-hand wing).
    pub(super) fn sensor_icons(&self, sensors: &[Sensor], a: f32, (x, cy): (f32, f32), scale: f32) {
        if a <= 0.0 {
            return;
        }
        for (i, &sensor) in sensors.iter().take(3).enumerate() {
            let (icon, rgb) = sensor_look(sensor);
            self.glyph(icon, ((x + 15.0 + 18.0 * i as f32) * scale, cy * scale), 13.0 * scale, Ink::new(rgb, a));
        }
    }

    /// What a notification says, in a card whose sides are `left` and `right` and whose middle is `cy`.
    pub(super) fn notice_card(&self, n: &crate::notifications::Notice, a: f32, (left, right, cy): (f32, f32, f32), scale: f32) {
        let (look, fonts) = (&self.look, &self.fonts);
        let p = |v: f32| v * scale;
        let bell = if crate::rules::important(n) { look.accent } else { ds::TEXT_2 };
        self.chip_icon(icons_data::BELL, (p(left + 28.0), p(cy)), p(18.0), Ink::new(bell, a));
        let room = right - 22.0 - (left + 50.0);
        let app = self.fit_text(&n.app, &fonts.side_text, room, scale);
        self.text_at(&app, &fonts.side_text, look.suffix, a, (p(left + 50.0), p(cy - 3.0)), Align::Left);
        let title = self.fit_text(&n.title, &fonts.date, room, scale);
        self.text_at(&title, &fonts.date, look.hour, a, (p(left + 50.0), p(cy + 14.0)), Align::Left);
        if !n.body.is_empty() {
            let used = self.measure(&title, &fonts.date) / scale + 8.0;
            if room - used > 40.0 {
                let body = self.fit_text(&n.body, &fonts.label, room - used, scale);
                self.text_at(&body, &fonts.label, look.suffix, a, (p(left + 50.0 + used), p(cy + 14.0)), Align::Left);
            }
        }
    }

    /// `w` and `h` are the notch's size while the activity shows; `a` fades the content.
    pub(super) fn live_activity(&self, kind: &Kind, a: f32, (mid, top): (f32, f32), (w, h): (f32, f32), scale: f32, time: f32) {
        if a <= 0.0 {
            return;
        }
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent) = (look.hour, look.accent);
        let p = |v: f32| v * scale;
        let (left, right, cy) = (mid - w / 2.0, mid + w / 2.0, top + h / 2.0);

        match kind {
            Kind::Notice(n) => self.notice_card(n, a, (left, right, cy), scale),
            Kind::Download { name, bytes, total, speed, count, paused, idle, .. } => {
                self.chip_icon(icons_data::DOWNLOAD, (p(left + 27.0), p(cy - 2.0)), p(18.0), Ink::new(ds::TEXT_2, a));
                let room = right - 22.0 - (left + 50.0);
                let running = count.saturating_sub(*idle);
                let label = match (*paused, *count > 1) {
                    (true, _) if running > 0 => format!("Paused \u{b7} {running} going"),
                    (true, true) => format!("Paused \u{b7} {count} files"),
                    (true, false) => "Paused".to_string(),
                    // Some going, some paused.
                    (false, _) if *idle > 0 && running > 1 => format!("Downloading {running} files \u{b7} {idle} paused"),
                    (false, _) if *idle > 0 => format!("Downloading \u{b7} {idle} paused"),
                    (false, true) => format!("Downloading {count} files"),
                    (false, false) => "Downloading".to_string(),
                };
                // The status dot: the accent while it goes, grey while it is paused.
                self.fill_round((p(left + 50.0), p(cy - 16.5)), (p(6.0), p(6.0)), p(3.0), if *paused { ds::TEXT_3 } else { accent }, a);
                self.text_at(&utf16(&label), &fonts.side_text, look.suffix, a, (p(left + 64.0), p(cy - 10.0)), Align::Left);
                // With a known size: how far along it is, and of how much.
                let amount = match total {
                    Some(t) => format!("{} of {}", crate::downloads::bytes_text(*bytes), crate::downloads::bytes_text(*t)),
                    None => crate::downloads::bytes_text(*bytes),
                };
                let detail = if *speed >= 1.0 { format!("{amount} \u{b7} {}/s", crate::downloads::bytes_text(*speed as u64)) } else { amount };
                self.text_at(&utf16(&detail), &fonts.side_text, look.suffix, a, (p(right - 22.0), p(cy - 10.0)), Align::Right);
                let shown = self.fit_text(&crate::downloads::display_name(name), &fonts.date, room, scale);
                self.text_at(&shown, &fonts.date, white, a, (p(left + 50.0), p(cy + 7.0)), Align::Left);
                let (x0, x1, y) = (left + 50.0, right - 22.0, cy + 19.0);
                let wavy = crate::settings::get().wavy_download;
                let phase = time / crate::dashboard::WAVE_PERIOD * std::f32::consts::TAU;
                // The ripples settle to a straight line when paused, and come back when it goes on.
                let ripple = FLATTEN.with(|f| {
                    let next = f.get() + ((if *paused { 0.0 } else { 1.0 }) - f.get()) * 0.15;
                    f.set(next);
                    next
                });
                let accent = if *paused { look.suffix } else { accent };
                // The path of a stretch of the bar from `from` to `to`: straight, or a wave that travels along it.
                let line = |from: f32, to: f32| -> Vec<(f32, f32)> {
                    let points = if wavy { crate::dashboard::wave(from, to, y, 1.6 * ripple, 18.0, phase, 1.5) } else { vec![(from, y), (to, y)] };
                    points.into_iter().map(|(x, y)| (p(x), p(y))).collect()
                };
                let width = p(if wavy { 2.6 } else { 2.5 });
                self.stroke_path(&[(p(x0), p(y)), (p(x1), p(y))], p(2.5), TRACK_COLOUR, a);
                match (*total).filter(|t| *t > 0) {
                    // A known size gives a bar that fills.
                    Some(t) => {
                        let done = (*bytes as f64 / t as f64).clamp(0.0, 1.0) as f32;
                        let end = (x0 + (x1 - x0) * done).max(x0 + 3.0);
                        self.stroke_path(&line(x0, end), width, accent, a);
                    }
                    // Otherwise a bar that keeps sweeping says it is working: it runs in from the left, across,
                    // and out at the right, once every couple of seconds.
                    // Paused, it has nothing to sweep: only the track.
                    None if *paused => {}
                    None => {
                        let seg = (x1 - x0) * 0.3;
                        let travel = (time / crate::dashboard::WAVE_PERIOD).fract();
                        let start = x0 - seg + (x1 - x0 + seg) * travel;
                        let (from, to) = (start.max(x0), (start + seg).min(x1));
                        if to - from > 1.0 {
                            self.stroke_path(&line(from, to), width, accent, a);
                        }
                    }
                }
            }
            Kind::Downloaded { name, bytes, .. } => {
                self.chip_icon(icons_data::CHECK_CIRCLE, (p(left + 28.0), p(cy)), p(18.0), Ink::new(ds::TEXT_2, a));
                let title = utf16("Downloaded");
                self.text_at(&title, &fonts.track, white, a, (p(left + 46.0), p(cy + 5.0)), Align::Left);
                let size = utf16(&crate::downloads::bytes_text(*bytes));
                self.text_at(&size, &fonts.label, look.suffix, a, (p(right - 22.0), p(cy + 4.5)), Align::Right);
                let from = left + 46.0 + self.measure(&title, &fonts.track) / scale + 12.0;
                let room = (right - 22.0 - self.measure(&size, &fonts.label) / scale - 10.0 - from).max(20.0);
                let fitted = self.fit_text(name, &fonts.label, room, scale);
                self.text_at(&fitted, &fonts.label, look.suffix, a, (p(from), p(cy + 4.5)), Align::Left);
            }
            Kind::Event { title, minutes } => {
                self.chip_icon(icons_data::CALENDAR, (p(left + 28.0), p(cy)), p(18.0), Ink::new(ds::TEXT_2, a));
                let when = utf16(&if *minutes <= 0 { "Starting now".to_string() } else { format!("in {minutes} min") });
                self.text_at(&when, &fonts.label, look.suffix, a, (p(right - 22.0), p(cy + 4.5)), Align::Right);
                let room = right - 22.0 - self.measure(&when, &fonts.label) / scale - 12.0 - (left + 46.0);
                let fitted = self.fit_text(title, &fonts.track, room.max(40.0), scale);
                self.text_at(&fitted, &fonts.track, white, a, (p(left + 46.0), p(cy + 5.0)), Align::Left);
            }
            Kind::Message { title, detail, .. } => {
                self.chip_icon(icons_data::CLOCK, (p(left + 28.0), p(cy)), p(18.0), Ink::new(ds::TEXT_2, a));
                let room = right - 22.0 - (left + 46.0);
                let fitted = self.fit_text(title, &fonts.track, room * 0.6, scale);
                self.text_at(&fitted, &fonts.track, white, a, (p(left + 46.0), p(cy + 5.0)), Align::Left);
                let used = self.measure(&fitted, &fonts.track) / scale + 10.0;
                let rest = self.fit_text(detail, &fonts.label, (room - used).max(30.0), scale);
                self.text_at(&rest, &fonts.label, look.suffix, a, (p(right - 22.0), p(cy + 4.5)), Align::Right);
            }
            Kind::Summary { count } => {
                self.chip_icon(icons_data::BELL, (p(left + 28.0), p(cy)), p(18.0), Ink::new(ds::TEXT_2, a));
                self.text_at(&utf16("While you were away"), &fonts.track, white, a, (p(left + 46.0), p(cy + 5.0)), Align::Left);
                let words = utf16(&match *count {
                    1 => "1 notification".to_string(),
                    n if n >= crate::quiet::MISSED_MAX => format!("{}+ notifications", crate::quiet::MISSED_MAX),
                    n => format!("{n} notifications"),
                });
                self.text_at(&words, &fonts.label, look.suffix, a, (p(right - 22.0), p(cy + 4.5)), Align::Right);
            }
            Kind::Rain { what, when } => {
                let icon = match *what {
                    "Snow" => icons_data::CLOUD_SNOW,
                    "Storm" => icons_data::CLOUD_LIGHTNING,
                    _ => icons_data::CLOUD_RAIN,
                };
                self.chip_icon(icon, (p(left + 28.0), p(cy)), p(18.0), Ink::new(ds::TEXT_2, a));
                self.text_at(&utf16(&format!("{what} at {when}")), &fonts.track, white, a, (p(left + 46.0), p(cy + 5.0)), Align::Left);
                self.text_at(&utf16("Coming up"), &fonts.label, look.suffix, a, (p(right - 22.0), p(cy + 4.5)), Align::Right);
            }
            Kind::Limit { name, percent } => {
                // Amber while it is nearly used, red once it is all used.
                let ink = if *percent >= 100 { (1.0, 0.45, 0.5) } else { (1.0, 0.7, 0.3) };
                self.chip_icon(icons_data::ROBOT, (p(left + 28.0), p(cy)), p(18.0), Ink::new(ink, a));
                self.text_at(&utf16(name), &fonts.track, white, a, (p(left + 46.0), p(cy + 5.0)), Align::Left);
                self.text_at(&utf16(&format!("{percent}% used")), &fonts.track, ink, a, (p(right - 22.0), p(cy + 5.0)), Align::Right);
            }
            Kind::Insert(overwrite) => {
                self.chip_icon(icons_data::CURSOR_TEXT, (p(left + 28.0), p(cy)), p(18.0), Ink::new(if *overwrite { ds::TEXT } else { ds::TEXT_3 }, a));
                self.text_at(&"Insert key".encode_utf16().collect::<Vec<u16>>(), &fonts.track, white, a, (p(left + 46.0), p(cy + 5.0)), Align::Left);
                let (word, rgb) = if *overwrite { ("Overwrite", ds::TEXT) } else { ("Insert", ds::TEXT_3) };
                self.text_at(&word.encode_utf16().collect::<Vec<u16>>(), &fonts.track, rgb, a, (p(right - 22.0), p(cy + 5.0)), Align::Right);
            }
            Kind::Sensor { sensor, app } => {
                let (icon, rgb) = sensor_look(*sensor);
                self.chip_icon(icon, (p(left + 28.0), p(cy)), p(18.0), Ink::new(rgb, a));
                let title: Vec<u16> = format!("{} in use", sensor.name()).encode_utf16().collect();
                self.text_at(&title, &fonts.track, white, a, (p(left + 46.0), p(cy + 5.0)), Align::Left);
                let from = left + 46.0 + self.measure(&title, &fonts.track) / scale + 12.0;
                if !app.is_empty() {
                    let fitted = self.fit_text(app, &fonts.label, (right - 22.0 - from).max(20.0), scale);
                    self.text_at(&fitted, &fonts.label, look.suffix, a, (p(right - 22.0), p(cy + 4.5)), Align::Right);
                }
            }
            Kind::Caps(on) => {
                self.chip_icon(icons_data::CAPS, (p(left + 28.0), p(cy)), p(18.0), Ink::new(if *on { ds::TEXT } else { ds::TEXT_3 }, a));
                self.text_at(&"Caps Lock".encode_utf16().collect::<Vec<u16>>(), &fonts.track, white, a, (p(left + 46.0), p(cy + 5.0)), Align::Left);
                let (word, rgb) = if *on { ("On", ds::TEXT) } else { ("Off", ds::TEXT_3) };
                self.text_at(&word.encode_utf16().collect::<Vec<u16>>(), &fonts.track, rgb, a, (p(right - 22.0), p(cy + 5.0)), Align::Right);
            }
            Kind::Copied { preview } => {
                self.chip_icon(icons_data::CHECK_CIRCLE, (p(left + 28.0), p(cy)), p(18.0), Ink::new(ds::TEXT_2, a));
                let title: Vec<u16> = "Copied".encode_utf16().collect();
                self.text_at(&title, &fonts.track, white, a, (p(left + 46.0), p(cy + 5.0)), Align::Left);
                // The copied text takes what is left of the line.
                let from = left + 46.0 + self.measure(&title, &fonts.track) / scale + 12.0;
                if !preview.is_empty() {
                    let fitted = self.fit_text(preview, &fonts.label, (right - 22.0 - from).max(20.0), scale);
                    self.text_at(&fitted, &fonts.label, look.suffix, a, (p(from), p(cy + 4.5)), Align::Left);
                }
            }
            Kind::Volume { level, muted } => {
                let silent = *muted || *level <= 0.0;
                let icon = if silent {
                    icons_data::SPEAKER_X
                } else if *level < 0.5 {
                    icons_data::SPEAKER_LOW
                } else {
                    icons_data::SPEAKER_HIGH
                };
                self.chip_icon(icon, (p(left + 28.0), p(cy)), p(17.0), Ink::new(ds::TEXT_2, a));
                let (x0, x1) = (left + 52.0, right - 64.0);
                self.fill_round((p(x0), p(cy - 2.5)), (p(x1 - x0), p(5.0)), p(2.5), TRACK_COLOUR, a);
                let filled = ((x1 - x0) * level.clamp(0.0, 1.0)).max(if *level > 0.0 { 5.0 } else { 0.0 });
                if filled > 0.0 {
                    self.fill_round((p(x0), p(cy - 2.5)), (p(filled), p(5.0)), p(2.5), accent, a * if *muted { 0.4 } else { 1.0 });
                }
                let text = if *muted { "Muted".to_string() } else { format!("{}%", (level * 100.0).round() as u32) };
                self.text_at(&text.encode_utf16().collect::<Vec<u16>>(), &fonts.side_num, white, a, (p(right - 24.0), p(cy + 4.5)), Align::Right);
            }
        }
    }
}
