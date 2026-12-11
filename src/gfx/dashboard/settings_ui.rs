//! Draws the settings window: a rail of pages on the left, groups of rows on the right. It also holds the
//! few pieces the installer and the list share: the window frame, the switch, the marks and the muted red.

use super::design::ds;
use super::*;
use crate::settings::ui::{Control, Layout, Motion as UiMotion, RAIL_W, Rect, View, Widget};

type Rgb = (f32, f32, f32);

/// What the preview needs to draw the closed island: the island itself with the settings' look, and the data it shows.
#[derive(Clone, Copy)]
pub struct Preview<'a> {
    pub island: &'a crate::island::Island,
    pub clock: &'a crate::clock::Clock,
    pub report: &'a crate::weather::Report,
    pub media: &'a crate::media::Media,
    pub motion: &'a crate::motion::Motion,
    pub stats: &'a crate::system::Stats,
    pub time: f32,
}

/// The one muted red: a dark surface, a step above it, and text on it.
pub(super) const DANGER: Rgb = (0.17, 0.07, 0.085);
pub(super) const DANGER_UP: Rgb = (0.21, 0.085, 0.10);
pub(super) const DANGER_INK: Rgb = (0.90, 0.48, 0.51);
/// A knob that sits on the accent.
const KNOB_ON: Rgb = (0.05, 0.05, 0.055);

/// Everything one frame of the settings window shows.
pub struct SettingsScene<'a> {
    pub layout: &'a Layout,
    pub view: &'a View,
    pub motion: &'a UiMotion,
    /// The closed island shown under the page, when there is one.
    pub preview: Option<Preview<'a>>,
}

pub(super) fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

impl Gfx {
    /// A window's soft shadow, `body` fill and hairline rim, with the window `w` by `h` DIPs at the origin.
    pub(super) fn window_frame(&self, w: f32, h: f32, radius: f32, scale: f32, body: Rgb, alpha: f32) {
        let p = |v: f32| v * scale;
        for k in (1..=12).rev() {
            let g = k as f32 * 2.0;
            self.fill_round((p(-g), p(-g + 5.0)), (p(w + 2.0 * g), p(h + 2.0 * g)), p(radius + g), (0.0, 0.0, 0.0), 0.03 * alpha);
        }
        self.fill_round((0.0, 0.0), (p(w), p(h)), p(radius), body, alpha);
    }

