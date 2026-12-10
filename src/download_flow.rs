//! What the notch does about downloads: when the chip shows, when only the button does, and which of
//! several downloads is on show. Kept apart from the main loop so it can be tried with made-up downloads.

use std::time::{Duration, Instant};

use crate::{
    downloads::Item,
    live::{Kind, Live},
};

/// Downloads found in the first seconds after the app starts were there before it: this long goes by
/// before the notch decides, to see which of them are really moving.
const SETTLE: Duration = Duration::from_secs(4);
const STARTUP: Duration = Duration::from_secs(15);

pub struct Flow {
    born: Instant,
    /// The download the user scrolled to; otherwise the first going.
    pick: Option<String>,
    first_seen: Option<Instant>,
    decided: bool,
    /// Put away at start only because everything looked paused.
    auto_parked: bool,
    /// The download that was last put on show.
    shown: Option<String>,
}

impl Flow {
    pub fn new(born: Instant) -> Self {
        Flow { born, pick: None, first_seen: None, decided: false, auto_parked: false, shown: None }
    }

    /// The download to show: the one scrolled to (else the first), moved by `step`, round and round.
    pub fn kind(&mut self, items: &[Item], step: i32) -> Option<Kind> {
        let count = items.len();
        if count == 0 {
            return None;
        }
        let at = self.pick.as_ref().and_then(|n| items.iter().position(|i| &i.key == n));
        if at.is_none() {
            self.pick = None;
        }
        let idle = items.iter().filter(|i| i.paused).count();
        let to = if step == 0 { at.unwrap_or(0) } else { (at.unwrap_or(0) as i32 + step).rem_euclid(count as i32) as usize };
        let item = items.get(to)?.clone();
        self.shown = Some(item.key.clone());
        if step != 0 {
            self.pick = Some(item.key.clone());
        }
        let path = item.path().to_string();
        Some(Kind::Download { name: item.name, bytes: item.bytes, total: item.total, speed: item.speed, count, paused: item.paused, idle, path })
    }

    /// One look at the downloads under way (once a second). Returns whether the notch needs drawing.
    pub fn tick(&mut self, live: &mut Live, items: &[Item], now: Instant) -> bool {
        let mut redraw = false;
        if let Some(kind) = self.kind(items, 0) {
            let since = *self.first_seen.get_or_insert(now);
            // A download that starts while the app is running shows at once.
            let startup = since.duration_since(self.born) < STARTUP;
            if self.decided || !startup || now.duration_since(since) >= SETTLE {
                let first = !std::mem::replace(&mut self.decided, true);
                if first && startup && items.iter().all(|d| d.paused) {
                    // Downloads that were paused when the app started are not pushed on the notch: the
                    // button is there to bring them up.
                    live.park_download(now);
                    self.auto_parked = true;
                } else {
                    live.show(kind, now);
                }
                redraw = true;
            }
        }
        // Put away for the start only because everything looked paused: once one moves, show it.
        if self.auto_parked && live.parked() && items.iter().any(|d| !d.paused) {
            self.auto_parked = false;
            live.unpark();
            if let Some(kind) = self.kind(items, 0) {
                live.show(kind, now);
                redraw = true;
            }
        }
        redraw
    }

    /// The user scrolls to another download.
    pub fn scroll(&mut self, live: &mut Live, items: &[Item], step: i32, now: Instant) -> bool {
        match self.kind(items, step) {
            Some(kind) => {
                live.show(kind, now);
                true
            }
            None => false,
        }
    }

    /// The user sends the download on show away; the next one, if there is one, takes its place.
    pub fn dismiss(&mut self, live: &mut Live, items: &[Item], now: Instant) -> bool {
        let Some(key) = self.shown.take() else {
            return false;
        };
        self.pick = None;
        crate::downloads::dismiss(&key);
        live.drop_downloads(now);
        let rest: Vec<Item> = items.iter().filter(|i| i.key != key).cloned().collect();
        match self.kind(&rest, 0) {
            Some(kind) => {
                live.show(kind, now);
                true
            }
            None => true,
        }
    }

    /// The user puts the chip away.
    pub fn put_away(&mut self, live: &mut Live, now: Instant) {
        self.auto_parked = false;
        live.park_download(now);
    }

