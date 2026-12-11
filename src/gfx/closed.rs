//! The closed notch: the date in small capitals over a large time, centred, with the weather beside them. The
//! time is in Rubik with tabular digits so it does not shift as it changes.

use super::*;
use super::design::ds;

/// The room between the date-and-time block and the weather, and between the weather icon and its number.
const GAP: f32 = 14.0;
const ICON: f32 = 16.0;
const ICON_GAP: f32 = 4.0;
/// The room between the date and the time.
const LINE_GAP: f32 = 3.0;
/// The room under the block, at the size the notch is designed for; the top gets what is left.
const BOTTOM_MARGIN: f32 = 9.0;
/// The mascot's radius at its normal size.
const MASCOT_R: f32 = 16.0;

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
        let (hours, minutes, colon) = (utf16(hours), utf16(&format!("{minutes:0>2}")), utf16(":"));
        let time_font = &fonts.closed_time;
        let (hours_w, colon_w, minutes_w) = (wide(&hours, time_font), wide(&colon, time_font), wide(&minutes, time_font));
        let time_w = hours_w + colon_w + minutes_w;

        // "WED 09": the weekday in capitals and the day of the month with two digits.
        let day = String::from_utf16_lossy(&clock.day);
        let (name, number) = day.split_once(' ').unwrap_or((day.as_str(), ""));
        let date = utf16(&format!("{} {number:0>2}", name.trim_end_matches('.').to_uppercase()));
        let date_w = wide(&date, &fonts.closed_date);
        let settings = crate::settings::get();
        let block_w = if settings.show_date { time_w.max(date_w) } else { time_w };
        let block_h = if settings.show_date { cap(&fonts.closed_date) + LINE_GAP + cap(time_font) } else { cap(time_font) };

        let sides = look.flanks && settings.flanks;
        let weather = match scene.report {
            Report::Ready(report) if sides => {
                let temp: Vec<u16> = format!("{}\u{b0}", crate::settings::temp(report.temp)).encode_utf16().collect();
                let temp_w = wide(&temp, &fonts.closed_temp);
                Some((report, temp, ICON + ICON_GAP + temp_w))
            }
            _ => None,
        };

        // The groups close together in a row in the middle, drawn at one size and scaled to fit the notch.
        // The mascot stands at the left, as wide as its face.
        let mascot_cfg = crate::mascot::Config::unpack(settings.mascot);
        let mascot = (mascot_cfg.on && !scene.island.mascot_hidden()).then(|| {
            let mood = super::dashboard::mascot_ui::current_mood(scene.sensors.len());
            let (expression, face) = crate::mascot::frame(&mood, &mascot_cfg, std::time::Instant::now());
            (expression, face, MASCOT_R * f32::from(mascot_cfg.size) / 100.0)
        });
        let mascot_w = mascot.as_ref().map_or(0.0, |m| 1.7 * m.2 + GAP);
        let total = mascot_w + block_w + weather.as_ref().map_or(0.0, |w| GAP + w.2);
        let k = (h / crate::island::CLOSED_HEIGHT).min(w / (total + 16.0));
        let pose = Pose { scale: pose.scale * k, ..pose };
        let left = mid - total / 2.0 + mascot_w;

        self.set_pose_at(centre, pose);
        // The date over the time, each centred on the block, with a margin below it.
        // With the date the block sits on the bottom margin; the time alone is centred.
        let block_top = if settings.show_date { cy + crate::island::CLOSED_HEIGHT / 2.0 - BOTTOM_MARGIN - block_h } else { cy - block_h / 2.0 };
        let date_base = block_top + cap(&fonts.closed_date);
        let time_base = if settings.show_date { date_base + LINE_GAP + cap(time_font) } else { block_top + cap(time_font) };
        let time_ink = if settings.accent_time { look.accent } else { ds::TEXT };
        let block_mid = left + block_w / 2.0;
        if settings.show_date {
            self.text_at(&date, &fonts.closed_date, ds::TEXT_2, alpha, (px(block_mid), px(date_base)), Align::Center);
        }
        let start = block_mid - time_w / 2.0;
        self.text_at(&hours, time_font, time_ink, alpha, (px(start), px(time_base)), Align::Left);
        self.text_at(&colon, time_font, time_ink, alpha, (px(start + hours_w), px(time_base)), Align::Left);
        self.text_at(&minutes, time_font, time_ink, alpha, (px(start + hours_w + colon_w), px(time_base)), Align::Left);

        if let Some((expression, face, r)) = mascot {
            let mid_y = block_top + block_h / 2.0;
            self.mascot_face((px(left - GAP - 0.85 * r), px(mid_y)), px(r), &mascot_cfg, expression, &face, alpha);
        }
        if let Some((report, temp, _)) = weather {
            let at = left + block_w + GAP;
            let glyph = Self::weather_glyph(weather::kind(report.code), report.is_day);
            let mid_y = block_top + block_h / 2.0;
            self.glyph(glyph, (px(at + ICON / 2.0), px(mid_y)), px(ICON), Ink::new(ds::TEXT_2, alpha));
            self.text_at(&temp, &fonts.closed_temp, ds::TEXT_2, alpha, (px(at + ICON + ICON_GAP), px(mid_y + cap(&fonts.closed_temp) / 2.0)), Align::Left);
        }
        self.clear_pose();
    }
}

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
