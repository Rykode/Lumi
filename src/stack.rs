//! The notifications on the island, newest first. The newest shows as the chip and the next ones as a
//! list under it, as many as the stack size allows; the rest wait out of sight, their time not started,
//! and come in from the bottom as room is made.

use std::time::{Duration, Instant};

use crate::notifications::Notice;

/// How many notifications are kept at most, shown or waiting.
pub const KEPT: usize = 50;
/// How long a row takes to slide away and fade, or to slide in.
pub const LEAVE: Duration = Duration::from_millis(280);

pub struct Item {
    pub notice: Notice,
    /// How many notifications from the same app with the same title this stands for.
    count: u32,
    /// The ids of the earlier ones it took in, for clearing them from Windows' list too.
    also: Vec<u32>,
    hold: Duration,
    /// When it goes; none while it waits to be shown.
    pub until: Option<Instant>,
    /// When it came into the list from the bottom.
    entered: Option<Instant>,
}

struct Leaving {
    notice: Notice,
    /// Where it was in the list under the chip.
    slot: usize,
    at: Instant,
}

impl Item {
    /// The notification as the island shows it: the latest one, with the count after its title.
    pub fn shown(&self) -> Notice {
        let mut notice = self.notice.clone();
        if self.count > 1 {
            notice.title = format!("{} \u{d7}{}", notice.title, self.count);
        }
        notice
    }
}

/// A row of the list under the chip: a notification, how far it has gone (0 here, 1 gone) and how far it
/// has come in (0 just starting, 1 in place).
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub notice: Notice,
    pub leave: f32,
    pub enter: f32,
}

#[derive(Default)]
pub struct Stack {
    items: Vec<Item>,
    leaving: Vec<Leaving>,
    /// How many are shown (the chip and the list under it).
    cap: usize,
}

impl Stack {
    /// The stack size from the settings. A smaller one sends the last ones back to waiting.
    pub fn set_cap(&mut self, cap: usize, now: Instant) {
        self.cap = cap.max(1);
        self.settle(now);
    }

    /// The ones that are shown run their time; the ones pushed out of sight stop it, and start it afresh
    /// when they come back, so every notification is on show for its whole time.
    fn settle(&mut self, now: Instant) {
        let cap = self.cap.max(1);
        for (at, item) in self.items.iter_mut().enumerate() {
            match (at < cap, item.until) {
                (true, None) => {
                    item.until = Some(now + item.hold);
                    if at > 0 {
                        item.entered = Some(now);
                    }
                }
                (false, Some(_)) => (item.until, item.entered) = (None, None),
                _ => {}
            }
        }
    }

    /// A notification arrives: it goes in front and stays for `hold` from when it is shown.
    pub fn push(&mut self, notice: Notice, now: Instant, hold: Duration) {
        // The same toast twice (Windows lists it again) is one; so are repeats from one app with one title,
        // which come in as a single notification with a count.
        let same = self.items.iter().position(|i| i.notice.id == notice.id);
        // A toast Windows lists again after it was merged into another is that one, not a new repeat.
        let relisted = self.items.iter().position(|i| i.also.contains(&notice.id));
        let group = same.or(relisted).or_else(|| self.items.iter().position(|i| !notice.title.is_empty() && i.notice.app == notice.app && i.notice.title == notice.title));
        let (mut count, mut also) = (1, Vec::new());
        if let Some(at) = group {
            let old = self.items.remove(at);
            if (1..self.cap.max(1)).contains(&at) {
                // The newest goes to the chip and the old chip drops into the list, so its row is one lower.
                self.leaving.push(Leaving { notice: old.shown(), slot: at, at: now });
            }
            (count, also) = (old.count, old.also);
            if old.notice.id != notice.id {
                if let Some(seen) = also.iter().position(|&x| x == notice.id) {
                    also.remove(seen);
                } else {
                    count += 1;
                }
                also.push(old.notice.id);
            }
        }
        self.items.insert(0, Item { notice, count, also, hold, until: None, entered: None });
        self.items.truncate(KEPT);
        self.settle(now);
    }

