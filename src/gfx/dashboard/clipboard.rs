use super::*;
use super::super::icons_data;
use crate::clipboard;
use crate::dashboard::{Floating, Page, Target};

const ROW: (f32, f32, f32) = (0.105, 0.12, 0.155);

impl Gfx {
    pub(super) fn disc(&self, (x, y): (f32, f32), radius: f32, rgb: (f32, f32, f32), alpha: f32) {
        self.color(rgb, alpha);
        let e = D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: radius, radiusY: radius };
        unsafe { self.ctx.FillEllipse(&e, &self.brush) };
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
        self.set_matrix(pose_matrix(center, Pose { scale: ((0.6 + 0.4 * a) * bubble).max(0.2), dy: 0.0 }));
        self.disc(center, radius, (0.0, 0.0, 0.0), a);
        // A faint rim keeps the black disc visible on a dark wallpaper.
        self.color(self.look.track, a * 0.7);
        let rim = D2D1_ELLIPSE { point: Vector2 { x: center.0, y: center.1 }, radiusX: radius - 0.5, radiusY: radius - 0.5 };
        unsafe { self.ctx.DrawEllipse(&rim, &self.brush, o.scale, None::<&ID2D1StrokeStyle>) };
        self.glyph(icons_data::GEAR, center, 24.0 * o.scale, Ink::new(self.look.suffix, a));
        self.clear_pose();

