use super::{Gfx, Pose, lucide};
use crate::weather::Kind;

/// How an icon is painted: colour, opacity, stroke in the icon's own 24-unit grid (Lucide uses 2),
/// and whether closed shapes are also filled.
#[derive(Clone, Copy)]
pub(super) struct Ink {
    rgb: (f32, f32, f32),
    alpha: f32,
    weight: f32,
    solid: bool,
}

impl Ink {
    pub(super) fn line(rgb: (f32, f32, f32), alpha: f32) -> Self {
        Self { rgb, alpha, weight: 2.0, solid: false }
    }

    pub(super) fn solid(rgb: (f32, f32, f32), alpha: f32) -> Self {
        Self { solid: true, ..Self::line(rgb, alpha) }
    }

    pub(super) fn weight(self, weight: f32) -> Self {
        Self { weight, ..self }
    }
}

const CLOUD: (f32, f32, f32) = (0.82, 0.89, 1.0);
const SKY: (f32, f32, f32) = (0.55, 0.74, 1.0);

impl Gfx {
    /// Draws a weather icon centred on `at`, `size` pixels across, under its own pose.
    pub(super) fn weather_icon(&self, kind: Kind, day: bool, at: (f32, f32), size: f32, alpha: f32, pose: Pose) {
        if alpha <= 0.0 {
            return;
        }
        self.set_pose_at(at, pose);
        self.draw_icon(kind, day, at, size, alpha);
        self.clear_pose();
    }

    /// The same under the current transform.
    pub(super) fn draw_icon(&self, kind: Kind, day: bool, at: (f32, f32), size: f32, alpha: f32) {
        let (icon, rgb) = match kind {
            Kind::Clear if day => (lucide::SUN, SKY),
            Kind::Clear => (lucide::MOON, SKY),
            Kind::PartlyCloudy if day => (lucide::CLOUD_SUN, CLOUD),
            Kind::PartlyCloudy => (lucide::CLOUD_MOON, CLOUD),
            Kind::Cloudy => (lucide::CLOUD, CLOUD),
            Kind::Fog => (lucide::CLOUD_FOG, CLOUD),
            Kind::Rain => (lucide::CLOUD_RAIN, SKY),
            Kind::Snow => (lucide::CLOUD_SNOW, SKY),
            Kind::Storm => (lucide::CLOUD_LIGHTNING, SKY),
        };
        self.lucide(icon, at, size, Ink::line(rgb, alpha.min(1.0)).weight(1.7));
    }

    /// A Lucide icon centred on `at`, `size` pixels across, under the current transform.
    pub(super) fn lucide(&self, icon: lucide::Icon, (cx, cy): (f32, f32), size: f32, ink: Ink) {
        let Ink { rgb, alpha, weight, solid } = ink;
        if alpha <= 0.0 {
            return;
        }
        let k = size / 24.0;
        for shape in icon {
            let points: Vec<(f32, f32)> = shape.iter().map(|&(x, y)| (cx + (x - 12.0) * k, cy + (y - 12.0) * k)).collect();
            if solid
                && points.len() > 2
                && points.first() == points.last()
                && let Ok(path) = self.shape(&points)
            {
                self.color(rgb, alpha);
                unsafe { self.ctx.FillGeometry(&path, &self.brush, None) };
            }
            self.stroke_path(&points, weight * k, rgb, alpha);
        }
    }
}
