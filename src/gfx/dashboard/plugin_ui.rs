use super::*;
use crate::dashboard::RowTool;
use crate::kit::{self, Item};

impl Gfx {
    /// The plugins' page: the page a plugin describes, drawn from the values Lumi keeps (nothing is read or run
    /// while drawing). A header button for each page when there are several.
    pub(super) fn plugin_page(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::clip_card();
        self.begin_card(&c, o, a, pose);
        let (fonts, scale, accent) = (&self.fonts, o.scale, self.look.accent);
        let pages = kit::pages();
        let (on, _) = kit::current();
        let Some(page) = pages.get(on) else {
            self.text_at(&utf16("No plugin pages"), &fonts.date, ds::TEXT, a, o.at(c.x + c.w / 2.0, c.y + 100.0), Align::Center);
            self.clear_pose();
            return;
        };
        self.text_at(&utf16("Plugins"), &fonts.greeting, ds::TEXT, a, o.at(c.x + 16.0, c.y + 26.5), Align::Left);
        {
            for (i, p) in pages.iter().take(kit::MAX_TOTAL_PAGES).enumerate() {
                let card = layout::plugin_switch(i);
                let hot = Self::hover_of(scene, layout::Target::RowTool(RowTool::Reveal, i.min(3)));
                let lit = if i == on { 1.0 } else { 0.0 };
                self.fill_round(o.at(card.x, card.y), (card.w * scale, card.h * scale), ds::R_CONTROL * scale, Self::mix3(Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, lit), ds::SURFACE_SEL, hot), a);
                let title = self.fit_text(&p.title, &fonts.side_text, card.w - 16.0, scale);
                self.text_at(&title, &fonts.side_text, Self::mix3(ds::TEXT_2, ds::TEXT, hot.max(lit)), a, o.at(card.x + card.w / 2.0, card.y + card.h / 2.0 + 4.5), Align::Center);
            }
        }

