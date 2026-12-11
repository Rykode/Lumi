use std::mem::ManuallyDrop;

use windows::{
    Foundation::Numerics::{Matrix3x2, Vector2},
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            DirectComposition::*,
            DirectWrite::*,
            Dxgi::{Common::*, *},
        },
    },
    core::*,
};

mod dashboard;
pub use dashboard::settings_ui::{Preview, SettingsScene};
pub use dashboard::setup_ui::SetupScene;
mod icons;
mod live_ui;
mod closed;
mod design;
use icons::Ink;
use design::ds;
pub(crate) mod icons_data;

use crate::clock::Clock;
use crate::island::Island;
use crate::weather::{self, Report};
use crate::motion::Motion;
use crate::media::{Art, Media};
use crate::system::Stats;

const TRANSPARENT: D2D1_COLOR_F = D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

/// A string, the scale and width it was cut for, and the cut text.
/// A colour as red, green and blue from 0 to 1.
type Rgb = (f32, f32, f32);
type Fitted = (String, (u32, u32), Vec<u16>);

pub struct Gfx {
    swap: IDXGISwapChain1,
    factory: ID2D1Factory1,
    ctx: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    dwrite: IDWriteFactory,
    fonts: Fonts,
    look: Look,
    /// Round caps and joins, for the wavy progress line.
    round: ID2D1StrokeStyle,
    /// Texts cut to fit (city, track title, artist), each for one string and scale.
    fit_cache: std::cell::RefCell<[Option<Fitted>; 3 + crate::dashboard::CLIP_ROWS + 2 * crate::dashboard::LAUNCH_ROWS]>,
    /// The cover art as a Direct2D bitmap, by picture id.
    art: std::cell::RefCell<Option<(u64, ID2D1Bitmap)>>,
    /// Thumbnails of copied pictures as Direct2D bitmaps, by picture key, oldest first.
    thumbs: std::cell::RefCell<Vec<(u64, ID2D1Bitmap)>>,
    /// App and file icons of the launcher as Direct2D bitmaps, by icon id, oldest first.
    icons: std::cell::RefCell<Vec<(u64, ID2D1Bitmap)>>,
    /// The colour of the current cover, by picture id.
    cover_tint: std::cell::RefCell<Option<(u64, Option<Rgb>)>>,
    _dcomp_device: IDCompositionDevice,
    _dcomp_target: Option<IDCompositionTarget>,
    _dcomp_visual: IDCompositionVisual,
    /// Where the drawing starts, in pixels; the settings window keeps a margin for its shadow.
    origin: std::cell::Cell<(f32, f32)>,
}

