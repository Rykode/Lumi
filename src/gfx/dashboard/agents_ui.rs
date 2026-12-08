use super::*;
use crate::agents::{Provider, Row, State, format_tokens};

const OK_DOT: (f32, f32, f32) = (0.35, 0.85, 0.45);
const BAD_DOT: (f32, f32, f32) = (1.0, 0.45, 0.5);

impl Gfx {
    /// The Agents page: one row per AI tool with what it has used and a week of days as small bars.
    pub(super) fn agents_page(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::CLIP_CARD;
        self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let middle = c.x + c.w / 2.0;
        self.text_at(&utf16("AI usage"), &fonts.greeting, muted, a, o.at(c.x + 18.0, c.y + 27.0), Align::Left);

        let rows: Vec<&Row> = scene.agents.map(|s| s.rows.iter().filter(|r| r.state != State::Missing).collect()).unwrap_or_default();
        if rows.is_empty() {
            let (first, second) = if scene.agents.is_none() {
                ("Reading usage\u{2026}", "")
            } else {
                ("No AI tools found", "Choose which to watch in Settings")
            };
            self.text_at(&utf16(first), &fonts.date, white, a, o.at(middle, c.y + 112.0), Align::Center);
            self.text_at(&utf16(second), &fonts.label, muted, a, o.at(middle, c.y + 134.0), Align::Center);
            self.clear_pose();
            return;
        }

        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        for (i, row) in rows.iter().take(4).enumerate() {
            let y = c.y + 40.0 + 42.0 * i as f32;
            self.fill_round(o.at(c.x + 10.0, y), (472.0 * o.scale, 38.0 * o.scale), 10.0 * o.scale * look.corner, look.card_active, a);

            let u = &row.usage;
            let (dot, sub) = match &row.state {
                State::Ready => {
                    let mut line = format!("5 h {}   today {}   7 days {}", format_tokens(u.last_5h.tokens()), format_tokens(u.today.tokens()), format_tokens(u.week.tokens()));
                    if u.week.cost > 0.0 {
                        line += &format!("   ${:.2}", u.week.cost);
                    }
                    (if u.active(now) { OK_DOT } else { muted }, line)
                }
                State::Unsupported => (muted, "Keeps no usage on disk that Lumi can read".to_string()),
                State::Failed(e) => (BAD_DOT, self.fit_text(e, &fonts.label, 330.0, o.scale).iter().map(|&u| char::from_u32(u as u32).unwrap_or('?')).collect()),
                State::Missing => continue,
            };
            self.disc(o.at(c.x + 26.0, y + 19.0), 4.0 * o.scale, dot, a);
            self.text_at(&utf16(row.provider.name()), &fonts.date, white, a, o.at(c.x + 40.0, y + 16.0), Align::Left);
            self.text_at(&utf16(&sub), &fonts.label, muted, a, o.at(c.x + 40.0, y + 31.0), Align::Left);

            // The plan's limits, when asked for: percentages on the right and a thin bar along the bottom.
            let edge = c.x + c.w - 14.0 - 7.0 * 12.0 - 16.0;
            match &row.limits {
                Some(Ok(l)) => {
                    let level = |used: f32| if used >= 90.0 { BAD_DOT } else if used >= 70.0 { (1.0, 0.72, 0.3) } else { accent };
                    let mut parts = Vec::new();
                    if let Some(w) = l.five_hour {
                        parts.push(format!("5 h {:.0}%", w.used));
                    }
                    if let Some(w) = l.week {
                        parts.push(format!("week {:.0}%", w.used));
                    }
                    self.text_at(&utf16(&parts.join("   ")), &fonts.side_text, white, a, o.at(edge, y + 16.0), Align::Right);
                    if let Some(w) = l.five_hour {
                        if let Some(at) = w.resets_at_ms.filter(|&t| t > now) {
                            let mins = (at - now) / 60_000;
                            let text = if mins >= 60 { format!("resets in {}h {}m", mins / 60, mins % 60) } else { format!("resets in {mins}m") };
                            self.text_at(&utf16(&text), &fonts.label, muted, a, o.at(edge, y + 31.0), Align::Right);
                        }
                        let (x, width) = (c.x + 22.0, 448.0);
                        self.fill_round(o.at(x, y + 35.0), (width * o.scale, 2.5 * o.scale), 1.2 * o.scale, look.track, a);
                        let fill = (width * (w.used / 100.0).clamp(0.0, 1.0)).max(2.0);
                        self.fill_round(o.at(x, y + 35.0), (fill * o.scale, 2.5 * o.scale), 1.2 * o.scale, level(w.used), a);
                    }
                }
                Some(Err(e)) => {
                    let fitted = self.fit_text(e, &fonts.label, 190.0, o.scale);
                    self.text_at(&fitted, &fonts.label, BAD_DOT, a, o.at(edge, y + 16.0), Align::Right);
                }
                None => {}
            }

            // The last seven days, today on the right.
            let top = u.days.iter().copied().max().unwrap_or(0);
            if top > 0 && matches!(row.state, State::Ready) {
                let x0 = c.x + c.w - 14.0 - 7.0 * 12.0 - 4.0;
                for (d, &tokens) in u.days.iter().enumerate() {
                    let h = (26.0 * tokens as f32 / top as f32).max(2.0);
                    let (rgb, alpha) = if d == 6 { (accent, a) } else { (muted, a * 0.45) };
                    self.fill_round(o.at(x0 + 12.0 * d as f32, y + 32.0 - h), (8.0 * o.scale, h * o.scale), 2.0 * o.scale, rgb, alpha);
                }
            }
            let _ = Provider::ALL;
        }
        self.clear_pose();
    }
}
