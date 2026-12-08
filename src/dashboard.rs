/// A card of the open notch's dashboard. `x` is measured from the notch's centre, `y` from its top.
#[derive(Clone, Copy)]
pub struct Card {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const CLOCK: Card = Card { x: -246.0, y: 16.0, w: 196.0, h: 146.0 };
pub const WEATHER: Card = Card { x: -42.0, y: 16.0, w: 150.0, h: 146.0 };
pub const SYSTEM: Card = Card { x: 116.0, y: 16.0, w: 130.0, h: 146.0 };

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
        for c in cards {
            assert!(c.x >= -260.0 + 14.0 - 0.01 && c.x + c.w <= 260.0 - 14.0 + 0.01);
            assert!(c.y >= 12.0 && c.y + c.h <= 176.0 - 12.0);
        }
        for pair in cards.windows(2) {
            let gap = pair[1].x - (pair[0].x + pair[0].w);
            assert!((gap - 8.0).abs() < 0.01, "gap {gap}");
        }
        assert!(WEATHER.contains(0.0, 60.0));
        assert!(!WEATHER.contains(-100.0, 60.0));
    }
}