thread_local! {
    /// 1 while the bring-back button's border ripples, easing to 0 when the downloads are paused.
    static BUTTON_FLATTEN: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

impl Gfx {
    /// `hwnd` is None for offscreen rendering in tests.
    pub fn new(hwnd: Option<HWND>, width: u32, height: u32, scale: f32) -> Result<Self> {
        unsafe {
            let mut d3d: Option<ID3D11Device> = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                None,
            )?;
            let d3d = d3d.ok_or_else(Error::empty)?;
            let dxgi_device: IDXGIDevice = d3d.cast()?;

            let dxgi_factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: width,
                Height: height,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let swap = dxgi_factory.CreateSwapChainForComposition(&dxgi_device, &desc, None)?;

            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d_device = factory.CreateDevice(&dxgi_device)?;
            let ctx = d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let brush = ctx.CreateSolidColorBrush(&TRANSPARENT, None)?;
            let round = factory
                .CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES1 {
                        startCap: D2D1_CAP_STYLE_ROUND,
                        endCap: D2D1_CAP_STYLE_ROUND,
                        dashCap: D2D1_CAP_STYLE_ROUND,
                        lineJoin: D2D1_LINE_JOIN_ROUND,
                        miterLimit: 10.0,
                        dashStyle: D2D1_DASH_STYLE_SOLID,
                        dashOffset: 0.0,
                        transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL,
                    },
                    None,
                )?
                .cast::<ID2D1StrokeStyle>()?;

            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let look = Look::default();
            let fonts = Fonts::new(&dwrite, scale, &look)?;

            let dcomp_device: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)?;
            let dcomp_visual = dcomp_device.CreateVisual()?;
            dcomp_visual.SetContent(&swap)?;
            let dcomp_target = match hwnd {
                Some(hwnd) => {
                    let target = dcomp_device.CreateTargetForHwnd(hwnd, true)?;
                    target.SetRoot(&dcomp_visual)?;
                    Some(target)
                }
                None => None,
            };
            dcomp_device.Commit()?;

            let gfx = Self {
                swap,
                factory,
                ctx,
                brush,
                dwrite,
                fonts,
                look,
                round,
                fit_cache: Default::default(),
                art: Default::default(),
                thumbs: Default::default(),
                icons: Default::default(),
                cover_tint: Default::default(),
                _dcomp_device: dcomp_device,
                _dcomp_target: dcomp_target,
                _dcomp_visual: dcomp_visual,
                origin: std::cell::Cell::new((0.0, 0.0)),
            };
            gfx.bind_target()?;
            Ok(gfx)
        }
    }

    fn bind_target(&self) -> Result<()> {
        unsafe {
            let surface: IDXGISurface = self.swap.GetBuffer(0)?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: ManuallyDrop::new(None),
            };
            let bitmap = self.ctx.CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
            self.ctx.SetTarget(&bitmap);
            Ok(())
        }
    }

    /// Copies the current target to memory (tests only).
    #[cfg(test)]
    pub fn snapshot(&self, width: u32, height: u32) -> Result<Vec<u8>> {
        unsafe {
            let target = self.ctx.GetTarget()?;
            let bitmap: ID2D1Bitmap1 = target.cast()?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: ManuallyDrop::new(None),
            };
            let cpu = self.ctx.CreateBitmap(D2D_SIZE_U { width, height }, None, 0, &props)?;
            cpu.CopyFromBitmap(None, &bitmap, None)?;
            let mapped = cpu.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut out = Vec::with_capacity((width * height * 4) as usize);
            for row in 0..height as usize {
                let line = std::slice::from_raw_parts(mapped.bits.add(row * mapped.pitch as usize), (width * 4) as usize);
                out.extend_from_slice(line);
            }
            cpu.Unmap()?;
            Ok(out)
        }
    }

    fn shape(&self, points: &[(f32, f32)]) -> Result<ID2D1PathGeometry1> {
        unsafe {
            let geometry = self.factory.CreatePathGeometry()?;
            let sink = geometry.Open()?;
            let at = |p: (f32, f32)| Vector2 { x: p.0, y: p.1 };
            sink.BeginFigure(at(points[0]), D2D1_FIGURE_BEGIN_FILLED);
            let rest: Vec<Vector2> = points[1..].iter().map(|&p| at(p)).collect();
            sink.AddLines(&rest);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            Ok(geometry)
        }
    }

    fn measure(&self, text: &[u16], font: &Font) -> f32 {
        self.layout(text, font, None).map_or(0.0, |l| l.1)
    }

    /// A top-aligned layout with its width and the distance from its top to the baseline.
    /// `weight` overrides the font's weight axis, for the swell on a changing digit.
    fn layout(&self, text: &[u16], font: &Font, weight: Option<f32>) -> Option<(IDWriteTextLayout, f32, f32)> {
        // One line only: a break in the text (a media title, an error message) would give several lines, and the
        // measuring below reads one.
        let flat: Vec<u16> = text.iter().map(|&c| if c == 10 || c == 13 { 32 } else { c }).collect();
        let text = &flat[..];
        unsafe {
            let layout = self.dwrite.CreateTextLayout(text, &font.format, 4000.0, 400.0).ok()?;
            // Figures are tabular: every digit is as wide as the others, so numbers do not shift as they change.
            if let Ok(typography) = self.dwrite.CreateTypography()
                && typography.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 }).is_ok()
            {
                let _ = layout.SetTypography(&typography, DWRITE_TEXT_RANGE { startPosition: 0, length: text.len() as u32 });
            }
            if let Some(weight) = weight {
                let axis = [DWRITE_FONT_AXIS_VALUE { axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT, value: weight }];
                let range = DWRITE_TEXT_RANGE { startPosition: 0, length: text.len() as u32 };
                let _ = layout.cast::<IDWriteTextLayout4>().and_then(|l| l.SetFontAxisValues(&axis, range));
            }
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics).ok()?;
            let mut lines = [DWRITE_LINE_METRICS::default()];
            let mut count = 0u32;
            layout.GetLineMetrics(Some(&mut lines), &mut count).ok()?;
            Some((layout, metrics.widthIncludingTrailingWhitespace, lines[0].baseline))
        }
    }

    /// Scales about `center` and shifts down by `dy` pixels.
    fn set_pose_at(&self, center: (f32, f32), pose: Pose) {
        self.set_matrix(pose_matrix(center, pose));
    }

    fn clear_pose(&self) {
        let (ox, oy) = self.origin.get();
        let identity = Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: ox, m32: oy };
        unsafe { self.ctx.SetTransform(&identity) };
    }

    fn color(&self, rgb: (f32, f32, f32), alpha: f32) {
        unsafe { self.brush.SetColor(&D2D1_COLOR_F { r: rgb.0, g: rgb.1, b: rgb.2, a: alpha.clamp(0.0, 1.0) }) };
    }

    /// Text with its baseline on `at.1`, aligned to `at.0`. Draws under the current transform.
    fn text_at(&self, text: &[u16], font: &Font, rgb: (f32, f32, f32), alpha: f32, at: (f32, f32), align: Align) {
        if alpha <= 0.0 {
            return;
        }
        let Some((layout, width, baseline)) = self.layout(text, font, None) else {
            return;
        };
        let x = match align {
            Align::Left => at.0,
            Align::Center => at.0 - width / 2.0,
            Align::Right => at.0 - width,
        };
        self.color(rgb, alpha);
        unsafe {
            self.ctx.DrawTextLayout(Vector2 { x, y: at.1 - baseline }, &layout, &self.brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
    }

    /// Like `text_at`, with colour glyphs (emoji) drawn in their own colours.
    fn colour_text_at(&self, text: &[u16], font: &Font, alpha: f32, at: (f32, f32), align: Align) {
        if alpha <= 0.0 {
            return;
        }
        let Some((layout, width, baseline)) = self.layout(text, font, None) else {
            return;
        };
        let x = match align {
            Align::Left => at.0,
            Align::Center => at.0 - width / 2.0,
            Align::Right => at.0 - width,
        };
        self.color((1.0, 1.0, 1.0), alpha);
        unsafe {
            self.ctx.DrawTextLayout(Vector2 { x, y: at.1 - baseline }, &layout, &self.brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
    }

    /// Width of the time as `time` draws it, each part in its own font.
    fn time_width(&self, text: &[u16], fonts: &TimeFonts) -> f32 {
        if !plain_text(text) {
            return self.measure(text, &fonts.hour);
        }
        parts(text)
            .into_iter()
            .zip(text)
            .map(|(part, ch)| self.measure(std::slice::from_ref(ch), fonts.of(part)) * if part == Part::Colon { COLON_SHARE } else { 1.0 })
            .sum()
    }

    /// The time, one character at a time so hours, colon, minutes and AM/PM get their own
    /// weight and colour and each changed digit can hop (`hops`, in ems) and swell.
    /// Centred on `at.0`, baseline on `at.1`, under the current transform.
    fn time_raw(&self, text: &[u16], fonts: &TimeFonts, alpha: f32, at: (f32, f32), hops: &[f32]) {
        if alpha <= 0.0 {
            return;
        }
        // Per-character drawing loses shaping, so anything beyond plain Latin goes out whole.
        if !plain_text(text) {
            return self.text_at(text, &fonts.hour, self.look.hour, alpha, at, Align::Center);
        }
        let look = &self.look;
        let mut cells = Vec::with_capacity(text.len());
        for (i, (part, ch)) in parts(text).into_iter().zip(text).enumerate() {
            let font = fonts.of(part);
            let hop = hops.get(i).copied().unwrap_or(0.0);
            let swell = (hop.abs() / 0.22).min(1.0) * look.swell;
            let weight = (swell > 0.0).then_some(font.weight + swell);
            let Some((layout, width, baseline)) = self.layout(std::slice::from_ref(ch), font, weight) else {
                return;
            };
            let rgb = match part {
                Part::Hour => look.hour,
                Part::Colon => look.colon,
                Part::Minute => look.minute,
                Part::Suffix => look.suffix,
            };
            // The colon may take less than its natural width (it takes all of it in Rubik), centred in what it keeps.
            let advance = if part == Part::Colon { width * COLON_SHARE } else { width };
            cells.push((layout, advance, (advance - width) / 2.0, baseline, rgb, hop * fonts.hour.px));
        }

        let total: f32 = cells.iter().map(|c| c.1).sum();
        let mut x = at.0 - total / 2.0;
        for (layout, width, inset, baseline, rgb, dy) in &cells {
            self.color(*rgb, alpha);
            unsafe {
                self.ctx.DrawTextLayout(
                    Vector2 { x: x + inset, y: at.1 - baseline + dy },
                    layout,
                    &self.brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            x += width;
        }
    }

    /// The collapsed notch while music plays: the cover as a big round picture that turns slowly all the
    /// time, with its middle on the top edge of the island so only its lower half shows, behind the
    /// clock. It is dimmed so the time stays easy to read.
    #[allow(clippy::too_many_arguments)]
    fn now_playing(&self, media: &Media, alpha: f32, (mid, cy): (f32, f32), clip_top: f32, diameter: f32, scale: f32, pose: Pose) {
        if alpha <= 0.0 {
            return;
        }
        let px = |v: f32| v * scale;
        let (centre, radius) = ((px(mid), px(cy)), px(diameter / 2.0));
        self.set_pose_at(centre, pose);
        let ellipse = D2D1_ELLIPSE { point: Vector2 { x: centre.0, y: centre.1 }, radiusX: radius, radiusY: radius };
        // Nothing above the island's top edge (the pill floats a little below the top of the screen).
        let clip = D2D_RECT_F { left: centre.0 - radius - 2.0, top: px(clip_top), right: centre.0 + radius + 2.0, bottom: centre.1 + radius + 2.0 };
        unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED) };
        // One turn every twelve seconds, from the wall clock so it never restarts or jumps.
        let turn = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| (d.as_millis() % 12_000) as f32 / 12_000.0) * std::f32::consts::TAU;
        let brush = media.art.as_deref().and_then(|art| {
            // The picture is turned about its own middle and laid so that middle is the disc's.
            let (fit, half) = (2.0 * radius / art.size as f32, art.size as f32 / 2.0);
            let (c, s) = (turn.cos() * fit, turn.sin() * fit);
            let place = Matrix3x2 { m11: c, m12: s, m21: -s, m22: c, m31: centre.0 - half * (c - s), m32: centre.1 - half * (s + c) };
            self.art_brush(art, place, alpha * 0.45)
        });
        match brush {
            Some(brush) => unsafe { self.ctx.FillEllipse(&ellipse, &brush) },
            None => {
                self.color(self.look.track, alpha * 0.5);
                unsafe { self.ctx.FillEllipse(&ellipse, &self.brush) };
                self.glyph(icons_data::MUSIC_NOTE, centre, radius * 1.1, Ink::new(self.look.suffix, alpha * 0.5));
            }
        }
        unsafe { self.ctx.PopAxisAlignedClip() };
        self.clear_pose();
    }

    fn set_matrix(&self, m: Matrix3x2) {
        let (ox, oy) = self.origin.get();
        let m = Matrix3x2 { m31: m.m31 + ox, m32: m.m32 + oy, ..m };
        unsafe { self.ctx.SetTransform(&m) };
    }

    /// A rounded line through `points`, `width` pixels thick.
    fn stroke_path(&self, points: &[(f32, f32)], width: f32, rgb: (f32, f32, f32), alpha: f32) {
        self.stroke_with(points, width, rgb, alpha, &self.round);
    }

    fn stroke_with(&self, points: &[(f32, f32)], width: f32, rgb: (f32, f32, f32), alpha: f32, style: &ID2D1StrokeStyle) {
        let Some((first, rest)) = points.split_first() else {
            return;
        };
        let at = |p: &(f32, f32)| Vector2 { x: p.0, y: p.1 };
        let path = || -> Result<ID2D1PathGeometry1> {
            unsafe {
                let geometry = self.factory.CreatePathGeometry()?;
                let sink = geometry.Open()?;
                sink.BeginFigure(at(first), D2D1_FIGURE_BEGIN_HOLLOW);
                let rest: Vec<Vector2> = rest.iter().map(at).collect();
                sink.AddLines(&rest);
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                Ok(geometry)
            }
        };
        if let Ok(geometry) = path() {
            self.color(rgb, alpha);
            unsafe { self.ctx.DrawGeometry(&geometry, &self.brush, width, Some(style)) };
        }
    }

    /// A line through `points` painted with `brush` (a gradient, say), so its colour and strength can
    /// change smoothly along it, in one piece.
    fn stroke_brush(&self, points: &[(f32, f32)], width: f32, brush: &ID2D1LinearGradientBrush, style: &ID2D1StrokeStyle) {
        let Some((first, rest)) = points.split_first() else {
            return;
        };
        let at = |p: &(f32, f32)| Vector2 { x: p.0, y: p.1 };
        let Ok(geometry) = (unsafe { self.factory.CreatePathGeometry() }) else {
            return;
        };
        unsafe {
            let Ok(sink) = geometry.Open() else {
                return;
            };
            sink.BeginFigure(at(first), D2D1_FIGURE_BEGIN_HOLLOW);
            let rest: Vec<Vector2> = rest.iter().map(at).collect();
            sink.AddLines(&rest);
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            if sink.Close().is_ok() {
                self.ctx.DrawGeometry(&geometry, brush, width, Some(style));
            }
        }
    }

    /// `fit_text`, remembered per `slot` so an unchanged string is not re-measured every frame.
    fn cached_fit(&self, slot: usize, text: &str, font: &Font, max: f32, scale: f32) -> Vec<u16> {
        let key = (scale.to_bits(), max.to_bits());
        if let Some((cached, k, line)) = &self.fit_cache.borrow()[slot]
            && cached == text
            && *k == key
        {
            return line.clone();
        }
        let line = self.fit_text(text, font, max, scale);
        self.fit_cache.borrow_mut()[slot] = Some((text.to_string(), key, line.clone()));
        line
    }

    /// The colour of the cover, worked out once per picture; the theme's accent without one.
    fn cover_accent(&self, media: &Media) -> (f32, f32, f32) {
        let Some(art) = media.art.as_ref() else {
            return self.look.accent;
        };
        let mut cache = self.cover_tint.borrow_mut();
        if cache.as_ref().is_none_or(|(id, _)| *id != art.id) {
            *cache = Some((art.id, crate::art_color::accent(&art.bgra, art.size)));
        }
        cache.as_ref().and_then(|(_, c)| *c).unwrap_or(self.look.accent)
    }

    /// The glow of an arriving notification: a wide, soft band along the whole bottom of the body, blue into
    /// violet with a touch of pink, that drifts sideways as it fades. It is a row of overlapping soft blobs
    /// painted into the body's own outline, so there is no mask and the edge stays as clean as the body's.
    fn pulse_wash(&self, island: &Island, body: &ID2D1PathGeometry1, scale: f32) {
        let (l, _, r, b) = island.rect();
        let level = island.pulse.clamp(0.0, 1.0);
        let (accent, t) = (self.look.accent, island.pulse_t);
        // The theme's accent leads; violet and a little pink follow along the band.
        let mix = |to: (f32, f32, f32), by: f32| (accent.0 + (to.0 - accent.0) * by, accent.1 + (to.1 - accent.1) * by, accent.2 + (to.2 - accent.2) * by);
        let blobs = [(0.0, mix((0.62, 0.45, 1.0), 0.5)), (0.22, accent), (0.5, mix((0.62, 0.45, 1.0), 0.7)), (0.76, mix((1.0, 0.5, 0.72), 0.35)), (1.0, accent)];
        let width = r - l;
        for (i, (at, colour)) in blobs.into_iter().enumerate() {
            let drift = 0.05 * (t * 2.2 + i as f32 * 1.7).sin();
            let stop = |position: f32, alpha: f32| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: colour.0, g: colour.1, b: colour.2, a: level * alpha } };
            let stops = [stop(0.0, 0.6), stop(0.4, 0.3), stop(0.75, 0.08), stop(1.0, 0.0)];
            unsafe {
                let Ok(collection) = self.ctx.CreateGradientStopCollection(&stops, D2D1_COLOR_SPACE_SRGB, D2D1_COLOR_SPACE_SRGB, D2D1_BUFFER_PRECISION_16BPC_FLOAT, D2D1_EXTEND_MODE_CLAMP, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED) else {
                    return;
                };
                let properties = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: Vector2 { x: (l + width * (at + drift)) * scale, y: b * scale },
                    gradientOriginOffset: Vector2 { x: 0.0, y: 0.0 },
                    radiusX: width * 0.34 * scale,
                    radiusY: (b * 0.8).max(30.0) * scale,
                };
                if let Ok(brush) = self.ctx.CreateRadialGradientBrush(&properties, None, &collection) {
                    self.ctx.FillGeometry(body, &brush, None);
                }
            }
        }
    }

    /// What is playing, on the closed island: a thin line in the cover's colour along the middle of the
    /// bottom edge, fading to nothing at both ends so it merges with the black. The light on the line rides
    /// the wave crests; a beat lights it all.
    fn wave_line(&self, island: &Island, media: &Media, ripple: f32, wave: crate::island::Wave, scale: f32) {
        let tint = self.cover_accent(media);
        let beat = wave.sound.pulse;
        // The line: strongest in the middle, nothing at the ends, brighter on the crests of the waves.
        // One path painted with a gradient along it, so the light changes smoothly with no seams.
        let line = island.bottom_line(scale, Some(wave), 0.0);
        let (Some(first), Some(last)) = (line.first(), line.last()) else {
            return;
        };
        let pass = |faint: bool| {
            let stops: Vec<D2D1_GRADIENT_STOP> = (0..=30)
                .map(|k| {
                    let u = k as f32 / 30.0;
                    let at = &line[((u * (line.len() - 1) as f32).round() as usize).min(line.len() - 1)];
                    let fade = (1.0 - (2.0 * u - 1.0).powi(2)).max(0.0).powf(1.3);
                    let crest = (at.swell * 0.5 + 0.5).powi(2);
                    let lit = |c: f32| c + (1.0 - c) * (crest * 0.4 + beat * 0.3);
                    let strength = if faint { 0.22 } else { 0.7 + 0.3 * crest };
                    D2D1_GRADIENT_STOP { position: u, color: D2D1_COLOR_F { r: lit(tint.0), g: lit(tint.1), b: lit(tint.2), a: ripple * fade * strength } }
                })
                .collect();
            unsafe {
                let collection = self.ctx.CreateGradientStopCollection(&stops, D2D1_COLOR_SPACE_SRGB, D2D1_COLOR_SPACE_SRGB, D2D1_BUFFER_PRECISION_16BPC_FLOAT, D2D1_EXTEND_MODE_CLAMP, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED).ok()?;
                self.ctx
                    .CreateLinearGradientBrush(
                        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: first.pos.0, y: 0.0 }, endPoint: Vector2 { x: last.pos.0, y: 0.0 } },
                        None,
                        &collection,
                    )
                    .ok()
            }
        };
        // A wider, fainter pass under a thin bright one gives the line a soft edge. Both lie flush
        // against the body's edge, on the very ripples that shape it, so the line and the wave are one
        // thing: each is moved in by half its own width, which puts its outer side exactly on the edge.
        for (faint, width) in [(true, (3.8 + 1.2 * wave.sound.pulse) * scale), (false, (1.5 + 0.6 * wave.sound.pulse) * scale)] {
            let points: Vec<(f32, f32)> = island.bottom_line(scale, Some(wave), width / 2.0).iter().map(|p| p.pos).collect();
            if let Some(brush) = pass(faint) {
                self.stroke_brush(&points, width, &brush, &self.round);
            }
        }
    }

    /// While an AI tool works: a smooth line runs along the outside of each side edge of the closed notch, in
    /// the tool's colour, with a gentle sway and fading to nothing at both ends. `level` is how much of it
    /// shows (0 to 1) and `time` moves the sway.
    fn agent_waves(&self, island: &Island, level: f32, time: f32, scale: f32) {
        if level <= 0.01 {
            return;
        }
        let tint = island.agent_color;
        let (left, right) = island.side_paths(scale, 5.0 * scale);
        let phase = time / crate::dashboard::WAVE_PERIOD * std::f32::consts::TAU;
        for (path, outward) in [(&left, -1.0_f32), (&right, 1.0)] {
            if path.len() < 3 {
                continue;
            }
            // The first stretch of the path from the top, with a point every couple of pixels.
            let path = resample(path, 2.0 * scale);
            let reach = ((30.0 * scale / (2.0 * scale)) as usize).max(3);
            // On the notch it starts at the top of the ear; on the pill it sits on the middle of the round end.
            let first = if island.style == crate::island::Style::Pill { path.len().saturating_sub(reach) / 2 } else { 0 };
            let path = &path[first..path.len().min(first + reach)];
            let count = path.len();
            let points: Vec<(f32, f32)> = path
                .iter()
                .enumerate()
                .map(|(i, &(x, y))| {
                    let u = i as f32 / (count - 1) as f32;
                    let (a, b) = (path[i.saturating_sub(1)], path[(i + 1).min(count - 1)]);
                    let (tx, ty) = (b.0 - a.0, b.1 - a.1);
                    let norm = (tx * tx + ty * ty).sqrt().max(1e-3);
                    let side = -outward;
                    let (nx, ny) = (-ty / norm * side, tx / norm * side);
                    // A slow, small sway that is still at both ends.
                    let sway = (std::f32::consts::PI * u).sin() * (std::f32::consts::TAU * 1.2 * u - phase).sin();
                    (x + nx * 0.8 * scale * sway, y + ny * 0.8 * scale * sway)
                })
                .collect();
            let (Some(first), Some(last)) = (points.first(), points.last()) else { continue };
            // One gradient along the whole line: solid for most of it, fading out at both ends.
            let fade = |u: f32| -> f32 {
                let ease = |t: f32| t * t * (3.0 - 2.0 * t);
                ease((u / 0.25).clamp(0.0, 1.0)) * ease(((1.0 - u) / 0.45).clamp(0.0, 1.0))
            };
            let stops: Vec<D2D1_GRADIENT_STOP> = (0..=12)
                .map(|k| {
                    let u = k as f32 / 12.0;
                    D2D1_GRADIENT_STOP { position: u, color: D2D1_COLOR_F { r: tint.0, g: tint.1, b: tint.2, a: level * 0.95 * fade(u) } }
                })
                .collect();
            unsafe {
                if let Ok(collection) = self.ctx.CreateGradientStopCollection(&stops, D2D1_COLOR_SPACE_SRGB, D2D1_COLOR_SPACE_SRGB, D2D1_BUFFER_PRECISION_16BPC_FLOAT, D2D1_EXTEND_MODE_CLAMP, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED)
                    && let Ok(brush) = self.ctx.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: first.0, y: first.1 }, endPoint: Vector2 { x: last.0, y: last.1 } }, None, &collection)
                {
                    self.stroke_brush(&points, 2.4 * scale, &brush, &self.round);
                }
            }
        }
    }

    /// How far the progress border pushes the radius out at `angle`: nothing outside the stretch that runs
    /// `sweep` radians from `from`, inside it fourteen lobes of height `amp` that travel with `phase`,
    /// easing to nothing at both ends.
    fn wobble(angle: f32, from: f32, sweep: f32, amp: f32, phase: f32) -> f32 {
        let along = (angle - from).rem_euclid(std::f32::consts::TAU);
        if sweep <= 0.0 || along > sweep {
            return 0.0;
        }
        let ease = (std::f32::consts::PI * along / sweep).sin().max(0.0).powf(0.6);
        amp * ease * (14.0 * angle - phase).sin()
    }

    /// An arc of a circle drawn as a wiggly line that travels along it: `sweep` radians from `from`.
    #[allow(clippy::too_many_arguments)]
    fn wavy_arc(&self, centre: (f32, f32), radius: f32, from: f32, sweep: f32, amp: f32, phase: f32, width: f32, rgb: (f32, f32, f32), alpha: f32) {
        if sweep <= 0.01 {
            return;
        }
        let steps = ((sweep * radius / 1.5).ceil() as usize).clamp(8, 160);
        let points: Vec<(f32, f32)> = (0..=steps)
            .map(|i| {
                let angle = from + sweep * i as f32 / steps as f32;
                let r = radius + Self::wobble(angle, from, sweep, amp, phase);
                (centre.0 + r * angle.cos(), centre.1 + r * angle.sin())
            })
            .collect();
        self.stroke_path(&points, width, rgb, alpha);
    }

    /// The outline of the round button: a circle that wiggles along the progress stretch, so the black fill ends
    /// exactly where the wiggly border is and nothing shows behind it.
    fn wavy_outline(centre: (f32, f32), radius: f32, from: f32, sweep: f32, amp: f32, phase: f32) -> Vec<(f32, f32)> {
        const STEPS: usize = 180;
        (0..=STEPS)
            .map(|i| {
                let angle = from + std::f32::consts::TAU * i as f32 / STEPS as f32;
                let r = radius + Self::wobble(angle, from, sweep, amp, phase);
                (centre.0 + r * angle.cos(), centre.1 + r * angle.sin())
            })
            .collect()
    }

    /// A brush that paints the cover art, placed by `place`.
    fn art_brush(&self, art: &Art, place: Matrix3x2, opacity: f32) -> Option<ID2D1BitmapBrush1> {
        let mut cache = self.art.borrow_mut();
        if cache.as_ref().is_none_or(|(id, _)| *id != art.id) {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: ManuallyDrop::new(None),
            };
            let size = D2D_SIZE_U { width: art.size, height: art.size };
            let bitmap = unsafe {
                self.ctx.CreateBitmap(size, Some(art.bgra.as_ptr() as *const std::ffi::c_void), art.size * 4, &props)
            }
            .ok()?;
            *cache = Some((art.id, bitmap.cast().ok()?));
        }
        let bitmap = &cache.as_ref()?.1;
        let brush = D2D1_BRUSH_PROPERTIES { opacity, transform: place };
        unsafe { self.ctx.CreateBitmapBrush(bitmap, None, Some(&brush)) }.ok()
    }

    /// A brush that paints the thumbnail of a copied picture, placed by `place`.
    fn thumb_brush(&self, image: &crate::clip_image::Image, place: Matrix3x2, opacity: f32) -> Option<ID2D1BitmapBrush1> {
        let mut cache = self.thumbs.borrow_mut();
        if !cache.iter().any(|(key, _)| *key == image.key) {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: ManuallyDrop::new(None),
            };
            let size = D2D_SIZE_U { width: image.thumb_w, height: image.thumb_h };
            let bitmap = unsafe { self.ctx.CreateBitmap(size, Some(image.thumb.as_ptr() as *const std::ffi::c_void), image.thumb_w * 4, &props) }.ok()?;
            if cache.len() >= 12 {
                cache.remove(0);
            }
            cache.push((image.key, bitmap.cast().ok()?));
        }
        let bitmap = &cache.iter().find(|(key, _)| *key == image.key)?.1;
        let brush = D2D1_BRUSH_PROPERTIES { opacity, transform: place };
        unsafe { self.ctx.CreateBitmapBrush(bitmap, None, Some(&brush)) }.ok()
    }

    /// A brush that paints a launcher icon, placed by `place`.
    fn icon_brush(&self, art: &Art, place: Matrix3x2, opacity: f32) -> Option<ID2D1BitmapBrush1> {
        let mut cache = self.icons.borrow_mut();
        if !cache.iter().any(|(id, _)| *id == art.id) {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: ManuallyDrop::new(None),
            };
            let size = D2D_SIZE_U { width: art.size, height: art.size };
            let bitmap = unsafe { self.ctx.CreateBitmap(size, Some(art.bgra.as_ptr() as *const std::ffi::c_void), art.size * 4, &props) }.ok()?;
            if cache.len() >= 40 {
                cache.remove(0);
            }
            cache.push((art.id, bitmap.cast().ok()?));
        }
        let bitmap = &cache.iter().find(|(id, _)| *id == art.id)?.1;
        let brush = D2D1_BRUSH_PROPERTIES { opacity, transform: place };
        unsafe { self.ctx.CreateBitmapBrush(bitmap, None, Some(&brush)) }.ok()
    }

    /// `text` cut with an ellipsis until it is at most `max` DIPs wide.
    fn fit_text(&self, text: &str, font: &Font, max: f32, scale: f32) -> Vec<u16> {
        let mut chars: Vec<char> = text.chars().collect();
        let mut cut = false;
        loop {
            let body: String = chars.iter().collect();
            let line: Vec<u16> = format!("{body}{}", if cut { "\u{2026}" } else { "" }).encode_utf16().collect();
            if chars.is_empty() || self.measure(&line, font) / scale <= max {
                return line;
            }
            chars.pop();
            cut = true;
        }
    }

    /// Changes the colours (a theme). Sizes of text stay as they are.
    pub fn set_look(&mut self, look: Look) {
        self.look = look;
    }

    pub fn resize(&mut self, width: u32, height: u32, scale: f32) -> Result<()> {
        unsafe {
            self.ctx.SetTarget(None::<&ID2D1Image>); // the old back buffer must be released first
            let resized = self.swap.ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0));
            // Always rebind, even if the resize failed, so drawing keeps a target.
            self.bind_target()?;
            resized?;
            self.fonts = Fonts::new(&self.dwrite, scale, &self.look)?;
            Ok(())
        }
    }

    pub fn draw(&self, scene: &Scene, scale: f32) -> Result<()> {
        self.render(scene, scale)?;
        unsafe { self.swap.Present(1, DXGI_PRESENT(0)).ok() }
    }

    pub fn render(&self, scene: &Scene, scale: f32) -> Result<()> {
        unsafe {
            self.ctx.BeginDraw();
            self.ctx.Clear(Some(&TRANSPARENT));
        }
        self.island_layers(scene, scale)?;
        unsafe { self.ctx.EndDraw(None, None) }
    }

    /// Draws the island (and what is open in it) into the frame being drawn, with its canvas's top left at the
    /// origin set now (`self.origin`) and the transform cleared to it.
    pub(super) fn island_layers(&self, scene: &Scene, scale: f32) -> Result<()> {
        let Scene { island, clock, motion, media, time, .. } = *scene;
        self.clear_pose();
        unsafe {
            let (l, t, r, b) = island.rect();

            self.brush.SetColor(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 });
            // While music plays the closed island's bottom edge ripples; open, it is flat.
            let ripple = motion.music.value.clamp(0.0, 1.0) * (1.0 - island.progress() * 3.0).clamp(0.0, 1.0) * island.revealed();
            // The ripples follow what is playing: their height, where along the edge they swell, a push on
            // every beat, and how fast they travel. Without a reading they drift by the clock.
            let mut sound = crate::spectrum::snapshot();
            if sound.phase == 0.0 {
                sound.phase = time / crate::dashboard::WAVE_PERIOD * std::f32::consts::TAU;
            }
            let wave = crate::island::Wave { height: 2.6 * island.look.wave * ripple * (0.35 + 0.65 * sound.loud.clamp(0.0, 1.0)), sound };
            let shape = self.shape(&island.outline_waved(scale, 0.0, Some(wave)))?;
            self.ctx.FillGeometry(&shape, &self.brush, None);
            if island.pulse > 0.01 {
                self.pulse_wash(island, &shape, scale);
            }
            if ripple > 0.02 {
                self.wave_line(island, media, ripple, wave, scale);
            }
            // An AI tool is working: waves along the outside of the closed notch's sides.
            let working = motion.working.value.clamp(0.0, 1.0) * (1.0 - island.progress() * 3.0).clamp(0.0, 1.0) * island.revealed();
            self.agent_waves(island, working, time, scale);

            let p = island.progress();
            let (mid, top) = ((l + r) / 2.0, t);
            let height = b - t;
            let half = (r - l) / 2.0;

            // dy is given in DIPs.
            let pose = |size: f32, dy: f32| Pose { scale: size.max(0.2), dy: dy * scale };

            let idle_pose = pose(0.6 + 0.4 * motion.closed_time.value, 0.0);
            // A live activity takes the closed notch over, so the clock and the rest step aside.
            let live_a = motion.live.value.clamp(0.0, 1.0);
            let idle_alpha = (1.0 - p * 3.0) * (1.0 - live_a) * island.revealed();
            // While music plays its cover turns behind the clock.
            let music = motion.music.value.clamp(0.0, 1.0);
            if music > 0.01 {
                // Its middle sits a little above the top edge, so only the lower part shows, and it ends well
                // short of the bottom of the notch.
                self.now_playing(media, music * idle_alpha, (mid, top - 7.0), top, 2.0 * (island.collapsed_height().min(40.0) - 2.0), scale, idle_pose);
            }
            self.closed_idle(scene, idle_alpha, (mid, top), idle_pose, scale);

            if !scene.sensors.is_empty() {
                let wing = island.wing();
                let base = island.collapsed_size().0;
                // The icons appear as the wings grow out.
                let grown = ((2.0 * half - base) / (2.0 * wing.max(1.0))).clamp(0.0, 1.0);
                self.sensor_icons(scene.sensors, idle_alpha * grown * grown, (mid + half - wing, top + island.collapsed_height() / 2.0), scale);
            }

            if let Some(kind) = scene.live
                && live_a > 0.01
            {
                let size = island.live.unwrap_or_else(|| kind.size(island.closed_size()));
                // The content waits until the body is nearly as wide as it needs.
                let room = ((2.0 * half - size.0 + 30.0) / 30.0).clamp(0.0, 1.0);
                let a = live_a * room * (1.0 - (p - 0.05).max(0.0) * 3.0).clamp(0.0, 1.0);
                self.live_activity(kind, a, (mid, top), size, scale, time);
            }

            // Round buttons beside the notch, like the settings button: arrows between activities, an arrow
            // that puts a download away, and the button that brings it back.
            let live_alpha = {
                let room = scene.live.map_or(0.0, |k| {
                    let size = island.live.unwrap_or_else(|| k.size(island.closed_size()));
                    ((2.0 * half - size.0 + 30.0) / 30.0).clamp(0.0, 1.0)
                });
                live_a * room * (1.0 - (p - 0.05).max(0.0) * 3.0).clamp(0.0, 1.0)
            };
            // Open, the island has no chip: the notification comes on a pill under it.
            if let (Some(crate::live::Kind::Notice(n)), Some((tl, tr, tt, tb))) = (scene.live, island.notice_toast()) {
                let a = live_a * ((p - 0.7) / 0.3).clamp(0.0, 1.0);
                if a > 0.01 {
                    let rise = (1.0 - a) * 8.0;
                    let (left, right, top) = (mid + tl, mid + tr, tt - rise);
                    self.fill_round((left * scale, top * scale), ((right - left) * scale, (tb - tt) * scale), 20.0 * scale, (0.0, 0.0, 0.0), a);
                    self.notice_card(n, a, (left, right, top + (tb - tt) / 2.0), scale);
                }
            }
            // The older notifications, in a list under the chip: black cards that slide in as it opens and
            // slide away, fading, when one goes.
            if let (Some((w, _)), true) = (island.live, island.notice_list_open()) {
                let open = island.notice_list.clamp(0.0, 1.0);
                for (row, (top, leave)) in island.notice_rows.iter().zip(island.notice_row_tops()) {
                    let came = row.enter * row.enter * (3.0 - 2.0 * row.enter);
                    let a = live_alpha * open * (1.0 - leave) * came;
                    if a <= 0.01 {
                        continue;
                    }
                    // A row goes to the right; one that comes in rises from below.
                    let slide = leave * 28.0 - (1.0 - open) * 10.0;
                    let top = top - (1.0 - open) * 8.0 + (1.0 - came) * 26.0;
                    let (left, right) = (mid - w / 2.0 + slide, mid + w / 2.0 + slide);
                    self.fill_round((left * scale, top * scale), (w * scale, crate::island::NOTICE_ROW_H * scale), 20.0 * scale, (0.0, 0.0, 0.0), a);
                    self.notice_card(&row.notice, a, (left, right, top + crate::island::NOTICE_ROW_H / 2.0), scale);
                }
            }
            // A little island with how many more there are: under the chip while the list is shut, under the
            // list while some wait for room.
            let open = island.notice_list.clamp(0.0, 1.0);
            for (shown, a) in [(island.notice_pill(), live_alpha * (1.0 - open)), (island.notice_tail(), live_alpha * open)] {
                if let Some((top, count)) = shown
                    && a > 0.01
                {
                    let (w, h) = crate::island::NOTICE_PILL;
                    let text = format!("+{count}");
                    let wide = (self.measure(&text.encode_utf16().collect::<Vec<u16>>(), &self.fonts.date) / scale + 22.0).max(w);
                    self.fill_round(((mid - wide / 2.0) * scale, top * scale), (wide * scale, h * scale), h / 2.0 * scale, (0.0, 0.0, 0.0), a);
                    self.text_at(&text.encode_utf16().collect::<Vec<u16>>(), &self.fonts.date, self.look.hour, a, (mid * scale, (top + h / 2.0 + 4.5) * scale), Align::Center);
                }
            }
            for (id, (dx, dy), r) in island.side_buttons() {
                let a = match id {
                    3 => idle_alpha * (1.0 - live_a),
                    10..=14 => live_alpha * island.notice_list.clamp(0.0, 1.0),
                    _ => live_alpha,
                };
                if a <= 0.01 {
                    continue;
                }
                let hot = island.arrow_hot == id;
                let (icon, size, ink) = match id {
                    -1 => (icons_data::CARET_LEFT, 17.0, if hot { self.look.hour } else { self.look.suffix }),
                    1 => (icons_data::CARET_RIGHT, 17.0, if hot { self.look.hour } else { self.look.suffix }),
                    2 => (icons_data::CARET_UP, 17.0, if hot { self.look.hour } else { self.look.suffix }),
                    4 | 10..=14 => (icons_data::CLOSE, 14.0, if hot { self.look.hour } else { self.look.suffix }),
                    5 => (icons_data::FOLDER, 16.0, if hot { self.look.hour } else { self.look.suffix }),
                    6 if island.code_copied => (icons_data::CHECK_CIRCLE, 16.0, self.look.accent),
                    6 => (icons_data::COPY, 16.0, if hot { self.look.hour } else { self.look.suffix }),
                    _ => (icons_data::DOWNLOAD, 16.0, ds::TEXT_2),
                };
                let (centre, radius) = (((mid + dx) * scale, (top + dy) * scale), r * scale);
                self.set_matrix(pose_matrix(centre, Pose { scale: ((0.6 + 0.4 * a) * if hot { 1.12 } else { 1.0 }).max(0.2), dy: 0.0 }));
                let body = D2D1_ELLIPSE { point: Vector2 { x: centre.0, y: centre.1 }, radiusX: radius, radiusY: radius };
                if id == 3 {
                    // The bring-back button's border is the download's progress: a wiggly arc that travels round it,
                    // from the top clockwise as far as the download has got (or a short one going round when the size
                    // is not known). The black disc has the same wiggly edge, so it is clipped to the border.
                    let wavy = crate::settings::get().wavy_download;
                    let phase = time / crate::dashboard::WAVE_PERIOD * std::f32::consts::TAU;
                    let top_of_ring = -std::f32::consts::FRAC_PI_2;
                    let (from, sweep) = match island.restore_fraction {
                        Some(f) => (top_of_ring, f.clamp(0.0, 1.0) * std::f32::consts::TAU),
                        None => (top_of_ring + (time / crate::dashboard::WAVE_PERIOD).fract() * std::f32::consts::TAU, std::f32::consts::TAU * 0.28),
                    };
                    let ripple = BUTTON_FLATTEN.with(|f| {
                        let next = f.get() + ((if island.restore_paused { 0.0 } else { 1.0 }) - f.get()) * 0.15;
                        f.set(next);
                        next
                    });
                    let amp = if wavy { 1.4 * scale * ripple } else { 0.0 };
                    let width = 2.4 * scale;
                    let arc_ink = if island.restore_paused { self.look.suffix } else { self.look.accent };
                    // The edge of the button sits half a line's width out from the line's middle.
                    let edge = radius - 1.2 * scale;
                    let outline = Self::wavy_outline(centre, edge, from, sweep, amp, phase);
                    if let Ok(shape) = self.shape(&outline) {
                        self.color((0.0, 0.0, 0.0), a);
                        self.ctx.FillGeometry(&shape, &self.brush, None);
                    }
                    self.stroke_path(&outline, scale, self.look.track, a * 0.7);
                    self.wavy_arc(centre, edge - width / 2.0, from, sweep, amp, phase, width, arc_ink, a);
                } else {
                    self.color((0.0, 0.0, 0.0), a);
                    self.ctx.FillEllipse(&body, &self.brush);
                }
                if id == 2 {
                    // The button that puts the download away is a little digital clock, like the one in the notch:
                    // the hour over the minutes, in the same numerals and colours. That is where it goes back to.
                    let text = String::from_utf16_lossy(&clock.time);
                    let digits = text.split_whitespace().next().unwrap_or("");
                    let (hours, minutes) = digits.split_once(':').unwrap_or((digits, ""));
                    let hours: Vec<u16> = hours.encode_utf16().collect();
                    let minutes: Vec<u16> = minutes.encode_utf16().collect();
                    let fonts = &self.fonts.idle;
                    self.text_at(&hours, &fonts.hour, if hot { ds::TEXT } else { self.look.hour }, a, (centre.0, centre.1 - 1.5 * scale), Align::Center);
                    self.text_at(&minutes, &fonts.minute, ds::TEXT_2, a, (centre.0, centre.1 + 14.5 * scale), Align::Center);
                } else {
                    self.glyph(icon, (centre.0 + f32::from(id.clamp(-1, 1)) * -0.5 * scale, centre.1), size * scale, Ink::new(ink, a));
                }
                self.clear_pose();
            }

            if height > 40.0 {
                self.dashboard(scene, (mid, top, half, height), scale);
            }
            self.floating(scene, (mid, top), scale);
        }
        Ok(())
    }
}

