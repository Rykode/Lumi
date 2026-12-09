use super::*;
use crate::dashboard::Glance;

impl Gfx {
    /// The glance under the player: what is open, or what was open while it fades out.
    /// `a` is how visible the glance's first row is; `full` is the same for the whole card, which
    /// differs only when the volume glance's list is opening or closing.
    pub(super) fn glance_panel(&self, scene: &Scene, o: Origin, a: f32, full: f32, pose: Pose) {
        match scene.island.glance.unwrap_or(scene.island.last_glance) {
            Glance::Music => self.volume_glance(scene, o, a, full, pose),
            Glance::Clock => self.clock_glance(scene, o, a, pose),
            Glance::Weather => self.weather_glance(scene, o, a, pose),
            Glance::System => self.system_glance(scene, o, a, pose),
        }
    }

    /// The music app's volume with an arrow that opens every audio source's volume under it.
    fn volume_glance(&self, scene: &Scene, o: Origin, a: f32, full: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let (media, look, fonts) = (scene.media, &self.look, &self.fonts);
        let c = scene.island.glance_card(Glance::Music);
        // The first row's own background, then the taller one (which fades in as the body grows).
        self.begin_card(&Glance::Music.card(), o, a, pose);
        let m = self.begin_card(&c, o, full.min(a), pose);
        let (white, accent) = (look.hour, look.accent);
        let s = o.scale;
        let app = media.app_source.and_then(|i| media.sources.get(i));
        let usable = if app.is_some() { 1.0 } else { 0.35 };

        // The music app: a speaker that shows how loud it is, the slider, and the number.
        let v = layout::volume();
        let (level, silent) = app.map_or((0.0, false), |s| (s.volume.clamp(0.0, 1.0), s.muted));
        self.speaker(o, (c.x + 30.0, v.y), level, silent, a * usable);
        self.volume_line(o, v, level, silent, a * usable, scene.motion.bubbles.scale(layout::Target::Volume));
        let percent = match app {
            None => "No audio".to_string(),
            Some(_) if silent => "Muted".to_string(),
            Some(_) => format!("{}%", (level * 100.0).round() as u32),
        };
        let font = if app.is_some() { &fonts.side_num } else { &fonts.label };
        self.text_at(&utf16(&percent), font, white, a * usable.max(0.6), o.at(c.x + c.w - 96.0, v.y + 4.4), Align::Right);

        // The arrow points down while the list is closed and up while it is open.
        let (ax, ay, r) = layout::arrow();
        let swell = scene.motion.bubbles.scale(layout::Target::Arrow);
        self.set_matrix(then(pose_matrix(o.at(ax, ay), Pose { scale: swell, dy: 0.0 }), m));
        self.fill_round(o.at(ax - r + 1.0, ay - r + 1.0), (2.0 * (r - 1.0) * s, 2.0 * (r - 1.0) * s), (r - 1.0) * s, self.look.track, a * 0.55);
        let chevron = if scene.island.sources_open { icons_data::CARET_UP } else { icons_data::CARET_DOWN };
        self.glyph(chevron, o.at(ax, ay), 16.0 * s, Ink::new((0.85, 0.89, 0.97), a));
        self.set_matrix(m);

        // Every source of sound: the system, then each app, with the music app highlighted.
        if !scene.island.sources_open {
            self.clear_pose();
            return;
        }
        let a = full;
        for (i, source) in media.sources.iter().take(layout::MAX_SOURCES).enumerate() {
            let slider = layout::source_slider(i);
            let name = self.fit_text(&source.name, &fonts.label, 100.0, s);
            let rgb = if media.app_source == Some(i) { accent } else { white };
            let strength = if source.active || source.master { 1.0 } else { 0.7 };
            self.text_at(&name, &fonts.label, rgb, a * strength, o.at(c.x + 22.0, slider.y + 4.2), Align::Left);
            let thumb = scene.motion.bubbles.scale(layout::Target::Source(i));
            self.volume_line(o, slider, source.volume.clamp(0.0, 1.0), source.muted, a * strength, thumb);
            let text = if source.muted { "Muted".to_string() } else { format!("{}%", (source.volume * 100.0).round() as u32) };
            self.text_at(&utf16(&text), &fonts.side_num, white, a * strength, o.at(c.x + c.w - 96.0, slider.y + 4.4), Align::Right);
        }
        self.clear_pose();
    }

