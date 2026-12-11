use super::super::design::ds;
use super::super::icons_data;
use super::clipboard::IconMove;
use super::*;
use crate::dashboard::{RowTool, Target};
use crate::launcher::{catalog::Kind, icon, state, store};

/// How far a result row rises as it arrives, in DIPs.
const RISE: f32 = 6.0;
/// Where the slots of `fit_cache` for the launcher's rows start: after the three of the cards and the clipboard's.
const FIT_FROM: usize = 3 + layout::CLIP_ROWS;

impl Gfx {
    /// An icon in a `size` DIP square whose top left is `at` (DIPs on the canvas, as `Origin::at` gives them),
    /// or a quiet tile while the shell has not answered yet: the lookup runs on its own thread.
    fn launcher_icon(&self, target: &str, o: Origin, (x, y): (f32, f32), size: f32, a: f32) {
        let scale = o.scale;
        let (px, py) = o.at(x, y);
        let shown = icon::cached(target).and_then(|art| {
            let fit = size * scale / art.size as f32;
            let place = Matrix3x2 { m11: fit, m12: 0.0, m21: 0.0, m22: fit, m31: px, m32: py };
            let brush = self.icon_brush(&art, place, a)?;
            let rect = D2D_RECT_F { left: px, top: py, right: px + size * scale, bottom: py + size * scale };
            unsafe { self.ctx.FillRectangle(&rect, &brush) };
            Some(())
        });
        if shown.is_none() {
            self.fill_round((px, py), (size * scale, size * scale), ds::R_ROW * scale, ds::SURFACE_SEL, a);
        }
    }

