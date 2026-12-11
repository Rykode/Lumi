//! Live activities: short-lived things the closed notch grows to show (the volume changing, a
//! copy, Caps Lock) and the background watcher that notices them.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
        UI::WindowsAndMessaging::{PostMessageW, WM_APP},
    },
};

use crate::audio;
use crate::privacy::{self, Sensor, Usage};

pub const WM_LIVE: u32 = WM_APP + 3;

/// What the notch is showing.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Volume { level: f32, muted: bool },
    /// Something was copied; `preview` is its first line.
    Copied { preview: String },
    Caps(bool),
    /// The Insert key was pressed; true is overwrite mode.
    Insert(bool),
    /// A Windows notification arrived.
    Notice(crate::notifications::Notice),
    /// An app started using the microphone, camera or location.
    Sensor { sensor: Sensor, app: String },
    /// A file is arriving: its name, what has come so far, how fast, and how many downloads are under way.
    /// `path` is the partial file, for the button that shows it in its folder.
    Download { name: String, bytes: u64, total: Option<u64>, speed: f64, count: usize, paused: bool, idle: usize, path: String },
    /// A download finished; clicking the chip shows the file.
    Downloaded { name: String, bytes: u64, path: String },
    /// A calendar event starts in a few minutes.
    Event { title: String, minutes: i64 },
    /// Rain, snow or a storm is coming in the next hours, at `when`.
    Rain { what: &'static str, when: String },
    /// A Claude limit is nearly or fully used.
    Limit { name: &'static str, percent: u32 },
    /// Quiet time or a snooze ended and this many notifications came in meanwhile; clicking the chip opens them.
    Summary { count: usize },
    /// A line of Lumi's own to say: a timer set or done, a command asked to be confirmed. `long` keeps it a while.
    Message { title: String, detail: String, long: bool },
}

impl Kind {
    /// How long it stays after it was last shown.
    fn hold(&self) -> Duration {
        match self {
            Kind::Volume { .. } => Duration::from_millis(1600),
            Kind::Copied { .. } => Duration::from_millis(1500),
            Kind::Caps(_) | Kind::Insert(_) => Duration::from_millis(1400),
            Kind::Notice(_) => Duration::from_secs(u64::from(crate::settings::get().notice_secs)),
            Kind::Sensor { .. } => Duration::from_millis(2600),
            // Shown again every second while the file arrives, so this only has to outlast one gap.
            Kind::Download { .. } => Duration::from_millis(2200),
            Kind::Downloaded { .. } => Duration::from_millis(3500),
            Kind::Event { .. } => Duration::from_millis(7000),
            Kind::Rain { .. } | Kind::Limit { .. } => Duration::from_millis(5000),
            Kind::Summary { .. } => Duration::from_millis(10_000),
            Kind::Message { long, .. } => Duration::from_millis(if *long { 10_000 } else { 2600 }),
        }
    }

    /// The size of the notch while it is shown, in DIPs, given the size of the closed notch.
    pub fn size(&self, closed: (f32, f32)) -> (f32, f32) {
        let width: f32 = match self {
            Kind::Volume { .. } => 250.0,
            Kind::Copied { .. } => 300.0,
            Kind::Caps(_) => 230.0,
            Kind::Insert(_) => 250.0,
            Kind::Sensor { .. } => 330.0,
            Kind::Notice(_) => 400.0,
            Kind::Download { .. } => 340.0,
            Kind::Downloaded { .. } => 360.0,
            Kind::Event { .. } => 340.0,
            Kind::Rain { .. } | Kind::Limit { .. } => 300.0,
            Kind::Summary { .. } => 340.0,
            Kind::Message { .. } => 340.0,
        };
        // A notification has two lines.
        // A notification has two lines, and a download three: the label, the name and its bar.
        let extra = match self {
            Kind::Notice(_) => 22.0,
            Kind::Download { .. } => 28.0,
            _ => 4.0,
        };
        // Always clearly wider than the closed notch, whatever size the user chose.
        // The chips are laid out for a notch about this tall; a taller closed notch (the stacked clock) keeps its own height.
        (width.max(closed.0 + 60.0), (closed.1.min(40.0) + extra).max(closed.1 + 4.0))
    }
}

struct Slot {
    kind: Kind,
    until: Instant,
}

/// The activities going on, each for its own time, one of them on show. A new one replaces the older
/// one of its own sort and becomes the one on show; arrows move between them. After the last ends,
/// its content is kept so it can fade out.
#[derive(Default)]
pub struct Live {
    slots: Vec<Slot>,
    selected: usize,
    last: Option<Kind>,
    /// A download was put away: its chip stays hidden until it is brought back or it finishes.
    parked: bool,
}

impl Live {
    /// Shows `kind`, replacing what was there of its sort and restarting the time it stays.
    pub fn show(&mut self, kind: Kind, now: Instant) {
        let hold = kind.hold();
        self.show_for(kind, now, hold);
    }

    /// Like `show`, for a time of its own.
    pub fn show_for(&mut self, kind: Kind, now: Instant, hold: Duration) {
        match kind {
            // A download that was put away stays away until it ends, which shows as ever.
            Kind::Download { .. } if self.parked => return,
            Kind::Downloaded { .. } => self.parked = false,
            _ => {}
        }
        let until = now + hold;
        // The once-a-second look at a download does not take the stage from "Downloaded" while it is on.
        let keep = matches!(kind, Kind::Download { .. }) && self.slots.get(self.selected).is_some_and(|s| s.until > now && matches!(s.kind, Kind::Downloaded { .. }));
        let before = self.selected;
        match self.slots.iter().position(|s| std::mem::discriminant(&s.kind) == std::mem::discriminant(&kind)) {
            Some(at) => {
                self.slots[at] = Slot { kind: kind.clone(), until };
                self.selected = at;
            }
            None => {
                self.slots.push(Slot { kind: kind.clone(), until });
                self.selected = self.slots.len() - 1;
            }
        }
        if keep {
            self.selected = before;
            return;
        }
        self.last = Some(kind);
    }

    /// Ends the notification chip now.
    pub fn drop_notice(&mut self, now: Instant) {
        for slot in self.slots.iter_mut().filter(|s| matches!(s.kind, Kind::Notice(_))) {
            slot.until = now;
        }
        self.prune(now);
    }

    /// Puts the download chip away: the notch goes back to the time (or to the other activities).
    pub fn park_download(&mut self, now: Instant) {
        self.parked = true;
        for slot in self.slots.iter_mut().filter(|s| matches!(s.kind, Kind::Download { .. })) {
            slot.until = now;
        }
        self.prune(now);
    }

    /// Ends the download chip now, without putting it away (another download may take its place).
    pub fn drop_downloads(&mut self, now: Instant) {
        for slot in self.slots.iter_mut().filter(|s| matches!(s.kind, Kind::Download { .. })) {
            slot.until = now;
        }
        self.prune(now);
    }

    /// Lets the download chip come back (the caller shows it again).
    pub fn unpark(&mut self) {
        self.parked = false;
    }

    pub fn parked(&self) -> bool {
        self.parked
    }

    /// Whether the activity on show is a download.
    pub fn download_on_show(&self, now: Instant) -> bool {
        self.slots.get(self.selected).is_some_and(|s| s.until > now && matches!(s.kind, Kind::Download { .. }))
    }

    /// Lets go of what has ended.
    pub fn prune(&mut self, now: Instant) {
        if self.slots.iter().all(|s| s.until > now) {
            return;
        }
        if let Some(s) = self.slots.get(self.selected) {
            self.last = Some(s.kind.clone());
        }
        let on_show = self.slots.get(self.selected).map(|s| s.until > now).unwrap_or(false);
        let before = self.slots.iter().take(self.selected).filter(|s| s.until > now).count();
        self.slots.retain(|s| s.until > now);
        self.selected = if on_show { before } else { before.min(self.slots.len().saturating_sub(1)) };
    }

    pub fn active(&self, now: Instant) -> bool {
        self.slots.iter().any(|s| s.until > now)
    }

    /// How many are going on.
    pub fn count(&self, now: Instant) -> usize {
        self.slots.iter().filter(|s| s.until > now).count()
    }

    /// Which of them is on show (0 first) among those going on.
    pub fn index(&self, now: Instant) -> usize {
        self.slots.iter().take(self.selected).filter(|s| s.until > now).count()
    }

    /// The activity to draw: the one on show, or the one that just ended.
    pub fn kind(&self) -> Option<&Kind> {
        self.slots.get(self.selected).map(|s| &s.kind).or(self.last.as_ref())
    }

    /// Moves to the next (`1`) or previous (`-1`) one, round the ring. Returns whether it moved.
    pub fn step(&mut self, dir: i32, now: Instant) -> bool {
        let live: Vec<usize> = (0..self.slots.len()).filter(|&i| self.slots[i].until > now).collect();
        if live.len() < 2 {
            return false;
        }
        let at = live.iter().position(|&i| i == self.selected).unwrap_or(0) as i32;
        self.selected = live[(at + dir).rem_euclid(live.len() as i32) as usize];
        true
    }

    /// Keeps everything going on for at least `at_least` more, for as long as the pointer is on the arrows.
    pub fn hold(&mut self, now: Instant, at_least: Duration) {
        for s in self.slots.iter_mut().filter(|s| s.until > now) {
            s.until = s.until.max(now + at_least);
        }
    }

    /// How long until the next one ends, if any is going on.
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        self.slots.iter().filter_map(|s| s.until.checked_duration_since(now)).filter(|d| !d.is_zero()).min()
    }

    /// The size the closed notch takes for what is on show.
    pub fn size(&self, closed: (f32, f32)) -> Option<(f32, f32)> {
        Some(self.kind()?.size(closed))
    }
}