/// Everything one frame shows.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub island: &'a Island,
    pub clock: &'a Clock,
    pub report: &'a Report,
    pub stats: &'a Stats,
    pub media: &'a Media,
    pub motion: &'a Motion,
    pub clips: &'a [crate::clipboard::Clip],
    /// The live activity to draw in the closed notch, fading in or out with `motion.live`.
    pub live: Option<&'a crate::live::Kind>,
    /// The sensors in use, shown as icons in the closed notch.
    pub sensors: &'a [crate::privacy::Sensor],
    /// What the AI tools have used, for the Agents page.
    pub agents: Option<&'a crate::agents::Snapshot>,
    /// The Google Calendar events for the Calendar page.
    pub calendar: Option<&'a crate::calendar::Snapshot>,
    /// The quick notes, newest first, and the note being typed.
    pub notes: &'a [String],
    /// The parked files and folders, newest first, and whether a drag is over the island.
    pub shelf: &'a [std::path::PathBuf],
    pub dropping: bool,
    pub typing: Option<&'a crate::settings::TextEdit>,
    /// Seconds into the wave's cycle (`dashboard::WAVE_PERIOD`), kept small so it stays precise.
    pub time: f32,
}

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
    Right,
}

/// Scale about `center`, then shift down by the pose's `dy`.
fn pose_matrix((cx, cy): (f32, f32), pose: Pose) -> Matrix3x2 {
    Matrix3x2 {
        m11: pose.scale,
        m12: 0.0,
        m21: 0.0,
        m22: pose.scale,
        m31: cx * (1.0 - pose.scale),
        m32: cy * (1.0 - pose.scale) + pose.dy,
    }
}

