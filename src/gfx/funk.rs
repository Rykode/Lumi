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
        let deep = |c: Rgb, lift: f32| (0.05 + c.0 * 0.3 + lift, 0.06 + c.1 * 0.3 + lift, 0.08 + c.2 * 0.3 + lift);
        Tones {
            primary: deep(accent, 0.0),
            primary_lit: deep(accent, 0.04),
            tertiary: deep(turned, 0.0),
            tertiary_lit: deep(turned, 0.04),
            secondary: (0.10 + accent.0 * 0.06, 0.11 + accent.1 * 0.06, 0.14 + accent.2 * 0.07),
            secondary_lit: (0.14 + accent.0 * 0.06, 0.15 + accent.1 * 0.06, 0.18 + accent.2 * 0.07),
            on_tertiary: (0.66 + turned.0 * 0.34, 0.66 + turned.1 * 0.34, 0.66 + turned.2 * 0.34),
            quiet: (0.74 + accent.0 * 0.1, 0.78 + accent.1 * 0.1, 0.86 + accent.2 * 0.1),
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