/// Follows a toggle key (Caps Lock, Insert) from the keyboard's key events. Windows keeps the real state per thread, and
/// a thread that is not typing into gets a stale one, so the state is counted instead: it starts
/// from what Windows says and flips on every press.
pub struct ToggleTracker {
    on: bool,
    down: bool,
}

impl ToggleTracker {
    pub const fn new(on: bool) -> Self {
        Self { on, down: false }
    }

    /// A Caps Lock key event. Returns the new state when this press changed it. Holding the key
    /// down (auto-repeat) does not toggle again.
    pub fn key(&mut self, pressed: bool) -> Option<bool> {
        let was_down = std::mem::replace(&mut self.down, pressed);
        if pressed && !was_down {
            self.on = !self.on;
            Some(self.on)
        } else {
            None
        }
    }
}

static USAGE: Mutex<Usage> = Mutex::new(Usage { apps: [None, None, None] });
static USAGE_SEQ: AtomicU32 = AtomicU32::new(0);

/// Which apps use the microphone, camera and location as the watcher last saw it, and a number
/// that changes with every change.
pub fn privacy() -> (Usage, u32) {
    let usage = USAGE.lock().map(|u| u.clone()).unwrap_or_default();
    (usage, USAGE_SEQ.load(Ordering::Relaxed))
}

