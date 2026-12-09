//! The closed notch: the date, the time and the weather in one quiet row. The time is in the monospaced face
//! so it does not shift as it changes; the date and the weather are secondary text.

use super::*;
use super::design::ds;

/// The room between the groups, and between the weather icon and its number.
const GAP: f32 = 14.0;
const ICON: f32 = 18.0;
const ICON_GAP: f32 = 4.0;

impl Gfx {
    /// `mid` and `top` are the notch's middle and top edge in DIPs, `pose` the clock's appear animation.
    pub(super) fn closed_idle(&self, scene: &Scene, alpha: f32, (mid, top): (f32, f32), pose: Pose, scale: f32) {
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
        let (hours, minutes, colon) = (two(hours), two(minutes), utf16(":"));
        let time_font = &fonts.closed_time;
        let (hours_w, minutes_w) = (wide(&hours, time_font), wide(&minutes, time_font));
        // The colon of a monospaced face has a whole digit's room; it keeps half and sits in the middle of it.
        let colon_full = wide(&colon, time_font);
        let colon_w = colon_full * 0.5;
        let time_w = hours_w + colon_w + minutes_w;

        let sides = look.flanks && crate::settings::get().flanks;
        let date = clock.day.clone();
        let date_w = wide(&date, &fonts.closed_date);
        let weather = match scene.report {
            Report::Ready(report) if sides => {
                let temp: Vec<u16> = format!("{}\u{b0}", crate::settings::temp(report.temp)).encode_utf16().collect();
                let temp_w = wide(&temp, &fonts.closed_temp);
                Some((report, temp, ICON + ICON_GAP + temp_w))
            }
            _ => None,
        };

        // The groups close together in a row in the middle, drawn at one size and scaled to fit the notch.
        let widths: Vec<f32> = if sides { [Some(date_w), Some(time_w), weather.as_ref().map(|w| w.2)].into_iter().flatten().collect() } else { vec![time_w] };
        let total = widths.iter().sum::<f32>() + GAP * (widths.len() - 1) as f32;
        let k = (h / crate::island::CLOSED_HEIGHT).min(w / (total + 16.0));
        let pose = Pose { scale: pose.scale * k, ..pose };
        let mut x = mid - total / 2.0;
        let mut place = |width: f32| {
            let at = x;
            x += width + GAP;
            at
        };

        self.set_pose_at(centre, pose);
        // One baseline for all three groups: the time's digits are centred on the middle line.
        let base = cy + cap(time_font) / 2.0;
        if sides {
            let left = place(date_w);
            self.text_at(&date, &fonts.closed_date, ds::TEXT_2, alpha, (px(left), px(base)), Align::Left);
        }

        let left = place(time_w);
        self.text_at(&hours, time_font, ds::TEXT, alpha, (px(left), px(base)), Align::Left);
        self.text_at(&colon, time_font, ds::TEXT_3, alpha, (px(left + hours_w - (colon_full - colon_w) / 2.0), px(base)), Align::Left);
        self.text_at(&minutes, time_font, ds::TEXT, alpha, (px(left + hours_w + colon_w), px(base)), Align::Left);

        if let Some((report, temp, width)) = weather {
            let left = place(width);
            let glyph = Self::weather_glyph(weather::kind(report.code), report.is_day);
            self.glyph(glyph, (px(left + ICON / 2.0), px(cy)), px(ICON), Ink::new(ds::TEXT_2, alpha));
            self.text_at(&temp, &fonts.closed_temp, ds::TEXT_2, alpha, (px(left + ICON + ICON_GAP), px(base)), Align::Left);
        }
        self.clear_pose();
    }
}

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
