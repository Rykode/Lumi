//! The closed notch: the date, the time and the weather as one cluster of overlapping Material 3
//! Expressive shapes, each a different one, in three tones. The time's pill is in front, the date's
//! soft square and the weather's scalloped cookie reach in behind its two ends.

use super::*;

/// Room inside the time's pill beside its digits.
const PAD: f32 = 14.0;
/// The width of the colon between the hour and the minutes.
const COLON: f32 = 12.0;
/// How far the date's and the weather's shapes reach in behind the time's.
const OVERLAP: f32 = 10.0;
/// A ring of the notch's own black round the time's pill, to part it from what is behind.
const RING: f32 = 3.0;
/// Sizes of the three shapes.
const TIME_H: f32 = 48.0;
const DATE_D: f32 = 48.0;
const WEATHER_D: f32 = 50.0;
/// Every shape's content sits between lines this far above and below the middle.
const HALF: f32 = 13.0;
const ICON: f32 = 14.0;

type Rgb = (f32, f32, f32);

/// The date's tone: a dark neutral tinted with the accent.
fn date_tone(accent: Rgb) -> Rgb {
    (0.12 + accent.0 * 0.07, 0.13 + accent.1 * 0.07, 0.16 + accent.2 * 0.08)
}

/// The time's tone: the accent container, a deeper tint of the accent.
fn time_tone(accent: Rgb) -> Rgb {
    (0.06 + accent.0 * 0.3, 0.07 + accent.1 * 0.3, 0.09 + accent.2 * 0.3)
}

/// The weather's tone and what is drawn on it: the accent's channels turned round to another hue.
fn weather_tones(accent: Rgb) -> (Rgb, Rgb) {
    let turned = (accent.2, accent.0, accent.1);
    ((0.07 + turned.0 * 0.3, 0.07 + turned.1 * 0.3, 0.07 + turned.2 * 0.3), (0.66 + turned.0 * 0.34, 0.66 + turned.1 * 0.34, 0.66 + turned.2 * 0.34))
}

const LABEL: Rgb = (0.66, 0.69, 0.76);