/// The transform that applies `a`, then `b` (both are scale and shift only).
fn then(a: Matrix3x2, b: Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        m11: a.m11 * b.m11,
        m12: 0.0,
        m21: 0.0,
        m22: a.m22 * b.m22,
        m31: a.m31 * b.m11 + b.m31,
        m32: a.m32 * b.m22 + b.m32,
    }
}

/// Plain text that is safe to draw a character at a time (no shaping needed).
fn plain_text(text: &[u16]) -> bool {
    text.iter().all(|&u| u < 0x300 || matches!(u, 0x2009 | 0x200A | 0x202F))
}

#[derive(Clone, Copy)]
struct Pose {
    scale: f32,
    /// Vertical shift in pixels.
    dy: f32,
}

/// Colours and weights of the clock. `Default` is the shipped look.
#[derive(Clone, Copy)]
pub struct Look {
    pub hour: (f32, f32, f32),
    pub minute: (f32, f32, f32),
    pub colon: (f32, f32, f32),
    pub suffix: (f32, f32, f32),
    pub accent: (f32, f32, f32),
    /// Weights of hours, colon, minutes in the collapsed notch.
    pub idle: (f32, f32, f32),
    /// Extra weight a digit gains while it hops.
    pub swell: f32,
    /// Short date and temperature either side of the time when collapsed.
    pub flanks: bool,
    /// The colour of hairlines and empty tracks.
    pub track: (f32, f32, f32),
    /// Multiplies the corner radii of the cards and rows in the open notch, like the notch's own.
    pub corner: f32,
}

impl Default for Look {
    fn default() -> Self {
        let accent = (0.50, 0.69, 1.0);
        Self {
            hour: design::ds::TEXT,
            minute: design::ds::TEXT,
            colon: design::ds::TEXT_3,
            suffix: design::ds::TEXT_2,
            accent,
            idle: (500.0, 400.0, 500.0),
            swell: 0.0,
            flanks: true,
            track: design::ds::HAIRLINE,
            corner: 1.0,
        }
    }
}

struct Font {
    format: IDWriteTextFormat,
    /// Size in pixels.
    px: f32,
    weight: f32,
}

struct TimeFonts {
    hour: Font,
    colon: Font,
    minute: Font,
    suffix: Font,
}

struct Fonts {
    idle: TimeFonts,
    big: TimeFonts,
    date: Font,
    temp: Font,
    side_text: Font,
    side_num: Font,
    closed_time: Font,
    closed_date: Font,
    closed_temp: Font,
    greeting: Font,
    display: Font,
    label: Font,
    track: Font,
}

impl TimeFonts {
    fn of(&self, part: Part) -> &Font {
        match part {
            Part::Hour => &self.hour,
            Part::Colon => &self.colon,
            Part::Minute => &self.minute,
            Part::Suffix => &self.suffix,
        }
    }
}

impl Fonts {
    fn new(dwrite: &IDWriteFactory, scale: f32, look: &Look) -> Result<Self> {
        let f6: IDWriteFactory6 = dwrite.cast()?;
        // Everything is in Rubik, which is built into the program (its weights run from 300 to 900); if it
        // cannot be loaded the system's own faces stand in. Figures are set tabular, so they do not shift.
        let collection = rubik(dwrite);
        let face = |weight: f32, dip: f32, backup: PCWSTR| match &collection {
            Some(c) => font(&f6, w!("Rubik"), Some(c), weight, dip * scale),
            None => font(&f6, backup, None, weight, dip * scale),
        };
        let numerals = |weight: f32, dip: f32| face(weight, dip, w!("Cascadia Mono"));
        let words = |weight: f32, dip: f32| face(weight, dip, w!("Segoe UI Variable Text"));
        let display = |weight: f32, dip: f32| face(weight, dip, w!("Segoe UI Variable Display"));
        Ok(Self {
            idle: TimeFonts {
                hour: numerals(look.idle.0, 14.0)?,
                colon: numerals(look.idle.1, 14.0)?,
                minute: numerals(look.idle.2, 14.0)?,
                suffix: words(500.0, 10.0)?,
            },
            big: TimeFonts { hour: numerals(300.0, 44.0)?, colon: numerals(300.0, 44.0)?, minute: numerals(300.0, 44.0)?, suffix: words(400.0, 14.0)? },
            date: words(400.0, 13.0)?,
            temp: display(400.0, 30.0)?,
            side_text: words(500.0, 11.0)?,
            side_num: numerals(500.0, 12.0)?,
            closed_time: numerals(600.0, 26.0)?,
            closed_date: words(400.0, 11.0)?,
            closed_temp: display(400.0, 18.0)?,
            greeting: words(500.0, 12.0)?,
            label: words(400.0, 12.0)?,
            track: words(500.0, 13.0)?,
            display: display(600.0, 20.0)?,
        })
    }
}

/// The file of the Rubik font (Google Fonts, SIL Open Font License, see assets/fonts/OFL.txt): one variable
/// font with every weight from 300 to 900.
static RUBIK: &[u8] = include_bytes!("../assets/fonts/Rubik[wght].ttf");

/// What keeps the built-in font alive while text uses it.
struct Loaded {
    collection: IDWriteFontCollection,
    _loader: IDWriteInMemoryFontFileLoader,
}

thread_local! {
    static LOADED: std::cell::RefCell<Option<Option<Loaded>>> = const { std::cell::RefCell::new(None) };
}

/// The collection that holds Rubik, made once; `None` when it cannot be loaded.
fn rubik(dwrite: &IDWriteFactory) -> Option<IDWriteFontCollection> {
    LOADED.with(|cell| {
        let mut cell = cell.borrow_mut();
        cell.get_or_insert_with(|| load_rubik(dwrite)).as_ref().map(|l| l.collection.clone())
    })
}

fn load_rubik(dwrite: &IDWriteFactory) -> Option<Loaded> {
    unsafe {
        let f5: IDWriteFactory5 = dwrite.cast().ok()?;
        let loader = f5.CreateInMemoryFontFileLoader().ok()?;
        f5.RegisterFontFileLoader(&loader).ok()?;
        let file = loader.CreateInMemoryFontFileReference(&f5, RUBIK.as_ptr() as *const _, RUBIK.len() as u32, None::<&windows::core::IUnknown>).ok()?;
        let builder = f5.CreateFontSetBuilder().ok()?;
        builder.AddFontFile(&file).ok()?;
        let set = builder.CreateFontSet().ok()?;
        let collection = f5.CreateFontCollectionFromFontSet(&set).ok()?.cast::<IDWriteFontCollection>().ok()?;
        Some(Loaded { collection, _loader: loader })
    }
}

fn font(f6: &IDWriteFactory6, family: PCWSTR, collection: Option<&IDWriteFontCollection>, weight: f32, px: f32) -> Result<Font> {
    unsafe {
        let axis = [DWRITE_FONT_AXIS_VALUE { axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT, value: weight }];
        let format = f6.CreateTextFormat(family, collection, &axis, px, w!("en-us"))?;
        let format: IDWriteTextFormat = format.cast()?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        Ok(Font { format, px, weight })
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Hour,
    Colon,
    Minute,
    Suffix,
}

/// `path` with a point every `step` pixels along it.
fn resample(path: &[(f32, f32)], step: f32) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let Some(&first) = path.first() else { return out };
    out.push(first);
    let mut carried = 0.0_f32;
    for pair in path.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let length = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        let mut at = step - carried;
        while at <= length {
            let t = at / length;
            out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
            at += step;
        }
        carried = length - (at - step);
    }
    if let Some(&last) = path.last()
        && out.last() != Some(&last)
    {
        out.push(last);
    }
    out
}

/// A turn in radians that goes once round every second, for an icon that shows something is loading.
fn spin() -> f32 {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() % 1000);
    ms as f32 / 1000.0 * std::f32::consts::TAU
}

/// How much of its natural width the colon between the hour and the minutes takes (all of it in a proportional
/// face; a monospaced one gives it a whole digit's room).
const COLON_SHARE: f32 = 1.0;

