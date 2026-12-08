use std::mem::ManuallyDrop;

use windows::{
    Foundation::Numerics::Vector2,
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

use crate::clock::Clock;
use crate::island::Island;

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

    fn text(&self, text: &[u16], font: &IDWriteTextFormat, rect: &D2D_RECT_F, rgb: (f32, f32, f32), alpha: f32) {
        if alpha <= 0.0 {
            return;
        }
        unsafe {
            self.brush.SetColor(&D2D1_COLOR_F { r: rgb.0, g: rgb.1, b: rgb.2, a: alpha.min(1.0) });
            self.ctx.DrawText(
                text,
                font,
                rect,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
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

    pub fn draw(&self, island: &Island, clock: &Clock, scale: f32) -> Result<()> {
        unsafe {
            let (l, t, r, b) = island.rect();

            self.ctx.BeginDraw();
            self.ctx.Clear(Some(&TRANSPARENT));

            self.brush.SetColor(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 });
            let shape = self.shape(&island.outline(scale, 0.0))?;
            self.ctx.FillGeometry(&shape, &self.brush, None);

            let p = island.progress();
            let (mid, top) = ((l + r) / 2.0, t);
            let slot = |from: f32, to: f32| D2D_RECT_F {
                left: (mid - 200.0) * scale,
                top: (top + from) * scale,
                right: (mid + 200.0) * scale,
                bottom: (top + to) * scale,
            };

            // A line fades in once the bottom edge has passed it, so it is never cut off.
            let height = b - t;
            let reveal = |from: f32, to: f32| ((height - from) / (to - from)).clamp(0.0, 1.0);

            let collapsed = island.collapsed_height();
            self.text(&clock.time, &self.fonts.small, &slot(0.0, collapsed), (0.93, 0.95, 1.0), 1.0 - p * 3.0);
            self.text(&clock.time, &self.fonts.big, &slot(8.0, 68.0), (0.96, 0.97, 1.0), reveal(50.0, 66.0));
            self.text(&clock.date, &self.fonts.date, &slot(66.0, 94.0), (0.50, 0.69, 1.0), reveal(76.0, 96.0));

            self.ctx.EndDraw(None, None)?;
            self.swap.Present(1, DXGI_PRESENT(0)).ok()
        }
    }
}

struct Fonts {
    small: IDWriteTextFormat,
    big: IDWriteTextFormat,
    date: IDWriteTextFormat,
}

impl Fonts {
    fn new(dwrite: &IDWriteFactory, scale: f32) -> Result<Self> {
        Ok(Self {
            small: format(dwrite, w!("Segoe UI Variable Text"), DWRITE_FONT_WEIGHT_SEMI_BOLD, 13.0 * scale)?,
            big: format(dwrite, w!("Segoe UI Variable Display"), DWRITE_FONT_WEIGHT_LIGHT, 46.0 * scale)?,
            date: format(dwrite, w!("Segoe UI Variable Text"), DWRITE_FONT_WEIGHT_NORMAL, 13.0 * scale)?,
        })
    }
}

fn format(dwrite: &IDWriteFactory, family: PCWSTR, weight: DWRITE_FONT_WEIGHT, size: f32) -> Result<IDWriteTextFormat> {
    unsafe {
        let format = dwrite.CreateTextFormat(
            family,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("en-us"),
        )?;
        format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        Ok(format)
    }
}
