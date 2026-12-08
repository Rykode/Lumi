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

mod icons;

use crate::clock::Clock;
use crate::island::Island;
use crate::weather::{self, Report};
use crate::motion::Motion;

const TRANSPARENT: D2D1_COLOR_F = D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

pub struct Gfx {
    swap: IDXGISwapChain1,
    factory: ID2D1Factory1,
    ctx: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    dwrite: IDWriteFactory,
    fonts: Fonts,
    _dcomp_device: IDCompositionDevice,
    _dcomp_target: IDCompositionTarget,
    _dcomp_visual: IDCompositionVisual,
}

impl Gfx {
    pub fn new(hwnd: HWND, width: u32, height: u32, scale: f32) -> Result<Self> {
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

            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let fonts = Fonts::new(&dwrite, scale)?;

            let dcomp_device: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)?;
            let dcomp_target = dcomp_device.CreateTargetForHwnd(hwnd, true)?;
            let dcomp_visual = dcomp_device.CreateVisual()?;
            dcomp_visual.SetContent(&swap)?;
            dcomp_target.SetRoot(&dcomp_visual)?;
            dcomp_device.Commit()?;

            let gfx = Self {
                swap,
                factory,
                ctx,
                brush,
                dwrite,
                fonts,
                _dcomp_device: dcomp_device,
                _dcomp_target: dcomp_target,
                _dcomp_visual: dcomp_visual,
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
        unsafe {
            let Ok(layout) = self.dwrite.CreateTextLayout(text, &font.format, 4000.0, 200.0) else {
                return 0.0;
            };
            let mut m = DWRITE_TEXT_METRICS::default();
            match layout.GetMetrics(&mut m) {
                Ok(()) => m.width,
                Err(_) => 0.0,
            }
        }
    }

    /// "Label - City", with the city cut until the line fits `max` DIPs.
    fn fit_label(&self, label: &str, city: &str, max: f32, scale: f32) -> Vec<u16> {
        let mut name: Vec<char> = city.chars().collect();
        let mut cut = false;
        loop {
            let text: String = name.iter().collect();
            let ellipsis = if cut { "\u{2026}" } else { "" };
            let line: Vec<u16> = format!("{label} \u{b7} {text}{ellipsis}").encode_utf16().collect();
            if name.is_empty() || self.measure(&line, &self.fonts.date) / scale <= max {
                return line;
            }
            name.pop();
            cut = true;
        }
    }

    /// Scales about the rect's centre and shifts it down by `dy` pixels.
    fn set_pose(&self, rect: &D2D_RECT_F, pose: Pose) {
        let cx = (rect.left + rect.right) / 2.0;
        let cy = (rect.top + rect.bottom) / 2.0;
        let m = Matrix3x2 {
            m11: pose.scale,
            m12: 0.0,
            m21: 0.0,
            m22: pose.scale,
            m31: cx * (1.0 - pose.scale),
            m32: cy * (1.0 - pose.scale) + pose.dy,
        };
        unsafe { self.ctx.SetTransform(&m) };
    }

