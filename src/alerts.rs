//! When a chip should tell about something that is coming: the next calendar event, rain in the next few
//! hours, a Claude limit that is nearly used. Each is told once, then not again until it has gone and come back.

use crate::calendar;
use crate::ics::{Event, Moment};
use crate::claude_usage::{Limits, Window};
use crate::live::Kind;
use crate::weather::{self, Weather};

/// An event is told about this many minutes before it starts.
pub const EVENT_LEAD: i64 = 5;
/// How many hours ahead the rain is looked for.
const RAIN_HOURS: usize = 3;
/// A limit is told about at these shares of it used, and told about again once it has dropped under `RESET`.
const LEVELS: [f32; 2] = [90.0, 100.0];
const RESET: f32 = 85.0;

#[derive(Default)]
pub struct Alerts {
    event: Option<(String, Moment)>,
    rain: Option<String>,
    limits: [usize; 2],
}

impl Alerts {
    /// The chip for an event that starts within `EVENT_LEAD` minutes, the first time it is looked at.
    pub fn event(&mut self, events: &[Event], now: Moment) -> Option<Kind> {
        let (event, minutes) = calendar::next_up(events, now)?;
        if !(0..=EVENT_LEAD).contains(&minutes) {
            return None;
        }
        let key = (event.title.clone(), event.start);
        if self.event.as_ref() == Some(&key) {
            return None;
        }
        self.event = Some(key);
        let title = if event.title.is_empty() { "Untitled".to_string() } else { event.title.clone() };
        Some(Kind::Event { title, minutes })
    }

    /// The chip for rain, snow or a storm in the next few hours when it is not already falling.
    pub fn rain(&mut self, weather: &Weather) -> Option<Kind> {
        let falling = |code: u8| matches!(weather::kind(code), weather::Kind::Rain | weather::Kind::Snow | weather::Kind::Storm);
        if falling(weather.code) {
            self.rain = None;
            return None;
        }
        let next = (1..=RAIN_HOURS).filter_map(|i| weather.hours.get(weather.now_index + i)).find(|h| falling(h.code));
        let Some(hour) = next else {
            self.rain = None;
            return None;
        };
        if self.rain.as_deref() == Some(hour.label.as_str()) {
            return None;
        }
        self.rain = Some(hour.label.clone());
        let what = match weather::kind(hour.code) {
            weather::Kind::Snow => "Snow",
            weather::Kind::Storm => "Storm",
            _ => "Rain",
        };
        Some(Kind::Rain { what, when: hour.label.clone() })
    }

    /// The chip for a limit that has just passed 90 % or 100 % used.
    pub fn limits(&mut self, limits: &Limits) -> Option<Kind> {
        let mut chip = None;
        for (i, (name, window)) in [("5 hour limit", limits.five_hour), ("Week limit", limits.week)].into_iter().enumerate() {
            let Some(Window { used, .. }) = window else { continue };
            if used < RESET {
                self.limits[i] = 0;
                continue;
            }
            let level = LEVELS.iter().filter(|&&l| used >= l).count();
            if level > self.limits[i] {
                self.limits[i] = level;
                // Two crossing together say the fuller one: both are marked as told.
                if !matches!(chip, Some(Kind::Limit { percent, .. }) if percent >= used.round() as u32) {
                    chip = Some(Kind::Limit { name, percent: used.round() as u32 });
                }
            }
        }
        chip
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weather::HourCell;

    fn event(title: &str, hour: u32, minute: u32) -> Event {
        let start = Moment::new(2026, 12, 9, hour, minute);
        Event { start, end: Moment::new(2026, 12, 9, hour + 1, minute), title: title.into(), all_day: false, location: String::new() }
    }

    #[test]
    fn an_event_is_told_about_once_when_it_is_close() {
        let mut alerts = Alerts::default();
        let events = [event("Standup", 10, 0)];
        assert!(alerts.event(&events, Moment::new(2026, 12, 9, 9, 40)).is_none(), "twenty minutes is too far");
        assert_eq!(alerts.event(&events, Moment::new(2026, 12, 9, 9, 55)), Some(Kind::Event { title: "Standup".into(), minutes: 5 }));
        assert!(alerts.event(&events, Moment::new(2026, 12, 9, 9, 57)).is_none(), "not again");
        // The next event is a new one.
        let later = [event("Review", 11, 0)];
        assert!(alerts.event(&later, Moment::new(2026, 12, 9, 10, 56)).is_some());
    }

    fn weather(codes: &[u8], now: usize) -> Weather {
        Weather {
            temp: 5,
            code: codes[now],
            is_day: true,
            city: "Paris".into(),
            high: 8,
            low: 2,
            hours: codes.iter().enumerate().map(|(i, &code)| HourCell { label: format!("{} PM", i + 1), temp: 5, code, is_day: true }).collect(),
            now_index: now,
            minute: 0,
            hour: 12,
            sunrise: None,
            sunset: None,
            feels: 4,
            humidity: None,
            wind_kmh: None,
            wind_from: None,
            pressure: None,
            uv: None,
            rain_chance: None,
            fetched: std::time::Instant::now(),
        }
    }

    #[test]
    fn rain_is_told_once_per_onset_and_not_while_it_falls() {
        let mut alerts = Alerts::default();
        let dry_then_rain = weather(&[1, 1, 1, 61, 1], 1);
        assert_eq!(alerts.rain(&dry_then_rain), Some(Kind::Rain { what: "Rain", when: "4 PM".into() }));
        assert!(alerts.rain(&dry_then_rain).is_none(), "once");
        assert!(alerts.rain(&weather(&[1, 1, 1, 1, 1], 1)).is_none());
        assert!(alerts.rain(&dry_then_rain).is_some(), "it comes back after a dry spell");
        assert!(alerts.rain(&weather(&[1, 61, 61, 61, 1], 1)).is_none(), "already raining");
        assert_eq!(alerts.rain(&weather(&[1, 1, 71, 1, 1], 1)), Some(Kind::Rain { what: "Snow", when: "3 PM".into() }));
    }

    #[test]
    fn a_limit_is_told_at_ninety_and_at_the_top_and_again_after_it_resets() {
        let mut alerts = Alerts::default();
        let used = |five: f32, week: f32| Limits { five_hour: Some(Window { used: five, resets_at_ms: None }), week: Some(Window { used: week, resets_at_ms: None }), at_ms: 0 };
        assert!(alerts.limits(&used(40.0, 10.0)).is_none());
        assert_eq!(alerts.limits(&used(92.0, 10.0)), Some(Kind::Limit { name: "5 hour limit", percent: 92 }));
        assert!(alerts.limits(&used(94.0, 10.0)).is_none(), "once at this level");
        assert_eq!(alerts.limits(&used(100.0, 10.0)), Some(Kind::Limit { name: "5 hour limit", percent: 100 }));
        assert!(alerts.limits(&used(20.0, 10.0)).is_none(), "it reset");
        assert!(alerts.limits(&used(91.0, 10.0)).is_some(), "so it is told again");
        assert_eq!(alerts.limits(&used(20.0, 95.0)), Some(Kind::Limit { name: "Week limit", percent: 95 }));
    }
}