    /// The search row at the top of the dashboard: the field, and the pinned apps beside it.
    pub(super) fn launcher_widget(&self, scene: &Scene, o: Origin, a: f32) {
        if a <= 0.0 {
            return;
        }
        let pins = store::pins();
        let shown = pins.len().min(layout::MAX_PINNED);
        let (look, fonts, scale, motion) = (&self.look, &self.fonts, o.scale, scene.motion);
        let f = layout::launch_field(shown);
        let radius = ds::R_CONTROL * scale;
        // The pointer lifts the field one surface step; the keyboard fades a ring in around it.
        let hot = Self::hover_of(scene, Target::LaunchField);
        let focus = motion.focus.value.clamp(0.0, 1.0);
        self.fill_round(o.at(f.x, f.y), (f.w * scale, f.h * scale), radius, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot * (1.0 - focus)), a);
        if focus > 0.01 {
            self.rim(o.at(f.x, f.y), (f.w * scale, f.h * scale), radius, look.accent, a * focus);
        }
        let ink_y = f.y + f.h / 2.0 + 4.5;
        let typing = scene.typing.filter(|_| crate::window::launching());
        let query = state::query();
        let lit = Self::mix3(ds::TEXT_3, ds::TEXT, focus.max(hot * 0.5));
        self.glyph(icons_data::SEARCH, o.at(f.x + 16.0, f.y + f.h / 2.0), 14.0 * scale, Ink::new(lit, a));
        let left = f.x + 30.0;
        let clip = D2D_RECT_F { left: o.at(left, 0.0).0, top: o.at(0.0, f.y).1, right: o.at(f.x + f.w - 12.0, 0.0).0, bottom: o.at(0.0, f.y + f.h).1 };
        match typing {
            Some(edit) => {
                let before = self.measure(&utf16(&edit.before_caret()), &fonts.label) / scale;
                let shift = (before - (f.w - 46.0) + 2.0).max(0.0);
                unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED) };
                if edit.is_empty() {
                    self.text_at(&utf16("Search apps and files"), &fonts.label, ds::TEXT_3, a, o.at(left, ink_y), Align::Left);
                } else {
                    self.text_at(&utf16(&edit.text()), &fonts.label, ds::TEXT, a, o.at(left - shift, ink_y), Align::Left);
                }
                let blink = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() / 530).is_multiple_of(2);
                if blink {
                    self.fill_round(o.at(left + before - shift, f.y + 7.0), (1.5 * scale, (f.h - 14.0) * scale), 0.0, ds::TEXT, a);
                }
                unsafe { self.ctx.PopAxisAlignedClip() };
            }
            None if query.trim().is_empty() => self.text_at(&utf16("Search apps and files"), &fonts.label, ds::TEXT_3, a, o.at(left, ink_y), Align::Left),
            None => {
                let fitted = self.fit_text(&query, &fonts.label, f.w - 46.0, scale);
                self.text_at(&fitted, &fonts.label, ds::TEXT, a, o.at(left, ink_y), Align::Left);
            }
        }
        for (i, target) in pins.iter().take(shown).enumerate() {
            let slot = layout::pinned_slot(i, shown);
            let pop = motion.pin_pop[i].value.clamp(0.0, 1.0);
            // A new pin grows in; the pointer lifts it a little, a press sinks it, and opening it makes it swell once.
            let size = ((0.7 + 0.3 * pop) * motion.bubbles.scale(Target::Pinned(i)) * (1.0 + motion.pin_kick[i].value)).max(0.2);
            let centre = o.at(slot.x + slot.w / 2.0, slot.y + slot.h / 2.0);
            self.set_matrix(pose_matrix(centre, Pose { scale: size, dy: 0.0 }));
            let step = Self::hover_of(scene, Target::Pinned(i));
            let a = a * pop;
            self.fill_round(o.at(slot.x, slot.y), (slot.w * scale, slot.h * scale), ds::R_CONTROL * scale, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, step), a);
            let inset = (slot.w - 20.0) / 2.0;
            self.launcher_icon(target, o, (slot.x + inset, slot.y + inset), 20.0, a);
            self.clear_pose();
        }
    }

    /// The small picture in front of an answer, a timer or a command: a tile in the accent with a mark on it.
    fn instant_icon(&self, target: &str, o: Origin, (x, y): (f32, f32), a: f32) {
        let scale = o.scale;
        let (tag, payload) = crate::instant::parts(target).map_or(("", ""), |p| (p.0, p.1));
        let centre = o.at(x + 11.0, y + 11.0);
        if tag == "swatch" {
            let hex = payload.split('\u{2}').nth(1).and_then(|h| u32::from_str_radix(h, 16).ok()).unwrap_or(0);
            let rgb = (((hex >> 16) & 255) as f32 / 255.0, ((hex >> 8) & 255) as f32 / 255.0, (hex & 255) as f32 / 255.0);
            self.fill_round(o.at(x, y), (22.0 * scale, 22.0 * scale), 6.0 * scale, ds::TEXT_3, a);
            self.fill_round(o.at(x + 1.0, y + 1.0), (20.0 * scale, 20.0 * scale), 5.0 * scale, rgb, a);
            return;
        }
        self.fill_round(o.at(x, y), (22.0 * scale, 22.0 * scale), 6.0 * scale, ds::SURFACE_SEL, a);
        match tag {
            "emoji" => self.colour_text_at(&utf16(payload), &self.fonts.date, a, (centre.0, centre.1 + 5.0 * scale), Align::Center),
            "ask" => self.glyph(icons_data::CHAT, centre, 14.0 * scale, Ink::new(self.look.accent, a)),
            "url" => self.glyph(icons_data::SEARCH, centre, 14.0 * scale, Ink::new(self.look.accent, a)),
            "secret" => self.glyph(icons_data::EYE, centre, 14.0 * scale, Ink::new(self.look.accent, a)),
            "calc" => self.text_at(&utf16("="), &self.fonts.date, self.look.accent, a, (centre.0, centre.1 + 5.0 * scale), Align::Center),
            "timer" | "cancel" | "none" => self.glyph(icons_data::CLOCK, centre, 14.0 * scale, Ink::new(self.look.accent, a)),
            _ => self.glyph(icons_data::GEAR, centre, 14.0 * scale, Ink::new(self.look.accent, a)),
        }
    }

    /// The matches under the search field, where the cards were. They come in one after another, each rising
    /// into place, and the selection is one surface that glides from row to row.
    pub(super) fn launcher_rows(&self, scene: &Scene, o: Origin, a: f32) {
        if a <= 0.0 {
            return;
        }
        let (fonts, scale, motion) = (&self.fonts, o.scale, scene.motion);
        let arrive = motion.search.value.clamp(0.0, 1.0);
        let results = state::shown();
        if results.is_empty() {
            let c = layout::launch_row(0);
            let middle = c.x + c.w / 2.0;
            let a = a * Self::stagger(arrive, 0);
            self.text_at(&utf16("No matches"), &fonts.date, ds::TEXT, a, o.at(middle, c.y + 40.0), Align::Center);
            self.text_at(&utf16("Apps and files by name"), &fonts.label, ds::TEXT_3, a, o.at(middle, c.y + 62.0), Align::Center);
            return;
        }
        let first = layout::launch_row(0);
        let step = layout::launch_row(1).y - first.y;
        let at = motion.launch_sel.value.clamp(0.0, (results.len() - 1) as f32);
        self.fill_round(o.at(first.x, first.y + at * step), (first.w * scale, first.h * scale), ds::R_ROW * scale, ds::SURFACE_SEL, a * Self::stagger(arrive, 0));
        let pins = store::pins();
        for (i, entry) in results.iter().enumerate() {
            let row = layout::launch_row(i);
            let came = Self::stagger(arrive, i);
            let a = a * came;
            let centre = o.at(row.x + row.w / 2.0, row.y + row.h / 2.0);
            self.set_matrix(pose_matrix(centre, Pose { scale: 1.0, dy: (1.0 - came) * RISE * scale }));
            let lit = Self::hover_of(scene, Target::ClipRow(i));
            if lit > 0.0 && i != state::selected() {
                self.fill_round(o.at(row.x, row.y), (row.w * scale, row.h * scale), ds::R_ROW * scale, ds::SURFACE_UP, a * lit);
            }
            if entry.kind == Kind::Instant {
                self.instant_icon(&entry.target, o, (row.x + 8.0, row.y + (row.h - 22.0) / 2.0), a);
            } else {
                self.launcher_icon(&entry.target, o, (row.x + 8.0, row.y + (row.h - 22.0) / 2.0), 22.0, a);
            }
            let ink_y = row.y + row.h / 2.0 + 4.5;
            let pin_x = row.x + row.w - 24.0;
            // An app says so; a file shows the folder it is in.
            let kind = match entry.kind {
                Kind::App => "App".to_string(),
                Kind::File => std::path::Path::new(&entry.target).parent().map_or_else(String::new, |p| p.to_string_lossy().into_owned()),
                Kind::Instant => crate::instant::parts(&entry.target).map_or_else(String::new, |p| p.2.to_string()),
            };
            let room = pin_x - 18.0 - (row.x + 40.0);
            let name = self.cached_fit(FIT_FROM + i, &entry.name, &fonts.label, room * 0.62, scale);
            self.text_at(&name, &fonts.label, ds::TEXT, a, o.at(row.x + 40.0, ink_y), Align::Left);
            let detail = self.cached_fit(FIT_FROM + layout::LAUNCH_ROWS + i, &kind, &fonts.side_num, room * 0.36, scale);
            self.text_at(&detail, &fonts.side_num, ds::TEXT_3, a, o.at(pin_x - 14.0, ink_y), Align::Right);
            if entry.kind == Kind::App {
                let pinned = pins.contains(&entry.target);
                let (rgb, pa) = if pinned { (self.look.accent, 1.0) } else { (ds::TEXT_3, 0.4 + 0.6 * lit) };
                self.tool_glyph(scene, Target::RowTool(RowTool::Pin, i), icons_data::PIN, o.at(pin_x, row.y + row.h / 2.0), 16.0 * scale, rgb, a * pa, IconMove::Turn(0.5));
            }
            self.clear_pose();
        }
    }
}
