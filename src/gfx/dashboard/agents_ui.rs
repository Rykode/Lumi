use super::*;
use crate::agents::{Row, State, format_tokens};

const OK_DOT: (f32, f32, f32) = (0.38, 0.76, 0.50);
const BAD_DOT: (f32, f32, f32) = (0.90, 0.42, 0.45);
const WARN: (f32, f32, f32) = (0.90, 0.69, 0.34);

impl Gfx {
    /// The Agents page: one widget per AI tool, like the clock or the weather, sliding sideways
    /// as the wheel or a click moves on to the next.
    pub(super) fn agents_page(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let tools = scene.agents.map(|s| s.visible()).unwrap_or_default();
        if tools.is_empty() {
            let c = layout::clip_card();
            self.begin_card(&c, o, a, pose);
            let middle = c.x + c.w / 2.0;
            let (first, second) = if scene.agents.is_none() { ("Reading usage\u{2026}", "") } else { ("No AI tools found", "Choose which to watch in Settings") };
            self.text_at(&utf16(first), &self.fonts.date, ds::TEXT, a, o.at(middle, c.y + 100.0), Align::Center);
            self.text_at(&utf16(second), &self.fonts.label, ds::TEXT_2, a, o.at(middle, c.y + 122.0), Align::Center);
            self.clear_pose();
            return;
        }

        let at = scene.motion.agent.value.clamp(0.0, (tools.len() - 1) as f32);
        let sliding = (at - at.round()).abs() > 0.001;
        if sliding {
            // Keep the widgets inside the body while they slide past each other.
            let clip = D2D_RECT_F { left: (o.mid - 254.0) * o.scale, top: (o.top + layout::BAR) * o.scale, right: (o.mid + 254.0) * o.scale, bottom: (o.top + 240.0 + layout::BAR - 12.0) * o.scale };
            unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED) };
        }
        for (i, row) in tools.iter().enumerate() {
            if (at - i as f32).abs() < 0.999 {
                let here = Origin { mid: o.mid + (i as f32 - at) * layout::slide(), ..o };
                self.agent_widget(scene, row, (i, tools.len()), here, a, pose);
            }
        }
        if sliding {
            unsafe { self.ctx.PopAxisAlignedClip() };
        }
    }

    /// One tool: today's tokens large with the last five hours and the week beside it, the plan's
    /// limits as two rings, and a bar for each of the last seven days. Numbers, rings and bars
    /// grow in as the page arrives.
    fn agent_widget(&self, scene: &Scene, row: &Row, (index, count): (usize, usize), o: Origin, a: f32, pose: Pose) {
        let c = layout::clip_card();
        self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let accent = look.accent;
        let scale = o.scale;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        let u = &row.usage;
        let left = c.x + 16.0;
        // 0 while the page is off to the side, 1 once it has arrived.
        let arrive = (1.0 - (scene.motion.page.value - layout::Page::Agents.index() as f32).abs()).clamp(0.0, 1.0);
        let ease = |t: f32| 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3);
        let grow = ease(arrive);

        let dot = match &row.state {
            State::Ready if u.active(now) => OK_DOT,
            State::Failed(_) => BAD_DOT,
            _ => ds::TEXT_3,
        };
        self.disc(o.at(left + 3.0, c.y + 23.0), 3.0 * scale, dot, a);
        self.text_at(&utf16(row.provider.name()), &fonts.greeting, ds::TEXT, a, o.at(left + 14.0, c.y + 27.0), Align::Left);

        // Reload the plan's limits now; they are otherwise only read when the use has changed.
        if row.provider == crate::agents::Provider::ClaudeCode && row.limits.is_some() {
            let b = layout::agent_reload();
            let busy = crate::agents::fetching();
            // It turns a third of a turn as the pointer comes on it, and keeps turning while the limits are read.
            let at = o.at(b.x + b.w / 2.0, b.y + b.h / 2.0);
            if busy {
                self.glyph_turned(icons_data::REFRESH, at, 16.0 * scale, Ink::new(accent, a), super::super::spin());
            } else {
                self.tool_glyph(scene, layout::Target::Tool(layout::Tool::AgentReload), icons_data::REFRESH, at, 16.0 * scale, ds::TEXT_2, a, super::clipboard::IconMove::Turn(2.1));
            }
        }

        // Which tool this is of how many.
        let dots_w = if count > 1 { 12.0 * count as f32 + 4.0 } else { 0.0 };
        if count > 1 {
            for k in 0..count {
                let x = c.x + c.w - 16.0 - 4.0 - 12.0 * (count - 1 - k) as f32;
                let rgb = if k == index { ds::TEXT } else { ds::TEXT_3 };
                self.disc(o.at(x, c.y + 23.0), 2.0 * scale, rgb, a);
            }
        }
        if let Some(Ok(l)) = &row.limits
            && l.at_ms > 0
            && now - l.at_ms > 6 * 60_000
        {
            let text = format!("Limits updated {} ago", crate::clipboard::ago(((now - l.at_ms) / 1000) as u64));
            self.text_at(&utf16(&text), &fonts.side_text, ds::TEXT_3, a, o.at(c.x + c.w - 16.0 - dots_w - 8.0, c.y + 27.0), Align::Right);
        }

        match &row.state {
            State::Ready | State::Missing => {}
            State::Unsupported | State::Failed(_) => {
                let middle = c.x + c.w / 2.0;
                self.glyph(icons_data::ROBOT, o.at(middle, c.y + 88.0), 24.0 * scale, Ink::new(ds::TEXT_3, a));
                let (first, second) = match &row.state {
                    State::Failed(e) => ("Could not read its usage".to_string(), e.clone()),
                    _ => ("No usage to show".to_string(), "This tool keeps no usage on disk".to_string()),
                };
                self.text_at(&utf16(&first), &fonts.date, ds::TEXT, a, o.at(middle, c.y + 128.0), Align::Center);
                let fitted = self.fit_text(&second, &fonts.label, c.w - 48.0, scale);
                self.text_at(&fitted, &fonts.label, ds::TEXT_2, a, o.at(middle, c.y + 148.0), Align::Center);
                self.clear_pose();
                return;
            }
        }

        // The figure that matters, counting up as the page arrives.
        let tokens = (u.today.tokens() as f64 * f64::from(grow)) as u64;
        self.text_at(&utf16(&format_tokens(tokens)), &fonts.big.hour, ds::TEXT, a, o.at(left, c.y + 80.0), Align::Left);
        self.text_at(&utf16("tokens today"), &fonts.label, ds::TEXT_2, a, o.at(left, c.y + 100.0), Align::Left);

        // What else it used, as plain pairs.
        let mut x = left;
        let pairs = [(format_tokens(u.last_5h.tokens()), "last 5 h".to_string()), (format_tokens(u.week.tokens()), "7 days".to_string())];
        let cost = (u.week.cost > 0.0).then(|| (format!("${:.2}", u.week.cost), "this week".to_string()));
        for (value, name) in pairs.into_iter().chain(cost) {
            let (vw, nw) = (self.measure(&utf16(&value), &fonts.side_num) / scale, self.measure(&utf16(&name), &fonts.side_text) / scale);
            if x + vw + 6.0 + nw > c.x + 246.0 {
                break;
            }
            self.text_at(&utf16(&value), &fonts.side_num, ds::TEXT, a, o.at(x, c.y + 128.0), Align::Left);
            self.text_at(&utf16(&name), &fonts.side_text, ds::TEXT_2, a, o.at(x + vw + 6.0, c.y + 128.0), Align::Left);
            x += vw + 6.0 + nw + 16.0;
        }

        // The plan's limits as rings, or the busiest day and the daily average.
        let level = |used: f32| if used >= 90.0 { BAD_DOT } else if used >= 70.0 { WARN } else { accent };
        let mut rings = false;
        match &row.limits {
            Some(Ok(l)) if l.five_hour.is_some() || l.week.is_some() => {
                rings = true;
                for (k, (label, w)) in [("5-hour limit", l.five_hour), ("Weekly limit", l.week)].into_iter().enumerate() {
                    let Some(w) = w else { continue };
                    let cx = c.x + 316.0 + 108.0 * k as f32;
                    let cy = c.y + 66.0;
                    let used = w.used * grow;
                    self.ring((cx, cy), 27.0, 1.0, ds::HAIRLINE, a, o);
                    self.ring((cx, cy), 27.0, (used / 100.0).clamp(0.0, 1.0).max(0.012), level(w.used), a, o);
                    self.text_at(&utf16(&format!("{used:.0}%")), &fonts.idle.hour, ds::TEXT, a, o.at(cx, cy + 5.0), Align::Center);
                    self.text_at(&utf16(label), &fonts.side_text, ds::TEXT_2, a, o.at(cx, c.y + 114.0), Align::Center);
                    if let Some(at) = w.resets_at_ms.filter(|&t| t > now) {
                        let mins = (at - now) / 60_000;
                        let text = match mins {
                            0..60 => format!("Resets in {mins}m"),
                            60..1440 => format!("Resets in {}h {}m", mins / 60, mins % 60),
                            _ => format!("Resets in {}d {}h", mins / 1440, mins % 1440 / 60),
                        };
                        self.text_at(&utf16(&text), &fonts.side_text, ds::TEXT_3, a, o.at(cx, c.y + 130.0), Align::Center);
                    }
                }
            }
            Some(Err(e)) => {
                let width = c.x + c.w - 16.0 - (c.x + 262.0);
                self.disc(o.at(c.x + 265.0, c.y + 58.0), 3.0 * scale, BAD_DOT, a);
                let fitted = self.fit_text(e, &fonts.side_text, width - 16.0, scale);
                self.text_at(&fitted, &fonts.side_text, BAD_DOT, a, o.at(c.x + 276.0, c.y + 61.0), Align::Left);
            }
            _ => {}
        }
        if !rings {
            let peak = u.days.iter().copied().max().unwrap_or(0);
            let average = u.days.iter().sum::<u64>() / u.days.len().max(1) as u64;
            let top = if matches!(row.limits, Some(Err(_))) { 96.0 } else { 70.0 };
            for (k, (label, value)) in [("Busiest day", peak), ("Daily average", average)].into_iter().enumerate() {
                let x = c.x + 262.0 + 112.0 * k as f32;
                self.text_at(&utf16(label), &fonts.label, ds::TEXT_2, a, o.at(x, c.y + top), Align::Left);
                self.text_at(&utf16(&format_tokens((value as f64 * f64::from(grow)) as u64)), &fonts.idle.hour, ds::TEXT, a, o.at(x, c.y + top + 24.0), Align::Left);
            }
        }

        // Seven days, today on the right, each growing in turn, with today's figure on top.
        let top = u.days.iter().copied().max().unwrap_or(0);
        let (base, tall, pitch) = (c.y + c.h - 28.0, 36.0, (c.w - 32.0) / 7.0);
        // The bars take most of their column, with a gap of a few pixels between them.
        let bar = (pitch - 12.0).clamp(16.0, 56.0);
        for (d, &tokens) in u.days.iter().enumerate() {
            let middle = left + pitch * (d as f32 + 0.5);
            let full = if top == 0 { 2.0 } else { (tall * tokens as f32 / top as f32).max(2.0) };
            let h = 2.0 + (full - 2.0) * ease(arrive * 1.5 - 0.06 * d as f32);
            let today = d == 6;
            let (rgb, alpha) = if today { (accent, a) } else { (ds::TEXT_3, a * 0.6) };
            self.fill_round(o.at(middle - bar / 2.0, base - h), (bar * scale, h * scale), 4.0 * scale, rgb, alpha);
            let weekday = (scene.clock.weekday + 7 * 7 - (6 - d)) % 7;
            let initial = scene.clock.initials.get(weekday).map_or("", String::as_str);
            self.text_at(&utf16(initial), &fonts.label, if today { ds::TEXT } else { ds::TEXT_3 }, a, o.at(middle, base + 16.0), Align::Center);
            if today && tokens > 0 {
                self.text_at(&utf16(&format_tokens(tokens)), &fonts.side_num, accent, a * grow, o.at(middle, base - h - 6.0), Align::Center);
            }
        }
        self.clear_pose();
    }

    /// A ring of radius `r` around `centre`, drawn clockwise from the top for `fraction` of the way round.
    fn ring(&self, centre: (f32, f32), r: f32, fraction: f32, rgb: (f32, f32, f32), alpha: f32, o: Origin) {
        let steps = (72.0 * fraction).ceil().max(2.0) as usize;
        let points: Vec<(f32, f32)> = (0..=steps)
            .map(|i| {
                let angle = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * fraction.clamp(0.0, 1.0) * i as f32 / steps as f32;
                o.at(centre.0 + r * angle.cos(), centre.1 + r * angle.sin())
            })
            .collect();
        self.stroke_path(&points, 3.0 * o.scale, rgb, alpha);
    }
}
