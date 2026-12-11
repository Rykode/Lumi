//! Reading the text off a part of the screen. The screen is captured, shown dimmed over every monitor, and the
//! box dragged on it is read with Windows' own text recognition (the languages installed for the user). The text goes
//! on the clipboard and a chip says so. It all happens on a thread of its own, so the island is never held up; what
//! it has to say is left for the main loop to pick up.

use std::sync::atomic::{AtomicBool, Ordering};

static RUNNING: AtomicBool = AtomicBool::new(false);
fn say(title: &str, detail: &str) {
    crate::instant::say_later(title, detail);
}

/// A rectangle of pixels cut out of a 32-bit top-down capture, with the alpha made opaque (a screen has none, and
/// a clear pixel would be read as no ink). Small ones are doubled, which text recognition reads better.
pub fn crop(pixels: &[u8], stride_px: usize, rect: (usize, usize, usize, usize)) -> (Vec<u8>, usize, usize) {
    let (x, y, w, h) = rect;
    let mut out = Vec::with_capacity(w * h * 4);
    for row in y..y + h {
        let start = (row * stride_px + x) * 4;
        for px in pixels[start..start + w * 4].chunks(4) {
            out.extend([px[0], px[1], px[2], 255]);
        }
    }
    if h < 90 && w * 2 <= 8000 {
        let mut big = Vec::with_capacity(w * h * 16);
        for row in out.chunks(w * 4) {
            let doubled: Vec<u8> = row.chunks(4).flat_map(|p| [p, p]).flatten().copied().collect();
            big.extend_from_slice(&doubled);
            big.extend_from_slice(&doubled);
        }
        return (big, w * 2, h * 2);
    }
    (out, w, h)
}

/// Reads the text in a 32-bit BGRA picture. The error is a sentence for the chip.
pub fn recognise(bgra: &[u8], width: usize, height: usize) -> Result<String, String> {
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED).ok() };
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| "No text recognition language is installed. Add one in Windows Settings, Language".to_string())?;
    let limit = OcrEngine::MaxImageDimension().unwrap_or(10_000) as usize;
    if width > limit || height > limit {
        return Err("That part of the screen is too big to read".to_string());
    }
    let sorry = |_| "Windows could not read that picture".to_string();
    let writer = DataWriter::new().map_err(sorry)?;
    writer.WriteBytes(bgra).map_err(sorry)?;
    let buffer = writer.DetachBuffer().map_err(sorry)?;
    let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(&buffer, BitmapPixelFormat::Bgra8, width as i32, height as i32, BitmapAlphaMode::Ignore).map_err(sorry)?;
    let result = engine.RecognizeAsync(&bitmap).and_then(|o| o.join()).map_err(sorry)?;
    let lines: Vec<String> = result.Lines().map_err(sorry)?.into_iter().filter_map(|l| l.Text().ok().map(|t| t.to_string_lossy())).collect();
    Ok(lines.join("\n"))
}

/// Starts a grab: the screen is captured now, then the box is dragged and read on a thread of its own.
pub fn start() {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        // The island is given a moment to fold, so it is not in the picture.
        std::thread::sleep(std::time::Duration::from_millis(450));
        let outcome = std::panic::catch_unwind(overlay::run);
        match outcome {
            Ok(Some((bgra, w, h))) => match recognise(&bgra, w, h) {
                Ok(text) if !text.trim().is_empty() => {
                    crate::instant::copy_later(&text, "Text copied", &text.lines().next().unwrap_or("").chars().take(40).collect::<String>());
                }
                Ok(_) => say("No text found", "Try a box around bigger or clearer text"),
                Err(e) => say("Could not read it", &e),
            },
            Ok(None) => {}
            Err(_) => say("Could not read it", "Something went wrong with the capture"),
        }
        RUNNING.store(false, Ordering::SeqCst);
    });
}

mod overlay {
    use std::cell::RefCell;

