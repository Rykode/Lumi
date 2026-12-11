use super::*;
use super::super::icons_data;
use super::super::design::ds;
use crate::clipboard;
use crate::dashboard::{Floating, Page, RowTool, Target};

/// What an icon does on hover besides growing and brightening.
#[derive(Clone, Copy)]
pub(super) enum IconMove {
    Still,
    /// Turns this many radians.
    Turn(f32),
    /// Leans this many DIPs sideways.
    Lean(f32),
}

impl Gfx {
    pub(super) fn disc(&self, (x, y): (f32, f32), radius: f32, rgb: (f32, f32, f32), alpha: f32) {
        self.color(rgb, alpha);
        let e = D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: radius, radiusY: radius };
        unsafe { self.ctx.FillEllipse(&e, &self.brush) };
    }

    /// How much the pointer is on `target`, from 0 to 1: how far its hover spring has got towards its hover
    /// size (a hair above rest for the parts that do not change size, so nothing swells). Pressing keeps it at 1.
    pub(super) fn hover_of(scene: &Scene, target: Target) -> f32 {
        let full = target.hover();
        if full <= 0.0 {
            return 0.0;
        }
        ((scene.motion.bubbles.scale(target) - 1.0).abs() / full).clamp(0.0, 1.0)
    }

    /// An icon button's icon: it grows a little and fades to the hover colour as the pointer comes on it,
    /// does its own small move (`mv`), and shrinks a little while pressed.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tool_glyph(&self, scene: &Scene, target: Target, icon: icons_data::Icon, centre: (f32, f32), size: f32, rest: (f32, f32, f32), alpha: f32, mv: IconMove) {
        let level = Self::hover_of(scene, target);
        let scale = scene.motion.bubbles.scale(target);
        let ink = Ink::new(Self::mix3(rest, ds::TEXT, level), alpha);
        let (lean, angle) = match mv {
            IconMove::Still => (0.0, 0.0),
            IconMove::Turn(a) => (0.0, level * a),
            IconMove::Lean(d) => (level * d, 0.0),
        };
        self.glyph_turned(icon, (centre.0 + lean, centre.1), size * scale, ink, angle);
    }

    /// The page tabs across the top of the open notch and the settings gear beside it.
    pub(super) fn floating_buttons(&self, scene: &Scene, o: Origin) {
        let a = scene.island.floating();
        if a <= 0.0 {
            return;
        }
        self.tabs(scene, o, a);

        let f = Floating::Settings;
        let (cx, cy, r) = f.spot();
        let bubble = scene.motion.bubbles.scale(Target::Floating(f));
        let (center, radius) = (o.at(cx, cy), r * o.scale);
        self.set_matrix(pose_matrix(center, Pose { scale: ((0.9 + 0.1 * a) * bubble).max(0.2), dy: 0.0 }));
        self.disc(center, radius, ds::BG, a);
        let hot = Self::hover_of(scene, Target::Floating(f));
        // The gear turns a sixth of a turn as the pointer comes on it, and back as it leaves.
        self.glyph_turned(icons_data::GEAR, center, 18.0 * o.scale, Ink::new(Self::mix3(ds::TEXT_2, ds::TEXT, hot), a), hot * std::f32::consts::FRAC_PI_3);
        self.clear_pose();

        // A newer version is waiting: a button in the accent under the gear.
        if scene.island.update_ready {
            let f = Floating::Update;
            let (cx, cy, r) = f.spot();
            let bubble = scene.motion.bubbles.scale(Target::Floating(f));
            let (center, radius) = (o.at(cx, cy), r * o.scale);
            self.set_matrix(pose_matrix(center, Pose { scale: ((0.9 + 0.1 * a) * bubble).max(0.2), dy: 0.0 }));
            self.disc(center, radius, self.look.accent, a);
            self.glyph(icons_data::DOWNLOAD, center, 20.0 * o.scale, Ink::new((0.04, 0.04, 0.05), a));
            self.clear_pose();
        }
    }

    pub(super) fn mix3(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> (f32, f32, f32) {
        (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
    }

    /// The tabs: the page you are on has a quiet raised surface that slides to the next as the page changes.
    fn tabs(&self, scene: &Scene, o: Origin, a: f32) {
        // Where the lit tab is, in places along the strip: Home stays lit on the calendar and the alerts, Files on the phone.
        let place = layout::slot_at(scene.motion.page.value);
        let strip = Page::strip();
        let (first, second) = (layout::tab(strip[0]), layout::tab(strip[1]));
        let fonts = &self.fonts;
        let about = |card: &Card| o.at(card.x + card.w / 2.0, card.y + card.h / 2.0);
        let size = (first.w * o.scale, first.h * o.scale);
        let radius = ds::R_CONTROL * o.scale;

        // Under the pointer, a tab takes the hover step; the page you are on takes the selected one.
        for page in Page::strip().iter().copied() {
            let hot = Self::hover_of(scene, Target::Floating(Floating::Page(page)));
            if hot > 0.0 {
                let card = layout::tab(page);
                self.fill_round(o.at(card.x, card.y), size, radius, ds::SURFACE_UP, a * hot);
            }
        }
        let lit = Card { x: first.x + (second.x - first.x) * place, ..first };
        self.fill_round(o.at(lit.x, lit.y), size, radius, ds::SURFACE_SEL, a);

        let glyphs = [icons_data::GRID, icons_data::CALENDAR, icons_data::BELL, icons_data::CLIPBOARD, icons_data::ROBOT, icons_data::FOLDER, icons_data::PHONE, icons_data::CHAT, icons_data::CHECK_CIRCLE, icons_data::GRID];
        for page in Page::strip().iter().copied() {
            let glyph = if page == Page::Plugin { crate::kit::current_icon() } else { glyphs[page.index()] };
            let label = page.label();
            let weight = (1.0 - (place - page.slot() as f32).abs()).clamp(0.0, 1.0);
            let centre = about(&layout::tab(page));
            let hot = Self::hover_of(scene, Target::Floating(Floating::Page(page)));
            // The icon of the tab under the pointer grows a little.
            // The tabs leave no room for every name: only the open page shows its own.
            let (icon, gap) = (16.0 * (1.0 + 0.12 * hot) * o.scale, 8.0 * o.scale * weight);
            let text = utf16(label);
            let width = icon + gap + self.measure(&text, &fonts.side_text) * weight;
            let left = centre.0 - width / 2.0;
            let rgb = Self::mix3(ds::TEXT_2, ds::TEXT, weight.max(hot));
            self.glyph(glyph, (left + icon / 2.0, centre.1), icon, Ink::new(rgb, a));
            if weight > 0.02 {
                self.text_at(&text, &fonts.side_text, rgb, a * weight, (left + icon + gap, centre.1 + 4.0 * o.scale), Align::Left);
            }
        }
    }

    pub(super) fn clipboard_page(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::clip_card();
        let m = self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (ds::TEXT, look.accent, ds::TEXT_2);
        let scale = o.scale;

        let copied = clipboard::just_copied();
        let title = if copied { "Copied" } else { "Clipboard" };
        self.text_at(&utf16(title), &fonts.greeting, if copied { accent } else { muted }, a, o.at(c.x + 16.0, c.y + 26.5), Align::Left);

        // Each part is placed about its own centre, on top of the card's pose.
        let place = |card: &Card, bubble: f32| {
            let at = o.at(card.x + card.w / 2.0, card.y + card.h / 2.0);
            self.set_matrix(then(pose_matrix(at, Pose { scale: bubble.max(0.2), dy: 0.0 }), m));
        };

        self.search_field(scene, o, a);

        let button = layout::clip_clear();
        place(&button, scene.motion.bubbles.scale(Target::ClipClear));
        let hot = Self::hover_of(scene, Target::ClipClear);
        self.fill_round(o.at(button.x, button.y), (button.w * scale, button.h * scale), ds::R_CONTROL * scale, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
        self.text_at(&utf16("Clear"), &fonts.side_text, Self::mix3(muted, white, hot), a, o.at(button.x + button.w / 2.0, button.y + button.h / 2.0 + 4.5), Align::Center);
        place(&c, 1.0);

        let clips = scene.clips;
        if clips.is_empty() {
            let middle = c.x + c.w / 2.0;
            let (head, tail) = if clipboard::query().trim().is_empty() {
                ("Nothing copied yet".to_string(), "Text and pictures you copy show up here".to_string())
            } else {
                ("No matches".to_string(), format!("Nothing copied has \u{201c}{}\u{201d} in it. Enter keeps it as a snippet", clipboard::query().trim()))
            };
            let tail = self.fit_text(&tail, &fonts.label, c.w - 48.0, scale);
            self.text_at(&utf16(&head), &fonts.date, white, a, o.at(middle, c.y + 118.0), Align::Center);
            self.text_at(&tail, &fonts.label, muted, a, o.at(middle, c.y + 140.0), Align::Center);
            self.clear_pose();
            return;
        }

        let first = clipboard::scroll().min(clips.len().saturating_sub(1));
        let arrive = self.arrival(scene, Page::Clipboard);
        for (i, clip) in clips.iter().skip(first).take(layout::CLIP_ROWS).enumerate() {
            let row = layout::clip_row(i);
            let came = Self::stagger(arrive, i);
            let a = a * came;
            let bubble = scene.motion.bubbles.scale(Target::ClipRow(i));
            let at = o.at(row.x + row.w / 2.0, row.y + row.h / 2.0);
            self.set_matrix(then(pose_matrix(at, Pose { scale: bubble.max(0.2), dy: (1.0 - came) * 6.0 * o.scale }), m));
            // A quiet step up under the pointer; the row just copied is selected for a moment.
            let lit = ((bubble - 1.0).abs() / 0.001).clamp(0.0, 1.0).max(Self::hover_of(scene, Target::RowTool(RowTool::Pin, i)));
            let flash = copied && first == 0 && i == 0;
            let rgb = if flash { ds::SURFACE_SEL } else { ds::SURFACE_UP };
            let strength = if flash { 1.0 } else { lit };
            self.fill_round(o.at(row.x, row.y), (row.w * scale, row.h * scale), ds::R_ROW * scale, rgb, a * strength);

            let mut text_x = row.x + 14.0;
            if let Some(image) = &clip.image {
                // The picture, shrunk to fit a 44 x 28 box.
                let fit = (44.0 / image.thumb_w as f32).min(28.0 / image.thumb_h as f32);
                let (w, h) = (image.thumb_w as f32 * fit, image.thumb_h as f32 * fit);
                let (x, y) = (row.x + 8.0 + (44.0 - w) / 2.0, row.y + (row.h - h) / 2.0);
                let (px, py) = o.at(x, y);
                let radius = 4.0 * scale;
                let corners = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: px, top: py, right: px + w * scale, bottom: py + h * scale }, radiusX: radius, radiusY: radius };
                let spot = Matrix3x2 { m11: fit * scale, m12: 0.0, m21: 0.0, m22: fit * scale, m31: px, m32: py };
                match self.thumb_brush(image, spot, a) {
                    Some(brush) => unsafe { self.ctx.FillRoundedRectangle(&corners, &brush) },
                    None => self.glyph(icons_data::IMAGE, (px + w * scale / 2.0, py + h * scale / 2.0), 18.0 * scale, Ink::new(muted, a)),
                }
                text_x = row.x + 8.0 + 44.0 + 12.0;
            }
            let ink_y = row.y + row.h / 2.0 + 4.5;

            // Pin: lit when pinned, faint otherwise and clearer under the pointer.
            let pin = (row.x + row.w - 24.0, row.y + row.h / 2.0);
            let (pin_rgb, pin_a) = if clip.pinned { (accent, 1.0) } else { (ds::TEXT_3, 0.4 + 0.6 * lit) };
            // The pin tilts a little when the pointer is on it.
            self.tool_glyph(scene, Target::RowTool(RowTool::Pin, i), icons_data::PIN, o.at(pin.0, pin.1), 16.0 * scale, pin_rgb, a * pin_a, IconMove::Turn(0.5));

            // Ask: a text can be sent to a chat with a request about it.
            if clip.image.is_none() {
                let (ask_rgb, ask_a) = (ds::TEXT_3, 0.4 + 0.6 * lit);
                self.tool_glyph(scene, Target::RowTool(RowTool::Reveal, i), icons_data::CHAT, o.at(row.x + row.w - 57.0, row.y + row.h / 2.0), 16.0 * scale, ask_rgb, a * ask_a, IconMove::Turn(0.0));
            }
            let age = utf16(&clipboard::ago(clip.at.elapsed().as_secs()));
            self.text_at(&age, &fonts.side_num, ds::TEXT_3, a, o.at(row.x + row.w - 76.0, ink_y), Align::Right);
            let room = row.x + row.w - 76.0 - 36.0 - text_x;
            let text = self.cached_fit(3 + i, &clip.title(), &fonts.label, room, scale);
            self.text_at(&text, &fonts.label, white, a, o.at(text_x, ink_y), Align::Left);
        }

        // A slim scroll bar when there is more than the rows show.
        if clips.len() > layout::CLIP_ROWS {
            self.clear_pose();
            place(&c, 1.0);
            let (top, bottom) = (layout::clip_row(0).y + 4.0, layout::clip_row(layout::CLIP_ROWS - 1).y + 32.0);
            let (track, share) = (bottom - top, layout::CLIP_ROWS as f32 / clips.len() as f32);
            let along = first as f32 / (clips.len() - layout::CLIP_ROWS) as f32;
            let x = c.x + c.w - 5.5;
            self.fill_round(o.at(x, top), (2.0 * scale, track * scale), scale, ds::SURFACE_SEL, a);
            self.fill_round(o.at(x, top + (track - track * share) * along), (2.0 * scale, track * share * scale), scale, ds::TEXT_3, a);
        }
        self.clear_pose();
    }

    /// The search field between the title and the Clear button.
    fn search_field(&self, scene: &Scene, o: Origin, a: f32) {
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent) = (ds::TEXT, look.accent);
        let (f, scale) = (layout::clip_search(), o.scale);
        let radius = ds::R_CONTROL * scale;
        self.fill_round(o.at(f.x, f.y), (f.w * scale, f.h * scale), radius, ds::SURFACE_UP, a);
        let ink_y = f.y + f.h / 2.0 + 4.5;
        let query = clipboard::query();
        let typing = scene.typing.filter(|_| crate::window::searching());
        let lit = if typing.is_some() { white } else { ds::TEXT_3 };
        self.glyph(icons_data::SEARCH, o.at(f.x + 16.0, f.y + f.h / 2.0), 14.0 * scale, Ink::new(lit, a));
        let left = f.x + 30.0;
        let clip = D2D_RECT_F { left: o.at(left, 0.0).0, top: o.at(0.0, f.y).1, right: o.at(f.x + f.w - 12.0, 0.0).0, bottom: o.at(0.0, f.y + f.h).1 };
        match typing {
            Some(edit) => {
                self.rim(o.at(f.x, f.y), (f.w * scale, f.h * scale), radius, accent, a);
                let before = self.measure(&utf16(&edit.before_caret()), &fonts.label) / scale;
                let shift = (before - (f.w - 46.0) + 2.0).max(0.0);
                unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED) };
                if edit.is_empty() {
                    self.text_at(&utf16("Search copies"), &fonts.label, ds::TEXT_3, a, o.at(left, ink_y), Align::Left);
                } else {
                    self.text_at(&utf16(&edit.text()), &fonts.label, white, a, o.at(left - shift, ink_y), Align::Left);
                }
                let blink = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() / 530).is_multiple_of(2);
                if blink {
                    self.fill_round(o.at(left + before - shift, f.y + 7.0), (1.5 * scale, (f.h - 14.0) * scale), 0.0, white, a);
                }
                unsafe { self.ctx.PopAxisAlignedClip() };
            }
            None if query.trim().is_empty() => self.text_at(&utf16("Search copies"), &fonts.label, ds::TEXT_3, a, o.at(left, ink_y), Align::Left),
            None => {
                let fitted = self.fit_text(&query, &fonts.label, f.w - 46.0, scale);
                self.text_at(&fitted, &fonts.label, white, a, o.at(left, ink_y), Align::Left);
            }
        }
    }
}
