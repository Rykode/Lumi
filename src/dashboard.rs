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
/// More music options, shown under the player when it is clicked.
pub const OPTIONS: Card = Card { x: -246.0, y: 238.0, w: 492.0, h: 58.0 };

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Button {
    Previous,
    PlayPause,
    Next,
    Shuffle,
    Repeat,
    Back,
    Forward,
    Mute,
}

impl Button {
    pub const ALL: [Button; 8] = [
        Button::Previous,
        Button::PlayPause,
        Button::Next,
        Button::Shuffle,
        Button::Repeat,
        Button::Back,
        Button::Forward,
        Button::Mute,
    ];

    /// Centre of the button and the radius that hits it, in DIPs from the notch's centre.
    pub fn spot(self) -> (f32, f32, f32) {
        let (player, dock) = (MEDIA.y + 33.0, OPTIONS.y + 29.0);
        match self {
            Button::Previous => (MEDIA.x + 372.0, player, 15.0),
            Button::PlayPause => (MEDIA.x + 418.0, player, 19.0),
            Button::Next => (MEDIA.x + 464.0, player, 15.0),
            Button::Shuffle => (OPTIONS.x + 34.0, dock, 16.0),
            Button::Repeat => (OPTIONS.x + 78.0, dock, 16.0),
            Button::Back => (OPTIONS.x + 136.0, dock, 17.0),
            Button::Forward => (OPTIONS.x + 192.0, dock, 17.0),
            Button::Mute => (OPTIONS.x + 246.0, dock, 16.0),
        }
    }

    pub fn in_dock(self) -> bool {
        matches!(self, Button::Shuffle | Button::Repeat | Button::Back | Button::Forward | Button::Mute)
    }
}

/// A horizontal slider: its ends and its line, in DIPs from the notch's centre.
#[derive(Clone, Copy)]
pub struct Slider {
    pub x0: f32,
    pub x1: f32,
    pub y: f32,
}

impl Slider {
    /// 0.0 to 1.0 for a pointer at `dx`, clamped to the ends.
    pub fn value_at(&self, dx: f32) -> f32 {
        ((dx - self.x0) / (self.x1 - self.x0)).clamp(0.0, 1.0)
    }

    fn hit(&self, dx: f32, dy: f32) -> bool {
        dx >= self.x0 - 8.0 && dx <= self.x1 + 8.0 && (dy - self.y).abs() <= 11.0
    }
}

/// The music progress line in the player.
pub const SEEK: Slider = Slider { x0: MEDIA.x + 72.0, x1: MEDIA.x + 292.0, y: MEDIA.y + 52.0 };
/// The system volume line in the dock.
pub const VOLUME: Slider = Slider { x0: OPTIONS.x + 272.0, x1: OPTIONS.x + 466.0, y: OPTIONS.y + 29.0 };

/// What a pointer is over.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Button(Button),
    Seek,
    Volume,
    /// The rest of the player row, which opens and closes the dock.
    Player,
}

/// Which parts of the open notch are drawn, and so can be hit.
#[derive(Clone, Copy)]
pub struct Shown {
    pub player: bool,
    pub dock: bool,
}

pub fn hit(dx: f32, dy: f32, shown: Shown) -> Option<Hit> {
    let buttons = Button::ALL.into_iter().filter(|b| if b.in_dock() { shown.dock } else { shown.player });
    for button in buttons {
        let (cx, cy, r) = button.spot();
        if (dx - cx).powi(2) + (dy - cy).powi(2) <= r * r {
            return Some(Hit::Button(button));
        }
    }
    if shown.dock && VOLUME.hit(dx, dy) {
        return Some(Hit::Volume);
    }
    if shown.player && SEEK.hit(dx, dy) {
        return Some(Hit::Seek);
    }
    (shown.player && MEDIA.contains(dx, dy)).then_some(Hit::Player)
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
        let dock_bottom = OPTIONS.y + OPTIONS.h;
        assert!(dock_bottom <= 308.0 - 12.0);
        assert!((OPTIONS.y - (MEDIA.y + MEDIA.h) - 8.0).abs() < 0.01);
        for pair in cards.windows(2) {
            let gap = pair[1].x - (pair[0].x + pair[0].w);
            assert!((gap - 8.0).abs() < 0.01, "gap {gap}");
        }
        assert!((MEDIA.y - (CLOCK.y + CLOCK.h) - 8.0).abs() < 0.01);
        assert!(WEATHER.contains(0.0, 60.0));
        assert!(!WEATHER.contains(-100.0, 60.0));
    }

    const BOTH: Shown = Shown { player: true, dock: true };

    #[test]
    fn buttons_sit_inside_their_row_and_do_not_overlap() {
        for b in Button::ALL {
            let (cx, cy, r) = b.spot();
            let row = if b.in_dock() { OPTIONS } else { MEDIA };
            assert!(row.contains(cx - r, cy - r) && row.contains(cx + r, cy + r), "{b:?}");
            assert_eq!(hit(cx, cy, BOTH), Some(Hit::Button(b)), "{b:?}");
        }
        for pair in Button::ALL.iter().enumerate().flat_map(|(i, a)| Button::ALL[i + 1..].iter().map(move |b| (a, b))) {
            let (a, b) = (pair.0.spot(), pair.1.spot());
            let gap = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
            assert!(gap >= a.2 + b.2, "{:?} overlaps {:?}", pair.0, pair.1);
        }
    }

    #[test]
    fn sliders_and_the_player_row_are_hit_in_order() {
        let mid = |s: Slider| (s.x0 + s.x1) / 2.0;
        assert_eq!(hit(mid(SEEK), SEEK.y, BOTH), Some(Hit::Seek));
        assert_eq!(hit(mid(VOLUME), VOLUME.y, BOTH), Some(Hit::Volume));
        assert_eq!(hit(MEDIA.x + 40.0, MEDIA.y + 33.0, BOTH), Some(Hit::Player));
        // Parts that are not drawn cannot be hit.
        assert_eq!(hit(mid(VOLUME), VOLUME.y, Shown { player: true, dock: false }), None);
        assert_eq!(hit(mid(SEEK), SEEK.y, Shown { player: false, dock: false }), None);
        assert_eq!(hit(0.0, 0.0, BOTH), None);
    }

    #[test]
    fn a_slider_clamps_to_its_ends() {
        assert_eq!(VOLUME.value_at(VOLUME.x0 - 50.0), 0.0);
        assert_eq!(VOLUME.value_at(VOLUME.x1 + 50.0), 1.0);
        assert!((VOLUME.value_at((VOLUME.x0 + VOLUME.x1) / 2.0) - 0.5).abs() < 1e-5);
    }
}
