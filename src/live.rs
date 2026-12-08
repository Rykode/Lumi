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
    Download { name: String, bytes: u64, total: Option<u64>, speed: f64, count: usize },
    /// A download finished.
    Downloaded { name: String, bytes: u64 },
}

impl Kind {
    /// How long it stays after it was last shown.
    fn hold(&self) -> Duration {
        match self {
            Kind::Volume { .. } => Duration::from_millis(1600),
            Kind::Copied { .. } => Duration::from_millis(1500),
            Kind::Caps(_) | Kind::Insert(_) => Duration::from_millis(1400),
            Kind::Notice(_) => Duration::from_millis(5000),
            Kind::Sensor { .. } => Duration::from_millis(2600),
            // Shown again every second while the file arrives, so this only has to outlast one gap.
            Kind::Download { .. } => Duration::from_millis(2200),
            Kind::Downloaded { .. } => Duration::from_millis(3500),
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
            Kind::Download { .. } | Kind::Downloaded { .. } => 360.0,
        };
        // A notification has two lines.
        let extra = if matches!(self, Kind::Notice(_) | Kind::Download { .. }) { 22.0 } else { 4.0 };
        // Always clearly wider than the closed notch, whatever size the user chose.
        (width.max(closed.0 + 60.0), closed.1 + extra)
    }
}

/// The activity being shown, and the last one after it ends so its content can fade out.
#[derive(Default)]
pub struct Live {
    kind: Option<Kind>,
    until: Option<Instant>,
}

impl Live {
    /// Shows `kind`, replacing what was there and restarting the time it stays.
    pub fn show(&mut self, kind: Kind, now: Instant) {
        self.until = Some(now + kind.hold());
        self.kind = Some(kind);
    }

    pub fn active(&self, now: Instant) -> bool {
        self.until.is_some_and(|until| now < until)
    }

    /// The activity to draw: the current one, or the one that just ended.
    pub fn kind(&self) -> Option<&Kind> {
        self.kind.as_ref()
    }

    /// How long until it ends, if it is showing.
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        self.until.and_then(|until| until.checked_duration_since(now)).filter(|d| !d.is_zero())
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
}
