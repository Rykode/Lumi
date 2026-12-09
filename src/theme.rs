//! The colour themes: each is an accent. The surfaces and text are the same neutral ramp in all of them.

use crate::gfx::Look;

pub const NAMES: [&str; 8] = ["Blue", "Teal", "Green", "Orange", "Pink", "Violet", "Yellow", "Silver"];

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


pub fn accent(theme: u16) -> (f32, f32, f32) {
    ACCENTS[theme.min(7) as usize]
}

/// The colours of `theme`; the weights and the rest of the look stay as they are.
pub fn look(theme: u16) -> Look {
    Look { accent: ACCENTS[theme.min(7) as usize], ..Look::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_theme_is_the_shipped_look() {
        let (shipped, first) = (Look::default(), look(0));
        assert_eq!(first.accent, shipped.accent);
        // Only the accent changes between themes: the surfaces and the text are one neutral ramp.
        for i in 0..8u16 {
            let l = look(i);
            assert_eq!((l.track, l.hour, l.suffix), (shipped.track, shipped.hour, shipped.suffix));
        }
    }

    #[test]
    fn every_theme_has_a_name_and_distinct_accent() {
        for i in 0..8u16 {
            for j in 0..i {
                assert_ne!(accent(i), accent(j), "{} and {}", NAMES[i as usize], NAMES[j as usize]);
            }
        }
        assert_eq!(accent(99), accent(7), "out of range is clamped");
    }
}