    use windows::Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    };
    use windows::core::*;

    struct State {
        size: (i32, i32),
        pixels: Vec<u8>,
        dim: HBITMAP,
        light: HBITMAP,
        start: Option<(i32, i32)>,
        now: (i32, i32),
        done: Option<(usize, usize, usize, usize)>,
    }

    thread_local! {
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    }

    /// The device contexts and bitmaps of a grab, given back when it is over.
    struct Gdi {
        screen: HDC,
        mem: HDC,
        bitmaps: Vec<HBITMAP>,
    }

    impl Drop for Gdi {
        fn drop(&mut self) {
            unsafe {
                let _ = DeleteDC(self.mem);
                ReleaseDC(None, self.screen);
                for b in &self.bitmaps {
                    let _ = DeleteObject((*b).into());
                }
            }
        }
    }

    fn rect_of(a: (i32, i32), b: (i32, i32)) -> (i32, i32, i32, i32) {
        (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
    }

    /// Captures every monitor, lets the user drag a box, and gives the pixels in it (BGRA, width, height).
    pub fn run() -> Option<(Vec<u8>, usize, usize)> {
        unsafe {
            let (ox, oy) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
            let (w, h) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
            if w <= 0 || h <= 0 {
                return None;
            }
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            // Whatever is made is given back however this ends.
            let mut gdi = Gdi { screen, mem, bitmaps: Vec::new() };
            let make = |dark: bool, pixels: Option<&[u8]>| -> Option<(HBITMAP, Vec<u8>)> {
                let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: 0, ..Default::default() }, ..Default::default() };
                let mut bits = std::ptr::null_mut();
                let bmp = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
                let len = (w * h * 4) as usize;
                let slice = std::slice::from_raw_parts_mut(bits as *mut u8, len);
                if let Some(src) = pixels {
                    for (d, s) in slice.chunks_mut(4).zip(src.chunks(4)) {
                        let f = if dark { 0.4 } else { 1.0 };
                        d[0] = (f64::from(s[0]) * f) as u8;
                        d[1] = (f64::from(s[1]) * f) as u8;
                        d[2] = (f64::from(s[2]) * f) as u8;
                        d[3] = 255;
                    }
                } else {
                    SelectObject(mem, bmp.into());
                    let _ = BitBlt(mem, 0, 0, w, h, Some(screen), ox, oy, SRCCOPY | CAPTUREBLT);
                }
                Some((bmp, slice.to_vec()))
            };
            let (first, pixels) = make(false, None)?;
            gdi.bitmaps.push(first);
            let (light, _) = make(false, Some(&pixels))?;
            gdi.bitmaps.push(light);
            let (dim, _) = make(true, Some(&pixels))?;
            gdi.bitmaps.push(dim);

            STATE.with(|s| *s.borrow_mut() = Some(State { size: (w, h), pixels, dim, light, start: None, now: (0, 0), done: None }));
            let class = w!("LumiGrabOverlay");
            let Ok(instance) = windows::Win32::System::LibraryLoader::GetModuleHandleW(None) else {
                STATE.with(|s| *s.borrow_mut() = None);
                return None;
            };
            let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance.into(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(), ..Default::default() };
            RegisterClassW(&wc);
            let Ok(hwnd) = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, class, w!("Lumi grab"), WS_POPUP | WS_VISIBLE, ox, oy, w, h, None, None, Some(instance.into()), None) else {
                STATE.with(|s| *s.borrow_mut() = None);
                return None;
            };
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = UnregisterClassW(class, Some(instance.into()));
            let state = STATE.with(|s| s.borrow_mut().take())?;
            let (x, y, rw, rh) = state.done?;
            let (bytes, cw, ch) = super::crop(&state.pixels, w as usize, (x, y, rw, rh));
            Some((bytes, cw, ch))
        }
    }

    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let point = |l: LPARAM| ((l.0 & 0xffff) as i16 as i32, ((l.0 >> 16) & 0xffff) as i16 as i32);
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = unsafe { BeginPaint(hwnd, &mut ps) };
                STATE.with(|s| {
                    if let Some(st) = s.borrow().as_ref() {
                        unsafe {
                            let mem = CreateCompatibleDC(Some(dc));
                            let old = SelectObject(mem, st.dim.into());
                            let _ = BitBlt(dc, 0, 0, st.size.0, st.size.1, Some(mem), 0, 0, SRCCOPY);
                            if let Some(a) = st.start {
                                let (l, t, r, b) = rect_of(a, st.now);
                                SelectObject(mem, st.light.into());
                                let _ = BitBlt(dc, l, t, r - l, b - t, Some(mem), l, t, SRCCOPY);
                                let brush = CreateSolidBrush(COLORREF(0x00FF_A050));
                                let frame = RECT { left: l - 1, top: t - 1, right: r + 1, bottom: b + 1 };
                                FrameRect(dc, &frame, brush);
                                let _ = DeleteObject(brush.into());
                            }
                            SelectObject(mem, old);
                            let _ = DeleteDC(mem);
                        }
                    }
                });
                unsafe { let _ = EndPaint(hwnd, &ps); }
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_LBUTTONDOWN => {
                let p = point(lparam);
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        st.start = Some(p);
                        st.now = p;
                    }
                });
                unsafe { SetCapture(hwnd) };
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let p = point(lparam);
                let moved = STATE.with(|s| s.borrow_mut().as_mut().is_some_and(|st| st.start.is_some() && std::mem::replace(&mut st.now, p) != p));
                if moved {
                    unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                unsafe { let _ = ReleaseCapture(); }
                let p = point(lparam);
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut()
                        && let Some(a) = st.start
                    {
                        let (l, t, r, b) = rect_of(a, p);
                        let (l, t, r, b) = (l.max(0), t.max(0), r.min(st.size.0), b.min(st.size.1));
                        if r - l >= 8 && b - t >= 8 {
                            st.done = Some((l as usize, t as usize, (r - l) as usize, (b - t) as usize));
                        }
                    }
                });
                unsafe { let _ = DestroyWindow(hwnd); }
                LRESULT(0)
            }
            WM_RBUTTONDOWN => {
                unsafe { let _ = DestroyWindow(hwnd); }
                LRESULT(0)
            }
            WM_KEYDOWN if wparam.0 as u16 == VK_ESCAPE.0 => {
                unsafe { let _ = DestroyWindow(hwnd); }
                LRESULT(0)
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crop_keeps_its_pixels_makes_them_opaque_and_doubles_small_ones() {
        // A 4 x 3 picture whose pixel (x, y) has blue = 10 * y + x, with no alpha.
        let mut pixels = Vec::new();
        for y in 0..3u8 {
            for x in 0..4u8 {
                pixels.extend([10 * y + x, 0, 0, 0]);
            }
        }
        let (out, w, h) = crop(&pixels, 4, (1, 1, 2, 2));
        // Short, so it is doubled.
        assert_eq!((w, h), (4, 4));
        assert_eq!(out.len(), 4 * 4 * 4);
        assert_eq!(out[0..4], [11, 0, 0, 255]);
        assert_eq!(out[4..8], [11, 0, 0, 255], "a pixel is repeated across");
        assert_eq!(out[8..12], [12, 0, 0, 255]);
        assert_eq!(out[4 * 4 * 2..4 * 4 * 2 + 4], [21, 0, 0, 255], "and down");
        // A tall one stays as it is.
        let tall = vec![7u8; 2 * 100 * 4];
        let (_, w, h) = crop(&tall, 2, (0, 0, 2, 100));
        assert_eq!((w, h), (2, 100));
    }

    /// Draws a word with GDI on white and reads it back with Windows' recognition. Skipped where no language is installed.
    #[test]
    fn text_drawn_on_a_bitmap_is_read_back() {
        use windows::Win32::Graphics::Gdi::*;
        use windows::core::w;
        let (width, height) = (420i32, 110i32);
        let mut bgra;
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            SelectObject(dc, bmp.into());
            let mut area = windows::Win32::Foundation::RECT { left: 0, top: 0, right: width, bottom: height };
            FillRect(dc, &area, HBRUSH(GetStockObject(WHITE_BRUSH).0));
            let font = CreateFontW(64, 0, 0, 0, 400, 0, 0, 0, Default::default(), Default::default(), Default::default(), Default::default(), Default::default(), w!("Segoe UI"));
            SelectObject(dc, font.into());
            SetBkMode(dc, TRANSPARENT);
            let mut text: Vec<u16> = "Hello world".encode_utf16().collect();
            DrawTextW(dc, &mut text, &mut area, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            bgra = std::slice::from_raw_parts(bits as *const u8, (width * height * 4) as usize).to_vec();
            let _ = DeleteObject(font.into());
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(dc);
        }
        for px in bgra.chunks_mut(4) {
            px[3] = 255;
        }
        match recognise(&bgra, width as usize, height as usize) {
            Ok(text) => assert!(text.to_lowercase().contains("hello"), "read {text:?}"),
            Err(e) => assert!(e.contains("language"), "{e}"),
        }
    }
}