    /// A straight slider: the track, the filled part and a thumb (`thumb` is its size factor).
    fn volume_line(&self, o: Origin, slider: layout::Slider, level: f32, silent: bool, alpha: f32, thumb: f32) {
        let s = o.scale;
        let quiet = if silent { 0.4 } else { 1.0 };
        let at = slider.x0 + (slider.x1 - slider.x0) * level;
        // A thick track that parts around a tall pill handle: filled to its left, empty to its right.
        let (height, gap) = (10.0 * s, 5.0 * s * thumb);
        let top = o.at(0.0, slider.y).1 - height / 2.0;
        let left_x = o.at(slider.x0, slider.y).0;
        let at_x = o.at(at, slider.y).0;
        let right_x = o.at(slider.x1, slider.y).0;
        if at_x - gap > left_x {
            self.round_rect_radii((left_x, top), (at_x - gap - left_x, height), [height / 2.0, 2.0 * s, 2.0 * s, height / 2.0], self.look.accent, alpha * quiet);
        }
        if right_x > at_x + gap {
            self.round_rect_radii((at_x + gap, top), (right_x - at_x - gap, height), [2.0 * s, height / 2.0, height / 2.0, 2.0 * s], self.look.track, alpha);
        }
        self.fill_round((at_x - 2.0 * s * thumb, o.at(0.0, slider.y).1 - 13.0 * s * thumb), (4.0 * s * thumb, 26.0 * s * thumb), 2.0 * s * thumb, self.look.accent, alpha * quiet);
    }

    /// A speaker icon: more waves the louder it is, a cross when silent.
    fn speaker(&self, o: Origin, (cx, cy): (f32, f32), level: f32, silent: bool, alpha: f32) {
        let icon = match level {
            _ if silent || level <= 0.0 => icons_data::SPEAKER_X,
            l if l < 0.5 => icons_data::SPEAKER_LOW,
            _ => icons_data::SPEAKER_HIGH,
        };
        self.glyph(icon, o.at(cx, cy), 20.0 * o.scale, Ink::new((0.85, 0.89, 0.97), alpha * if silent { 0.6 } else { 1.0 }));
    }

