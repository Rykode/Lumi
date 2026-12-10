//! When Lumi holds its chips and sounds back: a daily quiet span and a snooze. What arrives meanwhile is counted,
//! so a summary can say so when it ends.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

#[derive(Default)]
pub struct Hush {
    /// The hours of the quiet span (from, until); the same two hours means no span.
    quiet: Option<(u8, u8)>,
    snoozed: Option<SystemTime>,
    missed: usize,
    was_hushed: bool,
}

impl Hush {
    pub fn set_quiet(&mut self, hours: Option<(u8, u8)>) {
        self.quiet = hours;
    }

    pub fn snooze_until(&mut self, until: SystemTime) {
        self.snoozed = Some(until);
    }

    pub fn stop_snooze(&mut self) {
        self.snoozed = None;
    }

    /// Does what the Snooze list picked; `local_minutes` is the time of day now, for "until tomorrow".
    pub fn apply(&mut self, choice: Snooze, local_minutes: u32, now: SystemTime) {
        match choice {
            Snooze::Minutes(m) => self.snooze_until(now + Duration::from_secs(u64::from(m) * 60)),
            Snooze::Tomorrow => self.snooze_until(tomorrow_morning(local_minutes, now)),
            Snooze::Stop => self.stop_snooze(),
        }
    }

    pub fn snoozed_until(&self) -> Option<SystemTime> {
        self.snoozed
    }

    /// Whether it is quiet at local `hour`, or snoozed at `now`.
    pub fn hushed(&self, hour: u8, now: SystemTime) -> bool {
        let quiet = self.quiet.is_some_and(|(from, until)| match from.cmp(&until) {
            std::cmp::Ordering::Equal => false,
            std::cmp::Ordering::Less => (from..until).contains(&hour),
            std::cmp::Ordering::Greater => hour >= from || hour < until,
        });
        quiet || self.snoozed.is_some_and(|t| now < t)
    }

    /// One notification came in while hushed.
    pub fn note_missed(&mut self) {
        self.missed += 1;
    }

    /// Looks once; the moment hushing ends with something missed it says how many, once.
    pub fn tick(&mut self, hour: u8, now: SystemTime) -> Option<usize> {
        let hushed = self.hushed(hour, now);
        let ended = self.was_hushed && !hushed;
        self.was_hushed = hushed;
        if self.snoozed.is_some_and(|t| now >= t) {
            self.snoozed = None;
        }
        (ended && self.missed > 0).then(|| std::mem::take(&mut self.missed))
    }
}

static SNOOZED: AtomicBool = AtomicBool::new(false);

/// Tells the drawing whether a snooze is on, which it cannot ask the hush itself.
pub fn publish(hush: &Hush) {
    SNOOZED.store(hush.snoozed_until().is_some(), Ordering::Relaxed);
}

/// For previews: shows the Snooze button as on or off.
#[cfg(test)]
pub fn publish_for_preview(on: bool) {
    SNOOZED.store(on, Ordering::Relaxed);
}

pub fn snoozed() -> bool {
    SNOOZED.load(Ordering::Relaxed)
}

/// What the Snooze button's list can do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Snooze {
    Minutes(u32),
    Tomorrow,
    Stop,
}

/// The rows of that list; the way out only while a snooze is on.
pub fn snooze_choices(active: bool) -> Vec<(&'static str, Snooze)> {
    let mut rows = vec![("30 minutes", Snooze::Minutes(30)), ("1 hour", Snooze::Minutes(60)), ("Until tomorrow morning", Snooze::Tomorrow)];
    if active {
        rows.push(("Stop snoozing", Snooze::Stop));
    }
    rows
}

/// Opens the list at the pointer. What was picked, if anything.
pub fn choose_snooze(active: bool) -> Option<Snooze> {
    use crate::picker::{self, Item, Mark};
    let rows = snooze_choices(active);
    let items = rows.iter().map(|(label, _)| Item::new((*label).to_string(), Mark::None, true)).collect();
    picker::choose("Snooze notifications", items).and_then(|at| rows.get(at).map(|r| r.1))
}

/// What to do with a notification that arrived.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    /// Put it on the island, with its sound.
    Show,
    /// It is quiet: only the history gets it, and it is counted for the summary.
    Hold,
    /// Pop-ups for notifications are off: only the history gets it.
    Skip,
}

pub fn route(hushed: bool, pop_notify: bool) -> Route {
    match (pop_notify, hushed) {
        (false, _) => Route::Skip,
        (true, true) => Route::Hold,
        (true, false) => Route::Show,
    }
}

