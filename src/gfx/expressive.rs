//! The closed notch in the Material 3 Expressive manner: tonal containers with big rounded shapes, the
//! time in heavy upright numerals, and the weather in a scalloped "cookie". Nothing overlaps.

use super::*;

/// Height of the containers, in DIPs; the notch is drawn for 56.
const CHIP: f32 = 44.0;
const DATE_W: f32 = 60.0;
const DATE_RADIUS: f32 = 16.0;
const LOBES: f32 = 8.0;

type Rgb = (f32, f32, f32);

/// The tonal colours: a dark container tinted with the accent for the date, and one turned to another
/// hue for the weather, each with the colour its content takes.
struct Tones {
    date: Rgb,
    date_label: Rgb,
    cookie: Rgb,
    on_cookie: Rgb,
}

impl Tones {
    fn of(accent: Rgb) -> Self {
        let turned = (accent.2, accent.0, accent.1);
        Tones {
            date: (0.12 + accent.0 * 0.06, 0.13 + accent.1 * 0.06, 0.16 + accent.2 * 0.07),
            date_label: (0.66, 0.69, 0.76),
            cookie: (0.07 + turned.0 * 0.3, 0.07 + turned.1 * 0.3, 0.07 + turned.2 * 0.3),
            on_cookie: (0.66 + turned.0 * 0.34, 0.66 + turned.1 * 0.34, 0.66 + turned.2 * 0.34),
        }
    }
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
        // Drawn for a notch of one size and scaled to the one it is.
        let k = crate::island::poster_scale(crate::island::EXPRESSIVE_SIZE, (w, h));
        let (w, pose) = (w / k, Pose { scale: pose.scale * k, ..pose });
        let wide = |text: &[u16], font: &Font| self.measure(text, font) / scale;
        let tones = Tones::of(look.accent);
        let px = |v: f32| v * scale;

        let text = String::from_utf16_lossy(&clock.time);
        let digits = text.split_whitespace().next().unwrap_or("");
        let (hours, minutes) = digits.split_once(':').unwrap_or((digits, ""));
        let two = |s: &str| -> Vec<u16> { format!("{s:0>2}").encode_utf16().collect() };
        let (hours, minutes) = (two(hours), two(minutes));
        let time_w = wide(&hours, &fonts.m3_time).max(wide(&minutes, &fonts.m3_time));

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
                Some((report, temp, temp_w))
            }
            _ => None,
        };

        // The time in the middle; the date and the weather each centred in the room on its side.
        let time_x = mid - time_w / 2.0;
        let room = (w - time_w) / 2.0;
        let date_x = mid - w / 2.0 + (room - DATE_W) / 2.0;
        let weather_w = weather.as_ref().map_or(0.0, |(_, _, t)| CHIP + 6.0 + t);
        let weather_x = mid + time_w / 2.0 + (room - weather_w) / 2.0;

        self.set_pose_at(centre, pose);
        if sides {
            let top_edge = cy - CHIP / 2.0;
            self.fill_round((px(date_x), px(top_edge)), (px(DATE_W), px(CHIP)), px(DATE_RADIUS), tones.date, alpha);
            let date_mid = px(date_x + DATE_W / 2.0);
            self.text_at(&name, &fonts.side_text, tones.date_label, alpha, (date_mid, px(top_edge + 16.0)), Align::Center);
            self.text_at(&number, &fonts.m3_date, look.hour, alpha, (date_mid, px(top_edge + CHIP - 8.0)), Align::Center);

            if let Some((report, temp, _)) = weather {
                let left = weather_x;
                let cookie_mid = (left + CHIP / 2.0, cy);
                self.cookie((px(cookie_mid.0), px(cookie_mid.1)), px(CHIP / 2.0), tones.cookie, alpha);
                let glyph = Self::weather_glyph(weather::kind(report.code), report.is_day);
                self.glyph(glyph, (px(cookie_mid.0), px(cookie_mid.1)), px(22.0), Ink::new(tones.on_cookie, alpha));
                self.text_at(&temp, &fonts.poster_temp, look.hour, alpha, (px(left + CHIP + 6.0), px(cy + 6.5)), Align::Left);
            }
        }

        // The hour in the text colour over the minutes in the accent.
        let cap = 0.72 * fonts.m3_time.px / scale;
        let pitch = cap + 3.0;
        let first = cy - (cap + pitch) / 2.0 + cap;
        let time_mid = px(time_x + time_w / 2.0);
        self.text_at(&hours, &fonts.m3_time, look.hour, alpha, (time_mid, px(first)), Align::Center);
        self.text_at(&minutes, &fonts.m3_time, look.accent, alpha, (time_mid, px(first + pitch)), Align::Center);
        self.clear_pose();
    }

    /// A circle with scalloped edges, `radius` pixels from the middle to the tips of the lobes.
    fn cookie(&self, (cx, cy): (f32, f32), radius: f32, rgb: Rgb, alpha: f32) {
        let depth = 0.07;
        let points: Vec<(f32, f32)> = (0..=96)
            .map(|i| {
                let angle = std::f32::consts::TAU * i as f32 / 96.0;
                let r = radius * (1.0 - depth + depth * (LOBES * angle).cos());
                (cx + r * angle.cos(), cy + r * angle.sin())
            })
            .collect();
        if let Ok(shape) = self.shape(&points) {
            self.color(rgb, alpha);
            unsafe { self.ctx.FillGeometry(&shape, &self.brush, None) };
        }
    }
}