    /// The time here and in UTC, the date, and the sun's path across the day as a wave with the
    /// sunrise and sunset marked.
    fn clock_glance(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = Glance::Clock.card();
        self.begin_card(&c, o, a, pose);
        let (clock, look, fonts) = (scene.clock, &self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let s = o.scale;

        let left = c.x + 26.0;
        self.text_at(&utf16("Local"), &fonts.label, muted, a, o.at(left, c.y + 30.0), Align::Left);
        self.text_at(&clock.time, &fonts.temp, white, a, o.at(left, c.y + 66.0), Align::Left);
        let utc_x = c.x + 196.0;
        self.text_at(&utf16("UTC"), &fonts.label, muted, a, o.at(utc_x, c.y + 30.0), Align::Left);
        self.text_at(&clock.utc, &fonts.temp, accent, a, o.at(utc_x, c.y + 66.0), Align::Left);
        let right = c.x + c.w - 26.0;
        self.text_at(&clock.date, &fonts.date, white, a, o.at(right, c.y + 30.0), Align::Right);
        self.text_at(&utf16(&format!("Week {}", clock.week)), &fonts.label, muted, a, o.at(right, c.y + 52.0), Align::Right);

        let Report::Ready(w) = scene.report else {
            self.text_at(&utf16("Set a city to see sunrise and sunset"), &fonts.label, muted, a, o.at(c.x + c.w / 2.0, c.y + 140.0), Align::Center);
            self.clear_pose();
            return;
        };
        let (Some(rise), Some(set)) = (w.sunrise, w.sunset) else {
            self.text_at(&utf16("No sunrise or sunset today"), &fonts.label, muted, a, o.at(c.x + c.w / 2.0, c.y + 140.0), Align::Center);
            self.clear_pose();
            return;
        };

        // The day runs left to right, midnight to midnight, on a wave that crosses the horizon at sunrise and sunset.
        let (x0, x1, horizon, height) = (c.x + 26.0, c.x + c.w - 26.0, c.y + 130.0, 34.0);
        let at_minute = |t: f32| x0 + (x1 - x0) * t / 1440.0;
        let point = |t: f32| (at_minute(t), horizon - height * crate::weather::sun_height(t, rise as f32, set as f32));
        let px = |points: Vec<(f32, f32)>| -> Vec<(f32, f32)> { points.into_iter().map(|(x, y)| o.at(x, y)).collect() };
        let (rise, set) = (rise as f32, set as f32);
        let line = 2.6 * s;

        self.stroke_path(&px(vec![(x0, horizon), (x1, horizon)]), 1.0 * s, look.track, a * 0.8);
        let night: Vec<_> = (0..=96).map(|i| point(1440.0 * i as f32 / 96.0)).collect();
        self.stroke_path(&px(night), line, muted, a * 0.45);
        let day: Vec<_> = (0..=48).map(|i| point(rise + (set - rise) * i as f32 / 48.0)).collect();
        self.stroke_path(&px(day), line, accent, a);

        for t in [rise, set] {
            self.disc(o.at(at_minute(t), horizon), 3.2 * s, accent, a);
        }
        let now = w.city_minutes() as f32;
        let (sx, sy) = point(now);
        let up = now >= rise && now <= set;
        self.disc(o.at(sx, sy), 11.0 * s, if up { accent } else { muted }, a * 0.22);
        self.disc(o.at(sx, sy), 5.5 * s, if up { accent } else { muted }, a);

        self.text_at(&utf16(&w.city), &fonts.label, muted, a * 0.9, o.at(x0, c.y + 94.0), Align::Left);
        let daylight = (set - rise) as u32;
        self.text_at(&utf16(&format!("Daylight {}h {:02}m", daylight / 60, daylight % 60)), &fonts.label, muted, a * 0.9, o.at(x1, c.y + 94.0), Align::Right);

        for (name, t) in [("Sunrise", rise), ("Sunset", set)] {
            let centre = at_minute(t).clamp(c.x + 56.0, c.x + c.w - 56.0);
            self.text_at(&utf16(name), &fonts.label, muted, a, o.at(centre, c.y + 172.0), Align::Center);
            self.text_at(&utf16(&crate::clock::minutes_label(t as u32)), &fonts.side_text, white, a, o.at(centre, c.y + 192.0), Align::Center);
        }
        self.clear_pose();
    }

    /// The current hour and the next seven.
    fn weather_glance(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = Glance::Weather.card();
        self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let s = o.scale;

        let Report::Ready(w) = scene.report else {
            let message = match scene.report {
                Report::Loading => "Loading the forecast\u{2026}",
                Report::Offline => "Weather offline",
                _ => "Set a city to see the forecast",
            };
            self.text_at(&utf16(message), &fonts.date, muted, a, o.at(c.x + c.w / 2.0, c.y + 48.0), Align::Center);
            self.clear_pose();
            return;
        };
        let cell = (c.w - 24.0) / 8.0;
        for (i, hour) in w.upcoming().iter().enumerate() {
            let x = c.x + 12.0 + cell * (i as f32 + 0.5);
            let label_rgb = if i == 0 { accent } else { muted };
            let label = if i == 0 { "Now" } else { hour.label.as_str() };
            self.text_at(&utf16(label), &fonts.side_text, label_rgb, a, o.at(x, c.y + 20.0), Align::Center);
            self.draw_icon(weather::kind(hour.code), hour.is_day, o.at(x, c.y + 43.0), 26.0 * s, a);
            self.text_at(&utf16(&format!("{}\u{b0}", crate::settings::temp(hour.temp))), &fonts.side_num, white, a, o.at(x, c.y + 74.0), Align::Center);
        }

        // The details of the moment, six to a grid.
        let none = || "\u{2013}".to_string();
        let wind = match (w.wind_kmh, w.wind_from) {
            (Some(kmh), Some(from)) => {
                let (speed, unit) = crate::settings::wind(kmh);
                format!("{speed} {unit} {}", weather::compass(from))
            }
            _ => none(),
        };
        let stats = [
            ("Feels like", format!("{}\u{b0}", crate::settings::temp(w.feels))),
            ("Humidity", w.humidity.map_or_else(none, |h| format!("{h}%"))),
            ("Wind", wind),
            ("Chance of rain", w.rain_chance.map_or_else(none, |r| format!("{r}%"))),
            ("UV index", w.uv.map_or_else(none, |u| format!("{} {}", u.round() as u32, weather::uv_label(u)))),
            ("Pressure", w.pressure.map_or_else(none, |p| format!("{p} hPa"))),
        ];
        let divider = o.at(c.x + 16.0, c.y + 92.0);
        self.fill_round(divider, ((c.w - 32.0) * s, 1.0 * s), 0.5 * s, look.track, a * 0.8);
        let column = (c.w - 32.0) / 3.0;
        for (i, (name, value)) in stats.iter().enumerate() {
            let (col, row) = ((i % 3) as f32, (i / 3) as f32);
            let x = c.x + 16.0 + column * col;
            let top = c.y + 108.0 + 40.0 * row;
            self.text_at(&utf16(name), &fonts.label, muted, a, o.at(x, top), Align::Left);
            self.text_at(&utf16(value), &fonts.date, white, a, o.at(x, top + 21.0), Align::Left);
        }
        self.clear_pose();
    }

    /// Network speed on the left, the fixed drives on the right.
    fn system_glance(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = Glance::System.card();
        self.begin_card(&c, o, a, pose);
        let (look, fonts, stats) = (&self.look, &self.fonts, scene.stats);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let s = o.scale;
        let rows = [c.y + 40.0, c.y + 58.0, c.y + 76.0];

        let left = c.x + 16.0;
        let left_end = left + 196.0;
        self.text_at(&utf16("Network"), &fonts.side_text, muted, a, o.at(left, c.y + 20.0), Align::Left);
        let net = [
            ("Down", layout::speed_text(stats.net_down)),
            ("Up", layout::speed_text(stats.net_up)),
            ("Link", if stats.link_bps > 0 { layout::link_text(stats.link_bps) } else { "Offline".into() }),
        ];
        for ((name, value), base) in net.iter().zip(rows) {
            self.text_at(&utf16(name), &fonts.label, muted, a, o.at(left, base), Align::Left);
            self.text_at(&utf16(value), &fonts.side_num, white, a, o.at(left_end, base), Align::Right);
        }

        let right = c.x + 262.0;
        let right_end = c.x + c.w - 16.0;
        let more = stats.drives.len().saturating_sub(3);
        let title = if more > 0 { format!("Drives (+{more} more)") } else { "Drives".to_string() };
        self.text_at(&utf16(&title), &fonts.side_text, muted, a, o.at(right, c.y + 20.0), Align::Left);
        for (drive, base) in stats.drives.iter().take(3).zip(rows) {
            self.text_at(&utf16(&format!("{}:", drive.letter)), &fonts.label, muted, a, o.at(right, base), Align::Left);
            let bar = (84.0 * s, 4.0 * s);
            let origin = o.at(right + 22.0, base - 5.0);
            self.fill_round(origin, bar, bar.1 / 2.0, self.look.track, a);
            self.fill_round(origin, ((bar.0 * drive.used()).max(bar.1), bar.1), bar.1 / 2.0, accent, a);
            let free = utf16(&format!("{} free", layout::size_text(drive.free)));
            self.text_at(&free, &fonts.side_num, white, a, o.at(right_end, base), Align::Right);
        }
        self.clear_pose();
    }
}