/// Which part of the time each UTF-16 unit belongs to: "12:44 PM" -> hour, hour, colon, minute, minute, suffix...
fn parts(text: &[u16]) -> Vec<Part> {
    let colon = text.iter().position(|&u| u == u16::from(b':'));
    let mut in_suffix = false;
    text.iter()
        .enumerate()
        .map(|(i, &u)| match colon {
            Some(c) if i == c => Part::Colon,
            Some(c) if i > c => {
                in_suffix |= !(u16::from(b'0')..=u16::from(b'9')).contains(&u);
                if in_suffix { Part::Suffix } else { Part::Minute }
            }
            _ => Part::Hour,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_is_in_rubik_and_its_digits_are_tabular() {
        let gfx = Gfx::new(None, 8, 8, 1.0).expect("gfx");
        assert!(rubik(&gfx.dwrite).is_some(), "the built-in font loads");
        let width = |text: &str, font: &Font| gfx.measure(&text.encode_utf16().collect::<Vec<u16>>(), font);
        for font in [&gfx.fonts.big.hour, &gfx.fonts.label, &gfx.fonts.side_num] {
            let (ones, zeros) = (width("1111", font), width("0000", font));
            assert!((ones - zeros).abs() < 0.5, "{ones} vs {zeros}: digits differ in width");
        }
        // A heavier weight is a heavier face: bold text is wider than light text.
        let light = font(&gfx.dwrite.cast::<IDWriteFactory6>().unwrap(), w!("Rubik"), rubik(&gfx.dwrite).as_ref(), 300.0, 20.0).unwrap();
        let heavy = font(&gfx.dwrite.cast::<IDWriteFactory6>().unwrap(), w!("Rubik"), rubik(&gfx.dwrite).as_ref(), 800.0, 20.0).unwrap();
        assert!(width("Weights", &heavy) > width("Weights", &light) + 1.0);
    }

    fn kinds(text: &str) -> Vec<Part> {
        parts(&text.encode_utf16().collect::<Vec<_>>())
    }

    #[test]
    fn time_is_split_into_parts() {
        use Part::*;
        assert_eq!(kinds("12:44"), [Hour, Hour, Colon, Minute, Minute]);
        assert_eq!(kinds("9:05 PM"), [Hour, Colon, Minute, Minute, Suffix, Suffix, Suffix]);
        assert_eq!(kinds("21"), [Hour, Hour]);
        assert!(kinds("").is_empty());
    }
}

#[cfg(test)]
mod preview {
    use super::*;
    use crate::dashboard::Glance;
    use crate::island::Style;
    use crate::weather::Weather;

    pub fn weather() -> Report {
        let hour = |label: &str, temp, code, is_day| crate::weather::HourCell { label: label.into(), temp, code, is_day };
        Report::Ready(Weather {
            temp: 3,
            code: 2,
            is_day: true,
            city: "Paris".into(),
            high: 5,
            low: 1,
            now_index: 0,
            minute: 44,
            hour: 12,
            feels: 1,
            humidity: Some(78),
            wind_kmh: Some(17),
            wind_from: Some(250),
            pressure: Some(1016),
            uv: Some(1.4),
            rain_chance: Some(40),
            sunrise: Some(8 * 60 + 44),
            sunset: Some(16 * 60 + 56),
            fetched: std::time::Instant::now(),
            hours: vec![
                hour("Now", 3, 2, true),
                hour("1 PM", 4, 2, true),
                hour("2 PM", 5, 3, true),
                hour("3 PM", 5, 61, true),
                hour("4 PM", 4, 61, true),
                hour("5 PM", 3, 3, false),
                hour("6 PM", 2, 0, false),
                hour("7 PM", 1, 71, false),
            ],
        })
    }

    fn source(name: &str, volume: f32, muted: bool, active: bool) -> crate::audio::Source {
        crate::audio::Source { name: name.into(), volume, muted, active, master: name == "System" }
    }

    pub fn media(active: bool) -> Media {
        if !active {
            return Media::default();
        }
        let size = 96u32;
        let mut bgra = Vec::new();
        for y in 0..size {
            for x in 0..size {
                // A diagonal blue-to-violet gradient, premultiplied (fully opaque).
                let t = (x + y) as f32 / (2.0 * size as f32);
                bgra.extend_from_slice(&[(200.0 - 90.0 * t) as u8, (70.0 + 20.0 * t) as u8, (60.0 + 130.0 * t) as u8, 255]);
            }
        }
        Media {
            active: true,
            title: "Blinding Lights".into(),
            artist: "The Weeknd".into(),
            playing: true,
            position_ms: 83_000,
            duration_ms: 200_000,
            can_previous: true,
            can_next: true,
            can_toggle: true,
            art: Some(std::sync::Arc::new(Art { id: 1, size, bgra })),
            can_seek: true,
            app: "BitChord.exe".into(),
            sources: vec![
                source("System", 0.62, false, true),
                source("System sounds", 1.0, false, true),
                source("BitChord", 0.45, false, true),
                source("chrome", 0.8, false, true),
                source("Discord", 0.3, true, false),
            ],
            app_source: Some(2),
            read_at: None,
        }
    }

    pub fn stats() -> Stats {
        let drive = |letter, total_gb: u64, free_gb: u64| crate::system::Drive { letter, total: total_gb * 1_000_000_000, free: free_gb * 1_000_000_000 };
        Stats {
            cpu: 0.23,
            ram: 0.61,
            uptime_secs: 3 * 86_400 + 4 * 3600,
            net_down: 1_250_000,
            net_up: 85_000,
            link_bps: 1_000_000_000,
            drives: vec![drive('C', 200, 62), drive('E', 500, 317), drive('S', 932, 625)],
        }
    }

    fn island(style: Style, open: bool) -> Island {
        island_with(style, open, None)
    }

    fn island_with(style: Style, open: bool, glance: Option<crate::dashboard::Glance>) -> Island {
        let mut island = Island::new(style);
        island.hovered = open;
        island.glance = glance;
        island.source_rows = 5;
        island.retarget();
        island.w.snap();
        island.h.snap();
        island
    }

    fn settled(open: bool, time: &str) -> Motion {
        crate::spectrum::set_for_preview(crate::spectrum::Spectrum { bands: [0.95, 0.8, 0.55, 0.45, 0.35, 0.3, 0.2, 0.15], pulse: 0.6, phase: 1.1, loud: 0.55 });
        let mut motion = Motion::new();
        motion.on_time(&Clock::fixed(time).time);
        motion.set_open(open);
        motion.set_playing(true);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        motion
    }

    fn size(scale: f32) -> (u32, u32) {
        ((crate::island::CANVAS_W * scale) as u32, (crate::island::CANVAS_H * scale) as u32)
    }

    /// Draws one scene offscreen and returns BGRA pixels (premultiplied).
    fn shoot(scale: f32, scene: &Scene) -> (u32, u32, Vec<u8>) {
        let (w, h) = size(scale);
        let gfx = Gfx::new(None, w, h, scale).expect("gfx");
        gfx.render(scene, scale).expect("render");
        (w, h, gfx.snapshot(w, h).expect("snapshot"))
    }

    pub fn render_state(style: Style, open: bool, scale: f32, time: &str, report: &Report) -> (u32, u32, Vec<u8>) {
        render_with(style, open, scale, time, report, &media(true))
    }

    pub fn render_with(style: Style, open: bool, scale: f32, time: &str, report: &Report, media: &Media) -> (u32, u32, Vec<u8>) {
        render_glance(style, open, None, scale, time, report, media)
    }

    pub fn render_glance(style: Style, open: bool, glance: Option<crate::dashboard::Glance>, scale: f32, time: &str, report: &Report, media: &Media) -> (u32, u32, Vec<u8>) {
        let (mut island, clock, motion) = (island_with(style, open, glance), Clock::fixed(time), settled(open, time));
        island.player = media.active;
        island.retarget();
        island.w.snap();
        island.h.snap();
        shoot(scale, &Scene { island: &island, clock: &clock, report, stats: &stats(), media, motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.4 })
    }

    /// The open island with an update waiting: the button under the gear.
    pub fn render_update_ready(scale: f32, report: &Report) -> (u32, u32, Vec<u8>) {
        let mut island = island_with(Style::Notch, true, None);
        island.update_ready = true;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let (clock, motion) = (Clock::fixed("12:44"), settled(true, "12:44"));
        shoot(scale, &Scene { island: &island, clock: &clock, report, stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 })
    }

    /// The volume glance with the audio sources opened.
    pub fn render_sources(scale: f32, report: &Report) -> (u32, u32, Vec<u8>) {
        let mut island = island_with(Style::Notch, true, Some(crate::dashboard::Glance::Music));
        island.sources_open = true;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let (clock, motion) = (Clock::fixed("12:44"), settled(true, "12:44"));
        shoot(scale, &Scene { island: &island, clock: &clock, report, stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 })
    }

    /// The open notch with the pointer on something: `hover` and `pressed` are aimed and the springs run `steps` frames.
    pub fn render_pointer(scale: f32, hover: Option<crate::dashboard::Target>, pressed: Option<crate::dashboard::Target>, steps: usize) -> (u32, u32, Vec<u8>) {
        let island = island(Style::Notch, true);
        let clock = Clock::fixed("12:44");
        let mut motion = settled(true, "12:44");
        motion.bubbles.aim(hover, pressed);
        for _ in 0..steps {
            motion.step(1.0 / 120.0);
        }
        shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 })
    }

    fn sample_clips(n: usize) -> Vec<crate::clipboard::Clip> {
        let now = std::time::Instant::now();
        let ago = |secs: u64| now.checked_sub(std::time::Duration::from_secs(secs)).unwrap_or(now);
        [
            ("https://doc.rust-lang.org/std/collections/struct.HashMap.html", 3),
            ("cargo test --release -- --nocapture frame_cost", 95),
            ("Meeting moved to Thursday, 3 pm, room B. Bring the budget sheet and the new floor plans.", 420),
            ("fn main() {
    println!(\"hello\");
}", 2300),
            ("saad.aziz@example.com", 7300),
            ("A very long line that goes on and on and on and on and on and on and on and on and on and on and on and on and on", 90000),
            ("seventh, not drawn", 99000),
        ]
        .into_iter()
        .take(n)
        .enumerate()
        .map(|(i, (text, secs))| crate::clipboard::Clip { text: text.into(), at: ago(secs), pinned: i == 1, image: None })
        .collect::<Vec<_>>()
        .into_iter()
        .enumerate()
        .map(|(i, mut clip)| {
            // The third entry is a picture: a blue to orange gradient, 16:10.
            if i == 2 {
                let dib = crate::clip_image::test_dib(320, 200, 32, false, |x, y| [(255 - x * 255 / 319) as u8, (y * 120 / 199) as u8, (x * 255 / 319) as u8]);
                clip.image = crate::clip_image::from_dib(&dib);
                clip.text.clear();
            }
            clip
        })
        .collect()
    }

    /// The open notch on the clipboard page, settled, with the pointer on `hover`.
    pub fn render_clipboard(scale: f32, clips: usize, hover: Option<crate::dashboard::Target>) -> (u32, u32, Vec<u8>) {
        let mut island = island(Style::Notch, true);
        island.page = crate::dashboard::Page::Clipboard;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let clock = Clock::fixed("12:44");
        let mut motion = settled(true, "12:44");
        motion.set_page(crate::dashboard::Page::Clipboard);
        motion.bubbles.aim(hover, None);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        let list = sample_clips(clips);
        shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &list, live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 })
    }

    /// The Alerts page with `n` sample notifications, and the Snooze button lit when `snoozed`.
    pub fn render_alerts(scale: f32, n: usize, snoozed: bool) -> (u32, u32, Vec<u8>) {
        use crate::{history, notifications::Notice};
        history::clear();
        history::set_query("");
        let apps = [("Mail", "Invoice from Northwind", "Due on Friday, 4,210.00"), ("Slack", "Sana", "Are you free for a quick call at 3?"), ("Calendar", "Design review", "Starts in 10 minutes in Room 4"), ("Messages", "Mum", "Dinner on Sunday?"), ("GitHub", "Build passed", "main is green again after the last merge"), ("Photos", "A memory from 2019", "Open it to look back")];
        let now = std::time::Instant::now();
        for (id, (app, title, body)) in apps.iter().take(n).enumerate() {
            history::record(Notice { app: (*app).into(), title: (*title).into(), body: (*body).into(), id: id as u32, aumid: String::new() }, now);
        }
        crate::quiet::publish_for_preview(snoozed);
        let mut island = island(Style::Notch, true);
        island.page = crate::dashboard::Page::Alerts;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let clock = Clock::fixed("12:44");
        let mut motion = settled(true, "12:44");
        motion.set_page(crate::dashboard::Page::Alerts);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        let shot = shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 });
        history::clear();
        crate::quiet::publish_for_preview(false);
        shot
    }

    /// The Chats page with sample chats; `typing` puts the caret in the message field.
    pub fn render_chats(scale: f32, empty: bool, typing: bool) -> (u32, u32, Vec<u8>) {
        use crate::chats::sample_chat;
        let long = "A tab stop in the island is just a page you can reach from the strip along the top. Each one is a slide that comes in from the right, and the strip shows a small icon for all of them and the name only for the one that is open, so seven fit.";
        let chats = if empty {
            vec![sample_chat("New chat", false, false, &[])]
        } else {
            vec![
                sample_chat("How do I undo a rebase", true, false, &[(true, "How do I undo a rebase?"), (false, "Find the commit you want in `git reflog`, then run `git reset --hard <that commit>`."), (true, "What does a tab stop do in the island?"), (false, long)]),
                sample_chat("Regex for dates", false, true, &[(true, "A regex for 2026-12-11?")]),
                sample_chat("Plan for Friday", false, false, &[(true, "Plan Friday")]),
            ]
        };
        render_chats_with(scale, chats, typing)
    }

    /// The Chats page with a chat that has code in its answer, and the Copy code button on the status line.
    pub fn render_chats_code(scale: f32) -> (u32, u32, Vec<u8>) {
        use crate::chats::sample_chat;
        let answer = "Use a regex like this:\n```\n\\d{4}-\\d{2}-\\d{2}\n```\nIt matches 2026-12-11.";
        render_chats_with(scale, vec![sample_chat("Regex for dates", false, false, &[(true, "A regex for 2026-12-11?"), (false, answer)])], false)
    }

    fn render_chats_with(scale: f32, chats: Vec<crate::chats::Chat>, typing: bool) -> (u32, u32, Vec<u8>) {
        crate::chats::fill_for_preview(chats, 0);
        let mut island = island(Style::Notch, true);
        island.page = crate::dashboard::Page::Chats;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let clock = Clock::fixed("12:44");
        let mut motion = settled(true, "12:44");
        motion.set_page(crate::dashboard::Page::Chats);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        crate::window::preview_chat(typing);
        let edit = crate::settings::TextEdit::new("");
        let shot = shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: typing.then_some(&edit), time: 0.3 });
        crate::window::preview_chat(false);
        crate::chats::reset_for_tests();
        shot
    }

    /// The clipboard page with a search typed in: only the copies that match are listed.
    pub fn render_clipboard_search(scale: f32, query: &str) -> (u32, u32, Vec<u8>) {
        let mut island = island(Style::Notch, true);
        island.page = crate::dashboard::Page::Clipboard;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let clock = Clock::fixed("12:44");
        let mut motion = settled(true, "12:44");
        motion.set_page(crate::dashboard::Page::Clipboard);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        crate::clipboard::set_query(query);
        crate::window::preview_search(true);
        let list: Vec<_> = sample_clips(7).into_iter().filter(|c| c.title().to_lowercase().contains(&query.to_lowercase())).collect();
        let edit = crate::settings::TextEdit::new(query);
        let shot = shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &list, live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: Some(&edit), time: 0.3 });
        crate::clipboard::set_query("");
        crate::window::preview_search(false);
        shot
    }

    /// The dashboard with the search row: `query` typed into it, pinned apps beside it.
    pub fn render_launcher(scale: f32, query: &str, typing: bool, pins: usize, tweak: impl FnOnce(&mut Motion)) -> (u32, u32, Vec<u8>) {
        use crate::launcher::{catalog::{Entry, Kind}, state, store};
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        }
        let apps = [
            ("File Explorer", "C:\\Windows\\explorer.exe"),
            ("Notepad", "C:\\Windows\\notepad.exe"),
            ("Calculator", "C:\\Windows\\System32\\calc.exe"),
            ("Paint", "C:\\Windows\\System32\\mspaint.exe"),
            ("Command Prompt", "C:\\Windows\\System32\\cmd.exe"),
            ("Task Manager", "C:\\Windows\\System32\\Taskmgr.exe"),
        ];
        let mut entries: Vec<Entry> = apps.iter().map(|(n, t)| Entry { name: (*n).into(), target: (*t).into(), kind: Kind::App }).collect();
        entries.push(Entry { name: "Notes for the quarter.docx".into(), target: "S:\\Documents\\Work\\Notes for the quarter.docx".into(), kind: Kind::File });
        state::set_entries(entries);
        for (_, t) in apps.iter().take(pins) {
            store::pin(t);
        }
        state::set_query(query);
        crate::window::preview_launch(typing);
        let island = island(Style::Notch, true);
        let clock = Clock::fixed("12:44");
        let mut motion = settled(true, "12:44");
        motion.on_pins(0);
        motion.on_pins(pins);
        for s in motion.pin_pop.iter_mut() {
            s.snap();
        }
        tweak(&mut motion);
        let edit = crate::settings::TextEdit::new(query);
        let shot = shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: typing.then_some(&edit), time: 0.3 });
        state::set_query("");
        crate::window::preview_launch(false);
        for (_, t) in apps.iter().take(pins) {
            store::unpin(t);
        }
        shot
    }

    /// The Agents page with sample usage.
    pub fn render_agents(scale: f32, empty: bool, at: f32) -> (u32, u32, Vec<u8>) {
        use crate::agents::{Provider, Row, State, Snapshot, Totals, Usage};
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let totals = |tokens: u64, cost: f64| Totals { output: tokens, messages: 10, cost, ..Default::default() };
        let usage = |a: u64, b: u64, c: u64, active: bool, days: [u64; 7]| Usage { last_5h: totals(a, 0.0), today: totals(b, 0.0), week: totals(c, 4.5), days, last_at_ms: Some(if active { now - 30_000 } else { now - 86_400_000 }) };
        let snap = Snapshot {
            at_ms: now,
            rows: vec![
                Row { provider: Provider::ClaudeCode, state: State::Ready, limits: Some(Ok(crate::claude_usage::Limits { five_hour: Some(crate::claude_usage::Window { used: 64.0, resets_at_ms: Some(now + 2 * 3_600_000 + 600_000) }), week: Some(crate::claude_usage::Window { used: 27.0, resets_at_ms: Some(now + 3 * 86_400_000 + 5 * 3_600_000) }), at_ms: now - 12 * 60_000 })), usage: usage(5_100_000, 6_900_000, 41_000_000, true, [8_900_000, 5_000_000, 360_000, 17_700_000, 19_300_000, 16_300_000, 6_900_000]) },
                Row { provider: Provider::OpenCode, state: State::Ready, limits: None, usage: usage(0, 0, 820_000, false, [0, 300_000, 0, 520_000, 0, 0, 0]) },
                Row { provider: Provider::Codex, state: State::Missing, limits: None, usage: Usage::default() },
                Row { provider: Provider::Antigravity, state: State::Unsupported, limits: None, usage: Usage::default() },
            ],
        };
        let mut island = island(Style::Notch, true);
        island.page = crate::dashboard::Page::Agents;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let clock = Clock::fixed("12:44");
        let mut motion = settled(true, "12:44");
        motion.set_page(crate::dashboard::Page::Agents);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        motion.agent.value = at;
        motion.agent.target = at;
        let scene = Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: None, sensors: &[], agents: if empty { None } else { Some(&snap) }, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 };
        shoot(scale, &scene)
    }

    /// Halfway between the dashboard and the clipboard page while the body dips under its resting height.
    pub fn render_slide_dip(scale: f32, dip: f32, corner: f32) -> (u32, u32, Vec<u8>) {
        let look = crate::island::Appearance { corner, ..Default::default() };
        let mut island = crate::island::Island::with_look(Style::Notch, look);
        island.hovered = true;
        island.page = crate::dashboard::Page::Clipboard;
        island.retarget();
        island.w.snap();
        island.h.snap();
        island.h.value -= dip;
        let clock = Clock::fixed("12:44");
        let mut motion = settled(true, "12:44");
        motion.set_page(crate::dashboard::Page::Clipboard);
        motion.page.value = crate::dashboard::Page::Clipboard.index() as f32 - 0.07;
        let list = sample_clips(5);
        let (w, h) = size(scale);
        let mut gfx = Gfx::new(None, w, h, scale).expect("gfx");
        gfx.set_look(Look { corner, ..Look::default() });
        gfx.render(&Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &list, live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 }, scale).expect("render");
        (w, h, gfx.snapshot(w, h).expect("snapshot"))
    }

    /// The closed notch while an AI tool works, in that tool's colour.
    pub fn render_agent_waves(scale: f32, provider: crate::agents::Provider, time: f32, style: Style) -> (u32, u32, Vec<u8>) {
        let mut island = Island::with_look(style, crate::island::Appearance::default());
        island.agent_color = provider.color();
        island.agent_room = true;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let (clock, mut motion) = (Clock::fixed("12:44"), settled(false, "12:44"));
        motion.set_working(true);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        let (w, h) = size(scale);
        let gfx = Gfx::new(None, w, h, scale).expect("gfx");
        gfx.render(&Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(false), motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time }, scale).expect("render");
        (w, h, gfx.snapshot(w, h).expect("snapshot"))
    }

    /// The notch with a chosen look: closed or open, at `scale`.
    pub fn render_look(open: bool, scale: f32, appearance: crate::island::Appearance) -> (u32, u32, Vec<u8>) {
        let mut island = Island::with_look(Style::Notch, appearance);
        island.hovered = open;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let (clock, motion) = (Clock::fixed("12:44"), settled(open, "12:44"));
        let (w, h) = size(scale);
        let mut gfx = Gfx::new(None, w, h, scale).expect("gfx");
        gfx.set_look(Look { corner: appearance.corner, ..Look::default() });
        gfx.render(&Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 }, scale).expect("render");
        (w, h, gfx.snapshot(w, h).expect("snapshot"))
    }

    /// The Files page with parked items, empty, or with a drag over it.
    pub fn render_files(scale: f32, parked: bool, dropping: bool) -> (u32, u32, Vec<u8>) {
        let shelf: Vec<std::path::PathBuf> = if parked { ["C:/Users/me/Documents/Quarterly report.pdf", "C:/Users/me/Pictures/Holiday", "C:/Projects/Lumi/Cargo.toml", "C:/Users/me/Documents/Guild Wars 2", "C:/Users/me/Downloads/setup.exe"].map(std::path::PathBuf::from).to_vec() } else { vec![] };
        let mut island = island(Style::Notch, true);
        island.page = crate::dashboard::Page::Files;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let clock = Clock::fixed("12:44");
        let mut motion = settled(true, "12:44");
        motion.set_page(crate::dashboard::Page::Files);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &shelf, dropping, typing: None, time: 0.3 })
    }

    /// The note being edited with the roundest corners the settings allow.
    pub fn render_note_round(scale: f32) -> (u32, u32, Vec<u8>) {
        let mut edit = crate::settings::TextEdit::new("");
        edit.insert('H');
        let look = crate::island::Appearance { corner: 1.5, ..Default::default() };
        let mut island = crate::island::Island::with_look(Style::Notch, look);
        island.hovered = true;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let (clock, motion) = (Clock::fixed("12:44"), settled(true, "12:44"));
        let (w, h) = size(scale);
        let mut gfx = Gfx::new(None, w, h, scale).expect("gfx");
        gfx.set_look(Look { corner: 1.5, ..Look::default() });
        gfx.render(&Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: Some(&edit), time: 0.3 }, scale).expect("render");
        (w, h, gfx.snapshot(w, h).expect("snapshot"))
    }

    /// The dashboard with the note row: empty, filled, or being edited.
    pub fn render_note(scale: f32, text: &str, typing: bool) -> (u32, u32, Vec<u8>) {
        let notes: Vec<String> = Some(text).filter(|t| !t.is_empty()).map(String::from).into_iter().collect();
        let mut edit = crate::settings::TextEdit::new("");
        for c in text.chars() {
            edit.insert(c);
        }
        let mut island = island_with(Style::Notch, true, None);
        island.retarget();
        island.w.snap();
        island.h.snap();
        let (clock, motion) = (Clock::fixed("12:44"), settled(true, "12:44"));
        shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &notes, shelf: &[], dropping: false, typing: if typing { Some(&edit) } else { None }, time: 0.3 })
    }

    /// The Calendar page with sample events (or none).
    pub fn render_calendar(scale: f32, link: bool) -> (u32, u32, Vec<u8>) {
        use crate::calendar::{Snapshot, Status};
        use crate::ics::{Event, Moment};
        let ev = |day: u32, h: u32, m: u32, mins: i64, all: bool, title: &str| {
            let start = Moment::new(2026, 12, day, h, m);
            Event { start, end: if all { start.add_days(1) } else { start.add_minutes(mins) }, all_day: all, title: title.into(), location: String::new() }
        };
        let snap = Snapshot {
            status: if link { Status::Ready } else { Status::NoLink },
            events: if link { vec![ev(8, 10, 0, 60, false, "Design review"), ev(8, 14, 30, 30, false, "1:1 with Sana"), ev(9, 0, 0, 0, true, "Release freeze"), ev(9, 11, 0, 45, false, "Standup with the whole platform team"), ev(11, 9, 0, 60, false, "Dentist")] } else { vec![] },
        };
        let mut island = island(Style::Notch, true);
        island.page = crate::dashboard::Page::Calendar;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let clock = Clock::fixed("12:44");
        let mut motion = settled(true, "12:44");
        motion.set_page(crate::dashboard::Page::Calendar);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: Some(&snap), notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 })
    }

    /// The pages part-way through sliding: `t` is 0 for the dashboard, 1 for the clipboard.
    pub fn render_slide(scale: f32, t: f32) -> (u32, u32, Vec<u8>) {
        let mut island = island(Style::Notch, true);
        island.page = crate::dashboard::Page::Clipboard;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let clock = Clock::fixed("12:44");
        let mut motion = settled(true, "12:44");
        // `t` runs from Home (0) to the clipboard page.
        let t = t * crate::dashboard::Page::Clipboard.index() as f32;
        motion.page.value = t;
        motion.page.target = t;
        let list = sample_clips(5);
        shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &list, live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 })
    }

    /// The settings window with `hover` under the pointer, as BGRA at `scale`.
    pub fn render_settings(scale: f32, hover: Option<crate::settings::ui::Control>) -> (u32, u32, Vec<u8>) {
        render_settings_tab(scale, hover, crate::settings::ui::Tab::Look, 0)
    }

    /// A tab of the settings window, in colour theme `theme`.
    pub fn render_settings_tab(scale: f32, hover: Option<crate::settings::ui::Control>, tab: crate::settings::ui::Tab, theme: u16) -> (u32, u32, Vec<u8>) {
        render_settings_with(scale, hover, tab, crate::settings::Settings { music: false, fahrenheit: true, theme, ..Default::default() })
    }

    /// The settings window on `tab` with exactly these settings.
    pub fn render_settings_with(scale: f32, hover: Option<crate::settings::ui::Control>, tab: crate::settings::ui::Tab, settings: crate::settings::Settings) -> (u32, u32, Vec<u8>) {
        use crate::settings::ui::{Layout, Motion, View};
        let layout = Layout::for_tab(tab);
        let theme = settings.theme;
        let mut view = View { tab, settings, saved: crate::settings::Settings::default(), startup: true, city: Some("Paris".into()), hover, pressed: None, edit: None, caret_on: true };
        let mut motion = Motion::new(&view);
        motion.aim(&view);
        for _ in 0..240 {
            motion.step(1.0 / 120.0);
        }
        view.hover = hover;
        let (w, h) = crate::settings::ui::frame(&layout, scale);
        let mut gfx = Gfx::new(None, w, h, scale).expect("gfx");
        gfx.set_look(crate::theme::look(theme, view.settings.hue));
        let mut island = Island::preview(view.settings.style, view.settings.appearance());
        island.retarget();
        island.w.snap();
        island.h.snap();
        let (clock, closed, report, shown_media, numbers) = (Clock::fixed("12:44"), settled(false, "12:44"), weather(), media(true), stats());
        let preview = Preview { island: &island, clock: &clock, report: &report, media: &shown_media, motion: &closed, stats: &numbers, time: 0.4 };
        crate::settings::with_draft(settings, || gfx.render_settings(&SettingsScene { layout: &layout, view: &view, motion: &motion, preview: Some(preview) }, scale)).expect("render");
        (w, h, gfx.snapshot(w, h).expect("snapshot"))
    }

    /// A list taller than the window, scrolled by `scroll` DIPs.
    pub fn render_picker_scrolled(scale: f32, scroll: f32) -> (u32, u32, Vec<u8>) {
        use crate::picker::{Item, Mark, Scene as PickerScene, SHADOW, W};
        let items: Vec<Item> = (1..=24).map(|i| Item::new(format!("App number {i}"), if i % 5 == 0 { Mark::Check } else { Mark::None }, true)).collect();
        let height = 280.0;
        let (w, h) = (((W + 2.0 * SHADOW) * scale) as u32, ((height + 2.0 * SHADOW) * scale) as u32);
        let gfx = Gfx::new(None, w, h, scale).expect("gfx");
        gfx.render_picker(&PickerScene { title: "Hide behind these apps", items: &items, hover: Some(3), visible: height, scroll, open: 1.0 }, scale).expect("render");
        (w, h, gfx.snapshot(w, h).expect("snapshot"))
    }

    /// The list of choices (the apps to hide behind), with one row under the pointer.
    pub fn render_picker(scale: f32, hover: Option<usize>) -> (u32, u32, Vec<u8>) {
        use crate::picker::{Item, Mark, Scene as PickerScene, SHADOW, W, rows};
        let items = vec![
            Item::new("Bitchord", Mark::None, true),
            Item::new("Chrome", Mark::Check, true),
            Item::new("Discord", Mark::None, true),
            Item::new("Windowsterminal", Mark::None, true),
            Item::rule(),
            Item::new("Add a folder…", Mark::Plus, true),
        ];
        let height = rows(&items).1;
        let (w, h) = (((W + 2.0 * SHADOW) * scale) as u32, ((height + 2.0 * SHADOW) * scale) as u32);
        let gfx = Gfx::new(None, w, h, scale).expect("gfx");
        gfx.render_picker(&PickerScene { title: "Hide behind these apps", items: &items, hover, visible: height, scroll: 0.0, open: 1.0 }, scale).expect("render");
        (w, h, gfx.snapshot(w, h).expect("snapshot"))
    }

    /// A screen of the installer.
    pub fn render_setup(scale: f32, model: &crate::installer::Model, hover: Option<crate::installer::Btn>) -> (u32, u32, Vec<u8>) {
        use crate::installer::{H, SHADOW, W};
        let (w, h) = (((W + 2.0 * SHADOW) * scale) as u32, ((H + 2.0 * SHADOW) * scale) as u32);
        let gfx = Gfx::new(None, w, h, scale).expect("gfx");
        gfx.render_setup(&SetupScene { model, hover, pressed: None, time: 1.3, close_level: if hover == Some(crate::installer::Btn::Close) { 1.0 } else { 0.0 } }, scale).expect("render");
        (w, h, gfx.snapshot(w, h).expect("snapshot"))
    }

    /// The settings window with the city being typed.
    pub fn render_settings_city(scale: f32) -> (u32, u32, Vec<u8>) {
        use crate::settings::ui::{Layout, Motion, View};
        let layout = Layout::for_tab(crate::settings::ui::Tab::Widgets);
        let mut edit = crate::settings::TextEdit::new("Islamabad");
        edit.insert('L');
        edit.insert('i');
        let view = View { tab: crate::settings::ui::Tab::Widgets, settings: crate::settings::Settings::default(), saved: crate::settings::Settings::default(), startup: false, city: Some("Paris".into()), hover: Some(crate::settings::ui::Control::CitySave), pressed: None, edit: Some(edit), caret_on: true };
        let mut motion = Motion::new(&view);
        motion.aim(&view);
        for _ in 0..240 {
            motion.step(1.0 / 120.0);
        }
        let (w, h) = crate::settings::ui::frame(&layout, scale);
        let gfx = Gfx::new(None, w, h, scale).expect("gfx");
        let mut island = Island::preview(view.settings.style, view.settings.appearance());
        island.retarget();
        island.w.snap();
        island.h.snap();
        let (clock, closed, report, shown_media, numbers) = (Clock::fixed("12:44"), settled(false, "12:44"), weather(), media(true), stats());
        let preview = Preview { island: &island, clock: &clock, report: &report, media: &shown_media, motion: &closed, stats: &numbers, time: 0.4 };
        gfx.render_settings(&SettingsScene { layout: &layout, view: &view, motion: &motion, preview: Some(preview) }, scale).expect("render");
        (w, h, gfx.snapshot(w, h).expect("snapshot"))
    }

    /// The closed notch with the given sensors in use.
    pub fn render_sensors(scale: f32, sensors: &[crate::privacy::Sensor], playing: bool) -> (u32, u32, Vec<u8>) {
        let mut island = island(Style::Notch, false);
        island.sensors = sensors.len();
        island.retarget();
        island.w.snap();
        island.h.snap();
        let clock = Clock::fixed("12:44");
        let mut motion = settled(false, "12:44");
        motion.set_music(playing);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: None, sensors, agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 })
    }

    /// The closed notch showing a live activity.
    /// A download chip with its put-away arrow, or (`restore`) the plain notch with the button that brings it back.
    pub fn render_download_button(scale: f32, restore: bool) -> (u32, u32, Vec<u8>) {
        let kind = crate::live::Kind::Download { name: "Windows11_Client_x64_en-us.iso".into(), bytes: 3_100_000_000, total: Some(8_000_000_000), speed: 25_000_000.0, count: 1, paused: false, idle: 0, path: String::new() };
        let mut island = island(Style::Notch, false);
        if restore {
            island.restore = true;
            island.restore_fraction = Some(0.4);
        } else {
            island.live = Some(kind.size(island.closed_size()));
            island.live_park = true;
        }
        island.retarget();
        island.w.snap();
        island.h.snap();
        let clock = Clock::fixed("12:44");
        let mut motion = settled(false, "12:44");
        motion.set_live(!restore);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(false), motion: &motion, clips: &[], live: if restore { None } else { Some(&kind) }, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 })
    }

    /// A live chip while `count` activities are going on, with the pointer on an arrow (`hot` -1, 0 or 1).
    pub fn render_live_multi(scale: f32, kind: &crate::live::Kind, count: usize, hot: i8) -> (u32, u32, Vec<u8>) {
        let mut island = island(Style::Notch, false);
        let (w, h) = kind.size(island.closed_size());
        island.live = Some((w, h));
        island.live_count = count;
        island.arrow_hot = hot;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let clock = Clock::fixed("12:44");
        let mut motion = settled(false, "12:44");
        motion.set_live(true);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: Some(kind), sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 })
    }

    /// The notification chip with its list open under it: `leave` is how far the second row has slid away, `hot` the button lit.
    pub fn render_notice_list(scale: f32, leave: f32, hot: i8) -> (u32, u32, Vec<u8>) {
        render_notices(scale, leave, hot, 1.0)
    }

    /// The chip with the little island of the count under it (`open` 0), or with its list open (1).
    pub fn render_notices(scale: f32, leave: f32, hot: i8, open: f32) -> (u32, u32, Vec<u8>) {
        use crate::notifications::Notice;
        let notice = |id: u32, app: &str, title: &str, body: &str| Notice { app: app.into(), title: title.into(), body: body.into(), id, aumid: String::new() };
        let kind = crate::live::Kind::Notice(notice(1, "Messages", "Sana", "Are you free for a quick call at 3 this afternoon?"));
        let mut island = island(Style::Notch, false);
        island.live = Some(kind.size(island.closed_size()));
        island.live_count = 1;
        island.live_notice = true;
        island.notice_list = open;
        island.notice_others = 9;
        island.notice_waiting = 6;
        island.arrow_hot = hot;
        island.notice_rows = vec![
            crate::stack::Row { notice: notice(2, "Mail", "Invoice 4021", "Your invoice for December is ready"), leave: 0.0, enter: 1.0 },
            crate::stack::Row { notice: notice(3, "Calendar", "Standup in 5 minutes", ""), leave, enter: 1.0 },
            crate::stack::Row { notice: notice(4, "GodotHub", "Update available", "Version 1.4 is ready to install"), leave: 0.0, enter: 0.5 },
        ];
        island.retarget();
        island.w.snap();
        island.h.snap();
        let clock = Clock::fixed("12:44");
        let mut motion = settled(false, "12:44");
        motion.set_live(true);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: Some(&kind), sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 })
    }

    pub fn render_live(style: Style, scale: f32, kind: &crate::live::Kind) -> (u32, u32, Vec<u8>) {
        let mut island = island(style, false);
        island.live = Some(kind.size(island.closed_size()));
        island.live_downloads = usize::from(matches!(kind, crate::live::Kind::Download { .. }));
        island.retarget();
        island.w.snap();
        island.h.snap();
        let clock = Clock::fixed("12:44");
        let mut motion = settled(false, "12:44");
        motion.set_live(true);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: Some(kind), sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 })
    }

    /// A notification chip with the glow of its arrival at `pulse` (0 to 1).
    pub fn render_pulse(scale: f32, pulse: f32) -> (u32, u32, Vec<u8>) {
        let notice = crate::notifications::Notice { app: "Messages".into(), title: "Sana".into(), body: "Are you free for a quick call at 3 this afternoon?".into(), id: 1, aumid: String::new() };
        let kind = crate::live::Kind::Notice(notice);
        let mut island = island(Style::Notch, false);
        island.live = Some(kind.size(island.closed_size()));
        (island.live_notice, island.live_count, island.pulse, island.pulse_t) = (true, 1, pulse, 0.6);
        island.retarget();
        island.w.snap();
        island.h.snap();
        let clock = Clock::fixed("12:44");
        let mut motion = settled(false, "12:44");
        motion.set_live(true);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: Some(&kind), sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 })
    }

    /// A notification with a one-time code in it: the copy button beside the chip, `copied` once it has been used.
    pub fn render_code(scale: f32, copied: bool, hot: i8) -> (u32, u32, Vec<u8>) {
        let notice = crate::notifications::Notice { app: "Google".into(), title: "Verification code".into(), body: "482913 is your code".into(), id: 1, aumid: String::new() };
        let kind = crate::live::Kind::Notice(notice);
        let mut island = island(Style::Notch, false);
        island.live = Some(kind.size(island.closed_size()));
        (island.live_notice, island.notice_code, island.code_copied, island.arrow_hot) = (true, true, copied, hot);
        island.live_count = 1;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let clock = Clock::fixed("12:44");
        let mut motion = settled(false, "12:44");
        motion.set_live(true);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        shoot(scale, &Scene { island: &island, clock: &clock, report: &weather(), stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: Some(&kind), sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 })
    }

    /// The collapsed notch while music plays.
    pub fn render_music(style: Style, scale: f32, report: &Report) -> (u32, u32, Vec<u8>) {
        let island = island(style, false);
        let clock = Clock::fixed("12:44");
        let mut motion = settled(false, "12:44");
        motion.set_music(true);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        shoot(scale, &Scene { island: &island, clock: &clock, report, stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.3 })
    }

    /// A digit part-way through its hop in the open notch.
    pub fn render_hop(scale: f32, report: &Report) -> (u32, u32, Vec<u8>) {
        let island = island(Style::Notch, true);
        let mut motion = settled(true, "12:43");
        let clock = Clock::fixed("12:44");
        motion.on_time(&clock.time);
        for _ in 0..5 {
            motion.step(1.0 / 120.0);
        }
        shoot(scale, &Scene { island: &island, clock: &clock, report, stats: &stats(), media: &media(true), motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: 0.4 })
    }

    /// Every face at the size of the real notch, for looking at: `LUMI_PREVIEW_DIR=... cargo test write_faces -- --ignored`.
    #[test]
    #[ignore = "writes pictures"]
    fn write_faces() {
        let Some(dir) = std::env::var_os("LUMI_PREVIEW_DIR") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        for e in crate::mascot::Expression::ALL {
            crate::mascot::force(Some(e));
            let (w, h, data) = render_look(false, 4.0, crate::island::Appearance { notch: (180.0, 45.0), ..Default::default() });
            let (x0, cw, ch) = ((w as usize / 2).saturating_sub(400), 800usize.min(w as usize), 200usize.min(h as usize));
            let mut out = Vec::with_capacity(cw * ch * 4);
            for row in 0..ch {
                let start = (row * w as usize + x0) * 4;
                out.extend_from_slice(&data[start..start + cw * 4]);
            }
            let _ = std::fs::write(dir.join(format!("face_{:02}_{}_{cw}x{ch}.bgra", crate::mascot::Expression::ALL.iter().position(|x| *x == e).unwrap(), e.label())), out);
        }
        crate::mascot::force(None);
    }

    #[test]
    #[ignore]
    fn live_music() {
        let Some(dir) = std::env::var_os("LUMI_PREVIEW_DIR") else {
            return;
        };
        crate::media::start(HWND::default());
        std::thread::sleep(std::time::Duration::from_millis(2500));
        let live = crate::media::current();
        println!("active={} title={:?} art={:?}", live.active, live.title, live.art.as_ref().map(|a| a.size));
        let (w, h, pixels) = render_with(Style::Notch, true, 2.0, "12:44", &weather(), &live);
        std::fs::write(std::path::PathBuf::from(dir).join(format!("live_{w}x{h}.bgra")), pixels).unwrap();
    }

    /// How long one open-notch frame takes: `cargo test frame_cost -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn frame_cost() {
        let scale = 1.0;
        let (w, h) = size(scale);
        let gfx = Gfx::new(None, w, h, scale).expect("gfx");
        let (island, clock, motion) = (island(Style::Notch, true), Clock::fixed("12:44"), settled(true, "12:44"));
        let (report, media, stats) = (weather(), media(true), stats());
        let started = std::time::Instant::now();
        for i in 0..200 {
            let scene = Scene { island: &island, clock: &clock, report: &report, stats: &stats, media: &media, motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: i as f32 / 30.0 };
            gfx.render(&scene, scale).unwrap();
        }
        println!("open frame: {:.2} ms each", started.elapsed().as_secs_f64() * 1000.0 / 200.0);
    }

    /// What one collapsed frame costs while music plays (bars moving at 30 fps):
    /// `cargo test collapsed_cost -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn collapsed_cost() {
        let scale = 1.0;
        let (w, h) = size(scale);
        let gfx = Gfx::new(None, w, h, scale).expect("gfx");
        let (island, clock) = (island(Style::Notch, false), Clock::fixed("12:44"));
        let mut motion = settled(false, "12:44");
        motion.set_music(true);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        let (report, media, stats) = (weather(), media(true), stats());
        let started = std::time::Instant::now();
        for i in 0..200 {
            let scene = Scene { island: &island, clock: &clock, report: &report, stats: &stats, media: &media, motion: &motion, clips: &[], live: None, sensors: &[], agents: None, calendar: None, notes: &[], shelf: &[], dropping: false, typing: None, time: i as f32 / 30.0 % 1.6 };
            gfx.render(&scene, scale).unwrap();
        }
        println!("collapsed frame: {:.2} ms each", started.elapsed().as_secs_f64() * 1000.0 / 200.0);
    }

    /// `LUMI_PREVIEW_DIR=<dir> cargo test preview -- --ignored` writes raw BGRA files to look at.
    #[test]
    #[ignore]
    fn write_previews() {
        let Some(dir) = std::env::var_os("LUMI_PREVIEW_DIR") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let ready = weather();
        let mut shots = vec![
            ("idle", render_state(Style::Notch, false, 3.0, "12:44", &ready)),
            ("idle_1x", render_state(Style::Notch, false, 1.0, "12:44", &ready)),
            ("open", render_state(Style::Notch, true, 2.0, "12:44", &ready)),
            ("open_1x", render_state(Style::Notch, true, 1.0, "12:44", &ready)),
            ("open_wide", render_state(Style::Notch, true, 2.0, "12:44 PM", &ready)),
            ("glance_music", render_glance(Style::Notch, true, Some(Glance::Music), 2.0, "12:44", &ready, &media(true))),
            ("glance_sources", render_sources(2.0, &ready)),
            ("glance_clock", render_glance(Style::Notch, true, Some(Glance::Clock), 2.0, "12:44", &ready, &media(true))),
            ("glance_weather", render_glance(Style::Notch, true, Some(Glance::Weather), 2.0, "12:44", &ready, &media(true))),
            ("glance_system", render_glance(Style::Notch, true, Some(Glance::System), 2.0, "12:44", &ready, &media(true))),
            ("glance_system_1x", render_glance(Style::Notch, true, Some(Glance::System), 1.0, "12:44", &ready, &media(true))),
            ("glance_weather_nocity", render_glance(Style::Notch, true, Some(Glance::Weather), 2.0, "12:44", &Report::NoCity, &media(true))),
            ("open_nocity", render_state(Style::Notch, true, 2.0, "12:44", &Report::NoCity)),
            ("open_nomusic", render_with(Style::Notch, true, 2.0, "12:44", &ready, &media(false))),
            ("glance_clock_nomusic", render_glance(Style::Notch, true, Some(Glance::Clock), 2.0, "12:44", &ready, &media(false))),
            ("pill", render_state(Style::Pill, false, 3.0, "12:44", &ready)),
            ("pill_open", render_state(Style::Pill, true, 2.0, "12:44", &ready)),
        ];
        shots.push(("hop", render_hop(3.0, &ready)));
        {
            use crate::dashboard::{Button, Glance, Target};
            let play = Some(Target::Button(Button::PlayPause));
            shots.push(("press_play", render_pointer(2.0, play, play, 8)));
            shots.push(("hover_play", render_pointer(2.0, play, None, 240)));
            shots.push(("hover_card", render_pointer(2.0, Some(Target::Card(Glance::Clock)), None, 240)));
            shots.push(("press_player", render_pointer(2.0, Some(Target::Player), Some(Target::Player), 240)));
        }
        shots.push(("settings", render_settings(2.0, None)));
        shots.push(("picker", render_picker(2.0, Some(2))));
        shots.push(("picker_scrolled", render_picker_scrolled(2.0, 300.0)));
        {
            use crate::installer::{Btn, Job, Model, Screen};
            use crate::setup::Situation;
            let base = |s: Situation| Model::new(s, "1.0.0");
            shots.push(("setup_fresh", render_setup(2.0, &base(Situation::Fresh), Some(Btn::Install))));
            shots.push(("setup_same", render_setup(2.0, &base(Situation::Same("1.0.0".into())), None)));
            shots.push(("setup_older", render_setup(2.0, &base(Situation::Older("0.9.0".into())), Some(Btn::Update))));
            let mut working = base(Situation::Fresh);
            (working.screen, working.job, working.progress, working.label) = (Screen::Working, Job::Update, 0.62, "Downloading Lumi 1.0.1".into());
            shots.push(("setup_working", render_setup(2.0, &working, None)));
            let mut done = base(Situation::Fresh);
            (done.screen, done.job) = (Screen::Done, Job::Install);
            shots.push(("setup_done", render_setup(2.0, &done, None)));
            let mut confirm = base(Situation::Same("1.0.0".into()));
            confirm.screen = Screen::ConfirmRemove;
            shots.push(("setup_confirm", render_setup(2.0, &confirm, Some(Btn::ConfirmUninstall))));
            let mut failed = base(Situation::Fresh);
            (failed.screen, failed.message) = (Screen::Failed, "could not copy the program: access is denied".into());
            shots.push(("setup_failed", render_setup(2.0, &failed, None)));
        }
        for (name, tab, theme) in [("settings_look", crate::settings::ui::Tab::Look, 0), ("settings_look_sunset", crate::settings::ui::Tab::Look, 3), ("settings_behavior", crate::settings::ui::Tab::Behavior, 0), ("settings_popups", crate::settings::ui::Tab::Popups, 5), ("settings_widgets", crate::settings::ui::Tab::Widgets, 0), ("settings_mascot", crate::settings::ui::Tab::Mascot, 0)] {
            shots.push((name, render_settings_tab(2.0, None, tab, theme)));
        }
        shots.push(("settings_pill", render_settings_with(2.0, None, crate::settings::ui::Tab::Look, crate::settings::Settings { style: Style::Pill, ..Default::default() })));
        shots.push(("settings_pill_big", render_settings_with(2.0, None, crate::settings::ui::Tab::Look, crate::settings::Settings { style: Style::Pill, pill_w: 340, pill_h: 80, pill_margin: 40, ..Default::default() })));
        shots.push(("settings_custom", render_settings_with(2.0, None, crate::settings::ui::Tab::Look, crate::settings::Settings { theme: 8, hue: 300, accent_time: true, show_date: false, ..Default::default() })));
        shots.push(("settings_display", render_settings_with(2.0, None, crate::settings::ui::Tab::Display, crate::settings::Settings { accent_time: true, hue: 300, theme: 8, ..Default::default() })));
        shots.push(("notice_list", render_notice_list(2.0, 0.0, 11)));
        shots.push(("notice_list_leaving", render_notice_list(2.0, 0.5, 0)));
        shots.push(("notice_pill", render_notices(2.0, 0.0, 0, 0.0)));
        shots.push(("settings_city", render_settings_city(2.0)));
        shots.push(("settings_hover", render_settings(2.0, Some(crate::settings::ui::Control::Quit))));
        shots.push(("settings_hover_tab", render_settings_tab(2.0, Some(crate::settings::ui::Control::TabBehavior), crate::settings::ui::Tab::Look, 0)));
        shots.push(("settings_hover_toggle", render_settings_tab(2.0, Some(crate::settings::ui::Control::Music), crate::settings::ui::Tab::Behavior, 0)));
        shots.push(("settings_hover_close", render_settings_tab(2.0, Some(crate::settings::ui::Control::Close), crate::settings::ui::Tab::About, 0)));
        {
            use crate::live::Kind;
            shots.push(("live_volume", render_live(Style::Notch, 3.0, &Kind::Volume { level: 0.62, muted: false })));
            shots.push(("live_copied", render_live(Style::Notch, 3.0, &Kind::Copied { preview: "https://doc.rust-lang.org/std/collections/struct.HashMap.html".into() })));
            shots.push(("live_copied_short", render_live(Style::Notch, 3.0, &Kind::Copied { preview: "fn main()".into() })));
            shots.push(("live_insert_over", render_live(Style::Notch, 3.0, &Kind::Insert(true))));
            shots.push(("live_insert_mode", render_live(Style::Notch, 3.0, &Kind::Insert(false))));
            shots.push(("live_caps_on", render_live(Style::Notch, 3.0, &Kind::Caps(true))));
            shots.push(("live_caps_off", render_live(Style::Notch, 3.0, &Kind::Caps(false))));
            {
                use crate::privacy::Sensor::*;
                shots.push(("sensors_mic", render_sensors(3.0, &[Microphone], false)));
                shots.push(("sensors_all", render_sensors(3.0, &[Microphone, Camera, Location], false)));
                shots.push(("sensors_music", render_sensors(3.0, &[Camera, Location], true)));
            }
            shots.push(("live_sensor", render_live(Style::Notch, 3.0, &Kind::Sensor { sensor: crate::privacy::Sensor::Microphone, app: "chrome".into() })));
            shots.push(("live_notice", render_live(Style::Notch, 3.0, &Kind::Notice(crate::notifications::Notice { app: "Messages".into(), title: "Sana".into(), body: "Are you free for a quick call at 3 this afternoon?".into(), id: 1, aumid: String::new() }))));
            shots.push(("live_pulse_full", render_pulse(3.0, 1.0)));
            shots.push(("live_pulse_half", render_pulse(3.0, 0.5)));
            shots.push(("live_code", render_code(3.0, false, 0)));
            shots.push(("live_code_hot", render_code(3.0, false, 6)));
            shots.push(("live_code_copied", render_code(3.0, true, 0)));
            shots.push(("live_download", render_live(Style::Notch, 3.0, &Kind::Download { name: "ubuntu-24.04-desktop-amd64.iso".into(), bytes: 1_240_000_000, total: Some(5_800_000_000), speed: 8_400_000.0, count: 1, paused: false, idle: 0, path: String::new() })));
            let paused = Kind::Download { name: "ubuntu-24.04-desktop-amd64.iso".into(), bytes: 1_240_000_000, total: Some(5_800_000_000), speed: 0.0, count: 1, paused: true, idle: 0, path: String::new() };
            let mut flat = render_live(Style::Notch, 3.0, &paused);
            for _ in 0..30 {
                flat = render_live(Style::Notch, 3.0, &paused);
            }
            shots.push(("live_download_paused", flat));
            shots.push(("live_download_many", render_live(Style::Notch, 3.0, &Kind::Download { name: "setup.zip".into(), bytes: 48_000_000, total: None, speed: 2_100_000.0, count: 3, paused: false, idle: 0, path: String::new() })));
            shots.push(("live_event", render_live(Style::Notch, 3.0, &Kind::Event { title: "Design review with the team".into(), minutes: 5 })));
            shots.push(("live_rain", render_live(Style::Notch, 3.0, &Kind::Rain { what: "Rain", when: "4 PM".into() })));
            shots.push(("live_limit", render_live(Style::Notch, 3.0, &Kind::Limit { name: "5-hour limit", percent: 92 })));
            shots.push(("live_downloaded", render_live(Style::Notch, 3.0, &Kind::Downloaded { name: "Quarterly report final.pdf".into(), bytes: 2_400_000, path: String::new() })));
            shots.push(("download_park", render_download_button(3.0, false)));
            shots.push(("download_restore", render_download_button(3.0, true)));
            shots.push(("live_multi", render_live_multi(3.0, &Kind::Volume { level: 0.62, muted: false }, 3, 0)));
            shots.push(("live_multi_hot", render_live_multi(3.0, &Kind::Download { name: "setup.zip".into(), bytes: 48_000_000, total: Some(200_000_000), speed: 2_100_000.0, count: 1, paused: false, idle: 0, path: String::new() }, 2, 1)));
            shots.push(("live_muted", render_live(Style::Notch, 3.0, &Kind::Volume { level: 0.62, muted: true })));
            shots.push(("live_volume_pill", render_live(Style::Pill, 3.0, &Kind::Volume { level: 0.2, muted: false })));
        }
        shots.push(("closed", render_look(false, 3.0, crate::island::Appearance { notch: (180.0, 45.0), ..Default::default() })));
        shots.push(("open_round", render_look(true, 2.0, crate::island::Appearance { corner: 3.0, ..Default::default() })));
        shots.push(("open_480", render_look(true, 2.0, crate::island::Appearance { open_w: 480.0, ..Default::default() })));
        shots.push(("open_570", render_look(true, 2.0, crate::island::Appearance { open_w: 570.0, ..Default::default() })));
        shots.push(("closed_small", render_look(false, 3.0, crate::island::Appearance { notch: (150.0, 35.0), ..Default::default() })));
        shots.push(("nudge", render_look(false, 3.0, crate::island::Appearance { autohide: true, ..Default::default() })));
        shots.push(("slide_dip", render_slide_dip(2.0, 6.0, 1.0)));
        shots.push(("slide_dip_round", render_slide_dip(2.0, 6.0, 1.5)));
        shots.push(("agents", render_agents(2.0, false, 0.0)));
        shots.push(("agents_second", render_agents(2.0, false, 1.0)));
        shots.push(("agents_slide", render_agents(2.0, false, 0.4)));
        shots.push(("agents_loading", render_agents(2.0, true, 0.0)));
        for (name, provider) in [("agent_claude", crate::agents::Provider::ClaudeCode), ("agent_codex", crate::agents::Provider::Codex), ("agent_antigravity", crate::agents::Provider::Antigravity), ("agent_opencode", crate::agents::Provider::OpenCode)] {
            shots.push((name, render_agent_waves(3.0, provider, 0.4, Style::Notch)));
        }
        shots.push(("agent_pill", render_agent_waves(3.0, crate::agents::Provider::ClaudeCode, 0.4, Style::Pill)));
        shots.push(("update_ready", render_update_ready(2.0, &ready)));
        shots.push(("settings_about", render_settings_tab(2.0, None, crate::settings::ui::Tab::About, 0)));
        shots.push(("settings_agents", render_settings_tab(2.0, None, crate::settings::ui::Tab::Agents, 0)));
        {
            let look = crate::island::Appearance { notch: (250.0, 34.0), corner: 0.3, ..Default::default() };
            let round = crate::island::Appearance { corner: 1.5, ..Default::default() };
            shots.push(("look_round", render_look(true, 2.0, round)));
            shots.push(("look_closed", render_look(false, 3.0, look)));
            shots.push(("look_open", render_look(true, 2.0, look)));
        }
        {
            use crate::dashboard::Target;
            let on = |m: &mut Motion| {
                m.search.value = 1.0;
                m.search.target = 1.0;
                m.focus.value = 1.0;
                m.focus.target = 1.0;
            };
            shots.push(("launcher_idle", render_launcher(2.0, "", false, 3, |_| {})));
            shots.push(("launcher_typing", render_launcher(2.0, "", true, 3, |m| {
                m.focus.value = 1.0;
                m.focus.target = 1.0;
            })));
            shots.push(("launcher_results", render_launcher(2.0, "no", true, 3, on)));
            shots.push(("launcher_nomatch", render_launcher(2.0, "zzz", true, 0, on)));
            shots.push(("launcher_arriving", render_launcher(2.0, "no", true, 3, |m| {
                m.search.value = 0.45;
                m.search.target = 1.0;
                m.focus.value = 0.6;
                m.focus.target = 1.0;
            })));
            shots.push(("launcher_gliding", render_launcher(2.0, "no", true, 3, |m| {
                on(m);
                m.launch_sel.value = 1.4;
                m.launch_sel.target = 2.0;
            })));
            shots.push(("launcher_pin_pop", render_launcher(2.0, "", false, 3, |m| {
                m.pin_pop[2].value = 0.45;
                m.pin_pop[2].target = 1.0;
                m.pin_kick[0].value = 0.14;
            })));
            shots.push(("launcher_hover_pin", render_launcher(2.0, "", false, 3, |m| {
                m.bubbles.aim(Some(Target::Pinned(1)), None);
                for _ in 0..240 {
                    m.step(1.0 / 120.0);
                }
            })));
            shots.push(("launcher_hover_field", render_launcher(2.0, "", false, 3, |m| {
                m.bubbles.aim(Some(Target::LaunchField), None);
                for _ in 0..240 {
                    m.step(1.0 / 120.0);
                }
            })));
        }
        shots.push(("alerts", render_alerts(2.0, 6, false)));
        shots.push(("chats", render_chats(2.0, false, false)));
        shots.push(("chats_typing", render_chats(2.0, false, true)));
        shots.push(("chats_empty", render_chats(2.0, true, false)));
        shots.push(("chats_code", render_chats_code(2.0)));
        crate::dashboard::set_chat_extra(120.0);
        shots.push(("chats_tall", render_chats(2.0, false, true)));
        crate::dashboard::set_chat_extra(0.0);
        shots.push(("alerts_snoozed", render_alerts(2.0, 3, true)));
        shots.push(("alerts_empty", render_alerts(2.0, 0, false)));
        shots.push(("live_summary", render_live(Style::Notch, 3.0, &crate::live::Kind::Summary { count: 12 })));
        shots.push(("files", render_files(2.0, true, false)));
        shots.push(("files_empty", render_files(2.0, false, true)));
        crate::phone::RUNNING.store(true, std::sync::atomic::Ordering::SeqCst);
        shots.push(("files_zones", render_files(2.0, true, true)));
        crate::phone::RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
        shots.push(("note_empty", render_note(2.0, "", false)));
        shots.push(("note", render_note(2.0, "Renew the car insurance before Friday", false)));
        shots.push(("note_typing", render_note(2.0, "Call the bank about the card", true)));
        shots.push(("note_round", render_note_round(2.0)));
        shots.push(("calendar", render_calendar(2.0, true)));
        shots.push(("calendar_empty", render_calendar(2.0, false)));
        shots.push(("slide_40", render_slide(2.0, 0.4)));
        shots.push(("slide_75", render_slide(2.0, 0.75)));
        shots.push(("clipboard", render_clipboard(2.0, 7, None)));
        shots.push(("clipboard_1x", render_clipboard(1.0, 7, None)));
        shots.push(("clipboard_hover", render_clipboard(2.0, 7, Some(crate::dashboard::Target::ClipRow(1)))));
        shots.push(("clipboard_empty", render_clipboard(2.0, 0, None)));
        shots.push(("clipboard_search", render_clipboard_search(2.0, "e")));
        shots.push(("clipboard_nomatch", render_clipboard_search(2.0, "zzz")));
        shots.push(("clipboard_empty", render_clipboard(2.0, 0, None)));
        shots.push(("idle_music", render_music(Style::Notch, 3.0, &ready)));
        shots.push(("idle_music_1x", render_music(Style::Notch, 1.0, &ready)));
        shots.push(("pill_music", render_music(Style::Pill, 3.0, &ready)));
        for (name, (w, h, pixels)) in shots {
            std::fs::write(dir.join(format!("{name}_{w}x{h}.bgra")), pixels).unwrap();
        }
    }
}
