//! Draws the settings window in the island's own look: dark cards, blue accent, springy controls.

use super::*;
use crate::settings::ui::{Control, Layout, Motion as UiMotion, RAIL_W, Rect, View, Widget};

const BODY: (f32, f32, f32) = (0.035, 0.04, 0.055);
const WELL: (f32, f32, f32) = (0.05, 0.056, 0.074);
const SWITCH_OFF: (f32, f32, f32) = (0.17, 0.19, 0.25);
const CHIP: (f32, f32, f32) = (0.125, 0.145, 0.195);
const LIT: (f32, f32, f32) = (0.15, 0.2, 0.3);
const DANGER: (f32, f32, f32) = (0.17, 0.065, 0.085);
const DANGER_INK: (f32, f32, f32) = (1.0, 0.5, 0.55);

/// Everything one frame of the settings window shows.
pub struct SettingsScene<'a> {
    pub layout: &'a Layout,
    pub view: &'a View,
    pub motion: &'a UiMotion,
}

fn mix(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> (f32, f32, f32) {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

impl Gfx {
    /// A switch in `wr`: the track takes the accent as it turns on and the knob slides across.
    fn switch(&self, wr: &Rect, control: Control, scene: &SettingsScene, scale: f32) {
        let motion = scene.motion;
        let accent = self.look.accent;
        let p = |v: f32| v * scale;
        let (cx, cy) = wr.centre();
        self.set_matrix(pose_matrix((p(cx), p(cy)), Pose { scale: motion.scale(control).max(0.2), dy: 0.0 }));
        let t = motion.toggle(control);
        self.fill_round((p(wr.x), p(wr.y)), (p(wr.w), p(wr.h)), p(wr.h / 2.0), mix(SWITCH_OFF, accent, t), 1.0);
        // The knob is a cookie that turns as it slides across.
        let knob = (p(wr.x + 12.0 + t * 20.0), p(wr.y + wr.h / 2.0));
        self.shape_of(Shape::Sunny, knob, p(10.5 + 1.5 * t), t * std::f32::consts::PI, mix((0.75, 0.78, 0.85), (1.0, 1.0, 1.0), t), 1.0);
        // On, the knob carries a tick in the track's colour.
        if t > 0.5 {
            let ink = (accent.0 * 0.25, accent.1 * 0.25, accent.2 * 0.3);
            self.stroke_path(&[(knob.0 - p(3.4), knob.1 + p(0.2)), (knob.0 - p(1.0), knob.1 + p(2.8)), (knob.0 + p(3.6), knob.1 - p(2.6))], p(1.8), ink, (t - 0.5) * 2.0);
        }
        self.clear_pose();
    }

    /// The city row while it is typed into: a field with a caret, an accept and a cancel button.
    fn city_editor(&self, scene: &SettingsScene, scale: f32) {
        let SettingsScene { layout, view, motion } = *scene;
        let Some(edit) = view.edit.as_ref() else {
            return;
        };
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let p = |v: f32| v * scale;
        let (field, save, cancel) = layout.city_edit();

        self.fill_round((p(field.x), p(field.y)), (p(field.w), p(field.h)), p(10.0), WELL, 1.0);
        self.color(accent, 0.7);
        let rim = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: p(field.x) + 0.5, top: p(field.y) + 0.5, right: p(field.x + field.w) - 0.5, bottom: p(field.y + field.h) - 0.5 }, radiusX: p(10.0), radiusY: p(10.0) };
        unsafe { self.ctx.DrawRoundedRectangle(&rim, &self.brush, scale.max(1.0), None::<&ID2D1StrokeStyle>) };

        // The text is clipped to the field and slides left when it is longer than the field.
        let inner = field.w - 20.0;
        let text = utf16(&edit.text());
        let caret_x = self.measure(&utf16(&edit.before_caret()), &fonts.date) / scale;
        let shift = (caret_x - inner + 2.0).max(0.0);
        let left = field.x + 10.0 - shift;
        let clip = D2D_RECT_F { left: p(field.x + 6.0), top: p(field.y), right: p(field.x + field.w - 6.0), bottom: p(field.y + field.h) };
        unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED) };
        if edit.selected() {
            let width = self.measure(&text, &fonts.date) / scale;
            self.fill_round((p(left - 1.0), p(field.y + 5.0)), (p(width + 2.0), p(field.h - 10.0)), p(4.0), accent, 0.35);
        }
        if edit.is_empty() {
            self.text_at(&utf16("City name"), &fonts.date, muted, 0.7, (p(left), p(field.y + field.h / 2.0 + 4.5)), Align::Left);
        } else {
            self.text_at(&text, &fonts.date, white, 1.0, (p(left), p(field.y + field.h / 2.0 + 4.5)), Align::Left);
        }
        if view.caret_on && !edit.selected() {
            self.fill_round((p(left + caret_x), p(field.y + 6.0)), (p(1.5).max(1.0), p(field.h - 12.0)), 0.0, white, 1.0);
        }
        unsafe { self.ctx.PopAxisAlignedClip() };

        // Accept (a tick) and cancel (a cross).
        for (control, r) in [(Control::CitySave, save), (Control::CityCancel, cancel)] {
            let (cx, cy) = r.centre();
            let centre = (p(cx), p(cy));
            self.set_matrix(pose_matrix(centre, Pose { scale: motion.scale(control).max(0.2), dy: 0.0 }));
            let fill = if control == Control::CitySave { LIT } else { CHIP };
            self.fill_round((p(r.x), p(r.y)), (p(r.w), p(r.h)), p(r.h / 2.0), fill, 1.0);
            if control == Control::CitySave {
                self.stroke_path(&[(p(cx - 5.0), p(cy + 0.5)), (p(cx - 1.5), p(cy + 4.0)), (p(cx + 5.5), p(cy - 4.0))], p(1.8), accent, 1.0);
            } else {
                self.stroke_path(&[(p(cx - 4.5), p(cy - 4.5)), (p(cx + 4.5), p(cy + 4.5))], p(1.7), white, 1.0);
                self.stroke_path(&[(p(cx - 4.5), p(cy + 4.5)), (p(cx + 4.5), p(cy - 4.5))], p(1.7), white, 1.0);
            }
            self.clear_pose();
        }
    }

    pub fn draw_settings(&self, scene: &SettingsScene, scale: f32) -> Result<()> {
        self.render_settings(scene, scale)?;
        unsafe { self.swap.Present(1, DXGI_PRESENT(0)).ok() }
    }

    pub fn render_settings(&self, scene: &SettingsScene, scale: f32) -> Result<()> {
        let SettingsScene { layout, view, motion } = *scene;
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (look.hour, look.accent, look.suffix);
        let p = |v: f32| v * scale;
        let at = |x: f32, y: f32| (p(x), p(y));
        let size = |r: &Rect| (p(r.w), p(r.h));
        // A control swells about its own centre.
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
        // A soft shadow from rings that grow fainter outward, a little lower than the window.
        for k in (1..=15).rev() {
            let g = k as f32 * 2.0;
            self.fill_round(at(-g, -g + 5.0), at(w + 2.0 * g, h + 2.0 * g), p(20.0 + g), (0.0, 0.0, 0.0), 0.045);
        }
        self.fill_round((0.0, 0.0), at(w, h), p(20.0), BODY, 1.0);
        self.color(self.look.track, 0.7);
        let rim = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: 0.5, top: 0.5, right: p(w) - 0.5, bottom: p(h) - 0.5 }, radiusX: p(20.0), radiusY: p(20.0) };
        unsafe { self.ctx.DrawRoundedRectangle(&rim, &self.brush, 1.0, None::<&ID2D1StrokeStyle>) };

        let tones = Tones::of(accent);
        // The rail at the left: the app's name, then a button for each page; the highlight slides between them.
        let rail = layout.rail;
        self.fill_round(at(rail.x, rail.y), size(&rail), p(18.0), WELL, 1.0);
        self.shape_of(Shape::Flower, at(40.0, 32.0), p(15.0), 0.0, tones.primary_lit, 1.0);
        self.glyph(icons_data::GEAR, at(40.0, 32.0), p(18.0), Ink::new(accent, 1.0));
        self.text_at(&utf16("Settings"), &fonts.display, white, 1.0, at(64.0, 40.0), Align::Left);
        let t = motion.tab.value.clamp(0.0, (layout.tabs.len() - 1) as f32);
        let (first, second) = (layout.tabs[0], layout.tabs[1]);
        let lit = Rect { y: first.y + (second.y - first.y) * t, ..first };
        self.fill_round(at(lit.x, lit.y), size(&lit), p(lit.h / 2.0), tones.primary_lit, 1.0);
        let icons = [icons_data::PALETTE, icons_data::EYE, icons_data::BELL, icons_data::GRID, icons_data::ROBOT, icons_data::REFRESH];
        for (i, tab) in crate::settings::ui::Tab::ALL.into_iter().enumerate() {
            let near = (1.0 - (t - i as f32).abs()).clamp(0.0, 1.0);
            let r = layout.tabs[i];
            let rgb = mix(muted, accent, near);
            pose(&r, tab.control());
            self.glyph(icons[i], at(r.x + 26.0, r.y + r.h / 2.0), p(18.0 + 2.0 * near), Ink::new(rgb, 1.0));
            self.text_at(&utf16(tab.label()), &fonts.track, rgb, 1.0, at(r.x + 48.0, r.y + r.h / 2.0 + 4.5), Align::Left);
            self.clear_pose();
        }

        // The page's name in heavy type, with the window's two buttons at the right.
        let page = view.tab.label();
        self.text_at(&utf16(page), &fonts.display, white, 1.0, at(RAIL_W + 16.0, 38.0), Align::Left);
        for control in [Control::Minimize, Control::Close] {
            let Some(r) = layout.rect_of(control) else { continue };
            pose(&r, control);
            if view.hover == Some(control) || view.pressed == Some(control) {
                let fill = if control == Control::Close { (0.5, 0.13, 0.17) } else { CHIP };
                self.fill_round(at(r.x, r.y), size(&r), p(10.0), fill, 1.0);
            }
            let (cx, cy) = r.centre();
            if control == Control::Minimize {
                self.stroke_path(&[at(cx - 6.0, cy + 3.0), at(cx + 6.0, cy + 3.0)], p(1.7), white, 1.0);
            } else {
                self.stroke_path(&[at(cx - 5.0, cy - 5.0), at(cx + 5.0, cy + 5.0)], p(1.7), white, 1.0);
                self.stroke_path(&[at(cx - 5.0, cy + 5.0), at(cx + 5.0, cy - 5.0)], p(1.7), white, 1.0);
            }
            self.clear_pose();
        }

        for group in &layout.groups {
            self.shape_of(Shape::Clover, at(group.heading.x + 9.0, group.heading.y + 13.0), p(5.5), 0.0, accent, 1.0);
            self.text_at(&utf16(group.title), &fonts.greeting, tones.quiet, 1.0, at(group.heading.x + 20.0, group.heading.y + 17.0), Align::Left);
            self.fill_round(at(group.card.x, group.card.y), size(&group.card), p(24.0), tones.secondary, 1.0);

            for (i, row) in group.rows.iter().enumerate() {
                let r = row.rect;
                if i > 0 {
                    self.fill_round(at(r.x + 14.0, r.y), (p(r.w - 28.0), scale.max(1.0)), 0.0, self.look.track, 0.4);
                }
                if view.edit.is_some() && matches!(row.widget, Widget::Button(Control::City, _)) {
                    self.city_editor(scene, scale);
                    continue;
                }
                if matches!(row.widget, Widget::Swatches) {
                    // The theme's own name stands in for the label.
                    let name = crate::theme::NAMES[view.settings.theme.min(7) as usize];
                    self.text_at(&utf16(name), &fonts.date, white, 1.0, at(r.x + 16.0, r.y + r.h / 2.0 + 4.5), Align::Left);
                } else if !row.label.is_empty() {
                    self.text_at(&utf16(row.label), &fonts.date, white, 1.0, at(r.x + 16.0, r.y + r.h / 2.0 + 4.5), Align::Left);
                }
                let wr = row.widget_rect;
                match row.widget {
                    Widget::Toggle(control) => {
                        self.switch(&wr, control, scene, scale);
                    }
                    Widget::Slider(control) => {
                        let (Some(spec), track) = (control.slider(), row.slider_track()) else { continue };
                        let value = view.value_of(control);
                        let t = (value.saturating_sub(spec.min)) as f32 / (spec.max - spec.min).max(1) as f32;
                        let cy = track.y + track.h / 2.0;
                        // A thick track that parts around the handle: filled to its left, empty to its right.
                        let (h, gap) = (10.0, 4.0 * motion.scale(control));
                        let x = track.x + track.w * t;
                        if x - gap > track.x {
                            self.round_rect_radii(at(track.x, cy - h / 2.0), (p(x - gap - track.x), p(h)), [p(h / 2.0), p(2.0), p(2.0), p(h / 2.0)], accent, 1.0);
                        }
                        if track.x + track.w > x + gap {
                            self.round_rect_radii(at(x + gap, cy - h / 2.0), (p(track.x + track.w - x - gap), p(h)), [p(2.0), p(h / 2.0), p(h / 2.0), p(2.0)], self.look.track, 1.0);
                        }
                        self.fill_round(at(x - 2.0, cy - 12.0 * motion.scale(control)), (p(4.0), p(24.0 * motion.scale(control))), p(2.0), accent, 1.0);
                        let text = utf16(&format!("{value}{}", spec.unit));
                        self.text_at(&text, &fonts.side_num, white, 1.0, at(wr.x + wr.w - 2.0, cy + 4.5), Align::Right);
                    }
                    Widget::Swatches => {
                        for (i, control) in Control::THEMES.into_iter().enumerate() {
                            let (cx, cy) = row.swatch(i).centre();
                            let radius = p(9.0 * motion.scale(control));
                            self.shape_of(if i % 2 == 0 { Shape::Cookie } else { Shape::Flower }, at(cx, cy), radius * 1.05, 0.0, crate::theme::accent(i as u16), 1.0);
                            if view.is_on(control) {
                                self.color(white, 1.0);
                                let ring = D2D1_ELLIPSE { point: Vector2 { x: p(cx), y: p(cy) }, radiusX: p(12.5), radiusY: p(12.5) };
                                unsafe { self.ctx.DrawEllipse(&ring, &self.brush, p(1.6), None::<&ID2D1StrokeStyle>) };
                            }
                        }
                    }
                    Widget::Segmented(left, left_text, _, right_text) => {
                        let t = if left == Control::Notch { motion.style.value } else { motion.unit.value }.clamp(0.0, 1.0);
                        self.fill_round(at(wr.x, wr.y), size(&wr), p(wr.h / 2.0), WELL, 1.0);
                        let half = wr.w / 2.0;
                        self.fill_round(at(wr.x + 2.0 + t * half, wr.y + 2.0), (p(half - 4.0), p(wr.h - 4.0)), p((wr.h - 4.0) / 2.0), tones.primary_lit, 1.0);
                        let baseline = wr.y + wr.h / 2.0 + 4.0;
                        self.text_at(&utf16(left_text), &fonts.side_text, mix(accent, muted, t), 1.0, at(wr.x + half / 2.0, baseline), Align::Center);
                        self.text_at(&utf16(right_text), &fonts.side_text, mix(muted, accent, t), 1.0, at(wr.x + half * 1.5, baseline), Align::Center);
                    }
                    Widget::Button(control, text) => {
                        if control == Control::City {
                            let value = view.city.as_deref().unwrap_or("Not set");
                            let fitted = self.fit_text(value, &fonts.label, 118.0, scale);
                            self.text_at(&fitted, &fonts.label, muted, 1.0, at(wr.x - 12.0, r.y + r.h / 2.0 + 4.0), Align::Right);
                        }
                        if control == Control::Monitor {
                            let screen = usize::from(view.settings.monitor);
                            let name = if screen == 0 { "Main".to_string() } else { format!("Screen {}", screen + 1) };
                            self.text_at(&utf16(&name), &fonts.label, muted, 1.0, at(wr.x - 12.0, r.y + r.h / 2.0 + 4.0), Align::Right);
                        }
                        if matches!(control, Control::CheckNow | Control::InstallUpdate | Control::ReleaseNotes) {
                            use crate::update::Status;
                            let status = crate::update::status();
                            let (text, rgb) = match (control, &status) {
                                (Control::ReleaseNotes, _) => (format!("Version {}", crate::update::current()), muted),
                                (Control::CheckNow, Status::Checking) => ("Checking…".to_string(), muted),
                                (Control::CheckNow, Status::UpToDate) => ("Up to date".to_string(), accent),
                                (Control::CheckNow, Status::Failed(_)) => ("Could not check".to_string(), (1.0, 0.5, 0.55)),
                                (Control::CheckNow, Status::Available(r)) => (format!("{} is out", r.version), accent),
                                (Control::InstallUpdate, Status::Available(r)) => (format!("Version {}", r.version), accent),
                                (Control::InstallUpdate, _) => ("Nothing new".to_string(), muted),
                                _ => (String::new(), muted),
                            };
                            self.text_at(&utf16(&text), &fonts.label, rgb, 1.0, at(wr.x - 12.0, r.y + r.h / 2.0 + 4.0), Align::Right);
                        }
                        if control == Control::HotkeyCombo {
                            let name = crate::settings::HOTKEYS[usize::from(view.settings.hotkey_combo).min(crate::settings::HOTKEYS.len() - 1)];
                            self.text_at(&utf16(name), &fonts.label, muted, 1.0, at(wr.x - 12.0, r.y + r.h / 2.0 + 4.0), Align::Right);
                        }
                        if control == Control::CalendarPaste {
                            use crate::calendar::Status;
                            let snap = crate::calendar::snapshot();
                            let (text, rgb) = match &snap.status {
                                Status::NoLink => ("Not connected".to_string(), muted),
                                Status::Loading => ("Reading\u{2026}".to_string(), muted),
                                Status::Ready => (format!("{} events soon", snap.events.len()), accent),
                                Status::Failed(_) => ("Could not read it".to_string(), (1.0, 0.5, 0.55)),
                            };
                            self.text_at(&utf16(&text), &fonts.label, rgb, 1.0, at(wr.x - 12.0, r.y + r.h / 2.0 + 4.0), Align::Right);
                        }
                        pose(&wr, control);
                        // The support button is red, like Quit.
                        let (fill, ink) = if control == Control::Support { (DANGER, DANGER_INK) } else { (CHIP, white) };
                        self.fill_round(at(wr.x, wr.y), size(&wr), p(wr.h / 2.0), fill, 1.0);
                        self.text_at(&utf16(text), &fonts.side_text, ink, 1.0, at(wr.x + wr.w / 2.0, wr.y + wr.h / 2.0 + 4.0), Align::Center);
                        self.clear_pose();
                    }
                }
            }
        }

        let q = layout.quit;
        pose(&q, Control::Quit);
        self.fill_round(at(q.x, q.y), size(&q), p(14.0), DANGER, 1.0);
        self.text_at(&utf16("Quit Lumi"), &fonts.date, DANGER_INK, 1.0, at(q.x + q.w / 2.0, q.y + q.h / 2.0 + 4.5), Align::Center);
        self.clear_pose();

        unsafe { self.ctx.EndDraw(None, None) }
    }
}