impl Gfx {
    /// `mid` and `top` are the notch's middle and top edge in DIPs, `pose` the clock's appear animation.
    pub(super) fn expressive_idle(&self, scene: &Scene, alpha: f32, (mid, top): (f32, f32), pose: Pose, scale: f32) {
        if alpha <= 0.0 {
            return;
        }
        let (island, clock) = (scene.island, scene.clock);
        let (w, h) = island.collapsed_size();
        let cy = top + h / 2.0;
        let (look, fonts) = (&self.look, &self.fonts);
        let centre = (mid * scale, cy * scale);
        let wide = |text: &[u16], font: &Font| self.measure(text, font) / scale;
        let px = |v: f32| v * scale;

        let text = String::from_utf16_lossy(&clock.time);
        let digits = text.split_whitespace().next().unwrap_or("");
        let (hours, minutes) = digits.split_once(':').unwrap_or((digits, ""));
        let two = |s: &str| -> Vec<u16> { format!("{s:0>2}").encode_utf16().collect() };
        let (hours, minutes) = (two(hours), two(minutes));
        let time_font = &fonts.m3_time;
        let (hours_w, minutes_w) = (wide(&hours, time_font), wide(&minutes, time_font));
        let time_w = PAD + hours_w + COLON + minutes_w + PAD;

        let sides = look.flanks && crate::settings::get().flanks;
        let day = String::from_utf16_lossy(&clock.day);
        let (name, number) = day.split_once(' ').unwrap_or((day.as_str(), ""));
        let mut letters = name.trim_end_matches('.').chars();
        let name: Vec<u16> = letters.next().map(|c| c.to_uppercase().chain(letters.flat_map(char::to_lowercase)).collect::<String>()).unwrap_or_default().encode_utf16().collect();
        let number: Vec<u16> = number.encode_utf16().collect();
        let weather = match scene.report {
            Report::Ready(report) if sides => {
                let temp: Vec<u16> = format!("{}\u{b0}", crate::settings::temp(report.temp)).encode_utf16().collect();
                Some((report, temp))
            }
            _ => None,
        };

        // The cluster, left to right, drawn at one size and scaled to fit the notch.
        let (date_room, weather_room) = if sides { (DATE_D - OVERLAP, if weather.is_some() { WEATHER_D - OVERLAP } else { 0.0 }) } else { (0.0, 0.0) };
        let total = date_room + time_w + weather_room;
        let k = (h / crate::island::EXPRESSIVE_HEIGHT).min(w / (total + 16.0));
        let pose = Pose { scale: pose.scale * k, ..pose };
        let left = mid - total / 2.0;
        let time_left = left + date_room;

        self.set_pose_at(centre, pose);
        let tone = (date_tone(look.accent), time_tone(look.accent));

        // Behind: the date in a soft square, the weather in a cookie.
        if sides {
            let c = (left + DATE_D / 2.0, cy);
            self.squircle((px(c.0), px(c.1)), px(DATE_D / 2.0), 3.4, -0.14, tone.0, alpha);
            // Centred on the part that shows.
            let shown = px(c.0 - (OVERLAP + RING) / 2.0);
            self.text_at(&name, &fonts.side_text, LABEL, alpha, (shown, px(cy - HALF + 8.0)), Align::Center);
            self.text_at(&number, &fonts.m3_date, look.hour, alpha, (shown, px(cy + HALF)), Align::Center);

            if let Some((report, temp)) = &weather {
                let (fill, ink) = weather_tones(look.accent);
                let c = (time_left + time_w - OVERLAP + WEATHER_D / 2.0, cy);
                self.scalloped((px(c.0), px(c.1)), px(WEATHER_D / 2.0), 9.0, 0.06, -std::f32::consts::FRAC_PI_2, fill, alpha);
                let shown = px(c.0 + (OVERLAP + RING) / 2.0);
                let glyph = Self::weather_glyph(weather::kind(report.code), report.is_day);
                self.glyph(glyph, (shown, px(cy - HALF + ICON / 2.0)), px(ICON), Ink::new(ink, alpha));
                self.text_at(temp, &fonts.m3_temp, look.hour, alpha, (shown, px(cy + HALF)), Align::Center);
            }
        }

        // In front: the time in a pill with a ring of black round it, the hour in the text colour, a colon
        // and the minutes in the accent.
        self.fill_round((px(time_left - RING), px(cy - TIME_H / 2.0 - RING)), (px(time_w + 2.0 * RING), px(TIME_H + 2.0 * RING)), px((TIME_H + 2.0 * RING) / 2.0), (0.0, 0.0, 0.0), alpha);
        self.fill_round((px(time_left), px(cy - TIME_H / 2.0)), (px(time_w), px(TIME_H)), px(TIME_H / 2.0), tone.1, alpha);
        let (at, base) = (time_left + PAD, cy + HALF - (2.0 * HALF - 0.72 * time_font.px / scale) / 2.0);
        self.text_at(&hours, time_font, (0.96, 0.97, 1.0), alpha, (px(at), px(base)), Align::Left);
        for dy in [-5.0, 5.0] {
            self.fill_round((px(at + hours_w + COLON / 2.0 - 2.0), px(cy + dy - 2.0)), (px(4.0), px(4.0)), px(2.0), LABEL, alpha);
        }
        self.text_at(&minutes, time_font, look.accent, alpha, (px(at + hours_w + COLON), px(base)), Align::Left);
        self.clear_pose();
    }

    /// A square with big round corners (a superellipse of the given `power`, 2 being a circle), turned by
    /// `turn` radians.
    fn squircle(&self, (cx, cy): (f32, f32), radius: f32, power: f32, turn: f32, rgb: Rgb, alpha: f32) {
        let points: Vec<(f32, f32)> = (0..=120)
            .map(|i| {
                let angle = std::f32::consts::TAU * i as f32 / 120.0;
                let (c, s) = (angle.cos(), angle.sin());
                let r = radius / (c.abs().powf(power) + s.abs().powf(power)).powf(1.0 / power);
                let (x, y) = (r * c, r * s);
                (cx + x * turn.cos() - y * turn.sin(), cy + x * turn.sin() + y * turn.cos())
            })
            .collect();
        if let Ok(shape) = self.shape(&points) {
            self.color(rgb, alpha);
            unsafe { self.ctx.FillGeometry(&shape, &self.brush, None) };
        }
    }

    /// A circle whose edge swells into `lobes` bumps of `depth` (a share of the radius), the first one
    /// at `turn` radians.
    #[allow(clippy::too_many_arguments)]
    fn scalloped(&self, (cx, cy): (f32, f32), radius: f32, lobes: f32, depth: f32, turn: f32, rgb: Rgb, alpha: f32) {
        let points: Vec<(f32, f32)> = (0..=120)
            .map(|i| {
                let angle = std::f32::consts::TAU * i as f32 / 120.0;
                let r = radius * (1.0 - depth + depth * (lobes * (angle - turn)).cos());
                (cx + r * angle.cos(), cy + r * angle.sin())
            })
            .collect();
        if let Ok(shape) = self.shape(&points) {
            self.color(rgb, alpha);
            unsafe { self.ctx.FillGeometry(&shape, &self.brush, None) };
        }
    }
}
