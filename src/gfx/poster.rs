//! The closed notch in heavy type: the day over the date on the left, the hour over the minutes in the
//! middle with the minutes overlapping and slanted, and the temperature with its icon on the right.

use super::*;

/// How far the tops of the digits lean over to the right.
const SLANT: f32 = 0.2;
/// The weather icon's size in DIPs.
const ICON: f32 = 24.0;

impl Gfx {
    /// `mid` and `top` are the notch's middle and top edge in DIPs, `pose` the clock's appear animation.
    pub(super) fn poster_idle(&self, scene: &Scene, alpha: f32, (mid, top): (f32, f32), pose: Pose, scale: f32) {
        if alpha <= 0.0 {
            return;
        }
        if scene.island.look.wide {
            return self.poster_wide(scene, alpha, (mid, top), pose, scale);
        }
        let (island, clock) = (scene.island, scene.clock);
        let (w, h) = island.collapsed_size();
        let cy = top + h / 2.0;
        let look = &self.look;
        let fonts = &self.fonts;
        let centre = (mid * scale, cy * scale);
        // Drawn for a notch of one size and scaled to the one it is.
        let k = crate::island::poster_scale(false, (w, h));
        let (w, pose) = (w / k, Pose { scale: pose.scale * k, ..pose });
        let wide = |text: &[u16], font: &Font| self.measure(text, font) / scale;

        // The three groups, measured: the date, the time and the weather.
        let text = String::from_utf16_lossy(&clock.time);
        let digits = text.split_whitespace().next().unwrap_or("");
        let (hours, minutes) = digits.split_once(':').unwrap_or((digits, ""));
        let two = |s: &str| -> Vec<u16> { format!("{s:0>2}").encode_utf16().collect() };
        let (hours, minutes) = (two(hours), two(minutes));
        let time_w = wide(&hours, &fonts.poster_time).max(wide(&minutes, &fonts.poster_time)) + 4.0;

        let sides = look.flanks && crate::settings::get().flanks;
        let day = String::from_utf16_lossy(&clock.day);
        let (name, number) = day.split_once(' ').unwrap_or((day.as_str(), ""));
        let name: Vec<u16> = format!("{}.", name.trim_end_matches('.').to_uppercase()).encode_utf16().collect();
        let number: Vec<u16> = format!("{number:0>2}").encode_utf16().collect();
        let date_w = wide(&name, &fonts.poster_day).max(wide(&number, &fonts.poster_num));
        let weather = match scene.report {
            Report::Ready(report) if sides => {
                let temp: Vec<u16> = format!("{}\u{b0}", crate::settings::temp(report.temp)).encode_utf16().collect();
                let temp_w = wide(&temp, &fonts.poster_temp);
                Some((report, temp, temp_w * 0.5 + ICON))
            }
            _ => None,
        };

        // Equal room between the groups and at both ends.
        let widths: Vec<f32> = if sides { [Some(date_w), Some(time_w), weather.as_ref().map(|w| w.2)].into_iter().flatten().collect() } else { vec![time_w] };
        let gap = (w - widths.iter().sum::<f32>()) / (widths.len() as f32 + 1.0);
        let mut x = mid - w / 2.0 + gap;
        let mut place = |width: f32| {
            let at = x;
            x += width + gap;
            at
        };

        let (date_x, time_x) = if sides {
            let d = place(date_w);
            (d, place(time_w))
        } else {
            (0.0, place(time_w))
        };

        // The time: hour in white, the minutes in the accent colour on top of it.
        let cap = 0.72 * fonts.poster_time.px / scale;
        let pitch = 0.43 * fonts.poster_time.px / scale;
        let first = cy - (cap + pitch) / 2.0 + cap;
        let time_mid = time_x + time_w / 2.0;
        self.slanted(&hours, &fonts.poster_time, look.hour, alpha, (time_mid, first), centre, pose, scale);
        self.slanted(&minutes, &fonts.poster_time, look.minute, alpha, (time_mid, first + pitch), centre, pose, scale);
        if !sides {
            return;
        }

        self.set_pose_at(centre, pose);
        // The weekday over the date, both white, centred on each other.
        let date_mid = (date_x + date_w / 2.0) * scale;
        self.text_at(&name, &fonts.poster_day, look.hour, alpha, (date_mid, (cy - 2.5) * scale), Align::Center);
        self.text_at(&number, &fonts.poster_num, look.hour, alpha, (date_mid, (cy + 12.5) * scale), Align::Center);

        // The weather in the accent colour behind the temperature, which is drawn over its left part.
        if let Some((report, temp, group)) = weather {
            let left = place(group);
            let glyph = Self::weather_glyph(weather::kind(report.code), report.is_day);
            self.glyph(glyph, ((left + group - ICON / 2.0) * scale, (cy + 0.5) * scale), ICON * scale, Ink::new(look.accent, alpha));
            self.text_at(&temp, &fonts.poster_temp, look.hour, alpha, (left * scale, (cy + 7.5) * scale), Align::Left);
        }
        self.clear_pose();
    }