    fn clear_pose(&self) {
        let identity = Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: 0.0, m32: 0.0 };
        unsafe { self.ctx.SetTransform(&identity) };
    }

    fn text(&self, text: &[u16], font: &Font, rect: &D2D_RECT_F, rgb: (f32, f32, f32), alpha: f32, pose: Pose) {
        if alpha <= 0.0 {
            return;
        }
        unsafe {
            self.set_pose(rect, pose);
            self.brush.SetColor(&D2D1_COLOR_F { r: rgb.0, g: rgb.1, b: rgb.2, a: alpha.min(1.0) });
            self.ctx.DrawText(
                text,
                &font.format,
                rect,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
            self.clear_pose();
        }
    }

    /// Draws a string one character at a time so each can hop by its own `hops` offset (in ems).
    #[allow(clippy::too_many_arguments)]
    fn digits(
        &self,
        text: &[u16],
        font: &Font,
        rect: &D2D_RECT_F,
        rgb: (f32, f32, f32),
        alpha: f32,
        pose: Pose,
        hops: &[f32],
    ) {
        if alpha <= 0.0 {
            return;
        }
        // Per-character drawing loses shaping, so anything beyond plain Latin goes out whole.
        if text.iter().any(|&u| u >= 0x300) {
            return self.text(text, font, rect, rgb, alpha, pose);
        }
        unsafe {
            let height = rect.bottom - rect.top;
            let mut cells = Vec::with_capacity(text.len());
            for ch in text {
                let Ok(layout) = self.dwrite.CreateTextLayout(std::slice::from_ref(ch), &font.format, 1000.0, height)
                else {
                    return;
                };
                let mut m = DWRITE_TEXT_METRICS::default();
                if layout.GetMetrics(&mut m).is_err() {
                    return;
                }
                let _ = layout.SetMaxWidth(m.widthIncludingTrailingWhitespace);
                cells.push((layout, m.widthIncludingTrailingWhitespace));
            }

            self.set_pose(rect, pose);
            self.brush.SetColor(&D2D1_COLOR_F { r: rgb.0, g: rgb.1, b: rgb.2, a: alpha.min(1.0) });
            let total: f32 = cells.iter().map(|c| c.1).sum();
            let mut x = (rect.left + rect.right - total) / 2.0;
            for (i, (layout, width)) in cells.iter().enumerate() {
                let hop = hops.get(i).copied().unwrap_or(0.0) * font.px;
                let origin = Vector2 { x, y: rect.top + hop };
                self.ctx.DrawTextLayout(origin, layout, &self.brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
                x += width;
            }
            self.clear_pose();
        }
    }

    pub fn resize(&mut self, width: u32, height: u32, scale: f32) -> Result<()> {
        unsafe {
            self.ctx.SetTarget(None::<&ID2D1Image>); // the old back buffer must be released first
            let resized = self.swap.ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0));
            // Always rebind, even if the resize failed, so drawing keeps a target.
            self.bind_target()?;
            resized?;
            self.fonts = Fonts::new(&self.dwrite, scale)?;
            Ok(())
        }
    }

    pub fn draw(&self, island: &Island, clock: &Clock, report: &Report, motion: &Motion, scale: f32) -> Result<()> {
        unsafe {
            let (l, t, r, b) = island.rect();

            self.ctx.BeginDraw();
            self.ctx.Clear(Some(&TRANSPARENT));

            self.brush.SetColor(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 });
            let shape = self.shape(&island.outline(scale, 0.0))?;
            self.ctx.FillGeometry(&shape, &self.brush, None);

            let p = island.progress();
            let (mid, top) = ((l + r) / 2.0, t);
            // A slot centred `cx` DIPs from the middle, `half` DIPs to each side.
            let slot_at = |cx: f32, half: f32, from: f32, to: f32| D2D_RECT_F {
                left: (mid + cx - half) * scale,
                top: (top + from) * scale,
                right: (mid + cx + half) * scale,
                bottom: (top + to) * scale,
            };
            let slot = |from: f32, to: f32| slot_at(0.0, 200.0, from, to);

            // A line fades in once the bottom edge has passed it, so it is never cut off.
            let height = b - t;
            let reveal = |from: f32, to: f32| ((height - from) / (to - from)).clamp(0.0, 1.0);

            let collapsed = island.collapsed_height();
            let hops: Vec<f32> = motion.hops.iter().map(|s| s.value).collect();
            // dy is given in DIPs.
            let pose = |size: f32, dy: f32| Pose { scale: size.max(0.2), dy: dy * scale };

            let small = pose(0.6 + 0.4 * motion.closed_time.value, 0.0);
            self.digits(&clock.time, &self.fonts.small, &slot(0.0, collapsed), (0.93, 0.95, 1.0), 1.0 - p * 3.0, small, &hops);

            let half = (r - l) / 2.0;
            // Content also fades with the notch's width, so the side edges never cut it.
            let fade_h = |center: f32, width: f32| ((half - center.abs() - width / 2.0 - 6.0) / 12.0).clamp(0.0, 1.0);
            let wide = |text: &[u16], font: &Font| self.measure(text, font) / scale;
            let muted = (0.50, 0.69, 1.0);
            let white = (0.96, 0.97, 1.0);
            let (clock_x, weather_x) = (-92.0_f32, 96.0_f32);

            if height > 50.0 {
                let top_row = reveal(50.0, 66.0);
                let low_row = reveal(76.0, 96.0);

                let time_w = wide(&clock.time, &self.fonts.big);
                let fit = (176.0 / time_w.max(1.0)).min(1.0);
                let big = pose((0.7 + 0.3 * motion.open_time.value) * fit, (1.0 - motion.open_time.value) * -10.0);
                let a = top_row.min(fade_h(clock_x, time_w * fit));
                self.digits(&clock.time, &self.fonts.big, &slot_at(clock_x, 100.0, 8.0, 68.0), white, a, big, &hops);

                let date = pose(0.8 + 0.2 * motion.open_date.value, (1.0 - motion.open_date.value) * -6.0);
                let a = low_row.min(fade_h(clock_x, wide(&clock.date, &self.fonts.date)));
                self.text(&clock.date, &self.fonts.date, &slot_at(clock_x, 100.0, 66.0, 94.0), muted, a, date);

                // The weather pops with the date spring, so it trails the time.
                let wpose = pose(0.8 + 0.2 * motion.open_date.value, (1.0 - motion.open_date.value) * -8.0);
                match report {
                    Report::Ready(w) => {
                        let icon_at = ((mid + weather_x - 50.0) * scale, (top + 38.0) * scale);
                        let a = top_row.min(fade_h(weather_x - 50.0, 42.0));
                        self.weather_icon(weather::kind(w.code), w.is_day, icon_at, 42.0 * scale, a, wpose);

                        let temp: Vec<u16> = format!("{}\u{b0}", w.temp).encode_utf16().collect();
                        let a = top_row.min(fade_h(weather_x + 28.0, wide(&temp, &self.fonts.temp)));
                        self.text(&temp, &self.fonts.temp, &slot_at(weather_x + 28.0, 62.0, 12.0, 66.0), white, a, wpose);

                        let line = self.fit_label(weather::label(w.code), &w.city, 172.0, scale);
                        let a = low_row.min(fade_h(weather_x, wide(&line, &self.fonts.date)));
                        self.text(&line, &self.fonts.date, &slot_at(weather_x, 98.0, 66.0, 94.0), muted, a, wpose);
                    }
                    other => {
                        let hint = match other {
                            Report::NoCity => "No city set \u{b7} click to add",
                            Report::UnknownCity => "City not found \u{b7} click to change",
                            Report::Offline => "Weather offline",
                            _ => "Loading\u{2026}",
                        };
                        let hint: Vec<u16> = hint.encode_utf16().collect();
                        let a = top_row.min(fade_h(weather_x, wide(&hint, &self.fonts.date)));
                        self.text(&hint, &self.fonts.date, &slot_at(weather_x, 98.0, 30.0, 66.0), muted, a, wpose);
                    }
                }
            }

            self.ctx.EndDraw(None, None)?;
            self.swap.Present(1, DXGI_PRESENT(0)).ok()
        }
    }
}

