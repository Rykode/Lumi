use super::*;
use crate::dashboard::Dock;

impl Gfx {
    /// The dock under the player: what is open, or what was open while it fades out.
    /// `a` is how visible the dock's first row is; `full` is the same for the whole card, which
    /// differs only when the volume dock's list is opening or closing.
    pub(super) fn dock_panel(&self, scene: &Scene, o: Origin, a: f32, full: f32, pose: Pose) {
        match scene.island.dock.unwrap_or(scene.island.last_dock) {
            Dock::Music => self.volume_dock(scene, o, a, full, pose),
            Dock::Clock => self.clock_dock(scene, o, a, pose),
            Dock::Weather => self.weather_dock(scene, o, a, pose),
            Dock::System => self.system_dock(scene, o, a, pose),
        }
    }

    /// The music app's volume with an arrow that opens every audio source's volume under it.
    fn volume_dock(&self, scene: &Scene, o: Origin, a: f32, full: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let (media, look, fonts) = (scene.media, &self.look, &self.fonts);
        let c = scene.island.dock_card(Dock::Music);
        // The first row's own background, then the taller one (which fades in as the body grows).
        self.begin_card(&Dock::Music.card(), o, a, pose);
        let m = self.begin_card(&c, o, full.min(a), pose);
        let (white, accent) = (look.hour, look.accent);
        let s = o.scale;
        let app = media.app_source.and_then(|i| media.sources.get(i));
        let usable = if app.is_some() { 1.0 } else { 0.35 };

        // The music app: a speaker that shows how loud it is, the slider, and the number.
        let v = layout::VOLUME;
        let (level, silent) = app.map_or((0.0, false), |s| (s.volume.clamp(0.0, 1.0), s.muted));
        self.speaker(o, (c.x + 30.0, v.y), level, silent, a * usable);
        self.volume_line(o, v, level, silent, a * usable, scene.motion.bubbles.scale(layout::Target::Volume));
        let percent = match app {
            None => "No audio".to_string(),
            Some(_) if silent => "Muted".to_string(),
            Some(_) => format!("{}%", (level * 100.0).round() as u32),
        };
        let font = if app.is_some() { &fonts.side_num } else { &fonts.label };
        self.text_at(&utf16(&percent), font, white, a * usable.max(0.6), o.at(c.x + 400.0, v.y + 4.4), Align::Right);

        // The arrow points down while the list is closed and up while it is open.
        let (ax, ay, r) = layout::ARROW;
        let swell = scene.motion.bubbles.scale(layout::Target::Arrow);
        self.set_matrix(then(pose_matrix(o.at(ax, ay), Pose { scale: swell, dy: 0.0 }), m));
        self.fill_round(o.at(ax - r + 1.0, ay - r + 1.0), (2.0 * (r - 1.0) * s, 2.0 * (r - 1.0) * s), (r - 1.0) * s, TRACK, a * 0.55);
        let tip = if scene.island.sources_open { -2.5 } else { 2.5 };
        let chevron = [o.at(ax - 5.0, ay - tip * 0.8), o.at(ax, ay + tip * 0.8), o.at(ax + 5.0, ay - tip * 0.8)];
        self.stroke_path(&chevron, 1.8 * s, (0.85, 0.89, 0.97), a);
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
            self.text_at(&utf16(&text), &fonts.side_num, white, a * strength, o.at(c.x + 400.0, slider.y + 4.4), Align::Right);
        }
        self.clear_pose();
    }

    /// A straight slider: the track, the filled part and a thumb (`thumb` is its size factor).
    fn volume_line(&self, o: Origin, slider: layout::Slider, level: f32, silent: bool, alpha: f32, thumb: f32) {
        let s = o.scale;
        let quiet = if silent { 0.4 } else { 1.0 };
        let at = slider.x0 + (slider.x1 - slider.x0) * level;
        let width = 3.4 * s;
        self.stroke_path(&[o.at(slider.x0, slider.y), o.at(slider.x1, slider.y)], width, TRACK, alpha);
        if level > 0.0 {
            self.stroke_path(&[o.at(slider.x0, slider.y), o.at(at, slider.y)], width, self.look.accent, alpha * quiet);
        }
        self.fill_round(o.at(at - 2.0 * thumb, slider.y - 8.0 * thumb), (4.0 * s * thumb, 16.0 * s * thumb), 2.0 * s * thumb, self.look.accent, alpha * quiet);
    }

    /// A speaker icon: waves for how loud, a cross when silent.
    fn speaker(&self, o: Origin, (cx, cy): (f32, f32), level: f32, silent: bool, alpha: f32) {
        let rgb = (0.85, 0.89, 0.97);
        let line = 1.8 * o.scale;
        let pt = |dx: f32, dy: f32| o.at(cx + dx, cy + dy);
        self.fill_poly(&[pt(-8.0, -3.0), pt(-4.0, -3.0), pt(1.0, -7.0), pt(1.0, 7.0), pt(-4.0, 3.0), pt(-8.0, 3.0)], rgb, alpha * if silent { 0.4 } else { 1.0 });
        if silent || level == 0.0 {
            self.stroke_path(&[pt(4.0, -3.0), pt(9.0, 3.0)], line, rgb, alpha);
            self.stroke_path(&[pt(9.0, -3.0), pt(4.0, 3.0)], line, rgb, alpha);
        } else {
            self.stroke_path(&self.arc_points(o, (cx + 1.0, cy), 4.5, -50.0, 50.0), line, rgb, alpha);
            if level > 0.5 {
                self.stroke_path(&self.arc_points(o, (cx + 1.0, cy), 8.0, -50.0, 50.0), line, rgb, alpha);
            }
        }
    }

    /// The month as a calendar: its name and counts on the left, the Monday-first grid on the right.
    fn clock_dock(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = Dock::Clock.card();
        self.begin_card(&c, o, a, pose);
        let (clock, look, fonts) = (scene.clock, &self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let s = o.scale;

        // Left: the month in large type, the year, and where today sits in the year.
        let left = c.x + 26.0;
        self.text_at(&clock.month_name, &fonts.temp, white, a, o.at(left, c.y + 64.0), Align::Left);
        self.text_at(&utf16(&clock.year.to_string()), &fonts.date, accent, a, o.at(left, c.y + 90.0), Align::Left);
        let in_year = if crate::clock::days_in_month(clock.year, 2) == 29 { 366 } else { 365 };
        let day_of_year = (1..clock.month).map(|m| crate::clock::days_in_month(clock.year, m)).sum::<u32>() + clock.day_of_month;
        let days_left = crate::clock::days_in_month(clock.year, clock.month) - clock.day_of_month;
        let facts = [format!("Day {day_of_year} of {in_year}"), format!("Week {}", clock.week), format!("{days_left} days left this month")];
        for (text, base) in facts.iter().zip([c.y + 136.0, c.y + 158.0, c.y + 180.0]) {
            self.text_at(&utf16(text), &fonts.label, muted, a, o.at(left, base), Align::Left);
        }

        // Right: weekday letters, then six weeks with their ISO week number.
        let (cell, row, grid_x) = (36.0, 27.0, c.x + 204.0);
        let first_day = grid_x + 30.0;
        for (i, initial) in clock.initials.iter().enumerate().take(7) {
            let x = first_day + cell * (i as f32 + 0.5);
            self.text_at(&utf16(initial), &fonts.side_text, muted, a * 0.8, o.at(x, c.y + 30.0), Align::Center);
        }
        let grid = crate::clock::month_grid(clock.year, clock.month);
        for (r, week) in grid.chunks(7).enumerate() {
            let base = c.y + 58.0 + row * r as f32;
            let number = crate::clock::week_of_row(clock.year, clock.month, r);
            self.text_at(&utf16(&number.to_string()), &fonts.side_text, muted, a * 0.45, o.at(grid_x + 12.0, base), Align::Center);
            for (i, day) in week.iter().enumerate() {
                let x = first_day + cell * (i as f32 + 0.5);
                let today = day.in_month && day.day == clock.day_of_month;
                if today {
                    let size = 26.0 * s;
                    self.fill_round(o.at(x - 13.0, base - 18.5), (size, size), size / 2.0, accent, a * 0.28);
                }
                let (rgb, strength) = match (today, day.in_month, day.weekend) {
                    (true, _, _) => (white, 1.0),
                    (_, false, _) => (muted, 0.35),
                    (_, true, true) => (muted, 0.85),
                    _ => (white, 0.9),
                };
                self.text_at(&utf16(&day.day.to_string()), &fonts.label, rgb, a * strength, o.at(x, base), Align::Center);
            }
        }
        self.clear_pose();
    }

    /// The current hour and the next seven.
    fn weather_dock(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = Dock::Weather.card();
        self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let s = o.scale;

        let Report::Ready(w) = scene.report else {
            let message = match scene.report {
                Report::Loading => "Loading the forecast\u{2026}",
                Report::Offline => "The forecast is offline",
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
        self.clear_pose();
    }

    /// Network speed on the left, the fixed drives on the right.
    fn system_dock(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = Dock::System.card();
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
            self.fill_round(origin, bar, bar.1 / 2.0, TRACK, a);
            self.fill_round(origin, ((bar.0 * drive.used()).max(bar.1), bar.1), bar.1 / 2.0, accent, a);
            let free = utf16(&format!("{} free", layout::size_text(drive.free)));
            self.text_at(&free, &fonts.side_num, white, a, o.at(right_end, base), Align::Right);
        }
        self.clear_pose();
    }
}
