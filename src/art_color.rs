//! The colour a cover is known by: the vivid, bright part of the picture, for tinting things that
//! sit next to it.

/// The colour of a premultiplied BGRA picture `size` pixels square, as 0..1 RGB, made bright enough
/// to show on black. None for a picture without colour (black, white or grey).
pub fn accent(bgra: &[u8], size: u32) -> Option<(f32, f32, f32)> {
    let step = (size as usize / 48).max(1);
    let (mut sum, mut weight) = ((0.0f32, 0.0f32, 0.0f32), 0.0f32);
    let mut count = 0u32;
    for y in (0..size as usize).step_by(step) {
        for x in (0..size as usize).step_by(step) {
            let i = (y * size as usize + x) * 4;
            let Some(px) = bgra.get(i..i + 4) else {
                continue;
            };
            let a = f32::from(px[3]) / 255.0;
            if a < 0.5 {
                continue;
            }
            // Un-premultiply.
            let (b, g, r) = (f32::from(px[0]) / 255.0 / a, f32::from(px[1]) / 255.0 / a, f32::from(px[2]) / 255.0 / a);
            let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
            let saturation = if hi > 0.0 { (hi - lo) / hi } else { 0.0 };
            // Vivid and not too dark counts most; greys and near-blacks hardly at all.
            let w = saturation * saturation * hi.min(1.0);
            sum = (sum.0 + r * w, sum.1 + g * w, sum.2 + b * w);
            weight += w;
            count += 1;
        }
    }
    if count == 0 || weight / (count as f32) < 0.02 {
        return None;
    }
    let (r, g, b) = (sum.0 / weight, sum.1 / weight, sum.2 / weight);
    // Lift the brightest channel to at least 0.8 without changing the hue.
    let top = r.max(g).max(b).max(0.001);
    let lift = (0.8 / top).max(1.0);
    Some(((r * lift).min(1.0), (g * lift).min(1.0), (b * lift).min(1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(size: u32, paint: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        let mut out = Vec::new();
        for y in 0..size {
            for x in 0..size {
                let [r, g, b] = paint(x, y);
                out.extend([b, g, r, 255]);
            }
        }
        out
    }

    #[test]
    fn a_red_cover_gives_a_bright_red() {
        let (r, g, b) = accent(&picture(64, |_, _| [200, 20, 20]), 64).unwrap();
        assert!(r > 0.75 && g < 0.2 && b < 0.2, "{r} {g} {b}");
    }

    #[test]
    fn the_vivid_part_wins_over_a_grey_background() {
        // Mostly grey with a blue patch: the blue is the colour of the cover.
        let c = picture(64, |x, y| if x < 20 && y < 20 { [30, 60, 220] } else { [128, 128, 128] });
        let (r, _, b) = accent(&c, 64).unwrap();
        assert!(b > r + 0.3, "{r} {b}");
    }

    #[test]
    fn a_dark_picture_is_lifted_and_a_colourless_one_has_none() {
        let (r, g, b) = accent(&picture(64, |_, _| [40, 10, 60]), 64).unwrap();
        assert!(b >= 0.79 && r < b && g < r, "{r} {g} {b}");
        assert_eq!(accent(&picture(64, |_, _| [90, 90, 90]), 64), None);
        assert_eq!(accent(&picture(64, |_, _| [0, 0, 0]), 64), None);
        assert_eq!(accent(&picture(64, |_, _| [255, 255, 255]), 64), None);
        assert_eq!(accent(&[], 64), None);
    }
}
