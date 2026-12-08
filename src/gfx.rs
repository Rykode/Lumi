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
use crate::island::{Island, Style};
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
    look: Look,
    _dcomp_device: IDCompositionDevice,
    _dcomp_target: Option<IDCompositionTarget>,
    _dcomp_visual: IDCompositionVisual,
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

    /// "Label · City", with the city cut until the line fits `max` DIPs.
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

    /// A top-aligned layout with its width and the distance from its top to the baseline.
    /// `weight` overrides the font's weight axis, for the swell on a changing digit.
    fn layout(&self, text: &[u16], font: &Font, weight: Option<f32>) -> Option<(IDWriteTextLayout, f32, f32)> {
        unsafe {
            let layout = self.dwrite.CreateTextLayout(text, &font.format, 4000.0, 400.0).ok()?;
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

    /// Scales about a point just above the baseline and shifts down by `dy` pixels.
    fn set_pose(&self, at: (f32, f32), size: f32, pose: Pose) {
        self.set_pose_at((at.0, at.1 - 0.35 * size), pose);
    }

    /// Scales about `center` and shifts down by `dy` pixels.
    fn set_pose_at(&self, (cx, cy): (f32, f32), pose: Pose) {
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

    fn color(&self, rgb: (f32, f32, f32), alpha: f32) {
        unsafe { self.brush.SetColor(&D2D1_COLOR_F { r: rgb.0, g: rgb.1, b: rgb.2, a: alpha.clamp(0.0, 1.0) }) };
    }

    /// One line of text, centred on `at.0` with its baseline on `at.1` (pixels).
    fn text_line(&self, text: &[u16], font: &Font, rgb: (f32, f32, f32), alpha: f32, at: (f32, f32), pose: Pose) {
        if alpha <= 0.0 {
            return;
        }
        let Some((layout, width, baseline)) = self.layout(text, font, None) else {
            return;
        };
        self.set_pose(at, font.px, pose);
        self.color(rgb, alpha);
        unsafe {
            self.ctx.DrawTextLayout(
                Vector2 { x: at.0 - width / 2.0, y: at.1 - baseline },
                &layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        self.clear_pose();
    }

    /// Width of the time as `time` draws it, each part in its own font.
    fn time_width(&self, text: &[u16], fonts: &TimeFonts) -> f32 {
        if text.iter().any(|&u| u >= 0x300 && !matches!(u, 0x2009 | 0x200A | 0x202F)) {
            return self.measure(text, &fonts.hour);
        }
        parts(text)
            .into_iter()
            .zip(text)
            .map(|(part, ch)| self.measure(std::slice::from_ref(ch), fonts.of(part)))
            .sum()
    }

    /// The time, one character at a time so hours, colon, minutes and AM/PM get their own
    /// weight and colour and each changed digit can hop (`hops`, in ems) and swell.
    fn time(&self, text: &[u16], fonts: &TimeFonts, alpha: f32, at: (f32, f32), pose: Pose, hops: &[f32]) {
        if alpha <= 0.0 {
            return;
        }
        // Per-character drawing loses shaping, so anything beyond plain Latin goes out whole.
        if text.iter().any(|&u| u >= 0x300 && !matches!(u, 0x2009 | 0x200A | 0x202F)) {
            return self.text_line(text, &fonts.hour, self.look.hour, alpha, at, pose);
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
            cells.push((layout, width, baseline, rgb, hop * fonts.hour.px));
        }

        self.set_pose(at, fonts.hour.px, pose);
        let total: f32 = cells.iter().map(|c| c.1).sum();
        let mut x = at.0 - total / 2.0;
        for (layout, width, baseline, rgb, dy) in &cells {
            self.color(*rgb, alpha);
            unsafe {
                self.ctx.DrawTextLayout(
                    Vector2 { x, y: at.1 - baseline + dy },
                    layout,
                    &self.brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            x += width;
        }
        self.clear_pose();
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

    pub fn draw(&self, island: &Island, clock: &Clock, report: &Report, motion: &Motion, scale: f32) -> Result<()> {
        self.render(island, clock, report, motion, scale)?;
        unsafe { self.swap.Present(1, DXGI_PRESENT(0)).ok() }
    }

    pub fn render(&self, island: &Island, clock: &Clock, report: &Report, motion: &Motion, scale: f32) -> Result<()> {
        unsafe {
            let (l, t, r, b) = island.rect();

            self.ctx.BeginDraw();
            self.ctx.Clear(Some(&TRANSPARENT));

            self.brush.SetColor(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 });
            let shape = self.shape(&island.outline(scale, 0.0))?;
            self.ctx.FillGeometry(&shape, &self.brush, None);

            let p = island.progress();
            let (mid, top) = ((l + r) / 2.0, t);
            let px = |v: f32| v * scale;

            // A line fades in once the bottom edge has passed it, so it is never cut off.
            let height = b - t;
            let reveal = |from: f32, to: f32| ((height - from) / (to - from)).clamp(0.0, 1.0);

            let hops: Vec<f32> = motion.hops.iter().map(|s| s.value).collect();
            // dy is given in DIPs.
            let pose = |size: f32, dy: f32| Pose { scale: size.max(0.2), dy: dy * scale };

            let half = (r - l) / 2.0;
            // Content also fades with the notch's width, so the side edges never cut it.
            let fade_h = |center: f32, width: f32| ((half - center.abs() - width / 2.0 - 6.0) / 12.0).clamp(0.0, 1.0);
            let wide = |text: &[u16], font: &Font| self.measure(text, font) / scale;

            let idle_pose = pose(0.6 + 0.4 * motion.closed_time.value, 0.0);
            let idle_base = top + island.collapsed_height() / 2.0 + 5.3;
            let idle_alpha = 1.0 - p * 3.0;
            self.time(&clock.time, &self.fonts.idle, idle_alpha, (px(mid), px(idle_base)), idle_pose, &hops);
            // Only the notch is wide enough; the pill keeps just the time.
            if let (true, Style::Notch, Report::Ready(w)) = (self.look.flanks, island.style, report) {
                // Tighter margins than `fade_h`, so the flanks are fully bright at rest.
                let fade_side = |center: f32, width: f32| ((half - center.abs() - width / 2.0 - 2.0) / 8.0).clamp(0.0, 1.0);
                let (base, offset) = (idle_base - 0.3, 58.0);
                let dim = idle_alpha * 0.9;
                let day_w = wide(&clock.day, &self.fonts.side_text);
                let a = dim.min(fade_side(-offset, day_w));
                self.text_line(&clock.day, &self.fonts.side_text, self.look.suffix, a, (px(mid - offset), px(base)), idle_pose);

                // A small icon and the temperature, centred as a pair.
                let temp: Vec<u16> = format!("{}\u{b0}", w.temp).encode_utf16().collect();
                let temp_w = wide(&temp, &self.fonts.side_num);
                let group = 17.0 + 4.0 + temp_w;
                let icon_x = offset - group / 2.0 + 8.5;
                let temp_x = offset + group / 2.0 - temp_w / 2.0;
                let a = dim.min(fade_side(offset, group));
                let icon_at = (px(mid + icon_x), px(top + island.collapsed_height() / 2.0 + 1.4));
                self.weather_icon(weather::kind(w.code), w.is_day, icon_at, px(17.0), a * 0.9, idle_pose);
                self.text_line(&temp, &self.fonts.side_num, self.look.suffix, a, (px(mid + temp_x), px(base)), idle_pose);
            }

            let (muted, white) = (self.look.accent, self.look.hour);
            let (clock_x, weather_x) = (-92.0_f32, 96.0_f32);
            let (time_base, text_base) = (top + 60.0, top + 86.0);

            if height > 50.0 {
                let top_row = reveal(52.0, 68.0);
                let low_row = reveal(78.0, 94.0);

                let time_w = self.time_width(&clock.time, &self.fonts.big) / scale;
                let fit = (176.0 / time_w.max(1.0)).min(1.0);
                let big = pose((0.7 + 0.3 * motion.open_time.value) * fit, (1.0 - motion.open_time.value) * -10.0);
                let a = top_row.min(fade_h(clock_x, time_w * fit));
                self.time(&clock.time, &self.fonts.big, a, (px(mid + clock_x), px(time_base)), big, &hops);

                let date = pose(0.8 + 0.2 * motion.open_date.value, (1.0 - motion.open_date.value) * -6.0);
                let a = low_row.min(fade_h(clock_x, wide(&clock.date, &self.fonts.date)));
                self.text_line(&clock.date, &self.fonts.date, muted, a, (px(mid + clock_x), px(text_base)), date);

                // The weather pops with the date spring, so it trails the time.
                let wpose = pose(0.8 + 0.2 * motion.open_date.value, (1.0 - motion.open_date.value) * -8.0);
                match report {
                    Report::Ready(w) => {
                        // Icon and temperature sit together, centred as a pair.
                        let temp: Vec<u16> = format!("{}\u{b0}", w.temp).encode_utf16().collect();
                        let temp_w = wide(&temp, &self.fonts.temp);
                        let group = 46.0 + 8.0 + temp_w;
                        let icon_x = weather_x - group / 2.0 + 23.0;
                        let temp_x = weather_x + group / 2.0 - temp_w / 2.0;

                        let icon_at = (px(mid + icon_x), px(top + 41.0));
                        let a = top_row.min(fade_h(icon_x, 46.0));
                        self.weather_icon(weather::kind(w.code), w.is_day, icon_at, px(46.0), a, wpose);

                        let a = top_row.min(fade_h(temp_x, temp_w));
                        self.text_line(&temp, &self.fonts.temp, white, a, (px(mid + temp_x), px(time_base)), wpose);

                        let text = self.fit_label(weather::label(w.code), &w.city, 172.0, scale);
                        let a = low_row.min(fade_h(weather_x, wide(&text, &self.fonts.date)));
                        self.text_line(&text, &self.fonts.date, muted, a, (px(mid + weather_x), px(text_base)), wpose);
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
                        self.text_line(&hint, &self.fonts.date, muted, a, (px(mid + weather_x), px(top + 50.0)), wpose);
                    }
                }
            }

            self.ctx.EndDraw(None, None)
        }
    }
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
    /// The same in the open notch.
    pub big: (f32, f32, f32),
    /// Extra weight a digit gains while it hops.
    pub swell: f32,
    /// Short date and temperature either side of the time when collapsed.
    pub flanks: bool,
}

impl Default for Look {
    fn default() -> Self {
        let accent = (0.50, 0.69, 1.0);
        Self {
            hour: (0.96, 0.97, 1.0),
            minute: accent,
            colon: (0.34, 0.47, 0.72),
            suffix: (0.50, 0.58, 0.72),
            accent,
            idle: (520.0, 420.0, 520.0),
            big: (600.0, 300.0, 300.0),
            swell: 180.0,
            flanks: true,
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
        let numerals = |weight: f32, dip: f32| font(&f6, w!("Bahnschrift"), weight, dip * scale);
        let words = |weight: f32, dip: f32| font(&f6, w!("Segoe UI Variable Text"), weight, dip * scale);
        Ok(Self {
            idle: TimeFonts {
                hour: numerals(look.idle.0, 15.0)?,
                colon: numerals(look.idle.1, 15.0)?,
                minute: numerals(look.idle.2, 15.0)?,
                suffix: words(600.0, 10.0)?,
            },
            big: TimeFonts {
                hour: numerals(look.big.0, 56.0)?,
                colon: numerals(look.big.1, 56.0)?,
                minute: numerals(look.big.2, 56.0)?,
                suffix: words(500.0, 16.0)?,
            },
            date: words(400.0, 13.0)?,
            temp: numerals(300.0, 34.0)?,
            side_text: words(500.0, 11.0)?,
            side_num: numerals(500.0, 12.5)?,
        })
    }
}

fn font(f6: &IDWriteFactory6, family: PCWSTR, weight: f32, px: f32) -> Result<Font> {
    unsafe {
        let axis = [DWRITE_FONT_AXIS_VALUE { axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT, value: weight }];
        let format = f6.CreateTextFormat(family, None::<&IDWriteFontCollection>, &axis, px, w!("en-us"))?;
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
    use crate::island::Style;
    use crate::weather::Weather;

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    /// Draws the notch offscreen and returns BGRA pixels (premultiplied) for the 500x140 DIP canvas.
    pub fn render_state(open: bool, scale: f32, time: &str, report: &Report) -> (u32, u32, Vec<u8>) {
        let (w, h) = ((crate::island::CANVAS_W * scale) as u32, (crate::island::CANVAS_H * scale) as u32);
        let gfx = Gfx::new(None, w, h, scale).expect("gfx");
        let mut island = Island::new(Style::Notch);
        island.hovered = open;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let clock = Clock { time: utf16(time), date: utf16("Tue, 8 Dec"), day: utf16("Tue 8") };
        let mut motion = Motion::new();
        motion.on_time(&clock.time);
        motion.set_open(open);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        gfx.render(&island, &clock, report, &motion, scale).expect("render");
        (w, h, gfx.snapshot(w, h).expect("snapshot"))
    }

    /// A digit part-way through its hop in the open notch.
    pub fn render_hop(scale: f32, report: &Report) -> (u32, u32, Vec<u8>) {
        let (w, h) = ((crate::island::CANVAS_W * scale) as u32, (crate::island::CANVAS_H * scale) as u32);
        let gfx = Gfx::new(None, w, h, scale).expect("gfx");
        let mut island = Island::new(Style::Notch);
        island.hovered = true;
        island.retarget();
        island.w.snap();
        island.h.snap();
        let mut clock = Clock { time: utf16("12:43"), date: utf16("Tue, 8 Dec"), day: utf16("Tue 8") };
        let mut motion = Motion::new();
        motion.on_time(&clock.time);
        motion.set_open(true);
        for _ in 0..600 {
            motion.step(1.0 / 120.0);
        }
        clock.time = utf16("12:44");
        motion.on_time(&clock.time);
        for _ in 0..5 {
            motion.step(1.0 / 120.0);
        }
        gfx.render(&island, &clock, report, &motion, scale).expect("render");
        (w, h, gfx.snapshot(w, h).expect("snapshot"))
    }

    /// The pill style, collapsed.
    pub fn render_pill(scale: f32, report: &Report) -> (u32, u32, Vec<u8>) {
        let (w, h) = ((crate::island::CANVAS_W * scale) as u32, (crate::island::CANVAS_H * scale) as u32);
        let gfx = Gfx::new(None, w, h, scale).expect("gfx");
        let island = Island::new(Style::Pill);
        let clock = Clock { time: utf16("12:44"), date: utf16("Tue, 8 Dec"), day: utf16("Tue 8") };
        let mut motion = Motion::new();
        motion.on_time(&clock.time);
        gfx.render(&island, &clock, report, &motion, scale).expect("render");
        (w, h, gfx.snapshot(w, h).expect("snapshot"))
    }

    /// `LUMI_PREVIEW_DIR=<dir> cargo test preview -- --ignored` writes raw BGRA files to look at.
    #[test]
    #[ignore]
    fn write_previews() {
        let Some(dir) = std::env::var_os("LUMI_PREVIEW_DIR") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let weather = Report::Ready(Weather { temp: 3, code: 2, is_day: true, city: "Paris".into() });
        for (name, open, scale, time) in [
            ("idle", false, 3.0, "12:44"),
            ("idle_1x", false, 1.0, "12:44"),
            ("open", true, 2.0, "12:44"),
            ("open_wide", true, 2.0, "12:44 PM"),
        ] {
            let (w, h, pixels) = render_state(open, scale, time, &weather);
            std::fs::write(dir.join(format!("{name}_{w}x{h}.bgra")), pixels).unwrap();
        }
        let (w, h, pixels) = render_hop(3.0, &weather);
        std::fs::write(dir.join(format!("hop_{w}x{h}.bgra")), pixels).unwrap();
        let (w, h, pixels) = render_pill(3.0, &weather);
        std::fs::write(dir.join(format!("pill_{w}x{h}.bgra")), pixels).unwrap();
    }
}
