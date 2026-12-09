//! The notifications on the island, newest first, each with its own time. The newest shows as the chip;
//! the others wait behind it.

use std::time::{Duration, Instant};

use crate::notifications::Notice;

pub struct Item {
    pub notice: Notice,
    pub until: Instant,
}

/// How long a row takes to slide away and fade.
pub const LEAVE: Duration = Duration::from_millis(280);

struct Leaving {
    notice: Notice,
    /// Where it was in the list under the chip.
    slot: usize,
    at: Instant,
}

/// A row of the list under the chip: a notification and how far it has gone (0 here, 1 gone).
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub notice: Notice,
    pub leave: f32,
}

#[derive(Default)]
pub struct Stack {
    items: Vec<Item>,
    leaving: Vec<Leaving>,
}

impl Stack {
    /// A notification arrives: it goes in front and stays for `hold`. Beyond `cap` the oldest are let go.
    pub fn push(&mut self, notice: Notice, now: Instant, hold: Duration, cap: usize) {
        // The same toast twice (Windows lists it again) is one.
        self.items.retain(|i| i.notice.id != notice.id);
        self.items.insert(0, Item { notice, until: now + hold });
        self.items.truncate(cap.max(1));
    }

    /// Lets go of what has run out. Returns the ones that went; the ones from the list slide away.
    pub fn expire(&mut self, now: Instant) -> Vec<Notice> {
        let mut gone = Vec::new();
        let mut at = 0;
        self.items.retain(|i| {
            let alive = i.until > now;
            if !alive {
                gone.push((at, i.notice.clone()));
            }
            at += 1;
            alive
        });
        for (at, notice) in &gone {
            if *at > 0 {
                self.leaving.push(Leaving { notice: notice.clone(), slot: at - 1, at: now });
            }
        }
        gone.into_iter().map(|(_, n)| n).collect()
    }

    /// Keeps all of them for at least `at_least` more, while the pointer is on them.
    pub fn hold(&mut self, now: Instant, at_least: Duration) {
        for item in &mut self.items {
            item.until = item.until.max(now + at_least);
        }
    }

    /// Takes one out by its id.
    pub fn dismiss(&mut self, id: u32, now: Instant) -> Option<Notice> {
        let at = self.items.iter().position(|i| i.notice.id == id)?;
        let notice = self.items.remove(at).notice;
        if at > 0 {
            self.leaving.push(Leaving { notice: notice.clone(), slot: at - 1, at: now });
        }
        Some(notice)
    }

    /// The list under the chip: every notification but the newest, with the ones on their way out in their places.
    pub fn rows(&mut self, now: Instant) -> Vec<Row> {
        self.leaving.retain(|l| now.saturating_duration_since(l.at) < LEAVE);
        let mut rows: Vec<Row> = self.items.iter().skip(1).map(|i| Row { notice: i.notice.clone(), leave: 0.0 }).collect();
        let mut gone: Vec<&Leaving> = self.leaving.iter().collect();
        gone.sort_by_key(|l| l.slot);
        for l in gone {
            let leave = (now.saturating_duration_since(l.at).as_secs_f32() / LEAVE.as_secs_f32()).clamp(0.0, 1.0);
            rows.insert(l.slot.min(rows.len()), Row { notice: l.notice.clone(), leave });
        }
        rows
    }

    /// Whether a row is still sliding away.
    pub fn leaving(&self) -> bool {
        !self.leaving.is_empty()
    }

    /// How long until the next notification runs out.
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        self.items.iter().map(|i| i.until.saturating_duration_since(now)).min()
    }

    pub fn front(&self) -> Option<&Item> {
        self.items.first()
    }

    #[cfg(test)]
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.items.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(id: u32) -> Notice {
        Notice { app: "App".into(), title: format!("n{id}"), body: String::new(), id, aumid: String::new() }
    }

    #[test]
    fn the_newest_is_in_front_and_the_oldest_beyond_the_cap_go() {
        let (mut s, now) = (Stack::default(), Instant::now());
        for id in 1..=4 {
            s.push(notice(id), now, Duration::from_secs(5), 3);
        }
        let ids: Vec<u32> = s.items().iter().map(|i| i.notice.id).collect();
        assert_eq!(ids, [4, 3, 2]);
        s.push(notice(3), now, Duration::from_secs(5), 3);
        assert_eq!(s.len(), 3, "the same toast is not listed twice");
        assert_eq!(s.front().unwrap().notice.id, 3);
    }

    #[test]
    fn each_goes_after_its_own_time_and_holding_keeps_them() {
        let (mut s, t) = (Stack::default(), Instant::now());
        s.push(notice(1), t, Duration::from_secs(2), 5);
        s.push(notice(2), t + Duration::from_secs(1), Duration::from_secs(2), 5);
        assert!(s.expire(t + Duration::from_secs(1)).is_empty());
        let gone = s.expire(t + Duration::from_millis(2500));
        assert_eq!(gone.iter().map(|n| n.id).collect::<Vec<_>>(), [1], "the older one goes first");
        s.hold(t + Duration::from_millis(2900), Duration::from_secs(2));
        assert!(s.expire(t + Duration::from_millis(4500)).is_empty(), "held while the pointer is on it");
        assert_eq!(s.expire(t + Duration::from_secs(10)).len(), 1);
    }

    #[test]
    fn the_list_holds_all_but_the_newest_and_a_row_slides_away_in_its_place() {
        let (mut s, t) = (Stack::default(), Instant::now());
        for id in 1..=3 {
            s.push(notice(id), t, Duration::from_secs(5), 5);
        }
        let ids = |rows: &[Row]| rows.iter().map(|r| r.notice.id).collect::<Vec<_>>();
        assert_eq!(ids(&s.rows(t)), [2, 1]);
        s.dismiss(2, t);
        let rows = s.rows(t + Duration::from_millis(140));
        assert_eq!(ids(&rows), [2, 1], "it keeps its place while it goes");
        assert!(rows[0].leave > 0.4 && rows[0].leave < 0.6 && rows[1].leave == 0.0);
        assert!(s.leaving());
        assert_eq!(ids(&s.rows(t + LEAVE)), [1], "then it is gone");
        assert!(!s.leaving());
        s.dismiss(3, t);
        assert!(!s.leaving(), "the newest is the chip, which fades by itself");
    }

    #[test]
    fn dismissing_takes_one_out_by_id() {
        let (mut s, now) = (Stack::default(), Instant::now());
        s.push(notice(1), now, Duration::from_secs(5), 5);
        s.push(notice(2), now, Duration::from_secs(5), 5);
        assert_eq!(s.dismiss(1, now).map(|n| n.id), Some(1));
        assert!(s.dismiss(1, now).is_none());
        assert_eq!(s.front().unwrap().notice.id, 2);
    }
}
