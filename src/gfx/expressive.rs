//! The closed notch: the date, the time and the weather as plain type in a row, in heavy numerals. The
//! date lies on its side against the time, reading upwards. The hour is in the text colour, the minutes
//! in the accent, and the weather icon in a deeper accent behind the temperature.

use super::*;

/// The width of the colon between the hour and the minutes.
const COLON: f32 = 12.0;
const ICON: f32 = 28.0;
/// How far along the icon the temperature starts: the rest of the icon is behind the number.
const ICON_UNDER: f32 = 0.55;
/// The room between the weekday's dot and the date number.
const DOT_GAP: f32 = 1.0;
/// The room between the time and the weather, and the smaller one between the date and the time.
const GAP: f32 = 10.0;
const DATE_GAP: f32 = 4.0;

type Rgb = (f32, f32, f32);

const LABEL: Rgb = (0.66, 0.69, 0.76);
const TEXT: Rgb = (0.96, 0.97, 1.0);

/// The short form of a weekday: its first letter, or its first two when another day of the week starts with
/// the same letter, in capitals: `W`, `TU`, `TH`.
fn day_tag(name: &str, initials: &[String]) -> String {
    let name = name.trim_end_matches('.');
    let Some(first) = name.chars().next() else {
        return String::new();
    };
    let first: String = first.to_uppercase().collect();
    let same = initials.iter().filter(|i| i.to_uppercase() == first).count();
    if same > 1 { name.chars().take(2).flat_map(char::to_uppercase).collect() } else { first }
}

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
        // The weekday's first letter (two when another day starts with the same one) and a dot, then the date with two digits: W.09, TH.13
        let name: Vec<u16> = format!("{}.", day_tag(name, &clock.initials)).encode_utf16().collect();
        let number: Vec<u16> = format!("{number:0>2}").encode_utf16().collect();
        let (name_w, number_w) = (wide(&name, &fonts.m3_date), wide(&number, &fonts.m3_date));
        // The date reads upwards, so it is as wide as its letters are tall, and it is stretched or shrunk to be
        // exactly as long as the time's digits are high.
        let date_len = name_w + DOT_GAP + number_w;
        let date_f = cap(time_font) / date_len;
        let date_w = cap(&fonts.m3_date) * date_f;
        let weather = match scene.report {
            Report::Ready(report) if sides => {
                let temp: Vec<u16> = format!("{}\u{b0}", crate::settings::temp(report.temp)).encode_utf16().collect();
                let temp_w = wide(&temp, &fonts.m3_temp);
                // The number overlaps the right half of the icon, which is drawn first.
                Some((report, temp, ICON * ICON_UNDER + temp_w))
            }
            _ => None,
        };

        // The groups close together in a row in the middle, drawn at one size and scaled to fit the notch.
        let widths: Vec<f32> = if sides { [Some(date_w), Some(time_w), weather.as_ref().map(|w| w.2)].into_iter().flatten().collect() } else { vec![time_w] };
        let gaps = if sides { vec![DATE_GAP, GAP] } else { vec![] };
        let total = widths.iter().sum::<f32>() + gaps.iter().take(widths.len() - 1).sum::<f32>();
        let k = (h / crate::island::EXPRESSIVE_HEIGHT).min(w / (total + 16.0));
        let pose = Pose { scale: pose.scale * k, ..pose };
        let mut x = mid - total / 2.0;
        let mut after = gaps.into_iter();
        let mut place = |width: f32| {
            let at = x;
            x += width + after.next().unwrap_or(0.0);
            at
        };

        self.set_pose_at(centre, pose);
        // One baseline for all three groups: the time's digits are centred on the middle line and the date
        // number and the temperature stand on the same line.
        let base = cy + cap(time_font) / 2.0;
        if sides {
            // The weekday in grey and the date number after it, turned a quarter to the left so they read
            // upwards, centred on the middle line, the letters' tops towards the left.
            let left = place(date_w);
            let pivot = (px(left + date_w), px(cy));
            let p = pose_matrix(centre, pose);
            let f = date_f;
            self.set_matrix(Matrix3x2 { m11: 0.0, m12: -f * p.m11, m21: f * p.m22, m22: 0.0, m31: (pivot.0 - f * pivot.1) * p.m11 + p.m31, m32: (pivot.1 + f * pivot.0) * p.m22 + p.m32 });
            let start = pivot.0 - px(date_len) / 2.0;
            self.text_at(&name, &fonts.m3_date, LABEL, alpha, (start, pivot.1), Align::Left);
            self.text_at(&number, &fonts.m3_date, TEXT, alpha, (start + px(name_w + DOT_GAP), pivot.1), Align::Left);
            self.set_pose_at(centre, pose);
        }

        // The hour, a colon and the minutes, centred on the middle line by the height of the digits.
        let left = place(time_w);
        self.text_at(&hours, time_font, TEXT, alpha, (px(left), px(base)), Align::Left);
        for dy in [-5.0, 5.0] {
            self.fill_round((px(left + hours_w + COLON / 2.0 - 2.0), px(cy + dy - 2.0)), (px(4.0), px(4.0)), px(2.0), LABEL, alpha);
        }
        self.text_at(&minutes, time_font, look.accent, alpha, (px(left + hours_w + COLON), px(base)), Align::Left);

        if let Some((report, temp, width)) = weather {
            let left = place(width);
            let glyph = Self::weather_glyph(weather::kind(report.code), report.is_day);
            self.glyph(glyph, (px(left + ICON / 2.0), px(base - cap(&fonts.m3_temp) / 2.0)), px(ICON), Ink::new((look.accent.0 * 0.55, look.accent.1 * 0.55, look.accent.2 * 0.55), alpha));
            self.text_at(&temp, &fonts.m3_temp, TEXT, alpha, (px(left + ICON * ICON_UNDER), px(base)), Align::Left);
        }
        self.clear_pose();
    }
}

#[cfg(test)]
mod tests {
    use super::day_tag;

    #[test]
    fn days_that_share_an_initial_get_two_letters() {
        let initials: Vec<String> = "MTWTFSS".chars().map(String::from).collect();
        let tag = |name: &str| day_tag(name, &initials);
        assert_eq!([tag("Mon"), tag("Wed"), tag("Fri")], ["M", "W", "F"]);
        assert_eq!([tag("Tue"), tag("Thu"), tag("Sat"), tag("Sun")], ["TU", "TH", "SA", "SU"]);
        assert_eq!(tag("wed."), "W", "a trailing dot or lower case does not matter");
        assert_eq!(tag(""), "");
        // Without the week's initials nothing can clash.
        assert_eq!(day_tag("Tue", &[]), "T");
    }
}
