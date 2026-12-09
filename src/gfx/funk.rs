//! The look the whole app shares: heavy numerals, tonal fills taken from the accent, scalloped "cookie"
//! shapes, and text turned on its side. The closed notch draws its own with these ideas; the open one,
//! the settings window and the chips use the helpers here.

use super::*;

pub(super) type Rgb = (f32, f32, f32);

/// The fills and inks that follow the accent: a deep container of the accent, one of the accent turned to
/// another hue, a neutral one tinted with it, and the light inks that read on them.
#[derive(Clone, Copy)]
pub(super) struct Tones {
    pub primary: Rgb,
    pub primary_lit: Rgb,
    pub tertiary: Rgb,
    pub tertiary_lit: Rgb,
    /// The tinted neutral of ordinary surfaces, and one step above it.
    pub secondary: Rgb,
    pub secondary_lit: Rgb,
    /// The accent turned to the other hue, bright: for icons on the tertiary fill.
    pub on_tertiary: Rgb,
    /// A light, quiet ink for labels on the tinted fills.
    pub quiet: Rgb,
}

impl Tones {
    pub fn of(accent: Rgb) -> Self {
        let turned = (accent.2, accent.0, accent.1);
        let deep = |c: Rgb, lift: f32| (0.035 + c.0 * 0.2 + lift, 0.04 + c.1 * 0.2 + lift, 0.055 + c.2 * 0.2 + lift);
        Tones {
            primary: deep(accent, 0.0),
            primary_lit: deep(accent, 0.03),
            tertiary: deep(turned, 0.0),
            tertiary_lit: deep(turned, 0.03),
            secondary: (0.075 + accent.0 * 0.045, 0.082 + accent.1 * 0.045, 0.105 + accent.2 * 0.05),
            secondary_lit: (0.105 + accent.0 * 0.045, 0.112 + accent.1 * 0.045, 0.14 + accent.2 * 0.05),
            on_tertiary: (0.6 + turned.0 * 0.34, 0.6 + turned.1 * 0.34, 0.6 + turned.2 * 0.34),
            quiet: (0.68 + accent.0 * 0.1, 0.72 + accent.1 * 0.1, 0.8 + accent.2 * 0.1),
        }
    }
}

/// The transform that applies `a`, then `b`: any two affine transforms (row vectors).
pub(super) fn compose(a: Matrix3x2, b: Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        m11: a.m11 * b.m11 + a.m12 * b.m21,
        m12: a.m11 * b.m12 + a.m12 * b.m22,
        m21: a.m21 * b.m11 + a.m22 * b.m21,
        m22: a.m21 * b.m12 + a.m22 * b.m22,
        m31: a.m31 * b.m11 + a.m32 * b.m21 + b.m31,
        m32: a.m31 * b.m12 + a.m32 * b.m22 + b.m32,
    }
}

/// A turn of `radians` (clockwise on the screen) about a point.
pub(super) fn turn_about((cx, cy): (f32, f32), radians: f32) -> Matrix3x2 {
    let (s, c) = radians.sin_cos();
    Matrix3x2 { m11: c, m12: s, m21: -s, m22: c, m31: cx - cx * c + cy * s, m32: cy - cx * s - cy * c }
}

impl Gfx {
    /// A circle whose edge swells into `lobes` bumps of `depth` (a share of the radius), the first one
    /// at `turn` radians: a cookie.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn cookie(&self, (cx, cy): (f32, f32), radius: f32, lobes: f32, depth: f32, turn: f32, rgb: Rgb, alpha: f32) {
        let points: Vec<(f32, f32)> = (0..=120)
            .map(|i| {
                let angle = std::f32::consts::TAU * i as f32 / 120.0;
                let r = radius * (1.0 - depth + depth * (lobes * (angle - turn)).cos());
                (cx + r * angle.cos(), cy + r * angle.sin())
            })
            .collect();
        if let Ok(shape) = self.shape(&points) {
            self.color(rgb, alpha);
            unsafe { self.ctx.FillGeometry(&shape, &self.brush, None) };
        }
    }

    /// Text lying on its side, reading upwards, with its middle at `at.0` across and `at.1` along, under the
    /// transform `base` (pass the card's own, or the identity).
    pub(super) fn text_up(&self, text: &[u16], font: &Font, rgb: Rgb, alpha: f32, (x, y): (f32, f32), base: Matrix3x2) {
        let cap = 0.72 * font.px;
        // Turned a quarter to the left about the point the baseline starts from.
        let pivot = (x + cap / 2.0, y);
        self.set_matrix(compose(turn_about(pivot, -std::f32::consts::FRAC_PI_2), base));
        self.text_at(text, font, rgb, alpha, pivot, Align::Center);
        self.set_matrix(base);
    }
}

/// The shapes the app draws its icons and markers in, each a scalloped circle: lobes, how deep they cut.
#[derive(Clone, Copy)]
pub(super) enum Shape {
    /// Eight soft lobes.
    Cookie,
    /// Twelve shallow ones.
    Sunny,
    /// Five deep petals.
    Flower,
    /// Four deep leaves.
    Clover,
}

impl Shape {
    fn lobes_depth(self) -> (f32, f32) {
        match self {
            Shape::Cookie => (8.0, 0.09),
            Shape::Sunny => (12.0, 0.06),
            Shape::Flower => (5.0, 0.2),
            Shape::Clover => (4.0, 0.26),
        }
    }
}

impl Gfx {
    /// One of the shapes, `turn` radians round.
    pub(super) fn shape_of(&self, shape: Shape, at: (f32, f32), radius: f32, turn: f32, rgb: Rgb, alpha: f32) {
        let (lobes, depth) = shape.lobes_depth();
        self.cookie(at, radius, lobes, depth, turn, rgb, alpha);
    }

    /// A rectangle whose four corners (top left, top right, bottom right, bottom left) have their own radii:
    /// the ends of a connected group of buttons are round and the corners between them small.
    pub(super) fn round_rect_radii(&self, (x, y): (f32, f32), (w, h): (f32, f32), radii: [f32; 4], rgb: Rgb, alpha: f32) {
        use std::f32::consts::{FRAC_PI_2, PI};
        let r = radii.map(|r| r.min(w / 2.0).min(h / 2.0).max(0.0));
        let mut points: Vec<(f32, f32)> = Vec::new();
        let mut arc = |c: (f32, f32), radius: f32, from: f32| {
            for i in 0..=10 {
                let a = from + FRAC_PI_2 * i as f32 / 10.0;
                points.push((c.0 + radius * a.cos(), c.1 + radius * a.sin()));
            }
        };
        arc((x + r[0], y + r[0]), r[0], PI);
        arc((x + w - r[1], y + r[1]), r[1], PI * 1.5);
        arc((x + w - r[2], y + h - r[2]), r[2], 0.0);
        arc((x + r[3], y + h - r[3]), r[3], FRAC_PI_2);
        if let Ok(shape) = self.shape(&points) {
            self.color(rgb, alpha);
            unsafe { self.ctx.FillGeometry(&shape, &self.brush, None) };
        }
    }
}
