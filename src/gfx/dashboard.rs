use super::*;
use crate::dashboard::{self as layout, Card};

const CARD: (f32, f32, f32) = (0.075, 0.085, 0.105);
const TRACK: (f32, f32, f32) = (0.16, 0.18, 0.23);

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Where the notch sits on the canvas, to turn card coordinates (DIPs) into pixels.
#[derive(Clone, Copy)]
struct Origin {
    mid: f32,
    top: f32,
    scale: f32,
}

impl Origin {
    fn at(self, dx: f32, dy: f32) -> (f32, f32) {
        ((self.mid + dx) * self.scale, (self.top + dy) * self.scale)
    }
}

impl Gfx {
    /// The open notch: a row of cards. A card appears once the body has grown past it, so
    /// the window region never cuts one off, and pops with a spring as it does.
    pub(super) fn dashboard(&self, scene: &Scene, (mid, top, half, height): (f32, f32, f32, f32), scale: f32) {
        let o = Origin { mid, top, scale };
        let visible = |c: &Card| {
            let vertical = (height - (c.y + c.h) - 2.0) / 10.0;
            let horizontal = (half - c.x.abs().max((c.x + c.w).abs()) - 2.0) / 10.0;
            vertical.min(horizontal).clamp(0.0, 1.0)
        };
        let pop = |spring: f32| Pose { scale: (0.85 + 0.15 * spring).max(0.2), dy: (1.0 - spring) * -8.0 * scale };

        let motion = scene.motion;
        self.clock_card(scene, o, visible(&layout::CLOCK), pop(motion.open_time.value));
        // The weather and system cards trail the clock.
        self.weather_card(scene, o, visible(&layout::WEATHER), pop(motion.open_date.value));
        self.system_card(scene, o, visible(&layout::SYSTEM), pop(motion.open_date.value));
    }

    fn fill_round(&self, (x, y): (f32, f32), (w, h): (f32, f32), radius: f32, rgb: (f32, f32, f32), alpha: f32) {
        self.color(rgb, alpha);
        let rect = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
        unsafe {
            self.ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius }, &self.brush);
        }
    }

    /// Sets the card's pop transform, draws its background and returns the transform.
    fn begin_card(&self, c: &Card, o: Origin, alpha: f32, pose: Pose) -> Matrix3x2 {
        let (x, y) = o.at(c.x, c.y);
        let size = (c.w * o.scale, c.h * o.scale);
        let m = pose_matrix((x + size.0 / 2.0, y + size.1 / 2.0), pose);
        self.set_matrix(m);
        self.fill_round((x, y), size, 14.0 * o.scale, CARD, alpha);
        m
    }

    fn clock_card(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::CLOCK;
        let m = self.begin_card(&c, o, a, pose);
        let (clock, look, fonts) = (scene.clock, &self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let left = c.x + 14.0;

        self.text_at(&utf16(layout::greeting(clock.hour)), &fonts.greeting, muted, a, o.at(left, c.y + 26.0), Align::Left);

        // The time is left-aligned; a long 12-hour time is scaled down to fit.
        let hops: Vec<f32> = scene.motion.hops.iter().map(|s| s.value).collect();
        let time_w = self.time_width(&clock.time, &fonts.big) / o.scale;
        let fit = (168.0 / time_w.max(1.0)).min(1.0);
        let center = o.at(left + time_w * fit / 2.0, c.y + 80.0);
        let about = (center.0, center.1 - 0.35 * fonts.big.hour.px);
        self.set_matrix(then(pose_matrix(about, Pose { scale: fit, dy: 0.0 }), m));
        self.time_raw(&clock.time, &fonts.big, a, center, &hops);
        self.set_matrix(m);

        let date = format!("{} \u{b7} Week {}", String::from_utf16_lossy(&clock.date), clock.week);
        self.text_at(&utf16(&date), &fonts.date, accent, a, o.at(left, c.y + 104.0), Align::Left);

        // The week, with today in a circle.
        let cell = 168.0 / 7.0;
        for (i, initial) in clock.initials.iter().enumerate().take(7) {
            let x = left + cell * (i as f32 + 0.5);
            let today = i == clock.weekday;
            if today {
                let size = 22.0 * o.scale;
                self.fill_round(o.at(x - 11.0, c.y + 114.0), (size, size), size / 2.0, accent, a * 0.22);
            }
            let rgb = if today { white } else { muted };
            self.text_at(&utf16(initial), &fonts.side_text, rgb, a, o.at(x, c.y + 129.0), Align::Center);
        }
        self.clear_pose();
    }

    fn weather_card(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::WEATHER;
        self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let left = c.x + 14.0;

        match scene.report {
            Report::Ready(w) => {
                self.draw_icon(weather::kind(w.code), w.is_day, o.at(c.x + 36.0, c.y + 45.0), 44.0 * o.scale, a);
                let temp = utf16(&format!("{}\u{b0}", w.temp));
                self.text_at(&temp, &fonts.temp, white, a, o.at(c.x + 70.0, c.y + 59.0), Align::Left);
                self.text_at(&utf16(weather::label(w.code)), &fonts.date, accent, a, o.at(left, c.y + 92.0), Align::Left);
                let city = self.cached_city(&w.city, &fonts.label, c.w - 28.0, o.scale);
                self.text_at(&city, &fonts.label, white, a, o.at(left, c.y + 112.0), Align::Left);
                let range = utf16(&format!("H {}\u{b0}   L {}\u{b0}", w.high, w.low));
                self.text_at(&range, &fonts.side_num, muted, a, o.at(left, c.y + 134.0), Align::Left);
            }
            other => {
                let (first, second) = match other {
                    Report::NoCity => ("No city set", "Click to add one"),
                    Report::UnknownCity => ("City not found", "Click to change it"),
                    Report::Offline => ("Weather offline", ""),
                    _ => ("Loading\u{2026}", ""),
                };
                let middle = c.x + c.w / 2.0;
                self.text_at(&utf16(first), &fonts.date, white, a, o.at(middle, c.y + 70.0), Align::Center);
                self.text_at(&utf16(second), &fonts.label, muted, a, o.at(middle, c.y + 90.0), Align::Center);
            }
        }
        self.clear_pose();
    }

    fn system_card(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::SYSTEM;
        self.begin_card(&c, o, a, pose);
        let (look, fonts, stats) = (&self.look, &self.fonts, scene.stats);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let (left, right, inner) = (c.x + 14.0, c.x + c.w - 14.0, c.w - 28.0);

        self.text_at(&utf16("System"), &fonts.side_text, muted, a, o.at(left, c.y + 26.0), Align::Left);

        for (name, value, base) in [("CPU", stats.cpu, c.y + 58.0), ("Memory", stats.ram, c.y + 98.0)] {
            let value = value.clamp(0.0, 1.0);
            self.text_at(&utf16(name), &fonts.label, muted, a, o.at(left, base), Align::Left);
            let percent = utf16(&format!("{}%", (value * 100.0).round() as u32));
            self.text_at(&percent, &fonts.side_num, white, a, o.at(right, base), Align::Right);

            let height = 6.0 * o.scale;
            let track = o.at(left, base + 8.0);
            self.fill_round(track, (inner * o.scale, height), height / 2.0, TRACK, a);
            if value > 0.0 {
                let filled = (inner * value * o.scale).max(height);
                self.fill_round(track, (filled, height), height / 2.0, accent, a);
            }
        }

        let up = utf16(&format!("Up {}", layout::uptime(stats.uptime_secs)));
        self.text_at(&up, &fonts.label, muted, a, o.at(left, c.y + 134.0), Align::Left);
        self.clear_pose();
    }
}
