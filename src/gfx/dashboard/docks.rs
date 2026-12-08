use super::*;
use crate::dashboard::Dock;

impl Gfx {
    /// The dock under the player: what is open, or what was open while it fades out.
    pub(super) fn dock_panel(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        match scene.island.dock.unwrap_or(scene.island.last_dock) {
            Dock::Music => self.volume_dock(scene, o, a, pose),
            Dock::Clock => self.clock_dock(scene, o, a, pose),
            Dock::Weather => self.weather_dock(scene, o, a, pose),
            Dock::System => self.system_dock(scene, o, a, pose),
        }
    }

    fn volume_dock(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = Dock::Music.card();
        self.begin_card(&c, o, a, pose);
        let (media, look, fonts) = (scene.media, &self.look, &self.fonts);
        let (white, accent) = (look.hour, look.accent);
        let s = o.scale;
        let v = layout::VOLUME;
        let level = media.volume.clamp(0.0, 1.0);
        let quiet = if media.muted { 0.4 } else { 1.0 };

        // A speaker that shows how loud it is (nothing to click: the slider does the work).
        let (cx, cy) = (c.x + 30.0, v.y);
        let rgb = (0.85, 0.89, 0.97);
        let line = 1.8 * s;
        let pt = |dx: f32, dy: f32| o.at(cx + dx, cy + dy);
        self.fill_poly(&[pt(-8.0, -3.0), pt(-4.0, -3.0), pt(1.0, -7.0), pt(1.0, 7.0), pt(-4.0, 3.0), pt(-8.0, 3.0)], rgb, a * quiet);
        if media.muted || level == 0.0 {
            self.stroke_path(&[pt(4.0, -3.0), pt(9.0, 3.0)], line, rgb, a);
            self.stroke_path(&[pt(9.0, -3.0), pt(4.0, 3.0)], line, rgb, a);
        } else {
            self.stroke_path(&self.arc_points(o, (cx + 1.0, cy), 4.5, -50.0, 50.0), line, rgb, a);
            if level > 0.5 {
                self.stroke_path(&self.arc_points(o, (cx + 1.0, cy), 8.0, -50.0, 50.0), line, rgb, a);
            }
        }

        let at = v.x0 + (v.x1 - v.x0) * level;
        let width = 3.4 * s;
        self.stroke_path(&[o.at(v.x0, v.y), o.at(v.x1, v.y)], width, TRACK, a);
        if level > 0.0 {
            self.stroke_path(&[o.at(v.x0, v.y), o.at(at, v.y)], width, accent, a * quiet);
        }
        self.fill_round(o.at(at - 2.0, v.y - 8.0), (4.0 * s, 16.0 * s), 2.0 * s, accent, a * quiet);

        let percent = if media.muted { "Muted".to_string() } else { format!("{}%", (level * 100.0).round() as u32) };
        self.text_at(&utf16(&percent), &fonts.side_num, white, a, o.at(c.x + c.w - 24.0, v.y + 4.4), Align::Right);
        self.clear_pose();
    }

    /// The month as one ribbon of days, with today in a circle.
    fn clock_dock(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = Dock::Clock.card();
        self.begin_card(&c, o, a, pose);
        let (clock, look, fonts) = (scene.clock, &self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let s = o.scale;

        self.text_at(&clock.month_label, &fonts.greeting, muted, a, o.at(c.x + 16.0, c.y + 20.0), Align::Left);
        let in_year = if crate::clock::days_in_month(clock.year, 2) == 29 { 366 } else { 365 };
        let day_of_year = (1..clock.month).map(|m| crate::clock::days_in_month(clock.year, m)).sum::<u32>() + clock.day_of_month;
        let counted = utf16(&format!("Day {day_of_year} of {in_year}"));
        self.text_at(&counted, &fonts.label, muted, a, o.at(c.x + c.w - 16.0, c.y + 20.0), Align::Right);

        let days = crate::clock::days_in_month(clock.year, clock.month);
        let cell = (c.w - 32.0) / 31.0;
        for day in 1..=days {
            let x = c.x + 16.0 + cell * (day as f32 - 0.5);
            let weekday = crate::clock::weekday_monday0(clock.year, clock.month, day);
            let today = day == clock.day_of_month;
            if today {
                self.fill_round(o.at(x - cell / 2.0, c.y + 27.0), (cell * s, 29.0 * s), cell / 2.0 * s, accent, a * 0.22);
            }
            // Earlier days and weekends recede a little.
            let strength = if today { 1.0 } else if day < clock.day_of_month { 0.55 } else if weekday >= 5 { 0.75 } else { 0.95 };
            let rgb = if today { white } else { muted };
            let initial = clock.initials.get(weekday).map(String::as_str).unwrap_or("");
            self.text_at(&utf16(initial), &fonts.side_text, rgb, a * strength * 0.8, o.at(x, c.y + 38.0), Align::Center);
            self.text_at(&utf16(&day.to_string()), &fonts.side_text, rgb, a * strength, o.at(x, c.y + 53.0), Align::Center);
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
            self.text_at(&utf16("Set a city to see the forecast"), &fonts.date, muted, a, o.at(c.x + c.w / 2.0, c.y + 48.0), Align::Center);
            self.clear_pose();
            return;
        };
        let cell = (c.w - 24.0) / 8.0;
        for (i, hour) in w.hours.iter().enumerate().take(8) {
            let x = c.x + 12.0 + cell * (i as f32 + 0.5);
            let label_rgb = if i == 0 { accent } else { muted };
            self.text_at(&utf16(&hour.label), &fonts.side_text, label_rgb, a, o.at(x, c.y + 20.0), Align::Center);
            self.draw_icon(weather::kind(hour.code), hour.is_day, o.at(x, c.y + 43.0), 26.0 * s, a);
            self.text_at(&utf16(&format!("{}\u{b0}", hour.temp)), &fonts.side_num, white, a, o.at(x, c.y + 74.0), Align::Center);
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
        self.text_at(&utf16("Drives"), &fonts.side_text, muted, a, o.at(right, c.y + 20.0), Align::Left);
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
