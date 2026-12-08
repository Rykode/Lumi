use super::*;
use crate::dashboard::{self as layout, Card};
use crate::media::RepeatMode;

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
        self.media_panel(scene, o, visible(&layout::MEDIA), pop(motion.open_date.value));
        self.options_dock(scene, o, visible(&layout::OPTIONS), pop(motion.open_date.value));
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

    fn fill_poly(&self, points: &[(f32, f32)], rgb: (f32, f32, f32), alpha: f32) {
        if let Ok(shape) = self.shape(points) {
            self.color(rgb, alpha);
            unsafe { self.ctx.FillGeometry(&shape, &self.brush, None) };
        }
    }

    /// Material 3 Expressive style progress: the played part is a moving wave, the rest a flat
    /// track, with a thumb between them. The wave flattens when paused.
    fn progress_wave(&self, scene: &Scene, o: Origin, a: f32) {
        let (media, accent) = (scene.media, self.look.accent);
        let c = layout::MEDIA;
        let s = o.scale;
        let (x0, x1, cy) = (c.x + 72.0, c.x + 292.0, c.y + 52.0);
        let amplitude = 3.0 * scene.motion.wave.value.clamp(0.0, 1.0);
        let phase = scene.time / layout::WAVE_PERIOD * std::f32::consts::TAU;
        let to_px = |points: Vec<(f32, f32)>| -> Vec<(f32, f32)> { points.into_iter().map(|(x, y)| o.at(x, y)).collect() };
        let width = 3.4 * s;

        let Some(done) = media.progress().filter(|_| media.active) else {
            // Nothing playing or no length: a flat track, or a wave across the whole line for a live stream.
            let points = if media.active {
                layout::wave(x0, x1, cy, amplitude, 40.0, phase, 1.0)
            } else {
                vec![(x0, cy), (x1, cy)]
            };
            let (rgb, alpha) = if media.active { (accent, a) } else { (TRACK, a) };
            self.stroke_path(&to_px(points), width, rgb, alpha);
            return;
        };

        let at = x0 + (x1 - x0) * done;
        let gap = 5.0;
        if at - gap > x0 {
            self.stroke_path(&to_px(layout::wave(x0, at - gap, cy, amplitude, 40.0, phase, 1.0)), width, accent, a);
        }
        if at + gap < x1 {
            self.stroke_path(&to_px(vec![(at + gap, cy), (x1, cy)]), width, TRACK, a);
        }
        let thumb = (4.0 * s, 16.0 * s);
        self.fill_round(o.at(at - 2.0, cy - 8.0), thumb, 2.0 * s, accent, a);
    }

    fn media_panel(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::MEDIA;
        self.begin_card(&c, o, a, pose);
        let (media, look, fonts) = (scene.media, &self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let s = o.scale;
        let left = c.x + 72.0;

        // Cover art, or a placeholder when nothing is playing or the app sends none.
        let (art_x, art_y) = o.at(c.x + 10.0, c.y + 8.0);
        let art = 50.0 * s;
        let corners = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: art_x, top: art_y, right: art_x + art, bottom: art_y + art },
            radiusX: 8.0 * s,
            radiusY: 8.0 * s,
        };
        let brush = media.art.as_deref().and_then(|picture| {
            let fit = art / picture.size as f32;
            let place = Matrix3x2 { m11: fit, m12: 0.0, m21: 0.0, m22: fit, m31: art_x, m32: art_y };
            self.art_brush(picture, place, a)
        });
        match brush {
            Some(brush) => unsafe { self.ctx.FillRoundedRectangle(&corners, &brush) },
            None => {
                self.fill_round((art_x, art_y), (art, art), 8.0 * s, TRACK, a);
                self.text_at(&utf16("\u{266a}"), &fonts.track, muted, a, o.at(c.x + 35.0, c.y + 40.0), Align::Center);
            }
        }

        let (title, artist) = match (media.active, media.title.as_str(), media.artist.as_str()) {
            (false, _, _) => ("Nothing playing", "Start music in any app"),
            (true, "", artist) => ("Unknown title", artist),
            (true, title, artist) => (title, artist),
        };
        let title = self.cached_fit(1, title, &fonts.track, 220.0, s);
        self.text_at(&title, &fonts.track, white, a, o.at(left, c.y + 24.0), Align::Left);
        // The times take the right end of the artist's line; the artist gets what is left.
        let mut artist_room = 220.0;
        if media.active && media.duration_ms > 0 {
            let times = utf16(&format!("{} / {}", crate::media::clock_text(media.position_now()), crate::media::clock_text(media.duration_ms)));
            artist_room -= self.measure(&times, &fonts.side_num) / s + 10.0;
            self.text_at(&times, &fonts.side_num, muted, a, o.at(left + 220.0, c.y + 41.0), Align::Right);
        }
        let artist = self.cached_fit(2, artist, &fonts.label, artist_room.max(40.0), s);
        self.text_at(&artist, &fonts.label, accent, a, o.at(left, c.y + 41.0), Align::Left);
        self.progress_wave(scene, o, a);

        // A small chevron says the row opens something; it flips while the dock is open.
        let tip = if scene.island.options { -2.0 } else { 2.0 };
        let chevron = [o.at(c.x + 480.0, c.y + 12.0 - tip), o.at(c.x + 484.0, c.y + 12.0 + tip), o.at(c.x + 488.0, c.y + 12.0 - tip)];
        self.stroke_path(&chevron, 1.6 * s, muted, a * 0.8);

        for control in layout::Button::ALL.into_iter().filter(|b| !b.in_dock()) {
            let (cx, cy, _) = control.spot();
            let on = media.active
                && match control {
                    layout::Button::Previous => media.can_previous,
                    layout::Button::PlayPause => media.can_toggle,
                    _ => media.can_next,
                };
            let alpha = a * if on { 1.0 } else { 0.3 };
            let pt = |dx: f32, dy: f32| o.at(cx + dx, cy + dy);
            let bar = |x: f32, w: f32| (pt(x, -7.0), (w * s, 14.0 * s));
            match control {
                layout::Button::Previous => {
                    let (at, size) = bar(-9.0, 2.4);
                    self.fill_round(at, size, 1.0 * s, white, alpha);
                    self.fill_poly(&[pt(8.0, -7.0), pt(8.0, 7.0), pt(-5.0, 0.0)], white, alpha);
                }
                layout::Button::Next => {
                    let (at, size) = bar(6.6, 2.4);
                    self.fill_round(at, size, 1.0 * s, white, alpha);
                    self.fill_poly(&[pt(-8.0, -7.0), pt(-8.0, 7.0), pt(5.0, 0.0)], white, alpha);
                }
                _ => {
                    let disc = 34.0 * s;
                    self.fill_round(pt(-17.0, -17.0), (disc, disc), disc / 2.0, white, alpha);
                    let ink = (0.0, 0.0, 0.0);
                    if media.playing {
                        for x in [-6.0, 2.0] {
                            let (at, size) = bar(x, 4.0);
                            self.fill_round(at, size, 1.0 * s, ink, alpha);
                        }
                    } else {
                        self.fill_poly(&[pt(-4.0, -7.0), pt(-4.0, 7.0), pt(7.0, 0.0)], ink, alpha);
                    }
                }
            }
        }
        self.clear_pose();
    }

    /// Points along an arc, in the order drawn (angles in degrees, y down).
    fn arc_points(&self, o: Origin, centre: (f32, f32), radius: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
        (0..=8)
            .map(|i| {
                let a = (from + (to - from) * i as f32 / 8.0).to_radians();
                o.at(centre.0 + radius * a.cos(), centre.1 + radius * a.sin())
            })
            .collect()
    }

    fn options_dock(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::OPTIONS;
        self.begin_card(&c, o, a, pose);
        let (media, look, fonts) = (scene.media, &self.look, &self.fonts);
        let accent = look.accent;
        let s = o.scale;
        let line = 1.8 * s;

        for button in layout::Button::ALL.into_iter().filter(|b| b.in_dock()) {
            let (cx, cy, _) = button.spot();
            let (lit, usable) = match button {
                layout::Button::Shuffle => (media.shuffle, media.active && media.can_shuffle),
                layout::Button::Repeat => (media.repeat != RepeatMode::Off, media.active && media.can_repeat),
                layout::Button::Back | layout::Button::Forward => (false, media.active && media.can_seek),
                _ => (media.muted, true),
            };
            let alpha = a * if usable { 1.0 } else { 0.3 };
            let rgb = if lit { accent } else { (0.85, 0.89, 0.97) };
            let pt = |dx: f32, dy: f32| o.at(cx + dx, cy + dy);
            let path = |points: &[(f32, f32)]| -> Vec<(f32, f32)> { points.iter().map(|p| pt(p.0, p.1)).collect() };
            match button {
                layout::Button::Shuffle => {
                    self.stroke_path(&path(&[(-8.0, 5.0), (-3.0, 5.0), (3.0, -5.0), (6.0, -5.0)]), line, rgb, alpha);
                    self.stroke_path(&path(&[(-8.0, -5.0), (-3.0, -5.0), (3.0, 5.0), (6.0, 5.0)]), line, rgb, alpha);
                    self.fill_poly(&[pt(5.0, -8.5), pt(10.0, -5.0), pt(5.0, -1.5)], rgb, alpha);
                    self.fill_poly(&[pt(5.0, 1.5), pt(10.0, 5.0), pt(5.0, 8.5)], rgb, alpha);
                }
                layout::Button::Repeat => {
                    let ring = [(-4.0, -5.0), (5.0, -5.0), (8.0, -3.0), (8.0, 3.0), (5.0, 5.0), (-5.0, 5.0), (-8.0, 3.0), (-8.0, -3.0), (-5.0, -5.0)];
                    self.stroke_path(&path(&ring), line, rgb, alpha);
                    self.fill_poly(&[pt(0.0, -8.5), pt(5.0, -5.0), pt(0.0, -1.5)], rgb, alpha);
                    if media.repeat == RepeatMode::One {
                        self.text_at(&utf16("1"), &fonts.side_text, rgb, alpha, pt(0.0, 3.6), Align::Center);
                    }
                }
                layout::Button::Back | layout::Button::Forward => {
                    let forward = button == layout::Button::Forward;
                    let side = if forward { 1.0 } else { -1.0 };
                    self.fill_poly(&[pt(side * 13.0, 0.0), pt(side * 7.5, -5.0), pt(side * 7.5, 5.0)], rgb, alpha);
                    self.text_at(&utf16("10"), &fonts.side_num, rgb, alpha, pt(-side * 5.0, 4.4), Align::Center);
                }
                _ => {
                    self.fill_poly(&[pt(-8.0, -3.0), pt(-4.0, -3.0), pt(1.0, -7.0), pt(1.0, 7.0), pt(-4.0, 3.0), pt(-8.0, 3.0)], rgb, alpha);
                    if media.muted {
                        self.stroke_path(&path(&[(4.0, -3.0), (9.0, 3.0)]), line, rgb, alpha);
                        self.stroke_path(&path(&[(9.0, -3.0), (4.0, 3.0)]), line, rgb, alpha);
                    } else {
                        let centre = (cx + 1.0, cy);
                        self.stroke_path(&self.arc_points(o, centre, 4.5, -50.0, 50.0), line, rgb, alpha);
                        self.stroke_path(&self.arc_points(o, centre, 8.0, -50.0, 50.0), line, rgb, alpha);
                    }
                }
            }
        }

        // System volume: a straight slider with a thumb, dimmed while muted.
        let v = layout::VOLUME;
        let level = media.volume.clamp(0.0, 1.0);
        let at = v.x0 + (v.x1 - v.x0) * level;
        let strength = if media.muted { 0.4 } else { 1.0 };
        let width = 3.4 * s;
        self.stroke_path(&[o.at(v.x0, v.y), o.at(v.x1, v.y)], width, TRACK, a);
        if level > 0.0 {
            self.stroke_path(&[o.at(v.x0, v.y), o.at(at, v.y)], width, accent, a * strength);
        }
        self.fill_round(o.at(at - 2.0, v.y - 8.0), (4.0 * s, 16.0 * s), 2.0 * s, accent, a * strength);
        self.clear_pose();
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
                let city = self.cached_fit(0, &w.city, &fonts.label, c.w - 28.0, o.scale);
                self.text_at(&city, &fonts.label, white, a, o.at(left, c.y + 112.0), Align::Left);
                let range = utf16(&format!("H {}\u{b0}   L {}\u{b0}", w.high, w.low));
                self.text_at(&range, &fonts.side_num, muted, a, o.at(left, c.y + 131.0), Align::Left);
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
        self.text_at(&up, &fonts.label, muted, a, o.at(left, c.y + 131.0), Align::Left);
        self.clear_pose();
    }
}
