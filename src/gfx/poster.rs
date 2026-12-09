//! The closed notch in heavy type: the day over the date on the left, the hour over the minutes in the
//! middle with the minutes overlapping and slanted, and the temperature with its icon on the right.

use super::*;

/// How far the tops of the digits lean over to the right.
const SLANT: f32 = 0.2;

impl Gfx {
    /// `mid` and `top` are the notch's middle and top edge in DIPs, `pose` the clock's appear animation.
    pub(super) fn poster_idle(&self, scene: &Scene, alpha: f32, (mid, top): (f32, f32), pose: Pose, scale: f32) {
        if alpha <= 0.0 {
            return;
        }
        let (island, clock) = (scene.island, scene.clock);
        let (w, h) = island.collapsed_size();
        let cy = top + h / 2.0;
        let look = &self.look;
        let fonts = &self.fonts;
        let centre = (mid * scale, cy * scale);

        // The time: hour in white, the minutes in the accent colour on top of it.
        let text = String::from_utf16_lossy(&clock.time);
        let digits = text.split_whitespace().next().unwrap_or("");
        let (hours, minutes) = digits.split_once(':').unwrap_or((digits, ""));
        let two = |s: &str| -> Vec<u16> { format!("{s:0>2}").encode_utf16().collect() };
        let (hours, minutes) = (two(hours), two(minutes));
        let cap = 0.72 * fonts.poster_time.px / scale;
        let pitch = 0.43 * fonts.poster_time.px / scale;
        let first = cy - (cap + pitch) / 2.0 + cap;
        self.slanted(&hours, &fonts.poster_time, look.hour, alpha, (mid, first), centre, pose, scale);
        self.slanted(&minutes, &fonts.poster_time, look.minute, alpha, (mid, first + pitch), centre, pose, scale);

        if !(look.flanks && crate::settings::get().flanks) {
            return;
        }
        let side = w * 0.34;
        self.set_pose_at(centre, pose);
        // The weekday over the date, both white, centred on each other.
        let day = String::from_utf16_lossy(&clock.day);
        let (name, number) = day.split_once(' ').unwrap_or((day.as_str(), ""));
        let name: Vec<u16> = format!("{}.", name.trim_end_matches('.').to_uppercase()).encode_utf16().collect();
        let number: Vec<u16> = format!("{number:0>2}").encode_utf16().collect();
        let x = (mid - side) * scale;
        self.text_at(&name, &fonts.poster_day, look.hour, alpha, (x, (cy - 2.5) * scale), Align::Center);
        self.text_at(&number, &fonts.poster_num, look.hour, alpha, (x, (cy + 12.5) * scale), Align::Center);

        // The temperature and, beside it, the weather in the accent colour.
        if let Report::Ready(report) = scene.report {
            let temp: Vec<u16> = format!("{}\u{b0}", crate::settings::temp(report.temp)).encode_utf16().collect();
            let temp_w = self.measure(&temp, &fonts.poster_temp) / scale;
            // The icon sits behind the number, which is drawn over its left part.
            let icon = 24.0;
            let behind = temp_w * 0.5;
            let group = behind + icon;
            let left = mid + side - group / 2.0;
            let glyph = Self::weather_glyph(weather::kind(report.code), report.is_day);
            self.glyph(glyph, ((left + behind + icon / 2.0) * scale, (cy + 0.5) * scale), icon * scale, Ink::new(look.accent, alpha));
            self.text_at(&temp, &fonts.poster_temp, look.hour, alpha, (left * scale, (cy + 7.5) * scale), Align::Left);
        }
        self.clear_pose();
    }

    /// One line of heavy digits leaning to the right, centred on `at.0` with its baseline on `at.1` (DIPs).
    #[allow(clippy::too_many_arguments)]
    fn slanted(&self, text: &[u16], font: &Font, rgb: (f32, f32, f32), alpha: f32, at: (f32, f32), centre: (f32, f32), pose: Pose, scale: f32) {
        // The lean first, about the baseline, then the pose's scale and shift.
        let p = pose_matrix(centre, pose);
        let y0 = at.1 * scale;
        self.set_matrix(Matrix3x2 { m11: p.m11, m12: 0.0, m21: -SLANT * p.m22, m22: p.m22, m31: SLANT * y0 * p.m11 + p.m31, m32: p.m32 });
        self.text_at(text, font, rgb, alpha, (at.0 * scale, y0), Align::Center);
        self.clear_pose();
    }
}
