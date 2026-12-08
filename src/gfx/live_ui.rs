//! Draws a live activity inside the closed notch.

use super::*;
use crate::live::Kind;

const TRACK_COLOUR: (f32, f32, f32) = (0.2, 0.22, 0.28);

impl Gfx {
    /// `w` and `h` are the notch's size while the activity shows; `a` fades the content.
    pub(super) fn live_activity(&self, kind: &Kind, a: f32, (mid, top): (f32, f32), (w, h): (f32, f32), scale: f32) {
        if a <= 0.0 {
            return;
        }
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent) = (look.hour, look.accent);
        let p = |v: f32| v * scale;
        let (left, right, cy) = (mid - w / 2.0, mid + w / 2.0, top + h / 2.0);

        match kind {
            Kind::Volume { level, muted } => {
                let silent = *muted || *level <= 0.0;
                let icon = if silent {
                    icons_data::SPEAKER_X
                } else if *level < 0.5 {
                    icons_data::SPEAKER_LOW
                } else {
                    icons_data::SPEAKER_HIGH
                };
                self.glyph(icon, (p(left + 28.0), p(cy)), p(17.0), Ink::new(white, a));
                let (x0, x1) = (left + 52.0, right - 64.0);
                self.fill_round((p(x0), p(cy - 2.5)), (p(x1 - x0), p(5.0)), p(2.5), TRACK_COLOUR, a);
                let filled = ((x1 - x0) * level.clamp(0.0, 1.0)).max(if *level > 0.0 { 5.0 } else { 0.0 });
                if filled > 0.0 {
                    self.fill_round((p(x0), p(cy - 2.5)), (p(filled), p(5.0)), p(2.5), accent, a * if *muted { 0.4 } else { 1.0 });
                }
                let text = if *muted { "Muted".to_string() } else { format!("{}%", (level * 100.0).round() as u32) };
                self.text_at(&text.encode_utf16().collect::<Vec<u16>>(), &fonts.side_num, white, a, (p(right - 24.0), p(cy + 4.5)), Align::Right);
            }
        }
    }
}