    /// The wide look: one row, with the day and date in grey, a big hour over the minutes, and the
    /// temperature in grey over a dim weather icon.
    fn poster_wide(&self, scene: &Scene, alpha: f32, (mid, top): (f32, f32), pose: Pose, scale: f32) {
        let (island, clock) = (scene.island, scene.clock);
        let (w, h) = island.collapsed_size();
        let cy = top + h / 2.0;
        let look = &self.look;
        let fonts = &self.fonts;
        let centre = (mid * scale, cy * scale);
        let k = crate::island::poster_scale(true, (w, h));
        let (w, h, pose) = (w / k, h / k, Pose { scale: pose.scale * k, ..pose });
        let wide = |text: &[u16], font: &Font| self.measure(text, font) / scale;
        let grey = (0.55, 0.55, 0.58);
        let dim = (look.accent.0 * 0.42, look.accent.1 * 0.42, look.accent.2 * 0.42);

        let text = String::from_utf16_lossy(&clock.time);
        let digits = text.split_whitespace().next().unwrap_or("");
        let (hours, minutes) = digits.split_once(':').unwrap_or((digits, ""));
        let two = |s: &str| -> Vec<u16> { format!("{s:0>2}").encode_utf16().collect() };
        let (hours, minutes) = (two(hours), two(minutes));
        let time_w = wide(&hours, &fonts.wide_time).max(wide(&minutes, &fonts.wide_time)) + 6.0;

        let sides = look.flanks && crate::settings::get().flanks;
        let day = String::from_utf16_lossy(&clock.day);
        let (name, number) = day.split_once(' ').unwrap_or((day.as_str(), ""));
        let name: Vec<u16> = name.trim_end_matches('.').to_uppercase().encode_utf16().collect();
        let number: Vec<u16> = format!("{number:0>2}").encode_utf16().collect();
        let (name_w, number_w) = (wide(&name, &fonts.wide_side), wide(&number, &fonts.wide_side));
        // The date tucks in behind the last letter of the day.
        let tuck = number_w * 0.3;
        let date_w = name_w + number_w - tuck;
        let weather = match scene.report {
            Report::Ready(report) if sides => {
                let temp: Vec<u16> = format!("{}\u{b0}", crate::settings::temp(report.temp)).encode_utf16().collect();
                let temp_w = wide(&temp, &fonts.wide_temp);
                let icon = 0.36 * h;
                Some((report, temp, temp_w, icon, temp_w * 0.78 + icon))
            }
            _ => None,
        };

        let widths: Vec<f32> = if sides { [Some(date_w), Some(time_w), weather.as_ref().map(|w| w.4)].into_iter().flatten().collect() } else { vec![time_w] };
        let gap = (w - widths.iter().sum::<f32>()) / (widths.len() as f32 + 1.0);
        let mut x = mid - w / 2.0 + gap;
        let mut place = |width: f32| {
            let at = x;
            x += width + gap;
            at
        };
        let date_x = if sides { place(date_w) } else { 0.0 };
        let time_x = place(time_w);

        let cap = 0.72 * fonts.wide_time.px / scale;
        let pitch = 0.87 * cap;
        let first = cy - (cap + pitch) / 2.0 + cap;
        let time_mid = time_x + time_w / 2.0;
        self.slanted(&hours, &fonts.wide_time, look.hour, alpha, (time_mid, first), centre, pose, scale);
        self.slanted(&minutes, &fonts.wide_time, look.minute, alpha, (time_mid, first + pitch), centre, pose, scale);
        if !sides {
            return;
        }

        self.set_pose_at(centre, pose);
        let side_base = (cy + 0.36 * fonts.wide_side.px / scale) * scale;
        self.text_at(&number, &fonts.wide_side, dim, alpha, ((date_x + name_w - tuck) * scale, side_base), Align::Left);
        self.text_at(&name, &fonts.wide_side, grey, alpha, (date_x * scale, side_base), Align::Left);

        if let Some((report, temp, temp_w, icon, group)) = weather {
            let left = place(group);
            let glyph = Self::weather_glyph(weather::kind(report.code), report.is_day);
            self.glyph(glyph, ((left + group - icon / 2.0) * scale, (cy + 0.5) * scale), icon * scale, Ink::new(dim, alpha));
            let _ = temp_w;
            self.text_at(&temp, &fonts.wide_temp, grey, alpha, (left * scale, (cy + 0.36 * fonts.wide_temp.px / scale) * scale), Align::Left);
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
