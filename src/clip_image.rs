//! Pictures on the clipboard: read as a device independent bitmap, kept whole for putting back and
//! as a small thumbnail for the list.

use std::sync::Arc;

/// Clipboard format id of a device independent bitmap (CF_DIB).
pub const DIB: u32 = 8;
pub const MAX_BYTES: usize = 64 * 1024 * 1024;
const MAX_PIXELS: u64 = 60_000_000;
/// The thumbnail fits inside this many pixels.
const THUMB: (u32, u32) = (96, 64);

#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// The bitmap exactly as it was on the clipboard.
    pub dib: Arc<Vec<u8>>,
    /// A small copy for drawing: BGRA, premultiplied, `thumb_w` x `thumb_h`.
    pub thumb: Arc<Vec<u8>>,
    pub thumb_w: u32,
    pub thumb_h: u32,
    /// Tells two pictures apart without comparing them.
    pub key: u64,
}

impl Image {
    pub fn label(&self) -> String {
        format!("Image {} \u{d7} {}", self.width, self.height)
    }

    /// Stands for this picture where the last copy is remembered as text.
    pub fn marker(&self) -> String {
        format!("\u{1}image {}", self.key)
    }
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// A fingerprint of every byte (FNV-1a, eight bytes at a time), so pictures that differ anywhere get different keys.
fn fingerprint(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ bytes.len() as u64;
    let (words, rest) = bytes.as_chunks::<8>();
    for w in words {
        h = (h ^ u64::from_le_bytes(*w)).wrapping_mul(0x0000_0100_0000_01b3);
        h ^= h >> 29;
    }
    for &b in rest {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Reads a DIB (a 24 or 32 bit uncompressed one, bottom-up or top-down) and makes its thumbnail.
pub fn from_dib(dib: &[u8]) -> Option<Image> {
    if dib.len() < 40 || dib.len() > MAX_BYTES {
        return None;
    }
    let header = u32_at(dib, 0)? as usize;
    let width = u32_at(dib, 4)? as i32;
    let raw_height = u32_at(dib, 8)? as i32;
    let bits = u16_at(dib, 14)?;
    let compression = u32_at(dib, 16)?;
    let colors = u32_at(dib, 32)? as usize;
    if header < 40 || width <= 0 || raw_height == 0 || !matches!(bits, 24 | 32) || !matches!(compression, 0 | 3) {
        return None;
    }
    let (w, h) = (width as u32, raw_height.unsigned_abs());
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return None;
    }
    let top_down = raw_height < 0;
    // Bit fields add three masks after the header, and a palette (rare at 24 or 32 bits) follows.
    let start = header + if compression == 3 && header == 40 { 12 } else { 0 } + colors * 4;
    let stride = (w as usize * bits as usize).div_ceil(32) * 4;
    if dib.len() < start + stride * h as usize {
        return None;
    }
    let bytes_per = (bits / 8) as usize;

    let scale = (THUMB.0 as f32 / w as f32).min(THUMB.1 as f32 / h as f32).min(1.0);
    let (tw, th) = (((w as f32 * scale).round() as u32).max(1), ((h as f32 * scale).round() as u32).max(1));
    let mut thumb = vec![0u8; (tw * th * 4) as usize];
    for ty in 0..th {
        let sy = ((ty as u64 * h as u64) / th as u64) as usize;
        let row = if top_down { sy } else { h as usize - 1 - sy };
        for tx in 0..tw {
            let sx = ((tx as u64 * w as u64) / tw as u64) as usize;
            let p = start + row * stride + sx * bytes_per;
            let o = ((ty * tw + tx) * 4) as usize;
            // Alpha in a 32 bit DIB is usually unused, so the picture is taken as opaque.
            thumb[o..o + 3].copy_from_slice(&dib[p..p + 3]);
            thumb[o + 3] = 255;
        }
    }
    Some(Image { width: w, height: h, key: fingerprint(&dib[start..]) ^ (u64::from(w) << 32 | u64::from(h)).wrapping_mul(0x9E37_79B9_7F4A_7C15), dib: Arc::new(dib.to_vec()), thumb: Arc::new(thumb), thumb_w: tw, thumb_h: th })
}

#[cfg(test)]
pub fn test_dib(w: u32, h: u32, bits: u16, top_down: bool, paint: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    let stride = (w as usize * bits as usize).div_ceil(32) * 4;
    let mut out = vec![0u8; 40 + stride * h as usize];
    out[0..4].copy_from_slice(&40u32.to_le_bytes());
    out[4..8].copy_from_slice(&(w as i32).to_le_bytes());
    out[8..12].copy_from_slice(&(if top_down { -(h as i32) } else { h as i32 }).to_le_bytes());
    out[12..14].copy_from_slice(&1u16.to_le_bytes());
    out[14..16].copy_from_slice(&bits.to_le_bytes());
    for y in 0..h {
        for x in 0..w {
            // Row `y` as seen on screen, stored bottom-up unless top-down.
            let row = if top_down { y } else { h - 1 - y } as usize;
            let p = 40 + row * stride + x as usize * (bits / 8) as usize;
            out[p..p + 3].copy_from_slice(&paint(x, y));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // Blue, green, red as stored: the top-left pixel is red, the bottom-right is blue.
    fn corner(x: u32, y: u32) -> [u8; 3] {
        match (x, y) {
            (0, 0) => [0, 0, 255],
            (3, 1) => [255, 0, 0],
            _ => [10, 20, 30],
        }
    }

    #[test]
    fn a_small_bitmap_keeps_its_size_and_its_pixels_whichever_way_up_it_is_stored() {
        for (bits, top_down) in [(32, false), (32, true), (24, false), (24, true)] {
            let img = from_dib(&test_dib(4, 2, bits, top_down, corner)).unwrap_or_else(|| panic!("{bits} {top_down}"));
            assert_eq!((img.width, img.height, img.thumb_w, img.thumb_h), (4, 2, 4, 2));
            let px = |x: usize, y: usize| img.thumb[(y * 4 + x) * 4..(y * 4 + x) * 4 + 4].to_vec();
            assert_eq!(px(0, 0), [0, 0, 255, 255], "top left, {bits} bit, top-down {top_down}");
            assert_eq!(px(3, 1), [255, 0, 0, 255]);
            assert_eq!(px(1, 1), [10, 20, 30, 255]);
        }
    }

    #[test]
    fn a_big_picture_gets_a_thumbnail_that_fits_and_keeps_its_shape() {
        let img = from_dib(&test_dib(1920, 1080, 24, false, |x, _| [x as u8, 0, 0])).unwrap();
        assert!(img.thumb_w <= 96 && img.thumb_h <= 64);
        let (a, b) = (img.thumb_w as f32 / img.thumb_h as f32, 1920.0 / 1080.0);
        assert!((a - b).abs() < 0.06, "{a} vs {b}");
        assert_eq!(img.thumb.len(), (img.thumb_w * img.thumb_h * 4) as usize);
    }

    #[test]
    fn different_pictures_have_different_keys_and_the_same_one_the_same_key() {
        let a = from_dib(&test_dib(8, 8, 32, false, |x, _| [x as u8, 0, 0])).unwrap();
        let b = from_dib(&test_dib(8, 8, 32, false, |_, y| [0, y as u8, 0])).unwrap();
        let a2 = from_dib(&test_dib(8, 8, 32, false, |x, _| [x as u8, 0, 0])).unwrap();
        assert_ne!(a.key, b.key);
        assert_eq!(a.key, a2.key);
    }

    #[test]
    fn a_change_anywhere_changes_the_key() {
        let base = test_dib(64, 64, 32, false, |_, _| [9, 9, 9]);
        let a = from_dib(&base).unwrap();
        let mut moved = base.clone();
        let last = moved.len() - 5;
        moved[last] ^= 1;
        assert_ne!(a.key, from_dib(&moved).unwrap().key);
    }

    #[test]
    fn broken_or_unsupported_bitmaps_are_refused() {
        let ok = test_dib(4, 4, 32, false, corner);
        assert!(from_dib(&ok).is_some());
        assert!(from_dib(&ok[..60]).is_none(), "cut short");
        assert!(from_dib(&[]).is_none());
        let mut paletted = ok.clone();
        paletted[14..16].copy_from_slice(&8u16.to_le_bytes());
        assert!(from_dib(&paletted).is_none(), "8 bit");
        let mut compressed = ok.clone();
        compressed[16..20].copy_from_slice(&1u32.to_le_bytes());
        assert!(from_dib(&compressed).is_none(), "RLE");
        let mut zero = ok;
        zero[4..8].copy_from_slice(&0u32.to_le_bytes());
        assert!(from_dib(&zero).is_none());
    }
}
