//! The closed notch: the date, the time and the weather as plain type in a row, in heavy numerals, with
//! the same room between them and at both ends. The hour is in the text colour, the minutes and the
//! weather icon in the accent.

use super::*;

/// The width of the colon between the hour and the minutes.
const COLON: f32 = 12.0;
const ICON: f32 = 22.0;
/// The room between the icon and the temperature, and between the weekday and the date number.
const NEAR: f32 = 6.0;

type Rgb = (f32, f32, f32);

const LABEL: Rgb = (0.66, 0.69, 0.76);
const TEXT: Rgb = (0.96, 0.97, 1.0);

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
        let cap = |font: &Font| 0.72 * font.px / scale;
        let px = |v: f32| v * scale;

        let text = String::from_utf16_lossy(&clock.time);
        let digits = text.split_whitespace().next().unwrap_or("");
        let (hours, minutes) = digits.split_once(':').unwrap_or((digits, ""));
        let two = |s: &str| -> Vec<u16> { format!("{s:0>2}").encode_utf16().collect() };
        let (hours, minutes) = (two(hours), two(minutes));
        let time_font = &fonts.m3_time;
        let (hours_w, minutes_w) = (wide(&hours, time_font), wide(&minutes, time_font));
        let time_w = hours_w + COLON + minutes_w;

        let sides = look.flanks && crate::settings::get().flanks;
        let day = String::from_utf16_lossy(&clock.day);
        let (name, number) = day.split_once(' ').unwrap_or((day.as_str(), ""));
        let mut letters = name.trim_end_matches('.').chars();
        let name: Vec<u16> = letters.next().map(|c| c.to_uppercase().chain(letters.flat_map(char::to_lowercase)).collect::<String>()).unwrap_or_default().encode_utf16().collect();
        let number: Vec<u16> = number.encode_utf16().collect();
        let date_w = wide(&name, &fonts.side_text).max(wide(&number, &fonts.m3_date));
        let weather = match scene.report {
            Report::Ready(report) if sides => {
                let temp: Vec<u16> = format!("{}\u{b0}", crate::settings::temp(report.temp)).encode_utf16().collect();
                let temp_w = wide(&temp, &fonts.m3_date);
                Some((report, temp, ICON + NEAR + temp_w))
            }
            _ => None,
        };

        // The groups in a row, drawn at one size and scaled to fit the notch, with the same room between them.
        let widths: Vec<f32> = if sides { [Some(date_w), Some(time_w), weather.as_ref().map(|w| w.2)].into_iter().flatten().collect() } else { vec![time_w] };
        let need = widths.iter().sum::<f32>() + 8.0 * (widths.len() as f32 + 1.0);
        let k = (h / crate::island::EXPRESSIVE_HEIGHT).min(w / need);
        let (w, pose) = (w / k, Pose { scale: pose.scale * k, ..pose });
        let gap = (w - widths.iter().sum::<f32>()) / (widths.len() as f32 + 1.0);
        let mut x = mid - w / 2.0 + gap;
        let mut place = |width: f32| {
            let at = x;
            x += width + gap;
            at
        };

        self.set_pose_at(centre, pose);
        if sides {
            // The weekday over the date number, as one block centred on the middle line.
            let left = place(date_w);
            let (label_cap, number_cap) = (cap(&fonts.side_text), cap(&fonts.m3_date));
            let block = label_cap + NEAR / 2.0 + number_cap;
            let mid_x = px(left + date_w / 2.0);
            self.text_at(&name, &fonts.side_text, LABEL, alpha, (mid_x, px(cy - block / 2.0 + label_cap)), Align::Center);
            self.text_at(&number, &fonts.m3_date, TEXT, alpha, (mid_x, px(cy + block / 2.0)), Align::Center);
        }

        // The hour, a colon and the minutes, centred on the middle line by the height of the digits.
        let left = place(time_w);
        let base = cy + cap(time_font) / 2.0;
        self.text_at(&hours, time_font, TEXT, alpha, (px(left), px(base)), Align::Left);
        for dy in [-5.0, 5.0] {
            self.fill_round((px(left + hours_w + COLON / 2.0 - 2.0), px(cy + dy - 2.0)), (px(4.0), px(4.0)), px(2.0), LABEL, alpha);
        }
        self.text_at(&minutes, time_font, look.accent, alpha, (px(left + hours_w + COLON), px(base)), Align::Left);

        if let Some((report, temp, width)) = weather {
            let left = place(width);
            let glyph = Self::weather_glyph(weather::kind(report.code), report.is_day);
            self.glyph(glyph, (px(left + ICON / 2.0), px(cy)), px(ICON), Ink::new(look.accent, alpha));
            self.text_at(&temp, &fonts.m3_date, TEXT, alpha, (px(left + ICON + NEAR), px(cy + cap(&fonts.m3_date) / 2.0)), Align::Left);
        }
        self.clear_pose();
    }
}
