/// A card of the open notch's dashboard. `x` is measured from the notch's centre, `y` from its top.
#[derive(Clone, Copy)]
pub struct Card {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const CLOCK: Card = Card { x: -246.0, y: 14.0, w: 196.0, h: 142.0 };
pub const WEATHER: Card = Card { x: -42.0, y: 14.0, w: 150.0, h: 142.0 };
pub const SYSTEM: Card = Card { x: 116.0, y: 14.0, w: 130.0, h: 142.0 };
/// The music player, a full-width row under the other cards.
pub const MEDIA: Card = Card { x: -246.0, y: 164.0, w: 492.0, h: 66.0 };

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Control {
    Previous,
    PlayPause,
    Next,
}

impl Control {
    pub const ALL: [Control; 3] = [Control::Previous, Control::PlayPause, Control::Next];

    /// Centre of the button and the radius that hits it, in DIPs from the notch's centre.
    pub fn spot(self) -> (f32, f32, f32) {
        let y = MEDIA.y + 33.0;
        match self {
            Control::Previous => (MEDIA.x + 372.0, y, 15.0),
            Control::PlayPause => (MEDIA.x + 418.0, y, 19.0),
            Control::Next => (MEDIA.x + 464.0, y, 15.0),
        }
    }

    pub fn at(dx: f32, dy: f32) -> Option<Control> {
        Control::ALL.into_iter().find(|c| {
            let (cx, cy, r) = c.spot();
            (dx - cx).powi(2) + (dy - cy).powi(2) <= r * r
        })
    }
}

impl Card {
    pub fn contains(&self, dx: f32, dy: f32) -> bool {
        dx >= self.x && dx <= self.x + self.w && dy >= self.y && dy <= self.y + self.h
    }
}

/// Seconds for the wave's crests to travel one wavelength.
pub const WAVE_PERIOD: f32 = 1.6;

/// Points of the music progress wave from `x0` to `x1` around the line `cy`.
/// `phase` (radians) slides the crests along; the height eases in over the first few pixels
/// so the line starts flat under its round cap.
pub fn wave(x0: f32, x1: f32, cy: f32, amplitude: f32, wavelength: f32, phase: f32, step: f32) -> Vec<(f32, f32)> {
    let (step, wavelength) = (step.max(0.1), wavelength.max(1.0));
    let count = ((x1 - x0) / step).ceil().max(1.0) as usize;
    (0..=count)
        .map(|i| {
            let x = (x0 + i as f32 * step).min(x1);
            let ease = ((x - x0) / (wavelength / 4.0)).clamp(0.0, 1.0);
            (x, cy + amplitude * ease * (std::f32::consts::TAU * (x - x0) / wavelength - phase).sin())
        })
        .collect()
}

pub fn greeting(hour: u16) -> &'static str {
    match hour {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        18..=21 => "Good evening",
        _ => "Good night",
    }
}

/// "3d 4h", "5h 12m" or "12m".
pub fn uptime(seconds: u64) -> String {
    let (days, hours, minutes) = (seconds / 86_400, seconds / 3_600 % 24, seconds / 60 % 60);
    match (days, hours) {
        (0, 0) => format!("{minutes}m"),
        (0, _) => format!("{hours}h {minutes}m"),
        _ => format!("{days}d {hours}h"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wave_stays_within_its_height_and_starts_flat() {
        let points = wave(10.0, 110.0, 50.0, 3.0, 40.0, 1.0, 1.0);
        assert_eq!(points.first().map(|p| p.0), Some(10.0));
        assert_eq!(points.last().map(|p| p.0), Some(110.0));
        assert!(points.iter().all(|p| (p.1 - 50.0).abs() <= 3.0 + 1e-4));
        assert!((points[0].1 - 50.0).abs() < 1e-3, "a wave starts on the centre line");
        // A different phase moves the crests; no amplitude gives a straight line.
        assert_ne!(points[40].1, wave(10.0, 110.0, 50.0, 3.0, 40.0, 2.0, 1.0)[40].1);
        assert!(wave(10.0, 110.0, 50.0, 0.0, 40.0, 1.0, 1.0).iter().all(|p| p.1 == 50.0));
    }

    #[test]
    fn greeting_follows_the_hour() {
        assert_eq!(greeting(4), "Good night");
        assert_eq!(greeting(5), "Good morning");
        assert_eq!(greeting(12), "Good afternoon");
        assert_eq!(greeting(18), "Good evening");
        assert_eq!(greeting(22), "Good night");
        assert_eq!(greeting(0), "Good night");
    }

    #[test]
    fn uptime_picks_two_units() {
        assert_eq!(uptime(59), "0m");
        assert_eq!(uptime(12 * 60), "12m");
        assert_eq!(uptime(5 * 3600 + 12 * 60 + 30), "5h 12m");
        assert_eq!(uptime(3 * 86_400 + 4 * 3600 + 59 * 60), "3d 4h");
    }

    #[test]
    fn cards_fit_inside_the_open_body_without_overlapping() {
        let cards = [CLOCK, WEATHER, SYSTEM];
        for c in cards.into_iter().chain([MEDIA]) {
            assert!(c.x >= -260.0 + 14.0 - 0.01 && c.x + c.w <= 260.0 - 14.0 + 0.01);
            assert!(c.y >= 12.0 && c.y + c.h <= 242.0 - 12.0);
        }
        for pair in cards.windows(2) {
            let gap = pair[1].x - (pair[0].x + pair[0].w);
            assert!((gap - 8.0).abs() < 0.01, "gap {gap}");
        }
        assert!((MEDIA.y - (CLOCK.y + CLOCK.h) - 8.0).abs() < 0.01);
        assert!(WEATHER.contains(0.0, 60.0));
        assert!(!WEATHER.contains(-100.0, 60.0));
    }

    #[test]
    fn buttons_sit_inside_the_player_and_do_not_overlap() {
        for c in Control::ALL {
            let (cx, cy, r) = c.spot();
            assert!(MEDIA.contains(cx - r, cy - r) && MEDIA.contains(cx + r, cy + r), "{c:?}");
            assert_eq!(Control::at(cx, cy), Some(c));
        }
        let (px, py, _) = Control::PlayPause.spot();
        assert_eq!(Control::at(px, py + 40.0), None);
        assert_eq!(Control::at(0.0, 0.0), None);
    }
}
