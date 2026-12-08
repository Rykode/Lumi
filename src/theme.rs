//! The colour themes: each is an accent and a tint for the cards, from which the whole look follows.

use crate::gfx::Look;

pub const NAMES: [&str; 8] = ["Midnight", "Ocean", "Forest", "Sunset", "Rose", "Violet", "Gold", "Mono"];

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

/// A dark card colour with a hint of each theme's hue.
const CARDS: [(f32, f32, f32); 8] = [
    (0.075, 0.085, 0.105),
    (0.06, 0.09, 0.10),
    (0.07, 0.095, 0.08),
    (0.10, 0.085, 0.075),
    (0.10, 0.075, 0.09),
    (0.085, 0.075, 0.11),
    (0.10, 0.09, 0.07),
    (0.09, 0.09, 0.09),
];

fn mix(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> (f32, f32, f32) {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

pub fn accent(theme: u16) -> (f32, f32, f32) {
    ACCENTS[theme.min(7) as usize]
}

/// The colours of `theme`; the weights and the rest of the look stay as they are.
pub fn look(theme: u16) -> Look {
    let i = theme.min(7) as usize;
    let (accent, card) = (ACCENTS[i], CARDS[i]);
    Look {
        minute: accent,
        accent,
        colon: mix((0.1, 0.1, 0.12), accent, 0.55),
        suffix: mix((0.5, 0.55, 0.62), accent, 0.28),
        card,
        card_active: mix(card, accent, 0.14),
        track: mix((0.14, 0.15, 0.17), accent, 0.14),
        ..Look::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_theme_is_the_shipped_look() {
        let (shipped, first) = (Look::default(), look(0));
        assert_eq!(first.accent, shipped.accent);
        assert_eq!(first.card, shipped.card);
        // The derived colours stay close to the ones the look had before themes existed.
        let near = |a: (f32, f32, f32), b: (f32, f32, f32)| (a.0 - b.0).abs() < 0.06 && (a.1 - b.1).abs() < 0.06 && (a.2 - b.2).abs() < 0.06;
        assert!(near(first.track, shipped.track), "{:?}", first.track);
        assert!(near(first.card_active, shipped.card_active), "{:?}", first.card_active);
        assert!(near(first.suffix, shipped.suffix), "{:?}", first.suffix);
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
