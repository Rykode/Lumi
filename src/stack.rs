//! The notifications on the island, newest first, each with its own time. The newest shows as the chip;
//! the others wait behind it.

use std::time::{Duration, Instant};

use crate::notifications::Notice;

pub struct Item {
    pub notice: Notice,
    pub until: Instant,
}

#[derive(Default)]
pub struct Stack {
    items: Vec<Item>,
}

impl Stack {
    /// A notification arrives: it goes in front and stays for `hold`. Beyond `cap` the oldest are let go.
    pub fn push(&mut self, notice: Notice, now: Instant, hold: Duration, cap: usize) {
        // The same toast twice (Windows lists it again) is one.
        self.items.retain(|i| i.notice.id != notice.id);
        self.items.insert(0, Item { notice, until: now + hold });
        self.items.truncate(cap.max(1));
    }

    /// Lets go of what has run out. Returns the ones that went.
    pub fn expire(&mut self, now: Instant) -> Vec<Notice> {
        let mut gone = Vec::new();
        self.items.retain(|i| {
            let alive = i.until > now;
            if !alive {
                gone.push(i.notice.clone());
            }
            alive
        });
        gone
    }

    /// Keeps all of them for at least `at_least` more, while the pointer is on them.
    pub fn hold(&mut self, now: Instant, at_least: Duration) {
        for item in &mut self.items {
            item.until = item.until.max(now + at_least);
        }
    }

    /// Takes one out by its id.
    pub fn dismiss(&mut self, id: u32) -> Option<Notice> {
        let at = self.items.iter().position(|i| i.notice.id == id)?;
        Some(self.items.remove(at).notice)
    }

    pub fn front(&self) -> Option<&Item> {
        self.items.first()
    }

    #[allow(dead_code)]
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Fewer than the cap after the setting was lowered.
    #[allow(dead_code)]
    pub fn trim(&mut self, cap: usize) {
        self.items.truncate(cap.max(1));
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
    fn dismissing_takes_one_out_by_id() {
        let (mut s, now) = (Stack::default(), Instant::now());
        s.push(notice(1), now, Duration::from_secs(5), 5);
        s.push(notice(2), now, Duration::from_secs(5), 5);
        assert_eq!(s.dismiss(1).map(|n| n.id), Some(1));
        assert!(s.dismiss(1).is_none());
        assert_eq!(s.front().unwrap().notice.id, 2);
    }
}
