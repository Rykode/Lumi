//! The colour themes: each is an accent. The surfaces and text are the same neutral ramp in all of them.

use crate::gfx::Look;

pub const NAMES: [&str; 9] = ["Blue", "Teal", "Green", "Orange", "Pink", "Violet", "Yellow", "Silver", "Custom"];

/// The accent of each theme, which is also its colour in the settings swatches.
const ACCENTS: [(f32, f32, f32); 8] = [
    (0.50, 0.69, 1.0),
    (0.30, 0.82, 0.85),
    (0.45, 0.85, 0.55),
    (1.0, 0.66, 0.35),
    (1.0, 0.52, 0.68),
    (0.69, 0.58, 1.0),
    (1.0, 0.82, 0.35),
    (0.86, 0.88, 0.91),
];


/// The accent of `theme`; the custom one (8) is a soft colour of the given hue in degrees.
pub fn accent(theme: u16, hue: u16) -> (f32, f32, f32) {
    if theme >= 8 { from_hue(hue) } else { ACCENTS[theme as usize] }
}

/// The colours of `theme`; the weights and the rest of the look stay as they are.
pub fn look(theme: u16, hue: u16) -> Look {
    Look { accent: accent(theme, hue), ..Look::default() }
}

/// A colour as soft and light as the named accents, at hue `degrees`.
fn from_hue(degrees: u16) -> (f32, f32, f32) {
    let (sat, val) = (0.55_f32, 1.0_f32);
    let h = f32::from(degrees % 360) / 60.0;
    let c = val * sat;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = val - c;
    (r + m, g + m, b + m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_theme_is_the_shipped_look() {
        let (shipped, first) = (Look::default(), look(0, 0));
        assert_eq!(first.accent, shipped.accent);
        // Only the accent changes between themes: the surfaces and the text are one neutral ramp.
        for i in 0..9u16 {
            let l = look(i, 165);
            assert_eq!((l.track, l.hour, l.suffix), (shipped.track, shipped.hour, shipped.suffix));
        }
    }

    #[test]
    fn every_theme_has_a_name_and_distinct_accent() {
        for i in 0..9u16 {
            for j in 0..i {
                assert_ne!(accent(i, 165), accent(j, 165), "{} and {}", NAMES[i as usize], NAMES[j as usize]);
            }
        }
        assert_eq!(accent(99, 165), accent(8, 165), "out of range is the custom colour");
        assert_ne!(accent(8, 20), accent(8, 200), "the hue moves it");
    }
}
