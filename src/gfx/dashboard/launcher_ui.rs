use super::super::design::ds;
use super::super::icons_data;
use super::clipboard::IconMove;
use super::*;
use crate::dashboard::{RowTool, Target};
use crate::launcher::{catalog::Kind, icon, state, store};

impl Gfx {
    /// An icon in a `size` DIP square whose top left is `at` (DIPs on the canvas, as `Origin::at` gives them),
    /// or a plain tile while the shell has none.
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
            self.glyph(icons_data::GRID, (px + size * scale / 2.0, py + size * scale / 2.0), size * 0.55 * scale, Ink::new(ds::TEXT_3, a));
        }
    }

    /// The search row at the top of the dashboard: the field, and the pinned apps beside it.
    pub(super) fn launcher_widget(&self, scene: &Scene, o: Origin, a: f32) {
        if a <= 0.0 {
            return;
        }
        let pins = store::pins();
        let shown = pins.len().min(layout::MAX_PINNED);
        let (look, fonts, scale) = (&self.look, &self.fonts, o.scale);
        let f = layout::launch_field(shown);
        let radius = ds::R_CONTROL * scale;
        self.fill_round(o.at(f.x, f.y), (f.w * scale, f.h * scale), radius, ds::SURFACE_UP, a);
        let ink_y = f.y + f.h / 2.0 + 4.5;
        let typing = scene.typing.filter(|_| crate::window::launching());
        let query = state::query();
        self.glyph(icons_data::SEARCH, o.at(f.x + 16.0, f.y + f.h / 2.0), 14.0 * scale, Ink::new(if typing.is_some() { ds::TEXT } else { ds::TEXT_3 }, a));
        let left = f.x + 30.0;
        let clip = D2D_RECT_F { left: o.at(left, 0.0).0, top: o.at(0.0, f.y).1, right: o.at(f.x + f.w - 12.0, 0.0).0, bottom: o.at(0.0, f.y + f.h).1 };
        match typing {
            Some(edit) => {
                self.rim(o.at(f.x, f.y), (f.w * scale, f.h * scale), radius, look.accent, a);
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
            self.fill_round(o.at(slot.x, slot.y), (slot.w * scale, slot.h * scale), ds::R_CONTROL * scale, ds::SURFACE_UP, a);
            let inset = (slot.w - 20.0) / 2.0;
            self.launcher_icon(target, o, (slot.x + inset, slot.y + inset), 20.0, a);
        }
    }

    /// The matches under the search field, where the cards were.
    pub(super) fn launcher_rows(&self, scene: &Scene, o: Origin, a: f32) {
        if a <= 0.0 {
            return;
        }
        let (fonts, scale) = (&self.fonts, o.scale);
        let results = state::results();
        if results.is_empty() {
            let c = layout::launch_row(0);
            let middle = c.x + c.w / 2.0;
            self.text_at(&utf16("No matches"), &fonts.date, ds::TEXT, a, o.at(middle, c.y + 40.0), Align::Center);
            self.text_at(&utf16("Apps and files by name"), &fonts.label, ds::TEXT_3, a, o.at(middle, c.y + 62.0), Align::Center);
            return;
        }
        for (i, entry) in results.iter().enumerate() {
            let row = layout::launch_row(i);
            let lit = Self::hover_of(scene, Target::ClipRow(i));
            if i == state::selected() {
                self.fill_round(o.at(row.x, row.y), (row.w * scale, row.h * scale), ds::R_ROW * scale, ds::SURFACE_SEL, a);
            } else if lit > 0.0 {
                self.fill_round(o.at(row.x, row.y), (row.w * scale, row.h * scale), ds::R_ROW * scale, ds::SURFACE_UP, a * lit);
            }
            self.launcher_icon(&entry.target, o, (row.x + 8.0, row.y + (row.h - 22.0) / 2.0), 22.0, a);
            let ink_y = row.y + row.h / 2.0 + 4.5;
            let pin_x = row.x + row.w - 24.0;
            // An app says so; a file shows the folder it is in.
            let kind = match entry.kind {
                Kind::App => "App".to_string(),
                Kind::File => std::path::Path::new(&entry.target).parent().map_or_else(String::new, |p| p.to_string_lossy().into_owned()),
            };
            let room = pin_x - 18.0 - (row.x + 40.0);
            let name = self.fit_text(&entry.name, &fonts.label, room * 0.62, scale);
            self.text_at(&name, &fonts.label, ds::TEXT, a, o.at(row.x + 40.0, ink_y), Align::Left);
            let detail = self.fit_text(&kind, &fonts.side_num, room * 0.36, scale);
            self.text_at(&detail, &fonts.side_num, ds::TEXT_3, a, o.at(pin_x - 14.0, ink_y), Align::Right);
            if entry.kind == Kind::App {
                let pinned = store::is_pinned(&entry.target);
                let (rgb, pa) = if pinned { (self.look.accent, 1.0) } else { (ds::TEXT_3, 0.4 + 0.6 * lit) };
                self.tool_glyph(scene, Target::RowTool(RowTool::Pin, i), icons_data::PIN, o.at(pin_x, row.y + row.h / 2.0), 16.0 * scale, rgb, a * pa, IconMove::Turn(0.5));
            }
        }
    }
}