/// The next 08:00, from local `local_minutes` after midnight, as a time.
pub fn tomorrow_morning(local_minutes: u32, now: SystemTime) -> SystemTime {
    const MORNING: u32 = 8 * 60;
    let wait = if local_minutes < MORNING { MORNING - local_minutes } else { 24 * 60 - local_minutes + MORNING };
    now + Duration::from_secs(u64::from(wait) * 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hush(quiet: Option<(u8, u8)>) -> Hush {
        let mut h = Hush::default();
        h.set_quiet(quiet);
        h
    }

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    #[test]
    fn the_snooze_list_offers_the_lengths_and_a_way_out_only_while_snoozing() {
        let idle: Vec<&str> = snooze_choices(false).iter().map(|c| c.0).collect();
        assert_eq!(idle, ["30 minutes", "1 hour", "Until tomorrow morning"]);
        let active = snooze_choices(true);
        assert_eq!(active.last().map(|c| c.1), Some(Snooze::Stop));
        assert_eq!(active.len(), 4);
    }

    #[test]
    fn a_snooze_choice_sets_or_ends_the_snooze() {
        let mut h = hush(None);
        let now = at(10_000);
        h.apply(Snooze::Minutes(30), 12 * 60, now);
        assert_eq!(h.snoozed_until(), Some(at(10_000 + 1800)));
        h.apply(Snooze::Tomorrow, 23 * 60, now);
        assert_eq!(h.snoozed_until(), Some(at(10_000 + 9 * 3600)));
        h.apply(Snooze::Stop, 12 * 60, now);
        assert!(h.snoozed_until().is_none());
    }

    #[test]
    fn a_notification_is_shown_held_or_skipped() {
        assert_eq!(route(false, true), Route::Show);
        assert_eq!(route(true, true), Route::Hold, "quiet: kept for the summary");
        assert_eq!(route(true, false), Route::Skip, "no pop-ups wanted, nothing to summarise");
        assert_eq!(route(false, false), Route::Skip);
    }

    #[test]
    fn a_night_span_runs_past_midnight() {
        let h = hush(Some((22, 7)));
        for hour in [22, 23, 0, 3, 6] {
            assert!(h.hushed(hour, at(0)), "{hour}");
        }
        for hour in [7, 12, 21] {
            assert!(!h.hushed(hour, at(0)), "{hour}");
        }
    }

    #[test]
    fn a_day_span_and_the_edges() {
        let h = hush(Some((9, 17)));
        assert!(h.hushed(9, at(0)) && h.hushed(16, at(0)));
        assert!(!h.hushed(17, at(0)) && !h.hushed(8, at(0)), "the end hour is already over");
    }

    #[test]
    fn the_same_start_and_end_never_hushes_and_no_schedule_never_does() {
        assert!(!hush(Some((6, 6))).hushed(6, at(0)));
        assert!(!hush(None).hushed(3, at(0)));
    }

    #[test]
    fn a_snooze_holds_until_its_time() {
        let mut h = hush(None);
        h.snooze_until(at(1000));
        assert!(h.hushed(12, at(999)));
        assert!(!h.hushed(12, at(1000)), "at its time it is over");
        assert_eq!(h.snoozed_until(), Some(at(1000)));
        h.stop_snooze();
        assert!(!h.hushed(12, at(10)) && h.snoozed_until().is_none());
    }

    #[test]
    fn the_summary_comes_once_when_hushing_ends() {
        let mut h = hush(Some((22, 7)));
        assert_eq!(h.tick(23, at(0)), None);
        h.note_missed();
        h.note_missed();
        h.note_missed();
        assert_eq!(h.tick(3, at(0)), None, "still quiet");
        assert_eq!(h.tick(7, at(0)), Some(3), "the morning says how many came in");
        assert_eq!(h.tick(8, at(0)), None, "and only once");
    }

    #[test]
    fn nothing_missed_means_no_summary() {
        let mut h = hush(Some((22, 7)));
        h.tick(23, at(0));
        assert_eq!(h.tick(8, at(0)), None);
    }

    #[test]
    fn ending_a_snooze_early_brings_the_summary() {
        let mut h = hush(None);
        h.snooze_until(at(5000));
        h.tick(12, at(10));
        h.note_missed();
        h.stop_snooze();
        assert_eq!(h.tick(12, at(20)), Some(1));
    }

    #[test]
    fn until_tomorrow_means_the_next_eight_in_the_morning() {
        let hour = 3600;
        assert_eq!(tomorrow_morning(23 * 60 + 30, at(0)), at(8 * hour + hour / 2));
        assert_eq!(tomorrow_morning(7 * 60, at(0)), at(hour));
        assert_eq!(tomorrow_morning(8 * 60, at(0)), at(24 * hour), "at eight sharp it means the next day");
    }
}