        // A newer version is waiting: a button in the accent under the gear.
        if scene.island.update_ready {
            let f = Floating::Update;
            let (cx, cy, r) = f.spot();
            let bubble = scene.motion.bubbles.scale(Target::Floating(f));
            let (center, radius) = (o.at(cx, cy), r * o.scale);
            self.set_matrix(pose_matrix(center, Pose { scale: ((0.6 + 0.4 * a) * bubble).max(0.2), dy: 0.0 }));
            self.disc(center, radius, Tones::of(self.look.accent).primary_lit, a);
            self.glyph(icons_data::DOWNLOAD, center, 22.0 * o.scale, Ink::new(self.look.accent, a));
            self.clear_pose();
        }
    }

    /// Two tabs that share the width of the strip. A highlight slides from one to the other with the page.
    fn tabs(&self, scene: &Scene, o: Origin, a: f32) {
        let t = scene.motion.page.value.clamp(0.0, (Page::ALL.len() - 1) as f32);
        let (first, second) = (layout::tab(Page::Dashboard), layout::tab(Page::Clipboard));
        let (look, fonts) = (&self.look, &self.fonts);
        let grow = 0.9 + 0.1 * a;
        let swell = |page: Page| scene.motion.bubbles.scale(Target::Floating(Floating::Page(page)));
        let about = |card: &Card| o.at(card.x + card.w / 2.0, card.y + card.h / 2.0);
        let size = (first.w * o.scale, first.h * o.scale);
        let radius = size.1 / 2.0;

        for page in Page::ALL {
            let card = layout::tab(page);
            self.set_matrix(pose_matrix(about(&card), Pose { scale: (grow * swell(page)).max(0.2), dy: 0.0 }));
            self.fill_round(o.at(card.x, card.y), size, radius, Tones::of(look.accent).secondary, a);
        }

        let near = Page::ALL[(t.round() as usize).min(Page::ALL.len() - 1)];
        let lit_x = first.x + (second.x - first.x) * t;
        let lit = Card { x: lit_x, ..first };
        self.set_matrix(pose_matrix(about(&lit), Pose { scale: (grow * swell(near)).max(0.2), dy: 0.0 }));
        self.fill_round(o.at(lit.x, lit.y), size, radius, Tones::of(look.accent).primary_lit, a);

        let mix = |w: f32| {
            let (m, c) = (look.suffix, look.accent);
            (m.0 + (c.0 - m.0) * w, m.1 + (c.1 - m.1) * w, m.2 + (c.2 - m.2) * w)
        };
        let glyphs = [icons_data::GRID, icons_data::CLIPBOARD, icons_data::ROBOT, icons_data::CALENDAR, icons_data::FOLDER];
        for page in Page::ALL {
            let (label, glyph) = (page.label(), glyphs[page.index()]);
            let weight = (1.0 - (t - page.index() as f32).abs()).clamp(0.0, 1.0);
            let card = layout::tab(page);
            let centre = about(&card);
            self.set_matrix(pose_matrix(centre, Pose { scale: (grow * swell(page)).max(0.2), dy: 0.0 }));
            // The icon of the page you are on lifts a little.
            let (icon, gap) = ((16.0 + 2.0 * weight) * o.scale, 7.0 * o.scale);
            let text = utf16(label);
            // With many tabs only the one you are on has room for its name.
            let crowded = Page::ALL.len() > 5;
            let show = if crowded { weight } else { 1.0 };
            let width = icon + (gap + self.measure(&text, &fonts.side_text)) * show;
            let left = centre.0 - width / 2.0;
            let rgb = mix(weight);
            self.glyph(glyph, (left + icon / 2.0, centre.1), icon, Ink::new(rgb, a));
            self.text_at(&text, &fonts.side_text, rgb, a * show, (left + icon + gap, centre.1 + 4.0 * o.scale), Align::Left);
        }
        self.clear_pose();
    }

    pub(super) fn clipboard_page(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::clip_card();
        let m = self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let scale = o.scale;

        let copied = clipboard::just_copied();
        let title = if copied { "Copied" } else { "Clipboard" };
        self.text_at(&utf16(title), &fonts.greeting, if copied { accent } else { muted }, a, o.at(c.x + 18.0, c.y + 26.5), Align::Left);

        // Each part swells about its own centre, on top of the card's pose.
        let place = |card: &Card, bubble: f32| {
            let at = o.at(card.x + card.w / 2.0, card.y + card.h / 2.0);
            self.set_matrix(then(pose_matrix(at, Pose { scale: bubble.max(0.2), dy: 0.0 }), m));
        };

        self.search_field(scene, o, a);

        let button = layout::clip_clear();
        place(&button, scene.motion.bubbles.scale(Target::ClipClear));
        self.fill_round(o.at(button.x, button.y), (button.w * scale, button.h * scale), button.h / 2.0 * scale, look.track, a * 0.8);
        self.text_at(&utf16("Clear"), &fonts.side_text, white, a, o.at(button.x + button.w / 2.0, button.y + button.h / 2.0 + 4.5), Align::Center);
        place(&c, 1.0);

        let clips = scene.clips;
        if clips.is_empty() {
            let middle = c.x + c.w / 2.0;
            let (head, tail) = if clipboard::query().trim().is_empty() {
                ("Nothing copied yet".to_string(), "Text and pictures you copy show up here".to_string())
            } else {
                ("No matches".to_string(), format!("Nothing copied has \u{201c}{}\u{201d} in it", clipboard::query().trim()))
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
            self.set_matrix(then(pose_matrix(at, Pose { scale: bubble.max(0.2), dy: (1.0 - came) * 10.0 * o.scale }), m));
            // Brighter while the pointer is on it.
            let lit = ((bubble - 1.0) / 0.012).clamp(0.0, 1.0);
            let mut rgb = (ROW.0 + 0.04 * lit, ROW.1 + 0.045 * lit, ROW.2 + 0.055 * lit);
            // A pinned row is tinted; the row just copied flashes the accent.
            let tint = if clip.pinned { 0.1 } else { 0.0 } + if copied && first == 0 && i == 0 { 0.16 } else { 0.0 };
            rgb = (rgb.0 + (accent.0 - rgb.0) * tint, rgb.1 + (accent.1 - rgb.1) * tint, rgb.2 + (accent.2 - rgb.2) * tint);
            self.fill_round(o.at(row.x, row.y), (row.w * scale, row.h * scale), self.r_row() * scale, rgb, a);

            let mut text_x = row.x + 14.0;
            if let Some(image) = &clip.image {
                // The picture, shrunk to fit a 44 x 28 box.
                let fit = (44.0 / image.thumb_w as f32).min(28.0 / image.thumb_h as f32);
                let (w, h) = (image.thumb_w as f32 * fit, image.thumb_h as f32 * fit);
                let (x, y) = (row.x + 8.0 + (44.0 - w) / 2.0, row.y + (row.h - h) / 2.0);
                let (px, py) = o.at(x, y);
                let radius = 6.0 * scale;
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
            let (pin_rgb, pin_a) = if clip.pinned { (accent, 1.0) } else { (muted, 0.3 + 0.4 * lit) };
            self.glyph(icons_data::PIN, o.at(pin.0, pin.1), 16.0 * scale, Ink::new(pin_rgb, a * pin_a));

            let age = utf16(&clipboard::ago(clip.at.elapsed().as_secs()));
            self.text_at(&age, &fonts.label, muted, a * 0.9, o.at(row.x + row.w - 44.0, ink_y), Align::Right);
            let room = row.x + row.w - 44.0 - 36.0 - text_x;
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
            self.fill_round(o.at(x, top), (3.0 * scale, track * scale), 1.5 * scale, look.track, a * 0.5);
            self.fill_round(o.at(x, top + (track - track * share) * along), (3.0 * scale, track * share * scale), 1.5 * scale, muted, a * 0.8);
        }
        self.clear_pose();
    }

    /// The search field between the title and the Clear button.
    fn search_field(&self, scene: &Scene, o: Origin, a: f32) {
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let (f, scale) = (layout::clip_search(), o.scale);
        let radius = f.h / 2.0 * scale;
        self.fill_round(o.at(f.x, f.y), (f.w * scale, f.h * scale), radius, look.card_active, a);
        let ink_y = f.y + f.h / 2.0 + 4.5;
        let query = clipboard::query();
        let typing = scene.typing.filter(|_| crate::window::searching());
        let lit = if typing.is_some() { accent } else { muted };
        self.glyph(icons_data::SEARCH, o.at(f.x + 16.0, f.y + f.h / 2.0), 14.0 * scale, Ink::new(lit, a * 0.9));
        let left = f.x + 30.0;
        let clip = D2D_RECT_F { left: o.at(left, 0.0).0, top: o.at(0.0, f.y).1, right: o.at(f.x + f.w - 12.0, 0.0).0, bottom: o.at(0.0, f.y + f.h).1 };
        match typing {
            Some(edit) => {
                self.color(accent, a * 0.7);
                let rim = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: o.at(f.x, 0.0).0 + 0.5, top: o.at(0.0, f.y).1 + 0.5, right: o.at(f.x + f.w, 0.0).0 - 0.5, bottom: o.at(0.0, f.y + f.h).1 - 0.5 }, radiusX: radius, radiusY: radius };
                unsafe { self.ctx.DrawRoundedRectangle(&rim, &self.brush, scale.max(1.0), None::<&ID2D1StrokeStyle>) };
                let before = self.measure(&utf16(&edit.before_caret()), &fonts.label) / scale;
                let shift = (before - (f.w - 46.0) + 2.0).max(0.0);
                unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED) };
                if edit.is_empty() {
                    self.text_at(&utf16("Search copies"), &fonts.label, muted, a * 0.7, o.at(left, ink_y), Align::Left);
                } else {
                    self.text_at(&utf16(&edit.text()), &fonts.label, white, a, o.at(left - shift, ink_y), Align::Left);
                }
                let blink = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() / 530).is_multiple_of(2);
                if blink {
                    self.fill_round(o.at(left + before - shift, f.y + 7.0), (1.5 * scale, (f.h - 14.0) * scale), 0.0, white, a);
                }
                unsafe { self.ctx.PopAxisAlignedClip() };
            }
            None if query.trim().is_empty() => self.text_at(&utf16("Search copies"), &fonts.label, muted, a * 0.8, o.at(left, ink_y), Align::Left),
            None => {
                let fitted = self.fit_text(&query, &fonts.label, f.w - 46.0, scale);
                self.text_at(&fitted, &fonts.label, white, a, o.at(left, ink_y), Align::Left);
            }
        }
    }
}