        let remove = layout::clip_clear();
        let hot = Self::hover_of(scene, layout::Target::ClipClear);
        let armed = kit::remove_armed();
        self.ghost_button(o, &layout::Card { x: remove.x - 10.0, w: remove.w + 10.0, ..remove }, if armed { "Remove it?" } else { "Remove" }, hot.max(if armed { 1.0 } else { 0.0 }), a);
        let v = kit::viewport();
        let clip = D2D_RECT_F { left: o.at(v.x, 0.0).0, top: o.at(0.0, v.y).1, right: o.at(v.x + v.w, 0.0).0, bottom: o.at(0.0, v.y + v.h).1 };
        unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED) };
        let (placed, _) = kit::layout(&page.items);
        let shift = kit::scroll();
        for p in placed {
            let card = layout::Card { y: p.card.y - shift, ..p.card };
            if card.y + card.h < v.y || card.y > v.y + v.h {
                continue;
            }
            let (x, y, w, h) = (card.x, card.y, card.w, card.h);
            match &page.items[p.index] {
                Item::Text(t) => {
                    let line = self.fit_text(&kit::fill(t), &fonts.label, w - 8.0, scale);
                    self.text_at(&line, &fonts.label, ds::TEXT_2, a, o.at(x + 4.0, y + h / 2.0 + 4.5), Align::Left);
                }
                Item::Value(label, value) => {
                    self.fill_round(o.at(x, y), (w * scale, h * scale), ds::R_ROW * scale, ds::SURFACE_UP, a);
                    self.text_at(&self.fit_text(&kit::fill(label), &fonts.side_text, w - 24.0, scale), &fonts.side_text, ds::TEXT_3, a, o.at(x + 12.0, y + 18.0), Align::Left);
                    self.text_at(&self.fit_text(&kit::fill(value), &fonts.temp, w - 24.0, scale), &fonts.temp, ds::TEXT, a, o.at(x + 12.0, y + 54.0), Align::Left);
                }
                Item::Bar(label, value) => {
                    self.fill_round(o.at(x, y), (w * scale, h * scale), ds::R_ROW * scale, ds::SURFACE_UP, a);
                    let amount = kit::fill(value).trim().trim_end_matches('%').parse::<f32>().ok().filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 100.0);
                    self.text_at(&self.fit_text(&kit::fill(label), &fonts.side_text, w - 60.0, scale), &fonts.side_text, ds::TEXT_3, a, o.at(x + 12.0, y + 18.0), Align::Left);
                    self.text_at(&utf16(&format!("{amount:.0}%")), &fonts.side_num, ds::TEXT, a, o.at(x + w - 12.0, y + 18.0), Align::Right);
                    let track = (w - 24.0) * scale;
                    self.fill_round(o.at(x + 12.0, y + 36.0), (track, 4.0 * scale), 2.0 * scale, ds::SURFACE_SEL, a);
                    self.fill_round(o.at(x + 12.0, y + 36.0), (track * amount / 100.0, 4.0 * scale), 2.0 * scale, accent, a);
                }
                Item::List(title, name) => {
                    self.fill_round(o.at(x, y), (w * scale, h * scale), ds::R_ROW * scale, ds::SURFACE_UP, a);
                    self.text_at(&self.fit_text(title, &fonts.side_text, w - 24.0, scale), &fonts.side_text, ds::TEXT_3, a, o.at(x + 12.0, y + 18.0), Align::Left);
                    let lines = kit::list_of(name);
                    if lines.is_empty() {
                        self.text_at(&utf16("Nothing"), &fonts.label, ds::TEXT_3, a, o.at(x + 12.0, y + 40.0), Align::Left);
                    }
                    for (k, line) in lines.iter().take(4).enumerate() {
                        self.text_at(&self.fit_text(line, &fonts.label, w - 24.0, scale), &fonts.label, ds::TEXT, a, o.at(x + 12.0, y + 40.0 + 18.0 * k as f32), Align::Left);
                    }
                }
                Item::Title(t) => {
                    self.text_at(&self.fit_text(&kit::fill(t), &fonts.date, w - 8.0, scale), &fonts.date, ds::TEXT, a, o.at(x + 4.0, y + h / 2.0 + 4.5), Align::Left);
                }
                Item::Chart(label, value) => {
                    self.fill_round(o.at(x, y), (w * scale, h * scale), ds::R_ROW * scale, ds::SURFACE_UP, a);
                    self.text_at(&self.fit_text(&kit::fill(label), &fonts.side_text, w - 60.0, scale), &fonts.side_text, ds::TEXT_3, a, o.at(x + 12.0, y + 18.0), Align::Left);
                    self.text_at(&self.fit_text(&kit::fill(value), &fonts.side_num, 48.0, scale), &fonts.side_num, ds::TEXT, a, o.at(x + w - 12.0, y + 18.0), Align::Right);
                    let name = value.trim_matches(|c| c == '{' || c == '}');
                    let line = kit::series(name);
                    if line.len() >= 2 {
                        let (lo, hi) = line.iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
                        // A percentage keeps its scale; anything else fits the minute it shows.
                        let (lo, hi) = if matches!(name, "cpu" | "ram" | "disk" | "disk.free.pct" | "battery" | "volume") { (0.0, 100.0) } else { (lo, hi.max(lo + 1.0)) };
                        let (left, top, width, height) = (x + 12.0, y + 28.0, w - 24.0, h - 38.0);
                        let points: Vec<(f32, f32)> = line.iter().enumerate().map(|(k, v)| o.at(left + width * k as f32 / (line.len() - 1) as f32, top + height * (1.0 - ((v - lo) / (hi - lo)).clamp(0.0, 1.0)))).collect();
                        self.stroke_path(&points, 1.5 * scale, accent, a);
                    }
                }
                Item::Button(label, _) => {
                    let hot = Self::hover_of(scene, layout::Target::ClipRow(kit::button_ordinal(p.index).min(5)));
                    self.fill_round(o.at(x, y), (w * scale, h * scale), ds::R_CONTROL * scale, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
                    let text = self.fit_text(&kit::fill(label), &fonts.side_text, w - 16.0, scale);
                    self.text_at(&text, &fonts.side_text, Self::mix3(ds::TEXT_2, ds::TEXT, hot), a, o.at(x + w / 2.0, y + h / 2.0 + 4.5), Align::Center);
                }
            }
        }
        unsafe { self.ctx.PopAxisAlignedClip() };
        self.clear_pose();
    }
}
