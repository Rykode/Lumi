//! The closed notch in the Material 3 Expressive manner: the date, the time and the weather each in the
//! same tonal pill, with heavy numerals. Nothing overlaps.

use super::*;

/// Height of the pills, in DIPs; the notch is drawn for 56.
const PILL: f32 = 44.0;
/// Room inside a pill beside its content.
const PAD: f32 = 14.0;
const DATE_W: f32 = 64.0;
/// The width of the colon between the hour and the minutes.
const COLON: f32 = 12.0;

type Rgb = (f32, f32, f32);

/// The pill colour: a dark container tinted with the accent, and the colour of small labels on it.
fn container(accent: Rgb) -> Rgb {
    (0.12 + accent.0 * 0.06, 0.13 + accent.1 * 0.06, 0.16 + accent.2 * 0.07)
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
        // Drawn for a notch of one size and scaled to the one it is.
        let k = crate::island::fit_scale(crate::island::EXPRESSIVE_SIZE, (w, h));
        let (w, pose) = (w / k, Pose { scale: pose.scale * k, ..pose });
        let wide = |text: &[u16], font: &Font| self.measure(text, font) / scale;
        let px = |v: f32| v * scale;
        let fill = container(look.accent);

        let text = String::from_utf16_lossy(&clock.time);
        let digits = text.split_whitespace().next().unwrap_or("");
        let (hours, minutes) = digits.split_once(':').unwrap_or((digits, ""));
        let two = |s: &str| -> Vec<u16> { format!("{s:0>2}").encode_utf16().collect() };
        let (hours, minutes) = (two(hours), two(minutes));
        let (hours_w, minutes_w) = (wide(&hours, &fonts.m3_time), wide(&minutes, &fonts.m3_time));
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
                let temp_w = wide(&temp, &fonts.poster_temp);
                Some((report, temp, PAD + ICON + 6.0 + temp_w + PAD))
            }
            _ => None,
        };

        // The pills in a row with the same room between them and at both ends.
        let widths: Vec<f32> = if sides { [Some(DATE_W), Some(time_w), weather.as_ref().map(|w| w.2)].into_iter().flatten().collect() } else { vec![time_w] };
        let gap = (w - widths.iter().sum::<f32>()) / (widths.len() as f32 + 1.0);
        let mut x = mid - w / 2.0 + gap;
        let mut place = |width: f32| {
            let at = x;
            x += width + gap;
            at
        };
        let date_x = if sides { place(DATE_W) } else { 0.0 };
        let time_x = place(time_w);

        self.set_pose_at(centre, pose);
        let pill = |left: f32, width: f32| self.fill_round((px(left), px(cy - PILL / 2.0)), (px(width), px(PILL)), px(PILL / 2.0), fill, alpha);

        if sides {
            // The weekday over the date number.
            pill(date_x, DATE_W);
            let date_mid = px(date_x + DATE_W / 2.0);
            self.text_at(&name, &fonts.side_text, LABEL, alpha, (date_mid, px(cy - PILL / 2.0 + 16.0)), Align::Center);
            self.text_at(&number, &fonts.m3_date, look.hour, alpha, (date_mid, px(cy + PILL / 2.0 - 8.0)), Align::Center);
        }

        // The hour in the text colour, a colon, the minutes in the accent.
        pill(time_x, time_w);
        let base = cy + 0.36 * fonts.m3_time.px / scale;
        let hours_at = time_x + PAD;
        self.text_at(&hours, &fonts.m3_time, look.hour, alpha, (px(hours_at), px(base)), Align::Left);
        let colon = hours_at + hours_w + COLON / 2.0;
        for dy in [-5.0, 5.0] {
            self.fill_round((px(colon - 2.0), px(cy + dy - 2.0)), (px(4.0), px(4.0)), px(2.0), LABEL, alpha);
        }
        self.text_at(&minutes, &fonts.m3_time, look.accent, alpha, (px(hours_at + hours_w + COLON), px(base)), Align::Left);

        if let Some((report, temp, width)) = weather {
            let left = place(width);
            pill(left, width);
            let glyph = Self::weather_glyph(weather::kind(report.code), report.is_day);
            self.glyph(glyph, (px(left + PAD + ICON / 2.0), px(cy)), px(ICON), Ink::new(look.accent, alpha));
            self.text_at(&temp, &fonts.poster_temp, look.hour, alpha, (px(left + PAD + ICON + 6.0), px(cy + 6.5)), Align::Left);
        }
        self.clear_pose();
    }
}

/// The weather icon's size in DIPs.
const ICON: f32 = 22.0;
