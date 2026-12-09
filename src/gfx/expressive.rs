//! The closed notch in the Material 3 Expressive manner: the time in a big tonal pill with the date and
//! the weather in smaller quiet ones either side. Heavy numerals, nothing overlaps.

use super::*;

/// Room inside a pill beside its content.
const PAD: f32 = 14.0;
/// The width of the colon between the hour and the minutes.
const COLON: f32 = 12.0;
/// The weather icon's size in DIPs.
const ICON: f32 = 22.0;
/// Heights of the quiet pills and of the time's.
const SIDE: f32 = 36.0;
const TIME: f32 = 48.0;

type Rgb = (f32, f32, f32);

/// The quiet pills: a dark container tinted with the accent.
fn container(accent: Rgb) -> Rgb {
    (0.12 + accent.0 * 0.06, 0.13 + accent.1 * 0.06, 0.16 + accent.2 * 0.07)
}

/// The time's pill, the accent container: a deeper tint of the accent, a step above the others.
fn primary_container(accent: Rgb) -> Rgb {
    (0.06 + accent.0 * 0.3, 0.07 + accent.1 * 0.3, 0.09 + accent.2 * 0.3)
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
        let time_pill = PAD + hours_w + COLON + minutes_w + PAD;

        let sides = look.flanks && crate::settings::get().flanks;
        let day = String::from_utf16_lossy(&clock.day);
        let (name, number) = day.split_once(' ').unwrap_or((day.as_str(), ""));
        let mut letters = name.trim_end_matches('.').chars();
        let name: Vec<u16> = letters.next().map(|c| c.to_uppercase().chain(letters.flat_map(char::to_lowercase)).collect::<String>()).unwrap_or_default().encode_utf16().collect();
        let number: Vec<u16> = number.encode_utf16().collect();
        let date_pill = PAD + wide(&name, &fonts.side_text).max(wide(&number, &fonts.m3_date)).max(30.0) + PAD;
        let weather = match scene.report {
            Report::Ready(report) if sides => {
                let temp: Vec<u16> = format!("{}\u{b0}", crate::settings::temp(report.temp)).encode_utf16().collect();
                Some((report, temp.clone(), PAD + ICON + 6.0 + wide(&temp, &fonts.poster_temp) + PAD))
            }
            _ => None,
        };

        // Drawn at one size and scaled so that the row, with at least a little room between the pills, fits.
        let widths: Vec<f32> = if sides { [Some(date_pill), Some(time_pill), weather.as_ref().map(|w| w.2)].into_iter().flatten().collect() } else { vec![time_pill] };
        let need = widths.iter().sum::<f32>() + 8.0 * (widths.len() as f32 + 1.0);
        let k = (h / crate::island::EXPRESSIVE_HEIGHT).min(w / need);
        let (w, pose) = (w / k, Pose { scale: pose.scale * k, ..pose });

        // The pills in a row with the same room between them and at both ends.
        let gap = (w - widths.iter().sum::<f32>()) / (widths.len() as f32 + 1.0);
        let mut x = mid - w / 2.0 + gap;
        let mut place = |width: f32| {
            let at = x;
            x += width + gap;
            at
        };

        self.set_pose_at(centre, pose);
        let pill = |left: f32, width: f32, height: f32, rgb: Rgb| self.fill_round((px(left), px(cy - height / 2.0)), (px(width), px(height)), px(height / 2.0), rgb, alpha);
        let quiet = container(look.accent);

        if sides {
            // The weekday over the date number.
            let left = place(date_pill);
            pill(left, date_pill, SIDE, quiet);
            let mid_x = px(left + date_pill / 2.0);
            self.text_at(&name, &fonts.side_text, LABEL, alpha, (mid_x, px(cy - SIDE / 2.0 + 13.0)), Align::Center);
            self.text_at(&number, &fonts.m3_date, look.hour, alpha, (mid_x, px(cy + SIDE / 2.0 - 6.0)), Align::Center);
        }

        // The hour in the text colour, a colon, the minutes in the accent.
        let left = place(time_pill);
        pill(left, time_pill, TIME, primary_container(look.accent));
        let (at, base) = (left + PAD, cy + 0.36 * time_font.px / scale);
        self.text_at(&hours, time_font, (0.96, 0.97, 1.0), alpha, (px(at), px(base)), Align::Left);
        for dy in [-5.0, 5.0] {
            self.fill_round((px(at + hours_w + COLON / 2.0 - 2.0), px(cy + dy - 2.0)), (px(4.0), px(4.0)), px(2.0), LABEL, alpha);
        }
        self.text_at(&minutes, time_font, look.accent, alpha, (px(at + hours_w + COLON), px(base)), Align::Left);

        if let Some((report, temp, width)) = weather {
            let left = place(width);
            pill(left, width, SIDE, quiet);
            let glyph = Self::weather_glyph(weather::kind(report.code), report.is_day);
            self.glyph(glyph, (px(left + PAD + ICON / 2.0), px(cy)), px(ICON), Ink::new(look.accent, alpha));
            self.text_at(&temp, &fonts.poster_temp, look.hour, alpha, (px(left + PAD + ICON + 6.0), px(cy + 6.5)), Align::Left);
        }
        self.clear_pose();
    }
}