    /// Lets go of what has run out. Returns the ones that went; the ones from the list slide away.
    pub fn expire(&mut self, now: Instant) -> Vec<Notice> {
        let mut gone = Vec::new();
        let mut at = 0;
        self.items.retain(|i| {
            let alive = i.until.is_none_or(|u| u > now);
            if !alive {
                gone.push((at, i.shown()));
            }
            at += 1;
            alive
        });
        for (at, notice) in &gone {
            if (1..self.cap.max(1)).contains(at) {
                self.leaving.push(Leaving { notice: notice.clone(), slot: at - 1, at: now });
            }
        }
        self.settle(now);
        gone.into_iter().map(|(_, n)| n).collect()
    }

    /// Keeps the shown ones for at least `at_least` more, while the pointer is on them.
    pub fn hold(&mut self, now: Instant, at_least: Duration) {
        for until in self.items.iter_mut().filter_map(|i| i.until.as_mut()) {
            *until = (*until).max(now + at_least);
        }
    }

    /// Takes one out by its id; the next one waiting comes in.
    pub fn dismiss(&mut self, id: u32, now: Instant) -> Option<Notice> {
        let at = self.items.iter().position(|i| i.notice.id == id)?;
        let item = self.items.remove(at);
        if (1..self.cap.max(1)).contains(&at) {
            self.leaving.push(Leaving { notice: item.shown(), slot: at - 1, at: now });
        }
        self.settle(now);
        Some(item.notice)
    }

    /// The list under the chip: the shown notifications but the newest, with the ones on their way out in
    /// their places.
    pub fn rows(&mut self, now: Instant) -> Vec<Row> {
        self.leaving.retain(|l| now.saturating_duration_since(l.at) < LEAVE);
        let progress = |since: Instant| (now.saturating_duration_since(since).as_secs_f32() / LEAVE.as_secs_f32()).clamp(0.0, 1.0);
        let mut rows: Vec<Row> = self
            .items
            .iter()
            .take(self.cap.max(1))
            .skip(1)
            .map(|i| Row { notice: i.shown(), leave: 0.0, enter: i.entered.map_or(1.0, progress) })
            .collect();
        let mut gone: Vec<&Leaving> = self.leaving.iter().collect();
        gone.sort_by_key(|l| l.slot);
        for l in gone {
            rows.insert(l.slot.min(rows.len()), Row { notice: l.notice.clone(), leave: progress(l.at), enter: 1.0 });
        }
        rows
    }

    /// Whether a row is still sliding away or in.
    pub fn moving(&self, now: Instant) -> bool {
        !self.leaving.is_empty() || self.items.iter().any(|i| i.entered.is_some_and(|t| now.saturating_duration_since(t) < LEAVE))
    }

    /// How many are kept in all, the shown ones and the waiting.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// How many wait because the stack is full.
    pub fn waiting(&self) -> usize {
        self.items.len().saturating_sub(self.cap.max(1))
    }

