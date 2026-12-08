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
