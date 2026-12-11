use super::*;
use crate::mascot::{Config, EyeKind, Extra, Face, Expression};

const HEART: icons_data::Icon = &[&[
    (12.0, 21.0), (6.0, 15.5), (2.8, 11.6), (2.2, 8.4), (3.8, 5.2), (6.8, 4.0), (9.6, 5.0), (12.0, 7.6), (14.4, 5.0), (17.2, 4.0), (20.2, 5.2), (21.8, 8.4), (21.2, 11.6), (18.0, 15.5),
]];
const STAR: icons_data::Icon = &[&[(12.0, 2.0), (14.2, 9.8), (22.0, 12.0), (14.2, 14.2), (12.0, 22.0), (9.8, 14.2), (2.0, 12.0), (9.8, 9.8)]];
const HAT: icons_data::Icon = &[&[(12.0, 1.0), (19.0, 22.0), (5.0, 22.0)]];

/// A colour from a hue, bright enough to show on the black of the notch.
fn from_hue(hue: f32) -> (f32, f32, f32) {
    let (s, l) = (0.75, 0.7);
    let c = (1.0 - (2.0 * l - 1.0f32).abs()) * s;
    let x = c * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (hue / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (r + m, g + m, b + m)
}

impl Gfx {
    /// Limits drawing to a polygon of pixels, until `PopLayer`. False when it could not.
    fn push_clip(&self, points: &[(f32, f32)]) -> bool {
        let Ok(geometry) = self.shape(points) else { return false };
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
        let _ = std::mem::ManuallyDrop::into_inner(params.geometricMask);
        true
    }

    /// The colour of the eyes.
    fn mascot_eyes(&self, cfg: &Config) -> (f32, f32, f32) {
        match cfg.hue {
            Some(h) => from_hue(f32::from(h)),
            // The accent, kept light enough to read on the black.
            None => Self::mix3(self.look.accent, (1.0, 1.0, 1.0), 0.3),
        }
    }

    /// Draws the pair of eyes with its middle at `(cx, cy)` and `r` the half width of the pair, in pixels of the
    /// current transform.
    pub(in crate::gfx) fn mascot_face(&self, (cx, cy): (f32, f32), r: f32, cfg: &Config, expression: Expression, face: &Face, alpha: f32) {
        let ink = self.mascot_eyes(cfg);
        // The pair swells and hops with the look.
        let r = r * face.scale;
        let cy = cy + face.bob * r;
        let k = r / 12.0;
        let at = |x: f32, y: f32| (cx + x * r, cy + y * r);
        // The size of one eye, in radii of the pair.
        let (base_w, base_h): (f32, f32) = match cfg.eyes {
            1 => (0.38, 1.0),
            2 => (0.62, 0.62),
            _ => (0.5, 0.78),
        };
        let (ew, eh) = (base_w * face.eye_w, base_h * face.eye_open.max(0.04));
        let corner = if cfg.shape == 1 { 0.12 } else { 0.5 };
        for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
            // The wink: one eye shut.
            let winking = expression == Expression::Wink && i == 1;
            let kind = if winking { EyeKind::Line } else { face.kind };
            let (ex, ey) = (0.52 * side + face.look_x * 0.1, face.look_y * 0.12);
            match kind {
                EyeKind::Dot => {
                    let (x0, y0, w, h) = (ex - ew / 2.0, ey - eh / 2.0, ew, eh);
                    let (px, py) = at(x0, y0);
                    // What the lids leave of the eye: the top edge slopes from one end to the other, and a smile pushes
                    // the bottom edge up in a curve. The eye is drawn inside that shape, so nothing is painted over what
                    // is behind it (the cover of the music).
                    let (inner, outer) = (face.lid_in.min(0.7), face.lid_out.min(0.7));
                    let squint = if winking { 0.0 } else { face.squint };
                    let pad = 0.1;
                    let (cover_l, cover_r) = if side < 0.0 { (outer, inner) } else { (inner, outer) };
                    let mut region = vec![at(x0 - pad, y0 + h * cover_l), at(x0 + w + pad, y0 + h * cover_r)];
                    if squint > 0.01 {
                        let top = y0 + h * (1.0 - squint);
                        let bulge = 0.5 * squint * h;
                        region.extend((0..=8).rev().map(|n| {
                            let t = n as f32 / 8.0;
                            at(x0 - pad + (w + 2.0 * pad) * t, top - bulge * (std::f32::consts::PI * t).sin())
                        }));
                    } else {
                        region.push(at(x0 + w + pad, y0 + h + pad));
                        region.push(at(x0 - pad, y0 + h + pad));
                    }
                    let clipped = (inner + outer > 0.01 || squint > 0.01) && self.push_clip(&region);
                    self.fill_round((px, py), (w * r, h * r), (w.min(h) * corner).max(0.04) * r, ink, alpha);
                    if clipped {
                        unsafe { self.ctx.PopLayer() };
                    }
                }
                EyeKind::Arc => self.stroke_path(&[at(ex - 0.2, ey + 0.1), at(ex, ey - 0.12), at(ex + 0.2, ey + 0.1)], 2.4 * k, ink, alpha),
                EyeKind::Line => self.stroke_path(&[at(ex - 0.2, ey + 0.03), at(ex + 0.2, ey + 0.03)], 2.4 * k, ink, alpha),
                EyeKind::Heart => self.glyph(HEART, at(ex, ey), 0.78 * r, Ink::new((0.98, 0.3, 0.45), alpha)),
                EyeKind::Star => self.glyph(STAR, at(ex, ey), 0.8 * r, Ink::new((1.0, 0.82, 0.25), alpha)),
            }
            // Cheeks, under the eyes.
            if face.blush > 0.02 {
                let (x, y) = at(ex - 0.2, ey + 0.62);
                self.fill_round((x, y), (0.4 * r, 0.1 * r), 0.05 * r, (1.0, 0.5, 0.62), alpha * 0.85 * face.blush);
            }
        }
        if face.shades {
            for s in [-1.0f32, 1.0] {
                let (x, y) = at(0.52 * s - 0.3, -0.34);
                self.fill_round((x, y), (0.6 * r, 0.62 * r), 0.2 * r, (0.12, 0.13, 0.17), alpha);
                self.stroke_path(&[at(0.52 * s - 0.2, -0.26), at(0.52 * s - 0.05, -0.26)], 1.2 * k, (0.5, 0.6, 0.8), alpha * 0.7);
            }
            self.stroke_path(&[at(-0.22, -0.2), at(0.22, -0.2)], 1.5 * k, (0.12, 0.13, 0.17), alpha);
        }
        // What the look carries with it.
        match face.extra {
            Extra::None => {}
            Extra::Sweat => {
                self.disc(at(1.12, -0.35), 0.15 * r, (0.55, 0.82, 1.0), alpha);
                self.stroke_path(&[at(1.12, -0.8), at(1.12, -0.5)], 1.8 * k, (0.55, 0.82, 1.0), alpha);
            }
            Extra::Tear => self.disc(at(-0.62, 0.62), 0.14 * r, (0.55, 0.82, 1.0), alpha),
            Extra::Zzz => {
                for (i, s) in [0.22f32, 0.3, 0.38].into_iter().enumerate() {
                    let (ox, oy) = (0.95 + 0.26 * i as f32, -0.5 - 0.38 * i as f32);
                    self.stroke_path(&[at(ox - s * 0.5, oy - s * 0.5), at(ox + s * 0.5, oy - s * 0.5), at(ox - s * 0.5, oy + s * 0.5), at(ox + s * 0.5, oy + s * 0.5)], 1.2 * k, (0.8, 0.86, 1.0), alpha * (0.5 + 0.17 * i as f32));
                }
            }
            Extra::Note => {
                self.disc(at(1.25, -0.2), 0.17 * r, (1.0, 1.0, 1.0), alpha);
                self.stroke_path(&[at(1.4, -0.24), at(1.4, -0.95), at(1.75, -0.75)], 1.5 * k, (1.0, 1.0, 1.0), alpha);
            }
            Extra::Steam => {
                for s in [-0.45f32, 0.45] {
                    let line: Vec<(f32, f32)> = (0..=6).map(|i| at(s + 0.1 * (i as f32 * 1.3).sin(), -0.75 - 0.17 * i as f32)).collect();
                    self.stroke_path(&line, 1.3 * k, (1.0, 1.0, 1.0), alpha * 0.7);
                }
            }
            Extra::Spark => {
                self.glyph(STAR, at(1.2, -0.7), 0.55 * r, Ink::new((1.0, 0.86, 0.3), alpha));
                self.glyph(STAR, at(-1.25, -0.55), 0.38 * r, Ink::new((1.0, 0.86, 0.3), alpha * 0.85));
            }
            Extra::Bang => {
                self.fill_round(at(1.15, -1.0), (0.2 * r, 0.6 * r), 0.1 * r, (1.0, 0.5, 0.25), alpha);
                self.disc(at(1.25, -0.28), 0.11 * r, (1.0, 0.5, 0.25), alpha);
            }
            Extra::Question => {
                let q = [at(1.05, -0.8), at(1.2, -1.05), at(1.5, -1.05), at(1.65, -0.82), at(1.5, -0.58), at(1.35, -0.43), at(1.35, -0.33)];
                self.stroke_path(&q, 1.5 * k, (0.8, 0.86, 1.0), alpha);
                self.disc(at(1.35, -0.1), 0.08 * r, (0.8, 0.86, 1.0), alpha);
            }
            Extra::Heart => self.glyph(HEART, at(1.2, -0.8), 0.5 * r, Ink::new((0.98, 0.35, 0.5), alpha)),
        }
        // On top: what it wears.
        match cfg.accessory {
            1 => {
                for s in [-1.0f32, 1.0] {
                    let (x, y) = at(0.52 * s - 0.4, -0.52);
                    self.rim((x, y), (0.8 * r, 1.04 * r), 0.4 * r, (0.8, 0.84, 0.92), alpha);
                }
                self.stroke_path(&[at(-0.12, -0.05), at(0.12, -0.05)], 1.3 * k, (0.8, 0.84, 0.92), alpha);
            }
            2 => {
                for s in [-1.0f32, 1.0] {
                    let (x, y) = at(0.52 * s - 0.42, -0.5);
                    self.fill_round((x, y), (0.84 * r, 0.9 * r), 0.3 * r, (0.12, 0.13, 0.17), alpha);
                    self.stroke_path(&[at(0.52 * s - 0.28, -0.34), at(0.52 * s - 0.08, -0.34)], 1.1 * k, (0.5, 0.6, 0.8), alpha * 0.7);
                }
                self.stroke_path(&[at(-0.1, -0.1), at(0.1, -0.1)], 1.6 * k, (0.12, 0.13, 0.17), alpha);
            }
            3 => {
                let arc: Vec<(f32, f32)> = (0..=10).map(|i| {
                    let a = std::f32::consts::PI * (1.0 + i as f32 / 10.0);
                    at(1.2 * a.cos(), 0.1 + 0.95 * a.sin())
                }).collect();
                self.stroke_path(&arc, 2.2 * k, (0.7, 0.72, 0.8), alpha);
                for s in [-1.0f32, 1.0] {
                    let (x, y) = at(1.2 * s - 0.14, -0.3);
                    self.fill_round((x, y), (0.28 * r, 0.7 * r), 0.12 * r, (0.7, 0.72, 0.8), alpha);
                }
            }
            4 => self.glyph(HAT, at(0.15, -0.95), 0.95 * r, Ink::new((1.0, 0.7, 0.2), alpha)),
            _ => {}
        }
    }
}

/// What the mascot is going on about now: read from the values Lumi keeps.
pub(in crate::gfx) fn current_mood(sensors: usize) -> crate::mascot::Mood {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let num = |name: &str| crate::kit::peek(name).and_then(|v| v.trim().parse::<f32>().ok());
    let idle_secs = unsafe {
        let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if GetLastInputInfo(&mut info).as_bool() { u64::from(windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(info.dwTime)) / 1000 } else { 0 }
    };
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    crate::mascot::Mood {
        since_notice: None,
        since_done: None,
        battery: num("battery").unwrap_or(100.0) as u32,
        on_battery: crate::kit::peek("battery.state").as_deref() == Some("on battery"),
        cpu: num("cpu").unwrap_or(0.0),
        focus: crate::kit::peek("focus.state").as_deref() == Some("on"),
        music: crate::kit::peek("media.state").as_deref() == Some("playing"),
        idle_secs,
        hour: u32::from(st.wHour),
        watching: sensors > 0,
        searching: crate::window::launching(),
        tick: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()),
    }
}