    /// How long until the next shown notification runs out.
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        self.items.iter().filter_map(|i| i.until).map(|u| u.saturating_duration_since(now)).min()
    }

    pub fn front(&self) -> Option<&Item> {
        self.items.first()
    }

    /// The toast ids a notification stands for: its own and the repeats it took in.
    pub fn ids(&self, id: u32) -> Vec<u32> {
        self.items.iter().find(|i| i.notice.id == id).map(|i| [vec![id], i.also.clone()].concat()).unwrap_or_default()
    }

    pub fn find(&self, id: u32) -> Option<Notice> {
        self.items.iter().find(|i| i.notice.id == id).map(|i| i.notice.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(id: u32) -> Notice {
        Notice { app: "App".into(), title: format!("n{id}"), body: String::new(), id, aumid: String::new() }
    }

    fn stack(cap: usize, now: Instant) -> Stack {
        let mut s = Stack::default();
        s.set_cap(cap, now);
        s
    }

    fn ids(rows: &[Row]) -> Vec<u32> {
        rows.iter().map(|r| r.notice.id).collect()
    }

    const SEC: Duration = Duration::from_secs(1);

    #[test]
    fn the_newest_is_in_front_and_only_the_stack_size_is_shown() {
        let t = Instant::now();
        let mut s = stack(3, t);
        for id in 1..=10 {
            s.push(notice(id), t, 5 * SEC);
        }
        assert_eq!(s.front().unwrap().notice.id, 10);
        assert_eq!(ids(&s.rows(t + SEC)), [9, 8], "the chip and two rows");
        assert_eq!((s.len(), s.waiting()), (10, 7), "the others wait");
        s.push(notice(8), t, 5 * SEC);
        assert_eq!(s.len(), 10, "the same toast is not listed twice");
        assert_eq!(s.front().unwrap().notice.id, 8);
    }

    #[test]
    fn a_waiting_notification_does_not_run_out_until_it_is_shown() {
        let t = Instant::now();
        let mut s = stack(3, t);
        for id in 1..=5 {
            s.push(notice(id), t, 5 * SEC);
        }
        // Past the time of the shown ones: those go, and the waiting ones come in with their time just starting.
        let gone = s.expire(t + 6 * SEC);
        assert_eq!(gone.len(), 3);
        assert_eq!(s.len(), 2, "the two that waited are still here");
        assert_eq!(s.front().unwrap().until, Some(t + 11 * SEC));
        assert_eq!(s.expire(t + 10 * SEC).len(), 0);
        assert_eq!(s.expire(t + 12 * SEC).len(), 2);
    }

    #[test]
    fn one_pushed_out_of_sight_starts_its_time_afresh_when_it_comes_back() {
        let t = Instant::now();
        let mut s = stack(2, t);
        s.push(notice(1), t, 10 * SEC);
        s.push(notice(2), t + 4 * SEC, 10 * SEC);
        s.push(notice(3), t + 5 * SEC, 10 * SEC);
        assert_eq!(s.waiting(), 1);
        assert!(s.expire(t + 30 * SEC).len() == 2, "the shown ones go; the one in waiting stays");
        assert_eq!(s.find(1).map(|n| n.id), Some(1));
        assert_eq!(s.front().unwrap().until, Some(t + 40 * SEC), "all ten seconds, from when it came back at 30");
    }

    #[test]
    fn dismissing_one_brings_the_next_in_from_the_bottom() {
        let t = Instant::now();
        let mut s = stack(3, t);
        for id in 1..=6 {
            s.push(notice(id), t, 5 * SEC);
        }
        assert_eq!(ids(&s.rows(t + SEC)), [5, 4]);
        s.dismiss(5, t + SEC);
        let rows = s.rows(t + SEC + Duration::from_millis(140));
        assert_eq!(ids(&rows), [5, 4, 3], "the old one slides away in its place, the next waits at the bottom");
        assert!(rows[0].leave > 0.4 && rows[2].enter > 0.4 && rows[2].enter < 0.6 && rows[1].enter == 1.0);
        assert!(s.moving(t + SEC + Duration::from_millis(140)));
        let later = s.rows(t + 2 * SEC);
        assert_eq!(ids(&later), [4, 3]);
        assert!(!s.moving(t + 2 * SEC));
    }

    #[test]
    fn each_goes_after_its_own_time_and_holding_keeps_them() {
        let t = Instant::now();
        let mut s = stack(5, t);
        s.push(notice(1), t, 2 * SEC);
        s.push(notice(2), t + SEC, 2 * SEC);
        assert!(s.expire(t + SEC).is_empty());
        let gone = s.expire(t + Duration::from_millis(2500));
        assert_eq!(gone.iter().map(|n| n.id).collect::<Vec<_>>(), [1], "the older one goes first");
        s.hold(t + Duration::from_millis(2900), 2 * SEC);
        assert!(s.expire(t + Duration::from_millis(4500)).is_empty(), "held while the pointer is on it");
        assert_eq!(s.expire(t + 10 * SEC).len(), 1);
    }

    #[test]
    fn a_row_that_goes_slides_away_in_its_place_and_the_chip_is_not_a_row() {
        let t = Instant::now();
        let mut s = stack(5, t);
        for id in 1..=3 {
            s.push(notice(id), t, 5 * SEC);
        }
        assert_eq!(ids(&s.rows(t)), [2, 1]);
        s.dismiss(2, t);
        let rows = s.rows(t + Duration::from_millis(140));
        assert_eq!(ids(&rows), [2, 1]);
        assert!(rows[0].leave > 0.4 && rows[0].leave < 0.6 && rows[1].leave == 0.0);
        assert_eq!(ids(&s.rows(t + LEAVE)), [1]);
        s.dismiss(3, t);
        assert!(!s.moving(t + LEAVE), "the newest is the chip, which fades by itself");
    }

    #[test]
    fn repeats_from_one_app_and_title_become_one_with_a_count() {
        let t = Instant::now();
        let mut s = stack(3, t);
        let from = |app: &str, title: &str, id| Notice { app: app.into(), title: title.into(), body: format!("b{id}"), id, aumid: String::new() };
        s.push(from("Chat", "Sana", 1), t, 5 * SEC);
        s.push(from("Chat", "Omar", 2), t, 5 * SEC);
        s.push(from("Chat", "Sana", 3), t + SEC, 5 * SEC);
        s.push(from("Mail", "Sana", 4), t + SEC, 5 * SEC);
        s.push(from("Chat", "Sana", 5), t + 2 * SEC, 5 * SEC);
        assert_eq!(s.len(), 3, "Sana x3 in Chat, Omar, and Sana in Mail");
        let front = s.front().unwrap();
        assert_eq!((front.notice.id, front.notice.body.as_str()), (5, "b5"), "the latest one shows");
        assert_eq!(front.shown().title, "Sana \u{d7}3");
        assert_eq!(s.ids(5), [5, 1, 3], "all of them leave Windows' list together");
        let rows = s.rows(t + 3 * SEC);
        assert_eq!(rows.iter().map(|r| r.notice.title.as_str()).collect::<Vec<_>>(), ["Sana", "Omar"]);
        s.push(from("Chat", "", 6), t, 5 * SEC);
        s.push(from("Chat", "", 7), t, 5 * SEC);
        assert_eq!(s.len(), 5, "without a title nothing is grouped");
    }

    #[test]
    fn a_merged_toast_listed_again_does_not_count_twice_and_the_old_row_slides_away() {
        let t = Instant::now();
        let mut s = stack(4, t);
        let from = |title: &str, id| Notice { app: "Chat".into(), title: title.into(), body: String::new(), id, aumid: String::new() };
        s.push(from("Sana", 1), t, 5 * SEC);
        s.push(from("Omar", 2), t, 5 * SEC);
        s.push(from("Mia", 3), t, 5 * SEC);
        assert_eq!(ids(&s.rows(t)), [2, 1]);
        // Sana again: her old row (slot 1) slides away as the merged one takes the chip.
        s.push(from("Sana", 4), t + SEC, 5 * SEC);
        assert_eq!(s.front().unwrap().shown().title, "Sana \u{d7}2");
        let rows = s.rows(t + SEC + Duration::from_millis(100));
        let seen: Vec<(u32, bool)> = rows.iter().map(|r| (r.notice.id, r.leave > 0.0)).collect();
        assert_eq!(seen, [(3, false), (2, false), (1, true)]);
        assert_eq!(rows[2].notice.title, "Sana", "it leaves as it was");
        // Windows lists toast 1 again: still two, and nothing doubled in the ids.
        s.push(from("Sana", 1), t + 2 * SEC, 5 * SEC);
        assert_eq!(s.front().unwrap().shown().title, "Sana \u{d7}2");
        assert_eq!(s.ids(1), [1, 4]);
    }

    #[test]
    fn lowering_the_stack_size_sends_the_last_ones_back_to_waiting() {
        let t = Instant::now();
        let mut s = stack(5, t);
        for id in 1..=5 {
            s.push(notice(id), t, 5 * SEC);
        }
        s.set_cap(3, t);
        assert_eq!(ids(&s.rows(t + SEC)), [4, 3]);
        assert_eq!(s.waiting(), 2);
        assert_eq!(s.find(1).map(|n| n.id), Some(1));
    }
}