static LEVEL: AtomicU32 = AtomicU32::new(0);
static MUTED: AtomicBool = AtomicBool::new(false);
static VOLUME_SEQ: AtomicU32 = AtomicU32::new(0);

/// The system volume as the watcher last saw it, and a number that changes with every change.
pub fn volume() -> (f32, bool, u32) {
    (LEVEL.load(Ordering::Relaxed) as f32 / 10_000.0, MUTED.load(Ordering::Relaxed), VOLUME_SEQ.load(Ordering::Relaxed))
}

/// Whether a reading is different enough from the last to count as a change.
fn changed(last: (f32, bool), now: (f32, bool)) -> bool {
    (last.0 - now.0).abs() >= 0.005 || last.1 != now.1
}

/// Starts the watcher: it looks at the system volume ten times a second and posts `WM_LIVE` to
/// `hwnd` when it changes. The first reading is only a baseline.
pub fn start(hwnd: HWND) {
    let target = hwnd.0 as isize;
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let notify = || unsafe {
            let _ = PostMessageW(Some(HWND(target as *mut _)), WM_LIVE, WPARAM(0), LPARAM(0));
        };
        let mut last: Option<(f32, bool)> = None;
        let mut last_usage = Usage::default();
        let mut first_usage = true;
        let mut master = None;
        let mut tick = 0u32;
        // The reading after the output device was looked up again is a new baseline, not a change.
        let mut rebase = false;
        loop {
            // The default output can change (headphones plugged in), so look it up again now and then.
            if master.is_none() || tick.is_multiple_of(30) {
                master = audio::master();
                rebase = true;
            }
            tick = tick.wrapping_add(1);
            if let Some(reading) = master.as_ref().and_then(audio::master_state) {
                if !rebase && last.is_some_and(|l| changed(l, reading)) {
                    LEVEL.store((reading.0 * 10_000.0).round() as u32, Ordering::Relaxed);
                    MUTED.store(reading.1, Ordering::Relaxed);
                    VOLUME_SEQ.fetch_add(1, Ordering::Relaxed);
                    notify();
                }
                if last.is_none_or(|l| changed(l, reading)) {
                    last = Some(reading);
                }
                rebase = false;
            }
            // The registry is read once a second.
            if tick.is_multiple_of(10) {
                let usage = privacy::read();
                // The first reading is always published, so the notch knows the starting state.
                if usage != last_usage || first_usage {
                    first_usage = false;
                    if let Ok(mut shared) = USAGE.lock() {
                        shared.clone_from(&usage);
                    }
                    USAGE_SEQ.fetch_add(1, Ordering::Relaxed);
                    last_usage = usage;
                    notify();
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_summary_chip_is_wide_enough_to_read_and_stays_a_while() {
        let chip = Kind::Summary { count: 12 };
        assert!(chip.hold() >= Duration::from_secs(5));
        assert!(chip.size((180.0, 45.0)).0 >= 300.0);
    }

    use super::*;

    #[test]
    fn an_activity_stays_for_its_time_and_a_new_one_restarts_it() {
        let t0 = Instant::now();
        let mut live = Live::default();
        assert!(!live.active(t0) && live.kind().is_none());
        live.show(Kind::Volume { level: 0.3, muted: false }, t0);
        assert!(live.active(t0 + Duration::from_millis(1000)));
        assert!(live.remaining(t0 + Duration::from_millis(1000)).is_some());
        live.show(Kind::Volume { level: 0.4, muted: false }, t0 + Duration::from_millis(1000));
        assert!(live.active(t0 + Duration::from_millis(2000)), "restarted");
        assert!(!live.active(t0 + Duration::from_millis(2700)));
        assert_eq!(live.remaining(t0 + Duration::from_millis(2700)), None);
        // The content is still there to fade out.
        assert_eq!(live.kind(), Some(&Kind::Volume { level: 0.4, muted: false }));
    }

    /// Reads the real volume: `cargo test live_reading -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_reading() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let master = audio::master().expect("an output device");
        println!("master: {:?}", audio::master_state(&master));
    }

    #[test]
    fn caps_lock_toggles_once_per_press_even_while_held() {
        let mut caps = ToggleTracker::new(false);
        assert_eq!(caps.key(true), Some(true));
        assert_eq!(caps.key(true), None, "auto-repeat");
        assert_eq!(caps.key(false), None, "release");
        assert_eq!(caps.key(true), Some(false));
        assert_eq!(caps.key(false), None);
        let mut from_on = ToggleTracker::new(true);
        assert_eq!(from_on.key(true), Some(false));
    }

    #[test]
    fn the_looks_at_a_download_do_not_take_the_stage_from_downloaded() {
        let mut live = Live::default();
        let t0 = Instant::now();
        let dl = |bytes| Kind::Download { name: "a.iso".into(), bytes, total: None, speed: 1.0, count: 1, paused: false, idle: 0, path: String::new() };
        live.show(dl(1), t0);
        live.show(Kind::Downloaded { name: "b.zip".into(), bytes: 5, path: String::new() }, t0 + Duration::from_millis(500));
        assert!(matches!(live.kind(), Some(Kind::Downloaded { .. })));
        // The next look at the download, a second on, leaves "Downloaded" showing.
        live.show(dl(2), t0 + Duration::from_millis(1500));
        assert!(matches!(live.kind(), Some(Kind::Downloaded { .. })));
        assert_eq!(live.count(t0 + Duration::from_millis(1500)), 2);
        // Once it has had its time, the download is what is left.
        let later = t0 + Duration::from_secs(10);
        live.show(dl(3), later);
        live.prune(later);
        assert!(matches!(live.kind(), Some(Kind::Download { .. })));
    }

    #[test]
    fn small_wobble_is_not_a_volume_change() {
        assert!(!changed((0.5, false), (0.502, false)));
        assert!(changed((0.5, false), (0.52, false)));
        assert!(changed((0.5, false), (0.5, true)));
    }

    #[test]
    fn the_live_notch_is_wider_and_a_little_taller() {
        for closed in [(180.0, 30.0), (140.0, 36.0), (260.0, 44.0)] {
            let (w, h) = Kind::Volume { level: 0.5, muted: false }.size(closed);
            let (cw, ch) = closed;
            assert!(w > cw + 40.0 && h > ch && h < 50.0);
            assert!(w <= crate::island::CANVAS_W - 40.0);
        }
    }

    #[test]
    fn several_activities_can_be_going_on_and_the_arrows_move_between_them() {
        let t0 = Instant::now();
        let mut live = Live::default();
        live.show(Kind::Caps(true), t0);
        assert_eq!((live.count(t0), live.index(t0)), (1, 0));
        assert!(!live.step(1, t0), "one thing has nowhere to go");
        live.show(Kind::Volume { level: 0.5, muted: false }, t0 + Duration::from_millis(100));
        live.show(Kind::Copied { preview: "x".into() }, t0 + Duration::from_millis(200));
        assert_eq!(live.count(t0 + Duration::from_millis(300)), 3);
        let now = t0 + Duration::from_millis(300);
        assert!(matches!(live.kind(), Some(Kind::Copied { .. })), "the newest is on show");
        assert!(live.step(1, now) && matches!(live.kind(), Some(Kind::Caps(_))), "and the arrows go round the ring");
        assert!(live.step(-1, now) && matches!(live.kind(), Some(Kind::Copied { .. })));
        assert!(live.step(-1, now) && matches!(live.kind(), Some(Kind::Volume { .. })));
        // A newer one of the same sort replaces the old one rather than adding another.
        live.show(Kind::Volume { level: 0.9, muted: false }, now);
        assert_eq!(live.count(now), 3);
        assert!(matches!(live.kind(), Some(Kind::Volume { level, .. }) if *level == 0.9));
        // Each ends in its own time: caps 1.4 s, copied 1.7 s, the volume (shown again) 1.9 s.
        let later = t0 + Duration::from_millis(1_750);
        live.prune(later);
        assert_eq!(live.count(later), 1);
        assert!(matches!(live.kind(), Some(Kind::Volume { .. })));
        live.prune(t0 + Duration::from_secs(10));
        assert!(!live.active(t0 + Duration::from_secs(10)));
        assert!(live.kind().is_some(), "the last one is kept to fade out");
        assert_eq!(live.remaining(t0 + Duration::from_secs(10)), None);
    }

    #[test]
    fn the_notch_takes_the_size_of_what_is_on_show_and_holding_keeps_things_going() {
        let t0 = Instant::now();
        let mut live = Live::default();
        live.show(Kind::Caps(true), t0);
        assert_eq!(live.size((180.0, 30.0)), Some(Kind::Caps(true).size((180.0, 30.0))));
        live.show(Kind::Insert(true), t0);
        assert_eq!(live.size((180.0, 30.0)), Some(Kind::Insert(true).size((180.0, 30.0))), "the arrows are outside, so it does not grow");
        // Resting a pointer on the arrows keeps both from ending.
        let near_end = t0 + Duration::from_millis(1_300);
        live.hold(near_end, Duration::from_secs(2));
        assert_eq!(live.count(t0 + Duration::from_millis(2_000)), 2);
        assert!(live.remaining(near_end).unwrap() >= Duration::from_millis(1_900));
    }

    #[test]
    fn a_download_can_be_put_away_and_brought_back() {
        let t0 = Instant::now();
        let dl = |bytes| Kind::Download { name: "a.iso".into(), bytes, total: None, speed: 1.0, count: 1, paused: false, idle: 0, path: String::new() };
        let mut live = Live::default();
        live.show(dl(1), t0);
        assert!(live.download_on_show(t0));
        live.show(Kind::Caps(true), t0);
        assert!(!live.download_on_show(t0), "the newest is on show");
        live.park_download(t0);
        assert_eq!(live.count(t0), 1, "only the download went");
        assert!(matches!(live.kind(), Some(Kind::Caps(_))));
        // While it is away, new readings of it do not bring it back.
        live.show(dl(2), t0 + Duration::from_secs(1));
        assert_eq!(live.count(t0 + Duration::from_secs(1)), 1);
        assert!(live.parked());
        // Bringing it back lets them in again.
        live.unpark();
        live.show(dl(3), t0 + Duration::from_secs(1));
        assert_eq!(live.count(t0 + Duration::from_secs(1)), 2);
        // Finishing shows the chip even if it was put away.
        live.park_download(t0 + Duration::from_secs(2));
        live.show(Kind::Downloaded { name: "a.iso".into(), bytes: 9, path: String::new() }, t0 + Duration::from_secs(3));
        assert!(!live.parked() && matches!(live.kind(), Some(Kind::Downloaded { .. })));
    }
}
