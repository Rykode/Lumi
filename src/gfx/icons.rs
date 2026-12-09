use windows::{
    Foundation::Numerics::Vector2,
    Win32::Graphics::Direct2D::Common::*,
};

use super::{Gfx, Pose, icons_data};
use crate::weather::Kind;

const CLOUD: (f32, f32, f32) = (0.82, 0.89, 1.0);
const SKY: (f32, f32, f32) = (0.55, 0.74, 1.0);

/// The colour and opacity an icon is filled with.
#[derive(Clone, Copy)]
pub(super) struct Ink {
    rgb: (f32, f32, f32),
    alpha: f32,
}

impl Ink {
    pub(super) fn new(rgb: (f32, f32, f32), alpha: f32) -> Self {
        Self { rgb, alpha }
    }
}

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
        let (icon, rgb) = Self::weather_look(kind, day);
        self.glyph(icon, at, size, Ink::new(rgb, alpha.min(1.0)));
    }

    /// The shape of the weather's icon, without a colour.
    pub(super) fn weather_glyph(kind: Kind, day: bool) -> icons_data::Icon {
        Self::weather_look(kind, day).0
    }

    fn weather_look(kind: Kind, day: bool) -> (icons_data::Icon, (f32, f32, f32)) {
        match kind {
            Kind::Clear if day => (icons_data::SUN, SKY),
            Kind::Clear => (icons_data::MOON, SKY),
            Kind::PartlyCloudy if day => (icons_data::CLOUD_SUN, CLOUD),
            Kind::PartlyCloudy => (icons_data::CLOUD_MOON, CLOUD),
            Kind::Cloudy => (icons_data::CLOUD, CLOUD),
            Kind::Fog => (icons_data::CLOUD_FOG, CLOUD),
            Kind::Rain => (icons_data::CLOUD_RAIN, SKY),
            Kind::Snow => (icons_data::CLOUD_SNOW, SKY),
            Kind::Storm => (icons_data::CLOUD_LIGHTNING, SKY),
        }
    }

    /// A solid icon centred on `at`, `size` pixels across, under the current transform. The
    /// shapes are filled even-odd, so a shape inside another is a hole.
    pub(super) fn glyph(&self, icon: icons_data::Icon, (cx, cy): (f32, f32), size: f32, ink: Ink) {
        if ink.alpha <= 0.0 {
            return;
        }
        let k = size / 24.0;
        unsafe {
            let Ok(path) = self.factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = path.Open() else {
                return;
            };
            sink.SetFillMode(D2D1_FILL_MODE_ALTERNATE);
            for shape in icon {
                let mut points = shape.iter().map(|&(x, y)| Vector2 { x: cx + (x - 12.0) * k, y: cy + (y - 12.0) * k });
                let Some(first) = points.next() else {
                    continue;
                };
                sink.BeginFigure(first, D2D1_FIGURE_BEGIN_FILLED);
                let rest: Vec<Vector2> = points.collect();
                sink.AddLines(&rest);
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
            if sink.Close().is_ok() {
                self.color(ink.rgb, ink.alpha);
                self.ctx.FillGeometry(&path, &self.brush, None);
            }
        }
    }
}
