use super::*;
mod agents_ui;
mod calendar_ui;
mod files_ui;
mod phone_ui;
pub(super) mod mascot_ui;
mod plugin_ui;
mod dash_ui;
mod tasks_ui;
mod notes_ui;
mod alerts_ui;
mod chats_ui;
mod launcher_ui;
pub(super) mod clipboard;
mod glances;
pub mod settings_ui;
mod picker_ui;
pub mod setup_ui;

use crate::dashboard::{self as layout, Card};
use crate::media::Art;
use super::design::ds;


fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Where the notch sits on the canvas, to turn card coordinates (DIPs) into pixels.
#[derive(Clone, Copy)]
struct Origin {
    mid: f32,
    top: f32,
    scale: f32,
}

impl Origin {
    fn at(self, dx: f32, dy: f32) -> (f32, f32) {
        ((self.mid + dx) * self.scale, (self.top + dy) * self.scale)
    }
}

impl Gfx {
    /// The corner of a card, one step inside the open body's own (24 x roundness) by the edge gap, so the
    /// two curves run parallel at any roundness.
    pub(super) fn r_card(&self) -> f32 {
        (24.0 * self.look.corner.min(1.5) - layout::EDGE).max(0.0)
    }

    pub(super) fn floating(&self, scene: &Scene, (mid, top): (f32, f32), scale: f32) {
        self.floating_buttons(scene, Origin { mid, top, scale });
    }