#[derive(Clone, Copy)]
struct Pose {
    scale: f32,
    /// Vertical shift in pixels.
    dy: f32,
}

struct Font {
    format: IDWriteTextFormat,
    /// Size in pixels.
    px: f32,
}

struct Fonts {
    small: Font,
    big: Font,
    date: Font,
    temp: Font,
}

impl Fonts {
    fn new(dwrite: &IDWriteFactory, scale: f32) -> Result<Self> {
        Ok(Self {
            small: font(dwrite, w!("Segoe UI Variable Text"), DWRITE_FONT_WEIGHT_SEMI_BOLD, 13.0 * scale)?,
            big: font(dwrite, w!("Segoe UI Variable Display"), DWRITE_FONT_WEIGHT_LIGHT, 46.0 * scale)?,
            date: font(dwrite, w!("Segoe UI Variable Text"), DWRITE_FONT_WEIGHT_NORMAL, 13.0 * scale)?,
            temp: font(dwrite, w!("Segoe UI Variable Display"), DWRITE_FONT_WEIGHT_LIGHT, 34.0 * scale)?,
        })
    }
}

fn font(dwrite: &IDWriteFactory, family: PCWSTR, weight: DWRITE_FONT_WEIGHT, px: f32) -> Result<Font> {
    unsafe {
        let format = dwrite.CreateTextFormat(
            family,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            px,
            w!("en-us"),
        )?;
        format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        Ok(Font { format, px })
    }
}
