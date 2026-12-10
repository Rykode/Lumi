//! The icon of an app or file as the shell draws it, as premultiplied BGRA for the cover-art pipeline.

use windows::{
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::*,
        System::Com::IBindCtx,
        UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY},
    },
    core::*,
};

use crate::media::Art;

/// A stable id for a target, so the drawing side can cache its bitmap.
pub fn id(target: &str) -> u64 {
    // FNV-1a
    target.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3))
}

/// Premultiplies in place if the pixels look like straight alpha (a colour channel above its alpha).
fn premultiply_if_straight(bgra: &mut [u8]) {
    if bgra.as_chunks::<4>().0.iter().all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]) {
        return;
    }
    for p in bgra.as_chunks_mut::<4>().0.iter_mut() {
        let a = u32::from(p[3]);
        for c in &mut p[..3] {
            *c = ((u32::from(*c) * a + 127) / 255) as u8;
        }
    }
}

/// Nearest-neighbour copy of a `w` x `h` image into a `size` x `size` one.
fn fit_square(src: &[u8], w: usize, h: usize, size: usize) -> Vec<u8> {
    let mut out = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let (sx, sy) = (x * w / size, y * h / size);
            let from = (sy * w + sx) * 4;
            out[(y * size + x) * 4..][..4].copy_from_slice(&src[from..from + 4]);
        }
    }
    out
}

thread_local! {
    static SEEN: std::cell::RefCell<std::collections::HashMap<u64, Option<std::rc::Rc<Art>>>> = Default::default();
}

/// The icon of `target` for drawing, loaded once (a miss is remembered too).
pub fn cached(target: &str) -> Option<std::rc::Rc<Art>> {
    SEEN.with(|seen| {
        let mut seen = seen.borrow_mut();
        if seen.len() > 300 {
            seen.clear();
        }
        seen.entry(id(target)).or_insert_with(|| load(target, 48).map(std::rc::Rc::new)).clone()
    })
}

/// The icon of `target` (a path or an app id) at `px` pixels square, or `None` if the shell has none.
pub fn load(target: &str, px: u32) -> Option<Art> {
    let name = HSTRING::from(super::launch::shell_target(target));
    unsafe {
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&name, None::<&IBindCtx>).ok()?;
        let bitmap = factory.GetImage(SIZE { cx: px as i32, cy: px as i32 }, SIIGBF_ICONONLY).ok()?;
        let mut info = BITMAP::default();
        let got = GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as *mut _));
        let (w, h) = (info.bmWidth.max(0) as usize, info.bmHeight.max(0) as usize);
        let art = if got == 0 || w == 0 || h == 0 {
            None
        } else {
            let mut header = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = vec![0u8; w * h * 4];
            let dc = GetDC(None);
            let lines = GetDIBits(dc, bitmap, 0, h as u32, Some(pixels.as_mut_ptr() as *mut _), &mut header, DIB_RGB_COLORS);
            ReleaseDC(None, dc);
            (lines > 0).then(|| {
                premultiply_if_straight(&mut pixels);
                let size = px as usize;
                let bgra = if w == size && h == size { pixels } else { fit_square(&pixels, w, h, size) };
                Art { id: id(target), size: px, bgra }
            })
        };
        let _ = DeleteObject(bitmap.into());
        art
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_is_stable_and_differs() {
        assert_eq!(id("a.lnk"), id("a.lnk"));
        assert_ne!(id("a.lnk"), id("b.lnk"));
    }

    #[test]
    fn straight_alpha_is_premultiplied_and_premultiplied_is_left_alone() {
        let mut straight = vec![200, 100, 50, 128];
        premultiply_if_straight(&mut straight);
        assert_eq!(straight, vec![100, 50, 25, 128]);
        let mut already = vec![100, 50, 25, 128];
        premultiply_if_straight(&mut already);
        assert_eq!(already, vec![100, 50, 25, 128]);
    }

    #[test]
    fn fit_square_scales_nearest() {
        let src = vec![1, 1, 1, 1, 2, 2, 2, 2];
        let out = fit_square(&src, 2, 1, 2);
        assert_eq!(out.len(), 16);
        assert_eq!(out[0], 1);
        assert_eq!(out[4], 2);
    }

    #[test]
    fn the_shell_has_an_icon_for_explorer() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        }
        let art = load("C:\\Windows\\explorer.exe", 28).expect("an icon");
        assert_eq!((art.size, art.bgra.len()), (28, 28 * 28 * 4));
        assert!(art.bgra.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
    }
}