    /// The open notch: a row of cards. A card appears once the body has grown past it, so
    /// the window region never cuts one off, and pops with a spring as it does.
    pub(super) fn dashboard(&self, scene: &Scene, (mid, top, half, height): (f32, f32, f32, f32), scale: f32) {
        let home = Origin { mid, top, scale };
        // Without a player row the lower part sits higher; sizes are compared in the layout's terms.
        let shift = scene.island.shift();
        let visible = |c: &Card| {
            let vertical = (height + shift - (c.y + c.h) - 2.0) / 10.0;
            let horizontal = (half - c.x.abs().max((c.x + c.w).abs()) - 2.0) / 10.0;
            vertical.min(horizontal).clamp(0.0, 1.0)
        };
        // The pages slide: the dashboard leaves to the left as the clipboard comes in from the right.
        let page = scene.motion.page.value.clamp(0.0, (layout::Page::ALL.len() - 1) as f32);
        let o = Origin { mid: mid - page * layout::slide(), ..home };
        // A page is drawn while any of it is on screen.
        let near = |index: f32| (page - index).abs() < 0.999;
        // A search clears the cards well before the results have come in, so the two do not show through each other.
        let search = scene.motion.search.value.clamp(0.0, 1.0);
        let cards = (1.0 - search * 3.0).clamp(0.0, 1.0);
        let dash = |c: &Card| if near(0.0) { visible(c) * cards } else { 0.0 };
        let always = |c: &Card| if near(0.0) { visible(c) } else { 0.0 };
        let sliding = (page - page.round()).abs() > 0.001;
        // Keep the sliding pages inside the body's own shape (its rounded bottom corners too), clear of the top strip.
        let masked = sliding && self.push_body_mask(mid, half, top, height, scale);
        // A card arrives by rising a few pixels and growing a hair; `bubble` is the pointer's small size change on top.
        let pop = |spring: f32, bubble: f32| Pose { scale: ((0.97 + 0.03 * spring) * bubble).max(0.2), dy: (1.0 - spring) * -6.0 * scale };
        let bubble = |t: layout::Target| scene.motion.bubbles.scale(t);

        let motion = scene.motion;
        self.clock_card(scene, o, dash(&layout::clock()), pop(motion.open_time.value, bubble(layout::Target::Card(layout::Glance::Clock))));
        // The weather and system cards trail the clock.
        self.weather_card(scene, o, dash(&layout::weather()), pop(motion.open_date.value, bubble(layout::Target::Card(layout::Glance::Weather))));
        self.system_card(scene, o, dash(&layout::system()), pop(motion.open_date.value, bubble(layout::Target::Card(layout::Glance::System))));
        self.media_panel(scene, o, if scene.island.player { dash(&layout::media()) } else { 0.0 }, pop(motion.open_date.value, bubble(layout::Target::Player)));
        let glances = Origin { top: o.top - shift, ..o };
        self.notes_widget(scene, glances, dash(&layout::notes()), pop(motion.open_date.value, bubble(layout::Target::NoteCard)));
        self.dash_cards(scene, glances, dash(&layout::dash_calendar()), pop(motion.open_date.value, 1.0));
        if crate::kit::widget_count() > 0 && scene.island.glance.is_none() {
            self.widget_row(scene, glances, dash(&layout::widget_card(0, 1)), pop(motion.open_date.value, 1.0));
        }
        let glance = scene.island.glance.unwrap_or(scene.island.last_glance);
        // The first row shows as soon as it is inside the body; the list under it as the body grows.
        let (first, full) = (dash(&glance.card()), dash(&scene.island.glance_card(glance)));
        self.glance_panel(scene, glances, first, full, pop(motion.open_date.value, 1.0));
        self.launcher_widget(scene, o, always(&layout::launch_field(0)));
        if search > 0.003 {
            self.launcher_rows(scene, o, always(&layout::launch_row(0)));
        }
        let incoming = Origin { mid: mid + (3.0 - page) * layout::slide(), ..home };
        self.clipboard_page(scene, incoming, if near(3.0) { visible(&layout::clip_card()) } else { 0.0 }, pop(1.0, 1.0));
        let agents = Origin { mid: mid + (4.0 - page) * layout::slide(), ..home };
        self.agents_page(scene, agents, if near(4.0) { visible(&layout::clip_card()) } else { 0.0 }, pop(1.0, 1.0));
        let files = Origin { mid: mid + (5.0 - page) * layout::slide(), ..home };
        self.files_page(scene, files, if near(5.0) { visible(&layout::clip_card()) } else { 0.0 }, pop(1.0, 1.0));
        let alerts = Origin { mid: mid + (2.0 - page) * layout::slide(), ..home };
        self.alerts_page(scene, alerts, if near(2.0) { visible(&layout::clip_card()) } else { 0.0 }, pop(1.0, 1.0));
        let chats = Origin { mid: mid + (7.0 - page) * layout::slide(), ..home };
        self.chats_page(scene, chats, if near(7.0) { visible(&layout::chat_card()) } else { 0.0 }, pop(1.0, 1.0));
        let calendar = Origin { mid: mid + (1.0 - page) * layout::slide(), ..home };
        self.calendar_page(scene, calendar, if near(1.0) { visible(&layout::clip_card()) } else { 0.0 }, pop(1.0, 1.0));
        let phone = Origin { mid: mid + (6.0 - page) * layout::slide(), ..home };
        self.phone_page(scene, phone, if near(6.0) { visible(&layout::clip_card()) } else { 0.0 }, pop(1.0, 1.0));
        let plugins = Origin { mid: mid + (9.0 - page) * layout::slide(), ..home };
        self.plugin_page(scene, plugins, if near(9.0) { visible(&layout::clip_card()) } else { 0.0 }, pop(1.0, 1.0));
        let tasks = Origin { mid: mid + (8.0 - page) * layout::slide(), ..home };
        self.tasks_page(scene, tasks, if near(8.0) { visible(&layout::clip_card()) } else { 0.0 }, pop(1.0, 1.0));
        if masked {
            unsafe { self.ctx.PopLayer() };
        }
    }