    /// The user brings the chip back.
    pub fn bring_back(&mut self, live: &mut Live, items: &[Item], now: Instant) -> bool {
        self.auto_parked = false;
        self.pick = None;
        live.unpark();
        match self.kind(items, 0) {
            Some(kind) => {
                live.show(kind, now);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, bytes: u64, paused: bool) -> Item {
        Item { key: format!("C:/dl/{name}"), name: name.to_string(), bytes, total: None, speed: if paused { 0.0 } else { 1e6 }, paused }
    }

    fn on_show(live: &Live, now: Instant) -> Option<(usize, bool, usize)> {
        match live.kind() {
            Some(Kind::Download { count, paused, idle, .. }) if live.active(now) => Some((*count, *paused, *idle)),
            _ => None,
        }
    }

    /// A whole session, one look a second: a download, a second, one paused, all paused, one resumed.
    #[test]
    fn the_chip_carries_the_path_of_the_partial_file() {
        let mut flow = Flow::new(Instant::now());
        let Some(Kind::Download { path, .. }) = flow.kind(&[item("a.zip", 5, false)], 0) else {
            panic!("a download chip");
        };
        assert_eq!(path, "C:/dl/a.zip");
    }

    #[test]
    fn several_downloads_over_time() {
        let t0 = Instant::now();
        // The app has been running for a minute already.
        let (mut flow, mut live) = (Flow::new(t0), Live::default());
        let at = |s: u64| t0 + Duration::from_secs(60 + s);
        let a = |s: u64, paused| item("a.zip", s * 4_000_000, paused);
        let b = |s: u64, paused| item("b.mkv", s * 2_500_000, paused);
        // A download that starts while the app is running shows at once.
        flow.tick(&mut live, &[a(1, false)], at(1));
        assert_eq!(on_show(&live, at(1)), Some((1, false, 0)));
        // A second one: the label counts both, the first going leads.
        flow.tick(&mut live, &[a(5, false), b(1, false)], at(5));
        assert_eq!(on_show(&live, at(5)), Some((2, false, 0)));
        // The second is paused: the one going stays on show, and says one is paused.
        flow.tick(&mut live, &[a(12, false), b(8, true)], at(12));
        assert_eq!(on_show(&live, at(12)), Some((2, false, 1)));
        // Scrolling goes to the paused one, which stays on show while it is the one picked.
        assert!(flow.scroll(&mut live, &[a(13, false), b(8, true)], 1, at(13)));
        assert_eq!(on_show(&live, at(13)), Some((2, true, 1)));
        flow.tick(&mut live, &[a(14, false), b(8, true)], at(14));
        assert_eq!(on_show(&live, at(14)), Some((2, true, 1)));
        // Everything paused: the chip says so.
        flow.tick(&mut live, &[a(20, true), b(8, true)], at(20));
        assert_eq!(on_show(&live, at(20)), Some((2, true, 2)));
        // The user puts it away, and it stays away while downloads carry on.
        flow.put_away(&mut live, at(21));
        flow.tick(&mut live, &[a(22, false), b(8, true)], at(22));
        assert!(live.parked() && on_show(&live, at(22)).is_none());
        // Bringing it back shows the first going again.
        assert!(flow.bring_back(&mut live, &[a(23, false), b(8, true)], at(23)));
        assert_eq!(on_show(&live, at(23)), Some((2, false, 1)));
        // A pick of a download that has finished falls back to the first.
        flow.scroll(&mut live, &[a(24, false), b(8, true)], 1, at(24));
        flow.tick(&mut live, &[a(25, false)], at(25));
        assert_eq!(on_show(&live, at(25)), Some((1, false, 0)));
    }

    #[test]
    fn sending_the_download_on_show_away_brings_up_the_next() {
        let t0 = Instant::now();
        let (mut flow, mut live) = (Flow::new(t0), Live::default());
        let at = |s: u64| t0 + Duration::from_secs(60 + s);
        let items = [item("a.zip", 9, false), item("b.zip", 5, true)];
        flow.tick(&mut live, &items, at(0));
        assert_eq!(on_show(&live, at(0)), Some((2, false, 1)));
        assert!(flow.dismiss(&mut live, &items, at(1)));
        // The paused one is what is left.
        assert_eq!(on_show(&live, at(1)), Some((1, true, 1)));
        assert!(flow.dismiss(&mut live, &items[1..], at(2)));
        assert!(on_show(&live, at(2)).is_none(), "nothing is left to show");
        assert!(!flow.dismiss(&mut live, &[], at(3)), "and nothing more to send away");
    }

    #[test]
    fn at_start_a_few_seconds_go_by_before_the_notch_decides() {
        let t0 = Instant::now();
        let (mut flow, mut live) = (Flow::new(t0), Live::default());
        let at = |s: u64| t0 + Duration::from_secs(s);
        for s in 1..4 {
            assert!(!flow.tick(&mut live, &[item("a.zip", s * 100, false)], at(s)));
            assert!(on_show(&live, at(s)).is_none());
        }
        assert!(flow.tick(&mut live, &[item("a.zip", 500, false)], at(5)));
        assert_eq!(on_show(&live, at(5)), Some((1, false, 0)));
    }

    #[test]
    fn downloads_paused_at_start_leave_only_the_button_until_one_moves() {
        let t0 = Instant::now();
        let (mut flow, mut live) = (Flow::new(t0), Live::default());
        let at = |s: u64| t0 + Duration::from_secs(s);
        let paused = [item("a.iso", 5, true), item("b.iso", 9, true)];
        for s in 0..8 {
            flow.tick(&mut live, &paused, at(s));
        }
        assert!(live.parked() && on_show(&live, at(8)).is_none(), "the chip stays away");
        // The user can bring it up.
        assert!(flow.bring_back(&mut live, &paused, at(9)));
        assert_eq!(on_show(&live, at(9)), Some((2, true, 2)));
        // Another start: one of them is really going after all, so the chip comes.
        let (mut flow, mut live) = (Flow::new(t0), Live::default());
        for s in 0..4 {
            flow.tick(&mut live, &paused, at(s));
        }
        flow.tick(&mut live, &paused, at(4));
        assert!(live.parked());
        flow.tick(&mut live, &[item("b.iso", 99, false), item("a.iso", 5, true)], at(5));
        assert!(!live.parked());
        assert_eq!(on_show(&live, at(5)), Some((2, false, 1)));
        // But a download the user put away stays away.
        let (mut flow, mut live) = (Flow::new(t0), Live::default());
        for s in 0..6 {
            flow.tick(&mut live, &paused, at(s));
        }
        flow.put_away(&mut live, at(6));
        flow.tick(&mut live, &[item("a.iso", 5, false)], at(7));
        assert!(live.parked());
    }
}