    pub(super) fn dot(&self, (x, y): (f32, f32), radius: f32, rgb: Rgb, alpha: f32) {
        self.color(rgb, alpha);
        let e = D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: radius, radiusY: radius };
        unsafe { self.ctx.FillEllipse(&e, &self.brush) };
    }

    /// A tick in a `size` pixel box centred on `c`.
    pub(super) fn check_mark(&self, c: (f32, f32), size: f32, width: f32, rgb: Rgb, alpha: f32) {
        let k = size / 16.0;
        self.stroke_path(&[(c.0 - 4.5 * k, c.1 + 0.5 * k), (c.0 - 1.5 * k, c.1 + 3.5 * k), (c.0 + 4.5 * k, c.1 - 3.5 * k)], width, rgb, alpha);
    }

    pub(super) fn cross_mark(&self, c: (f32, f32), size: f32, width: f32, rgb: Rgb, alpha: f32) {
        self.cross_turned(c, size, width, rgb, alpha, 0.0);
    }

    /// The cross turned `angle` radians about its middle.
    pub(super) fn cross_turned(&self, c: (f32, f32), size: f32, width: f32, rgb: Rgb, alpha: f32, angle: f32) {
        let h = size * 0.3;
        let (sin, cos) = angle.sin_cos();
        for (sx, sy) in [(1.0, 1.0), (1.0, -1.0)] {
            let (dx, dy) = (h * sx, h * sy);
            let (rx, ry) = (dx * cos - dy * sin, dx * sin + dy * cos);
            self.stroke_path(&[(c.0 - rx, c.1 - ry), (c.0 + rx, c.1 + ry)], width, rgb, alpha);
        }
    }

    pub(super) fn plus_mark(&self, c: (f32, f32), size: f32, width: f32, rgb: Rgb, alpha: f32) {
        let h = size * 0.3;
        self.stroke_path(&[(c.0 - h, c.1), (c.0 + h, c.1)], width, rgb, alpha);
        self.stroke_path(&[(c.0, c.1 - h), (c.0, c.1 + h)], width, rgb, alpha);
    }

    /// A switch in `r` (36 by 20 DIPs): a pill that takes the accent as it turns on, and a round knob.
    pub(super) fn switch_track(&self, r: &Rect, t: f32, scale: f32) {
        let p = |v: f32| v * scale;
        self.fill_round((p(r.x), p(r.y)), (p(r.w), p(r.h)), p(r.h / 2.0), mix(ds::SURFACE_SEL, self.look.accent, t), 1.0);
        let knob = (p(r.x + r.h / 2.0 + t * (r.w - r.h)), p(r.y + r.h / 2.0));
        self.dot(knob, p(r.h / 2.0 - 2.0), mix(ds::TEXT_3, KNOB_ON, t), 1.0);
    }

    /// A button: a rounded rectangle with a centred label.
    pub(super) fn plain_button(&self, r: &Rect, label: &str, font: &Font, fill: Rgb, ink: Rgb, scale: f32) {
        let p = |v: f32| v * scale;
        self.fill_round((p(r.x), p(r.y)), (p(r.w), p(r.h)), p(ds::R_CONTROL), fill, 1.0);
        self.text_at(&utf16(label), font, ink, 1.0, (p(r.x + r.w / 2.0), p(r.y + r.h / 2.0 + font.px / scale * 0.36)), Align::Center);
    }

    /// The city row while it is typed into: a field with a caret, an accept and a cancel button.
    fn city_editor(&self, scene: &SettingsScene, scale: f32) {
        let SettingsScene { layout, view, motion, .. } = *scene;
        let Some(edit) = view.edit.as_ref() else {
            return;
        };
        let (look, fonts) = (&self.look, &self.fonts);
        let accent = look.accent;
        let p = |v: f32| v * scale;
        let (field, save, cancel) = layout.city_edit();

        self.fill_round((p(field.x), p(field.y)), (p(field.w), p(field.h)), p(ds::R_CONTROL), ds::BG, 1.0);
        self.rim((p(field.x), p(field.y)), (p(field.w), p(field.h)), p(ds::R_CONTROL), accent, 0.8);

        // The text is clipped to the field and slides left when it is longer than the field.
        let inner = field.w - 20.0;
        let text = utf16(&edit.text());
        let caret_x = self.measure(&utf16(&edit.before_caret()), &fonts.date) / scale;
        let shift = (caret_x - inner + 2.0).max(0.0);
        let left = field.x + 10.0 - shift;
        let baseline = field.y + field.h / 2.0 + 4.5;
        let clip = D2D_RECT_F { left: p(field.x + 6.0), top: p(field.y), right: p(field.x + field.w - 6.0), bottom: p(field.y + field.h) };
        unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED) };
        if edit.selected() {
            let width = self.measure(&text, &fonts.date) / scale;
            self.fill_round((p(left - 1.0), p(field.y + 6.0)), (p(width + 2.0), p(field.h - 12.0)), p(4.0), accent, 0.35);
        }
        if edit.is_empty() {
            self.text_at(&utf16("City name"), &fonts.date, ds::TEXT_3, 1.0, (p(left), p(baseline)), Align::Left);
        } else {
            self.text_at(&text, &fonts.date, ds::TEXT, 1.0, (p(left), p(baseline)), Align::Left);
        }
        if view.caret_on && !edit.selected() {
            self.fill_round((p(left + caret_x), p(field.y + 7.0)), (p(1.0).max(1.0), p(field.h - 14.0)), 0.0, ds::TEXT, 1.0);
        }
        unsafe { self.ctx.PopAxisAlignedClip() };

        // Accept (a tick) and cancel (a cross).
        for (control, r) in [(Control::CitySave, save), (Control::CityCancel, cancel)] {
            let (cx, cy) = r.centre();
            let centre = (p(cx), p(cy));
            let lit = view.hover == Some(control) || view.pressed == Some(control);
            self.set_matrix(pose_matrix(centre, Pose { scale: motion.scale(control).max(0.2), dy: 0.0 }));
            self.fill_round((p(r.x), p(r.y)), (p(r.w), p(r.h)), p(ds::R_CONTROL), if lit { ds::SURFACE_SEL } else { ds::SURFACE_UP }, 1.0);
            if control == Control::CitySave {
                self.check_mark(centre, p(16.0), p(1.5), ds::TEXT, 1.0);
            } else {
                self.cross_mark(centre, p(16.0), p(1.5), if lit { ds::TEXT } else { ds::TEXT_2 }, 1.0);
            }
            self.clear_pose();
        }
    }

    pub fn draw_settings(&self, scene: &SettingsScene, scale: f32) -> Result<()> {
        self.render_settings(scene, scale)?;
        unsafe { self.swap.Present(1, DXGI_PRESENT(0)).ok() }
    }

    pub fn render_settings(&self, scene: &SettingsScene, scale: f32) -> Result<()> {
        let SettingsScene { layout, view, motion, .. } = *scene;
        let (look, fonts) = (&self.look, &self.fonts);
        let accent = look.accent;
        let p = |v: f32| v * scale;
        let at = |x: f32, y: f32| (p(x), p(y));
        let size = |r: &Rect| (p(r.w), p(r.h));
        let lit = |control: Control| view.hover == Some(control) || view.pressed == Some(control);
        // A control shrinks a little while it is pressed.
        let pose = |r: &Rect, control: Control| {
            let (cx, cy) = r.centre();
            self.set_matrix(pose_matrix(at(cx, cy), Pose { scale: motion.scale(control).max(0.2), dy: 0.0 }));
        };

        unsafe {
            self.ctx.BeginDraw();
            self.ctx.Clear(Some(&TRANSPARENT));
        }
        let m = crate::settings::ui::SHADOW * scale;
        self.origin.set((m, m));
        self.clear_pose();
        let (w, h) = (crate::settings::ui::W, layout.height);
        self.window_frame(w, h, ds::R_PANEL, scale, ds::BG, 1.0);

        // The rail: the window's name, then a row for each page. The highlight slides to the page chosen.
        self.fill_round(at(RAIL_W, 12.0), (scale.max(1.0), p(h - 24.0)), 0.0, ds::HAIRLINE, 1.0);
        self.glyph(icons_data::GEAR, at(28.0, 28.0), p(16.0), Ink::new(ds::TEXT_2, 1.0));
        self.text_at(&utf16("Settings"), &fonts.track, ds::TEXT, 1.0, at(44.0, 33.0), Align::Left);
        let t = motion.tab.value.clamp(0.0, (layout.tabs.len() - 1) as f32);
        let (first, second) = (layout.tabs[0], layout.tabs[1]);
        for (i, tab) in crate::settings::ui::Tab::ALL.into_iter().enumerate() {
            let hot = motion.level(tab.control()) * (1.0 - (1.0 - (t - i as f32).abs()).clamp(0.0, 1.0));
            if hot > 0.0 {
                let r = layout.tabs[i];
                self.fill_round(at(r.x, r.y), size(&r), p(ds::R_CONTROL), ds::SURFACE_UP, hot);
            }
        }
        let selected = Rect { y: first.y + (second.y - first.y) * t, ..first };
        self.fill_round(at(selected.x, selected.y), size(&selected), p(ds::R_CONTROL), ds::SURFACE_SEL, 1.0);
        let icons = [icons_data::PALETTE, icons_data::CLOCK, icons_data::GEAR, icons_data::BELL, icons_data::GRID, icons_data::ROBOT, icons_data::EYE, icons_data::REFRESH];
        for (i, tab) in crate::settings::ui::Tab::ALL.into_iter().enumerate() {
            let near = (1.0 - (t - i as f32).abs()).clamp(0.0, 1.0);
            let r = layout.tabs[i];
            let rgb = mix(ds::TEXT_2, ds::TEXT, near.max(motion.level(tab.control())));
            pose(&r, tab.control());
            // The icon of the page under the pointer grows a little.
            self.glyph(icons[i], at(r.x + 20.0, r.y + r.h / 2.0), p(16.0 * (1.0 + 0.12 * motion.level(tab.control()))), Ink::new(rgb, 1.0));
            self.text_at(&utf16(tab.label()), &fonts.date, rgb, 1.0, at(r.x + 40.0, r.y + r.h / 2.0 + 4.5), Align::Left);
            self.clear_pose();
        }

        // The page's name, with the window's two buttons at the right.
        self.text_at(&utf16(view.tab.label()), &fonts.display, ds::TEXT, 1.0, at(RAIL_W + 20.0, 35.0), Align::Left);
        for control in [Control::Minimize, Control::Close] {
            let Some(r) = layout.rect_of(control) else { continue };
            pose(&r, control);
            let hot = motion.level(control);
            if hot > 0.0 {
                self.fill_round(at(r.x, r.y), size(&r), p(ds::R_CONTROL), if control == Control::Close { (0.30, 0.11, 0.13) } else { ds::SURFACE_UP }, hot);
            }
            let (cx, cy) = r.centre();
            let ink = mix(ds::TEXT_2, ds::TEXT, hot);
            if control == Control::Minimize {
                // The line sinks a pixel or two, towards where the window goes.
                self.stroke_path(&[at(cx - 5.0, cy + 2.0 * hot), at(cx + 5.0, cy + 2.0 * hot)], p(1.5), ink, 1.0);
            } else {
                // The cross turns a quarter.
                self.cross_turned(at(cx, cy), p(16.0), p(1.5), ink, 1.0, hot * std::f32::consts::FRAC_PI_2);
            }
            self.clear_pose();
        }

        for group in &layout.groups {
            self.text_at(&utf16(group.title), &fonts.greeting, ds::TEXT_2, 1.0, at(group.heading.x + 4.0, group.heading.y + 19.0), Align::Left);
            self.fill_round(at(group.card.x, group.card.y), size(&group.card), p(ds::R_CARD), ds::SURFACE, 1.0);

            for (i, row) in group.rows.iter().enumerate() {
                let r = row.rect;
                if let Widget::Toggle(control) = row.widget
                    && lit(control)
                {
                    self.fill_round(at(r.x + 4.0, r.y), (p(r.w - 8.0), p(r.h)), p(ds::R_CONTROL), ds::SURFACE_UP, 1.0);
                }
                if i > 0 {
                    self.fill_round(at(r.x + 16.0, r.y), (p(r.w - 32.0), scale.max(1.0)), 0.0, ds::HAIRLINE, 1.0);
                }
                if view.edit.is_some() && matches!(row.widget, Widget::Button(Control::City, _)) {
                    self.city_editor(scene, scale);
                    continue;
                }
                let baseline = r.y + r.h / 2.0 + 4.5;
                if matches!(row.widget, Widget::Swatches) {
                    // The theme's own name stands in for the label.
                    let name = crate::theme::NAMES[view.settings.theme.min(8) as usize];
                    self.text_at(&utf16(name), &fonts.date, ds::TEXT, 1.0, at(r.x + 16.0, baseline), Align::Left);
                } else if !row.label.is_empty() {
                    self.text_at(&utf16(row.label), &fonts.date, ds::TEXT, 1.0, at(r.x + 16.0, baseline), Align::Left);
                }
                let wr = row.widget_rect;
                match row.widget {
                    Widget::Toggle(control) => {
                        let (cx, cy) = wr.centre();
                        self.set_matrix(pose_matrix(at(cx, cy), Pose { scale: motion.scale(control).max(0.2), dy: 0.0 }));
                        self.switch_track(&wr, motion.toggle(control), scale);
                        self.clear_pose();
                    }
                    Widget::Slider(control) => {
                        let (Some(spec), track) = (control.slider(), row.slider_track()) else { continue };
                        let value = view.value_of(control);
                        let t = (value.saturating_sub(spec.min)) as f32 / (spec.max - spec.min).max(1) as f32;
                        let cy = track.y + track.h / 2.0;
                        let x = track.x + track.w * t;
                        self.fill_round(at(track.x, cy - 1.0), (p(track.w), p(2.0)), p(1.0), ds::SURFACE_SEL, 1.0);
                        self.fill_round(at(track.x, cy - 1.0), (p(x - track.x), p(2.0)), p(1.0), accent, 1.0);
                        self.dot(at(x, cy), p(7.0), ds::TEXT, 1.0);
                        let text = utf16(&format!("{value}{}", spec.unit));
                        self.text_at(&text, &fonts.side_num, ds::TEXT_2, 1.0, at(wr.x + wr.w, cy + 4.0), Align::Right);
                    }
                    Widget::Swatches => {
                        for (i, control) in Control::THEMES.into_iter().enumerate() {
                            let (cx, cy) = row.swatch(i).centre();
                            self.dot(at(cx, cy), p(8.0), crate::theme::accent(i as u16, view.settings.hue), 1.0);
                            if view.is_on(control) {
                                self.color(ds::TEXT, 1.0);
                                let ring = D2D1_ELLIPSE { point: Vector2 { x: p(cx), y: p(cy) }, radiusX: p(11.25), radiusY: p(11.25) };
                                unsafe { self.ctx.DrawEllipse(&ring, &self.brush, p(1.5), None::<&ID2D1StrokeStyle>) };
                            }
                        }
                    }
                    Widget::Segmented(left, left_text, _, right_text) => {
                        let t = match left {
                            Control::Notch => motion.style.value,
                            Control::MascotSoft => 1.0 - motion.toggle(left),
                            _ => motion.unit.value,
                        }
                        .clamp(0.0, 1.0);
                        self.fill_round(at(wr.x, wr.y), size(&wr), p(ds::R_CONTROL), ds::BG, 1.0);
                        let half = wr.w / 2.0;
                        self.fill_round(at(wr.x + 2.0 + t * (half - 2.0), wr.y + 2.0), (p(half - 2.0), p(wr.h - 4.0)), p(ds::R_CONTROL - 2.0), ds::SURFACE_SEL, 1.0);
                        let baseline = wr.y + wr.h / 2.0 + 4.0;
                        self.text_at(&utf16(left_text), &fonts.side_text, mix(ds::TEXT, ds::TEXT_2, t), 1.0, at(wr.x + half / 2.0, baseline), Align::Center);
                        self.text_at(&utf16(right_text), &fonts.side_text, mix(ds::TEXT_2, ds::TEXT, t), 1.0, at(wr.x + half * 1.5, baseline), Align::Center);
                    }
                    Widget::Button(control, text) => {
                        let beside = |value: &str, rgb: Rgb| {
                            self.text_at(&utf16(value), &fonts.label, rgb, 1.0, at(wr.x - 12.0, r.y + r.h / 2.0 + 4.0), Align::Right);
                        };
                        if control == Control::City {
                            let value = view.city.as_deref().unwrap_or("Not set");
                            let fitted = self.fit_text(value, &fonts.label, 118.0, scale);
                            self.text_at(&fitted, &fonts.label, ds::TEXT_2, 1.0, at(wr.x - 12.0, r.y + r.h / 2.0 + 4.0), Align::Right);
                        }
                        if matches!(control, Control::MascotEyes | Control::MascotAccessory | Control::MascotTry | Control::MascotEnergy) {
                            let cfg = crate::mascot::Config::unpack(view.settings.mascot);
                            let value = match control {
                                Control::MascotEyes => crate::mascot::EYES[usize::from(cfg.eyes)].to_string(),
                                Control::MascotEnergy => crate::mascot::ENERGY[usize::from(cfg.energy)].to_string(),
                                Control::MascotAccessory => crate::mascot::ACCESSORIES[usize::from(cfg.accessory)].to_string(),
                                _ => crate::mascot::forced().map_or("Automatic".to_string(), |e| e.label().to_string()),
                            };
                            beside(&value, ds::TEXT_2);
                        }
                        if control == Control::Monitor {
                            let screen = usize::from(view.settings.monitor);
                            beside(&if screen == 0 { "Main".to_string() } else { format!("Screen {}", screen + 1) }, ds::TEXT_2);
                        }
                        if matches!(control, Control::CheckNow | Control::InstallUpdate | Control::ReleaseNotes) {
                            use crate::update::Status;
                            let status = crate::update::status();
                            let (text, rgb) = match (control, &status) {
                                (Control::ReleaseNotes, _) => (format!("Version {}", crate::update::current()), ds::TEXT_2),
                                (Control::CheckNow, Status::Checking) => ("Checking…".to_string(), ds::TEXT_2),
                                (Control::CheckNow, Status::UpToDate) => ("Up to date".to_string(), ds::TEXT_2),
                                (Control::CheckNow, Status::Failed(_)) => ("Could not check".to_string(), DANGER_INK),
                                (Control::CheckNow, Status::Available(r)) => (format!("{} is out", r.version), accent),
                                (Control::InstallUpdate, Status::Available(r)) => (format!("Version {}", r.version), accent),
                                (Control::InstallUpdate, _) => ("Nothing new".to_string(), ds::TEXT_2),
                                _ => (String::new(), ds::TEXT_2),
                            };
                            beside(&text, rgb);
                        }
                        if control == Control::HotkeyCombo {
                            let name = crate::settings::HOTKEYS[usize::from(view.settings.hotkey_combo).min(crate::settings::HOTKEYS.len() - 1)];
                            beside(name, ds::TEXT_2);
                        }
                        if control == Control::CalendarPaste {
                            use crate::calendar::Status;
                            let snap = crate::calendar::snapshot();
                            let (text, rgb) = match &snap.status {
                                Status::NoLink => ("Not connected".to_string(), ds::TEXT_2),
                                Status::Loading => ("Reading…".to_string(), ds::TEXT_2),
                                Status::Ready => (format!("{} events soon", snap.events.len()), ds::TEXT_2),
                                Status::Failed(_) => ("Could not read link".to_string(), DANGER_INK),
                            };
                            beside(&text, rgb);
                        }
                        pose(&wr, control);
                        let hot = motion.level(control);
                        let (fill, ink) = if control == Control::Support { (mix(DANGER, DANGER_UP, hot), DANGER_INK) } else { (mix(ds::SURFACE_UP, ds::SURFACE_SEL, hot), mix(ds::TEXT_2, ds::TEXT, hot)) };
                        self.plain_button(&wr, text, &fonts.side_text, fill, ink, scale);
                        self.clear_pose();
                    }
                }
            }
        }

        // Save takes the accent while there is something to keep; Reset waits until something differs from the defaults.
        let (save_on, reset_on) = (view.dirty(), view.settings != crate::settings::Settings::default());
        for (r, control, label, on) in [(layout.save, Control::Save, "Save", save_on), (layout.reset, Control::Reset, "Reset to default", reset_on)] {
            let hot = if on { motion.level(control) } else { 0.0 };
            if on {
                pose(&r, control);
            }
            let (fill, ink) = match (control, on) {
                (Control::Save, true) => (mix(self.look.accent, (1.0, 1.0, 1.0), 0.12 * hot), KNOB_ON),
                (_, true) => (mix(ds::SURFACE_UP, ds::SURFACE_SEL, hot), mix(ds::TEXT_2, ds::TEXT, hot)),
                _ => (ds::SURFACE, ds::TEXT_3),
            };
            self.fill_round(at(r.x, r.y), size(&r), p(ds::R_CONTROL), fill, 1.0);
            self.text_at(&utf16(label), &fonts.date, ink, 1.0, at(r.x + r.w / 2.0, r.y + r.h / 2.0 + 4.5), Align::Center);
            self.clear_pose();
        }

        let q = layout.quit;
        pose(&q, Control::Quit);
        self.fill_round(at(q.x, q.y), size(&q), p(ds::R_CONTROL), mix(ds::SURFACE, DANGER, motion.level(Control::Quit)), 1.0);
        self.text_at(&utf16("Quit Lumi"), &fonts.date, DANGER_INK, 1.0, at(q.x + q.w / 2.0, q.y + q.h / 2.0 + 4.5), Align::Center);
        self.clear_pose();

        self.settings_preview(scene, scale);
        unsafe { self.ctx.EndDraw(None, None) }
    }

    /// The closed island as the settings now describe it, on a stand-in for the top of a screen under the page.
    fn settings_preview(&self, scene: &SettingsScene, scale: f32) {
        let Some(pv) = scene.preview else {
            return;
        };
        let r = scene.layout.preview;
        let p = |v: f32| v * scale;
        self.fill_round((p(r.x), p(r.y)), (p(r.w), p(r.h)), p(ds::R_CARD), ds::SURFACE_UP, 1.0);
        self.text_at(&utf16("Preview"), &self.fonts.side_text, ds::TEXT_3, 1.0, (p(r.x + 16.0), p(r.y + r.h - 14.0)), Align::Left);
        // The island is drawn at the size it has on the screen, hanging from the top edge of the panel, the pill a little below it; what
        // would reach outside the panel is cut.
        let clip = D2D_RECT_F { left: p(r.x), top: p(r.y), right: p(r.x + r.w), bottom: p(r.y + r.h) };
        unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        let m = crate::settings::ui::SHADOW * scale;
        self.origin.set((m + p(r.x + r.w / 2.0 - crate::island::CANVAS_W / 2.0), m + p(r.y + pv.island.top_margin())));
        self.clear_pose();
        let shown = Scene { island: pv.island, clock: pv.clock, report: pv.report, stats: pv.stats, media: pv.media, motion: pv.motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: pv.time };
        let _ = self.island_layers(&shown, scale);
        self.origin.set((m, m));
        self.clear_pose();
        unsafe { self.ctx.PopAxisAlignedClip() };
    }
}