    /// Limits drawing to the open body, inset a little: flat along the top strip, rounded at the bottom
    /// like the body itself. Returns whether a mask was pushed (pop it with `PopLayer`).
    fn push_body_mask(&self, mid: f32, half: f32, top: f32, height: f32, scale: f32) -> bool {
        let inset = 6.0;
        let radius = ((24.0 * self.look.corner.min(1.5) - inset).max(0.0)) * scale;
        let rect = D2D_RECT_F {
            left: (mid - half + inset) * scale,
            top: (top - 40.0) * scale,
            right: (mid + half - inset) * scale,
            bottom: (top + height - inset) * scale,
        };
        let Ok(geometry) = (unsafe { self.factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius }) }) else {
            return false;
        };
        let everything = D2D_RECT_F { left: f32::MIN, top: f32::MIN, right: f32::MAX, bottom: f32::MAX };
        let params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: everything,
            geometricMask: std::mem::ManuallyDrop::new(geometry.cast::<ID2D1Geometry>().ok()),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: 0.0, m32: 0.0 },
            opacity: 1.0,
            opacityBrush: std::mem::ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe { self.ctx.PushLayer(&params, None::<&ID2D1Layer>) };
        // The mask was handed over as a borrowed reference; take it back so it is released.
        let _ = std::mem::ManuallyDrop::into_inner(params.geometricMask);
        true
    }

    /// How far page `page` has arrived: 0 while it is off to the side, 1 once it has settled.
    pub(super) fn arrival(&self, scene: &Scene, page: layout::Page) -> f32 {
        (1.0 - (scene.motion.page.value - page.index() as f32).abs()).clamp(0.0, 1.0)
    }

    /// Row `i` of a list coming in: 0 until its turn, then easing to 1, each row a little after the one above.
    pub(super) fn stagger(arrive: f32, i: usize) -> f32 {
        let t = (arrive * 1.7 - 0.12 * i as f32).clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    }

    pub(super) fn fill_round(&self, (x, y): (f32, f32), (w, h): (f32, f32), radius: f32, rgb: (f32, f32, f32), alpha: f32) {
        self.color(rgb, alpha);
        let rect = D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
        unsafe {
            self.ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius }, &self.brush);
        }
    }

    /// A one pixel line round a rounded rectangle, just inside its edge.
    pub(super) fn rim(&self, (x, y): (f32, f32), (w, h): (f32, f32), radius: f32, rgb: (f32, f32, f32), alpha: f32) {
        self.color(rgb, alpha);
        let rect = D2D_RECT_F { left: x + 0.5, top: y + 0.5, right: x + w - 0.5, bottom: y + h - 0.5 };
        let r = (radius - 0.5).max(0.0);
        unsafe { self.ctx.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: r, radiusY: r }, &self.brush, 1.0, None::<&ID2D1StrokeStyle>) };
    }

    /// Sets the card's pop transform, draws its background and returns the transform.
    fn begin_card(&self, c: &Card, o: Origin, alpha: f32, pose: Pose) -> Matrix3x2 {
        self.begin_card_with(c, o, alpha, pose, ds::SURFACE)
    }

    fn begin_card_with(&self, c: &Card, o: Origin, alpha: f32, pose: Pose, fill: (f32, f32, f32)) -> Matrix3x2 {
        let (x, y) = o.at(c.x, c.y);
        let size = (c.w * o.scale, c.h * o.scale);
        let m = pose_matrix((x + size.0 / 2.0, y + size.1 / 2.0), pose);
        self.set_matrix(m);
        let radius = self.r_card() * o.scale;
        self.fill_round((x, y), size, radius, fill, alpha);
        m
    }

    /// The progress line of the player: a thin track with the played part in the accent and a small thumb.
    fn progress_wave(&self, scene: &Scene, o: Origin, a: f32) {
        let (media, accent) = (scene.media, self.look.accent);
        let c = layout::media();
        let s = o.scale;
        let (x0, x1, cy) = (c.x + 72.0, c.x + 72.0 + layout::media_text_w(), c.y + 52.0);
        let height = 3.0 * s;
        self.fill_round(o.at(x0, cy - 1.5), ((x1 - x0) * s, height), height / 2.0, ds::SURFACE_SEL, a);
        let Some(done) = media.progress().filter(|_| media.active) else {
            return;
        };
        let at = x0 + (x1 - x0) * done;
        self.fill_round(o.at(x0, cy - 1.5), ((at - x0) * s, height), height / 2.0, accent, a);
        // The thumb is a little bigger when the pointer is on the line, and more while it is dragged.
        let g = scene.motion.bubbles.scale(layout::Target::Seek);
        let centre = o.at(at, cy);
        self.disc(centre, 4.0 * s * g, ds::TEXT, a);
    }

    /// Cover art in a rounded square at `(x, y)` pixels, or a note on a tile when there is none.
    pub(super) fn draw_art(&self, art: Option<&Art>, (x, y): (f32, f32), size: f32, radius: f32, alpha: f32) {
        let corners = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: x, top: y, right: x + size, bottom: y + size },
            radiusX: radius,
            radiusY: radius,
        };
        let brush = art.and_then(|picture| {
            let fit = size / picture.size as f32;
            let place = Matrix3x2 { m11: fit, m12: 0.0, m21: 0.0, m22: fit, m31: x, m32: y };
            self.art_brush(picture, place, alpha)
        });
        match brush {
            Some(brush) => unsafe { self.ctx.FillRoundedRectangle(&corners, &brush) },
            None => {
                self.fill_round((x, y), (size, size), radius, self.look.track, alpha);
                self.glyph(icons_data::MUSIC_NOTE, (x + size / 2.0, y + size / 2.0), size * 0.5, Ink::new(self.look.suffix, alpha));
            }
        }
    }

    fn media_panel(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::media();
        let m = self.begin_card_with(&c, o, a, pose, Self::mix3(ds::SURFACE, ds::SURFACE_UP, Self::hover_of(scene, layout::Target::Player)));
        let (media, look, fonts) = (scene.media, &self.look, &self.fonts);
        let (white, muted) = (ds::TEXT, ds::TEXT_2);
        let s = o.scale;
        let left = c.x + 72.0;

        // Cover art, or a placeholder when nothing is playing or the app sends none.
        let art_at = o.at(c.x + 8.0, c.y + 8.0);
        self.draw_art(media.art.as_deref(), art_at, 48.0 * s, 8.0 * s, a);

        let (title, artist) = match (media.active, media.title.as_str(), media.artist.as_str()) {
            (false, _, _) => ("Nothing playing", "Start music in any app"),
            (true, "", artist) => ("Unknown title", artist),
            (true, title, artist) => (title, artist),
        };
        let text_w = layout::media_text_w();
        let title = self.cached_fit(1, title, &fonts.track, text_w, s);
        self.text_at(&title, &fonts.track, white, a, o.at(left, c.y + 24.0), Align::Left);
        // The times take the right end of the artist's line; the artist gets what is left.
        let mut artist_room = text_w;
        if media.active && media.duration_ms > 0 {
            let times = utf16(&format!("{} / {}", crate::media::clock_text(media.position_now()), crate::media::clock_text(media.duration_ms)));
            artist_room -= self.measure(&times, &fonts.side_num) / s + 10.0;
            self.text_at(&times, &fonts.side_num, ds::TEXT_3, a, o.at(left + text_w, c.y + 41.0), Align::Right);
        }
        let artist = self.cached_fit(2, artist, &fonts.label, artist_room.max(40.0), s);
        self.text_at(&artist, &fonts.label, muted, a, o.at(left, c.y + 41.0), Align::Left);
        self.progress_wave(scene, o, a);

        for control in layout::Button::ALL {
            let (cx, cy, _) = control.spot();
            let on = media.active
                && match control {
                    layout::Button::Previous => media.can_previous,
                    layout::Button::PlayPause => media.can_toggle,
                    _ => media.can_next,
                };
            let alpha = a * if on { 1.0 } else { 0.3 };
            let centre = o.at(cx, cy);
            // The button grows a touch on hover and shrinks a touch when pressed, about its own centre.
            let swell = scene.motion.bubbles.scale(layout::Target::Button(control));
            self.set_matrix(then(pose_matrix(o.at(cx, cy), Pose { scale: swell, dy: 0.0 }), m));
            match control {
                layout::Button::Previous | layout::Button::Next => {
                    if on && swell > 1.01 {
                        self.fill_round((centre.0 - 17.0 * s, centre.1 - 17.0 * s), (34.0 * s, 34.0 * s), ds::R_CONTROL * s, ds::SURFACE_UP, alpha);
                    }
                    // On hover the icon leans a couple of pixels the way it points.
                    let (icon, way) = if control == layout::Button::Previous { (icons_data::SKIP_BACK, -1.0) } else { (icons_data::SKIP_FORWARD, 1.0) };
                    let lean = ((swell - 1.0) / 0.04).clamp(0.0, 1.0) * 2.0 * s * way;
                    self.glyph(icon, (centre.0 + lean, centre.1), 18.0 * s, Ink::new(white, alpha));
                }
                _ => {
                    // The play button is the one solid thing in the row: an off-white disc with a dark icon.
                    self.disc(centre, 18.0 * s, white, alpha);
                    let glyph = if media.playing { icons_data::PAUSE } else { icons_data::PLAY };
                    self.glyph(glyph, centre, 18.0 * s, Ink::new((0.04, 0.04, 0.05), alpha));
                }
            }
            self.set_matrix(m);
        }
        let _ = look;
        self.clear_pose();
    }

    fn clock_card(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::clock();
        let lit = scene.island.glance == Some(layout::Glance::Clock);
        let m = self.begin_card_with(&c, o, a, pose, if lit { ds::SURFACE_SEL } else { Self::mix3(ds::SURFACE, ds::SURFACE_UP, Self::hover_of(scene, layout::Target::Card(layout::Glance::Clock))) });
        let (clock, fonts) = (scene.clock, &self.fonts);
        let left = c.x + 16.0;

        self.text_at(&utf16("Local time"), &fonts.greeting, ds::TEXT_2, a, o.at(left, c.y + 26.0), Align::Left);
        self.text_at(&utf16(&format!("Week {}", clock.week)), &fonts.label, ds::TEXT_3, a, o.at(c.x + c.w - 16.0, c.y + 26.0), Align::Right);

        // The time is left-aligned; a long 12-hour time is scaled down to fit.
        let hops: Vec<f32> = scene.motion.hops.iter().map(|s| s.value).collect();
        let time_w = self.time_width(&clock.time, &fonts.big) / o.scale;
        let inner = c.w - 32.0;
        let fit = (inner / time_w.max(1.0)).min(1.0);
        let center = o.at(left + time_w * fit / 2.0, c.y + 80.0);
        let about = (center.0, center.1 - 0.35 * fonts.big.hour.px);
        self.set_matrix(then(pose_matrix(about, Pose { scale: fit, dy: 0.0 }), m));
        self.time_raw(&clock.time, &fonts.big, a, center, &hops);
        self.set_matrix(m);

        self.text_at(&clock.date, &fonts.date, ds::TEXT_2, a, o.at(left, c.y + 104.0), Align::Left);

        // The week, with today on a quiet square.
        let cell = inner / 7.0;
        for (i, initial) in clock.initials.iter().enumerate().take(7) {
            let x = left + cell * (i as f32 + 0.5);
            let today = i == clock.weekday;
            if today {
                let at = o.at(x - 10.0, c.y + 115.0);
                self.fill_round(at, (20.0 * o.scale, 20.0 * o.scale), 6.0 * o.scale, ds::SURFACE_SEL, a);
            }
            let rgb = if today { ds::TEXT } else { ds::TEXT_3 };
            self.text_at(&utf16(initial), &fonts.side_text, rgb, a, o.at(x, c.y + 129.0), Align::Center);
        }
        self.clear_pose();
    }

    fn weather_card(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::weather();
        let lit = scene.island.glance == Some(layout::Glance::Weather);
        self.begin_card_with(&c, o, a, pose, if lit { ds::SURFACE_SEL } else { Self::mix3(ds::SURFACE, ds::SURFACE_UP, Self::hover_of(scene, layout::Target::Card(layout::Glance::Weather))) });
        let fonts = &self.fonts;
        let left = c.x + 16.0;

        match scene.report {
            Report::Ready(w) => {
                let glyph = Self::weather_glyph(weather::kind(w.code), w.is_day);
                self.glyph(glyph, o.at(left + 12.0, c.y + 38.0), 24.0 * o.scale, Ink::new(ds::TEXT_2, a));
                let temp = utf16(&format!("{}\u{b0}", crate::settings::temp(w.temp)));
                self.text_at(&temp, &fonts.temp, ds::TEXT, a, o.at(left + 34.0, c.y + 50.0), Align::Left);
                self.text_at(&utf16(weather::label(w.code)), &fonts.date, ds::TEXT_2, a, o.at(left, c.y + 92.0), Align::Left);
                let city = self.cached_fit(0, &w.city, &fonts.label, c.w - 32.0, o.scale);
                self.text_at(&city, &fonts.label, ds::TEXT, a, o.at(left, c.y + 112.0), Align::Left);
                let range = utf16(&format!("H {}\u{b0}  L {}\u{b0}", crate::settings::temp(w.high), crate::settings::temp(w.low)));
                self.text_at(&range, &fonts.side_num, ds::TEXT_3, a, o.at(left, c.y + 131.0), Align::Left);
            }
            other => {
                let (icon, first, second) = match other {
                    Report::NoCity => (icons_data::LOCATION, "Set your city", "Click to choose one"),
                    Report::UnknownCity => (icons_data::LOCATION, "Could not find it", "Click to try another"),
                    Report::Offline => (icons_data::CLOUD, "Weather is offline", "It will try again"),
                    _ => (icons_data::CLOUD, "Loading", ""),
                };
                let middle = c.x + c.w / 2.0;
                self.glyph(icon, o.at(middle, c.y + 48.0), 22.0 * o.scale, Ink::new(ds::TEXT_3, a));
                self.text_at(&utf16(first), &fonts.date, ds::TEXT, a, o.at(middle, c.y + 84.0), Align::Center);
                self.text_at(&utf16(second), &fonts.label, ds::TEXT_3, a, o.at(middle, c.y + 104.0), Align::Center);
            }
        }
        self.clear_pose();
    }

    fn system_card(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::system();
        let lit = scene.island.glance == Some(layout::Glance::System);
        self.begin_card_with(&c, o, a, pose, if lit { ds::SURFACE_SEL } else { Self::mix3(ds::SURFACE, ds::SURFACE_UP, Self::hover_of(scene, layout::Target::Card(layout::Glance::System))) });
        let (fonts, stats) = (&self.fonts, scene.stats);
        let (left, right, inner) = (c.x + 16.0, c.x + c.w - 16.0, c.w - 32.0);

        self.text_at(&utf16("System"), &fonts.side_text, ds::TEXT_2, a, o.at(left, c.y + 22.0), Align::Left);
        let up = utf16(&format!("Up {}", layout::uptime(stats.uptime_secs)));
        self.text_at(&up, &fonts.label, ds::TEXT_3, a, o.at(right, c.y + 22.0), Align::Right);

        let disk = stats.drives.first().map(|d| (format!("Disk {}", d.letter), d.used()));
        let bars = [("CPU".to_string(), stats.cpu), ("Memory".to_string(), stats.ram)];
        for (i, (name, value)) in bars.into_iter().chain(disk).enumerate() {
            let base = c.y + 46.0 + 28.0 * i as f32;
            let name = name.as_str();
            let value = value.clamp(0.0, 1.0);
            self.text_at(&utf16(name), &fonts.label, ds::TEXT_2, a, o.at(left, base), Align::Left);
            let percent = utf16(&format!("{}%", (value * 100.0).round() as u32));
            self.text_at(&percent, &fonts.side_num, ds::TEXT, a, o.at(right, base), Align::Right);

            let height = 3.0 * o.scale;
            let track = o.at(left, base + 9.0);
            self.fill_round(track, (inner * o.scale, height), height / 2.0, ds::SURFACE_SEL, a);
            if value > 0.0 {
                let filled = (inner * value * o.scale).max(height);
                self.fill_round(track, (filled, height), height / 2.0, ds::TEXT_2, a);
            }
        }

        let (down, upload) = (layout::speed_text(stats.net_down), layout::speed_text(stats.net_up));
        let (down, upload) = (down.trim_end_matches("/s"), upload.trim_end_matches("/s"));
        self.text_at(&utf16(&format!("\u{2193} {down}")), &fonts.label, ds::TEXT_3, a, o.at(left, c.y + 133.0), Align::Left);
        self.text_at(&utf16(&format!("\u{2191} {upload}")), &fonts.label, ds::TEXT_3, a, o.at(right, c.y + 133.0), Align::Right);
        self.clear_pose();
    }
}
