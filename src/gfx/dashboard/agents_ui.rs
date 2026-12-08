use super::*;
use crate::agents::{Row, State, format_tokens};

const OK_DOT: (f32, f32, f32) = (0.35, 0.85, 0.45);
const BAD_DOT: (f32, f32, f32) = (1.0, 0.45, 0.5);
const WARN: (f32, f32, f32) = (1.0, 0.72, 0.3);

impl Gfx {
    /// The Agents page: one widget per AI tool, like the clock or the weather, sliding sideways
    /// as the wheel or a click moves on to the next.
    pub(super) fn agents_page(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let tools = scene.agents.map(|s| s.visible()).unwrap_or_default();
        if tools.is_empty() {
            let c = layout::CLIP_CARD;
            self.begin_card(&c, o, a, pose);
            let middle = c.x + c.w / 2.0;
            let (first, second) = if scene.agents.is_none() { ("Reading usage\u{2026}", "") } else { ("No AI tools found", "Choose which to watch in Settings") };
            self.text_at(&utf16(first), &self.fonts.date, self.look.hour, a, o.at(middle, c.y + 100.0), Align::Center);
            self.text_at(&utf16(second), &self.fonts.label, self.look.suffix, a, o.at(middle, c.y + 122.0), Align::Center);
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
                let here = Origin { mid: o.mid + (i as f32 - at) * layout::SLIDE, ..o };
                self.agent_widget(scene, row, (i, tools.len()), here, a, pose);
            }
        }
        if sliding {
            unsafe { self.ctx.PopAxisAlignedClip() };
        }
    }

    /// One tool: today's tokens large, the last five hours and the week beside it, the plan's
    /// limits, and a bar for each of the last seven days.
    fn agent_widget(&self, scene: &Scene, row: &Row, (index, count): (usize, usize), o: Origin, a: f32, pose: Pose) {
        let c = layout::CLIP_CARD;
        let swell = scene.motion.bubbles.scale(layout::Target::AgentCard);
        let pose = Pose { scale: (pose.scale * swell).max(0.2), ..pose };
        self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        let u = &row.usage;
        let left = c.x + 16.0;

        let dot = match &row.state {
            State::Ready if u.active(now) => OK_DOT,
            State::Failed(_) => BAD_DOT,
            _ => muted,
        };
        self.disc(o.at(left + 4.0, c.y + 23.0), 4.0 * o.scale, dot, a);
        self.text_at(&utf16(row.provider.name()), &fonts.greeting, muted, a, o.at(left + 16.0, c.y + 27.0), Align::Left);

        // Which tool this is of how many.
        if count > 1 {
            for k in 0..count {
                let x = c.x + c.w - 16.0 - 4.0 - 12.0 * (count - 1 - k) as f32;
                let (rgb, alpha) = if k == index { (white, a) } else { (muted, a * 0.4) };
                self.disc(o.at(x, c.y + 23.0), 3.0 * o.scale, rgb, alpha);
            }
        }

        match &row.state {
            State::Ready => {}
            State::Unsupported => {
                self.text_at(&utf16("No usage Lumi can read"), &fonts.date, white, a, o.at(left, c.y + 100.0), Align::Left);
                self.text_at(&utf16("This tool keeps no usage on disk"), &fonts.label, muted, a, o.at(left, c.y + 122.0), Align::Left);
                self.clear_pose();
                return;
            }
            State::Failed(e) => {
                self.text_at(&utf16("Could not read its usage"), &fonts.date, white, a, o.at(left, c.y + 100.0), Align::Left);
                let fitted = self.fit_text(e, &fonts.label, c.w - 32.0, o.scale);
                self.text_at(&fitted, &fonts.label, muted, a, o.at(left, c.y + 122.0), Align::Left);
                self.clear_pose();
                return;
            }
            State::Missing => {}
        }

        // The figure that matters, then what else it used.
        self.text_at(&utf16(&format_tokens(u.today.tokens())), &fonts.temp, white, a, o.at(left, c.y + 78.0), Align::Left);
        self.text_at(&utf16("tokens today"), &fonts.label, muted, a, o.at(left, c.y + 98.0), Align::Left);
        let mut cost = String::new();
        if u.week.cost > 0.0 {
            cost = format!("   ${:.2} this week", u.week.cost);
        }
        let side = format!("{} in 5 h   {} in 7 days{cost}", format_tokens(u.last_5h.tokens()), format_tokens(u.week.tokens()));
        self.text_at(&utf16(&side), &fonts.label, muted, a, o.at(left, c.y + 116.0), Align::Left);

        // The plan's limits, when asked for.
        let col = c.x + 260.0;
        match &row.limits {
            Some(Ok(l)) => {
                let level = |used: f32| if used >= 90.0 { BAD_DOT } else if used >= 70.0 { WARN } else { accent };
                let mut y = c.y + 48.0;
                for (label, w) in [("5 h limit", l.five_hour), ("Week limit", l.week)] {
                    let Some(w) = w else { continue };
                    self.text_at(&utf16(label), &fonts.label, muted, a, o.at(col, y), Align::Left);
                    self.text_at(&utf16(&format!("{:.0}%", w.used)), &fonts.side_num, white, a, o.at(c.x + c.w - 16.0, y), Align::Right);
                    let width = c.x + c.w - 16.0 - col;
                    self.fill_round(o.at(col, y + 8.0), (width * o.scale, 4.0 * o.scale), 2.0 * o.scale, look.track, a);
                    self.fill_round(o.at(col, y + 8.0), ((width * (w.used / 100.0).clamp(0.0, 1.0)).max(4.0) * o.scale, 4.0 * o.scale), 2.0 * o.scale, level(w.used), a);
                    y += 34.0;
                }
                if let Some(at) = l.five_hour.and_then(|w| w.resets_at_ms).filter(|&t| t > now) {
                    let mins = (at - now) / 60_000;
                    let text = if mins >= 60 { format!("resets in {}h {}m", mins / 60, mins % 60) } else { format!("resets in {mins}m") };
                    self.text_at(&utf16(&text), &fonts.label, muted, a, o.at(col, y + 4.0), Align::Left);
                }
            }
            Some(Err(e)) => {
                let fitted = self.fit_text(e, &fonts.label, c.x + c.w - 16.0 - col, o.scale);
                self.text_at(&fitted, &fonts.label, BAD_DOT, a, o.at(col, c.y + 56.0), Align::Left);
            }
            None => {}
        }

        // Seven days, today on the right, each with its weekday.
        let top = u.days.iter().copied().max().unwrap_or(0);
        let (base, tall, pitch) = (c.y + c.h - 30.0, 44.0, (c.w - 32.0) / 7.0);
        for (d, &tokens) in u.days.iter().enumerate() {
            let x = left + pitch * d as f32;
            let bar = pitch - 8.0;
            let h = if top == 0 { 2.0 } else { (tall * tokens as f32 / top as f32).max(2.0) };
            let (rgb, alpha) = if d == 6 { (accent, a) } else { (muted, a * 0.45) };
            self.fill_round(o.at(x, base - h), (bar * o.scale, h * o.scale), 3.0 * o.scale * look.corner, rgb, alpha);
            let weekday = (scene.clock.weekday + 7 * 7 - (6 - d)) % 7;
            let initial = scene.clock.initials.get(weekday).map_or("", String::as_str);
            self.text_at(&utf16(initial), &fonts.label, muted, a * if d == 6 { 1.0 } else { 0.6 }, o.at(x + bar / 2.0, base + 16.0), Align::Center);
        }
        self.clear_pose();
    }
}
