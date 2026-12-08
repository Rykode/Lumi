use windows::{
    Foundation::Numerics::Vector2,
    Win32::Graphics::Direct2D::{Common::*, *},
    core::Interface,
};

use super::{Gfx, Pose};
use crate::weather::Kind;

const CLOUD: (f32, f32, f32) = (0.82, 0.89, 1.0);
const SKY: (f32, f32, f32) = (0.55, 0.74, 1.0);

fn v(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

impl Gfx {
    /// Draws an icon centred on (cx, cy), `size` pixels across.
    pub(super) fn weather_icon(&self, kind: Kind, day: bool, (cx, cy): (f32, f32), size: f32, alpha: f32, pose: Pose) {
        if alpha <= 0.0 {
            return;
        }
        let half = size / 2.0;
        self.set_pose(&D2D_RECT_F { left: cx - half, top: cy - half, right: cx + half, bottom: cy + half }, pose);
        let u = size / 48.0;
        let o = (cx, cy - 2.0 * u);
        let a = alpha.min(1.0);

        match kind {
            Kind::Clear => self.sun_or_moon(day, o, (0.0, 0.0), 15.0 * u, a),
            Kind::PartlyCloudy => {
                self.sun_or_moon(day, o, (-9.0 * u, -9.0 * u), 11.0 * u, a);
                self.cloud(o, (5.0 * u, 5.0 * u), 0.85 * u, a);
            }
            Kind::Cloudy => self.cloud(o, (0.0, 0.0), 1.1 * u, a),
            Kind::Fog => {
                self.color(CLOUD, a);
                for (i, len) in [22.0, 30.0, 22.0].into_iter().enumerate() {
                    let y = o.1 + (i as f32 - 1.0) * 9.0 * u;
                    self.line((o.0 - len * u, y), (o.0 + len * u, y), 3.0 * u);
                }
            }
            Kind::Rain => {
                self.cloud(o, (0.0, -6.0 * u), u, a);
                self.color(SKY, a);
                for x in [-9.0, 0.0, 9.0] {
                    self.line((o.0 + x * u, o.1 + 10.0 * u), (o.0 + (x - 3.0) * u, o.1 + 19.0 * u), 2.4 * u);
                }
            }
            Kind::Snow => {
                self.cloud(o, (0.0, -6.0 * u), u, a);
                self.color(SKY, a);
                for (x, y) in [(-9.0, 14.0), (0.0, 19.0), (9.0, 14.0)] {
                    self.dot((o.0 + x * u, o.1 + y * u), 2.2 * u);
                }
            }
            Kind::Storm => {
                self.cloud(o, (0.0, -6.0 * u), u, a);
                self.color(SKY, a);
                let bolt = [(3.0, 6.0), (-6.0, 17.0), (-1.0, 17.0), (-4.0, 27.0), (7.0, 13.0), (1.0, 13.0)]
                    .map(|(x, y)| (o.0 + x * u, o.1 + y * u));
                if let Ok(shape) = self.shape(&bolt) {
                    unsafe { self.ctx.FillGeometry(&shape, &self.brush, None) };
                }
            }
        }
        self.clear_pose();
    }

    fn color(&self, rgb: (f32, f32, f32), alpha: f32) {
        unsafe { self.brush.SetColor(&D2D1_COLOR_F { r: rgb.0, g: rgb.1, b: rgb.2, a: alpha }) };
    }

    fn dot(&self, at: (f32, f32), radius: f32) {
        let e = D2D1_ELLIPSE { point: v(at.0, at.1), radiusX: radius, radiusY: radius };
        unsafe { self.ctx.FillEllipse(&e, &self.brush) };
    }

    fn line(&self, from: (f32, f32), to: (f32, f32), width: f32) {
        unsafe {
            self.ctx.DrawLine(v(from.0, from.1), v(to.0, to.1), &self.brush, width, None::<&ID2D1StrokeStyle>);
        }
    }

    fn cloud(&self, o: (f32, f32), shift: (f32, f32), s: f32, alpha: f32) {
        self.color(CLOUD, alpha);
        let (x, y) = (o.0 + shift.0, o.1 + shift.1);
        self.dot((x - 9.0 * s, y + 2.0 * s), 9.0 * s);
        self.dot((x + 3.0 * s, y - 4.0 * s), 12.0 * s);
        self.dot((x + 14.0 * s, y + 3.0 * s), 8.0 * s);
        let base = D2D_RECT_F { left: x - 16.0 * s, top: y + 1.0 * s, right: x + 20.0 * s, bottom: y + 11.0 * s };
        let rounded = D2D1_ROUNDED_RECT { rect: base, radiusX: 5.0 * s, radiusY: 5.0 * s };
        unsafe { self.ctx.FillRoundedRectangle(&rounded, &self.brush) };
    }

    fn sun_or_moon(&self, day: bool, o: (f32, f32), shift: (f32, f32), r: f32, alpha: f32) {
        let (x, y) = (o.0 + shift.0, o.1 + shift.1);
        self.color(SKY, alpha);
        if day {
            self.dot((x, y), r * 0.55);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let (s, c) = a.sin_cos();
                self.line((x + c * r * 0.8, y + s * r * 0.8), (x + c * r * 1.15, y + s * r * 1.15), r * 0.14);
            }
        } else {
            self.crescent((x, y), r * 0.8);
        }
    }

    /// A moon: a disc with a smaller one cut out, so it stays correct while fading.
    fn crescent(&self, at: (f32, f32), r: f32) {
        let disc = |x: f32, y: f32, r: f32| D2D1_ELLIPSE { point: v(x, y), radiusX: r, radiusY: r };
        unsafe {
            let (Ok(moon), Ok(bite), Ok(path)) = (
                self.factory.CreateEllipseGeometry(&disc(at.0, at.1, r)),
                self.factory.CreateEllipseGeometry(&disc(at.0 + r * 0.5, at.1 - r * 0.3, r * 0.85)),
                self.factory.CreatePathGeometry(),
            ) else {
                return;
            };
            let Ok(sink) = path.Open() else {
                return;
            };
            let Ok(simple) = sink.cast::<ID2D1SimplifiedGeometrySink>() else {
                return;
            };
            if moon.CombineWithGeometry(&bite, D2D1_COMBINE_MODE_EXCLUDE, None, 0.1, &simple).is_ok()
                && sink.Close().is_ok()
            {
                self.ctx.FillGeometry(&path, &self.brush, None);
            }
        }
    }
}
