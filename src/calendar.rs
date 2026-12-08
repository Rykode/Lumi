//! The Google Calendar link and the events read from it: the calendar's private iCal address is
//! kept in a file of its own (it is a secret), fetched every ten minutes on a thread.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

use crate::ics::{self, Event, Moment};

pub const WM_CALENDAR: u32 = WM_APP + 6;
/// How many days ahead are read.
pub const AHEAD_DAYS: i64 = 14;

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Status {
    /// No link has been added.
    #[default]
    NoLink,
    Loading,
    Ready,
    Failed(String),
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub status: Status,
    pub events: Vec<Event>,
}

static SNAPSHOT: Mutex<Snapshot> = Mutex::new(Snapshot { status: Status::NoLink, events: Vec::new() });
static NUDGE: AtomicBool = AtomicBool::new(false);

fn path() -> Option<std::path::PathBuf> {
    Some(std::path::Path::new(&std::env::var_os("APPDATA")?).join("Lumi").join("calendar.txt"))
}

/// The saved link, if there is one.
pub fn link() -> Option<String> {
    let text = std::fs::read_to_string(path()?).ok()?;
    let link = text.trim().trim_start_matches('\u{feff}').trim();
    (!link.is_empty()).then(|| link.to_string())
}

/// Whether `text` could be a calendar address: https, and long enough to carry a secret.
pub fn looks_like_link(text: &str) -> bool {
    let t = text.trim();
    t.len() > 30 && t.len() < 600 && t.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")) && !t.contains(char::is_whitespace)
}

/// What a piece of copied text is, for connecting the calendar.
#[derive(Debug, PartialEq)]
pub enum Pasted {
    /// An iCal address.
    Link,
    /// A web address, but not an iCal feed (the page address of the calendar, for one).
    WrongAddress,
    Nothing,
}

pub fn classify(text: &str) -> Pasted {
    let t = text.trim();
    if !looks_like_link(t) {
        return if t.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")) { Pasted::WrongAddress } else { Pasted::Nothing };
    }
    let path = t.split(['?', '#']).next().unwrap_or(t).to_ascii_lowercase();
    if path.ends_with(".ics") || path.contains("/ical/") { Pasted::Link } else { Pasted::WrongAddress }
}

thread_local! {
    static NOTE: std::cell::Cell<Option<(&'static str, std::time::Instant)>> = const { std::cell::Cell::new(None) };
}

/// A short message about the last paste, shown for a few seconds.
pub fn note() -> Option<&'static str> {
    NOTE.get().filter(|(_, at)| at.elapsed() < Duration::from_secs(8)).map(|(text, _)| text)
}

/// Connects the calendar to the address in `copied` (the clipboard's text), and says what happened.
pub fn connect_from(copied: Option<String>) {
    let (message, link) = match copied.as_deref().map(|t| (classify(t), t)) {
        Some((Pasted::Link, text)) => ("Linked. Reading your calendar\u{2026}", Some(text)),
        Some((Pasted::WrongAddress, _)) => ("That is not the iCal address: it should end in .ics", None),
        _ => ("Nothing to paste: copy the secret address first", None),
    };
    if let Some(text) = link {
        set_link(text);
    }
    NOTE.set(Some((message, std::time::Instant::now())));
}

/// Saves the link (an empty text removes it) and asks for a fresh read.
pub fn set_link(text: &str) {
    let Some(path) = path() else {
        return;
    };
    let text = text.trim();
    if text.is_empty() {
        let _ = std::fs::remove_file(&path);
    } else {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&path, format!("{text}\n"));
    }
    if let Ok(mut s) = SNAPSHOT.lock() {
        *s = Snapshot { status: if text.is_empty() { Status::NoLink } else { Status::Loading }, ..Default::default() };
    }
    NUDGE.store(true, Ordering::Relaxed);
}

pub fn snapshot() -> Snapshot {
    SNAPSHOT.lock().map(|s| s.clone()).unwrap_or_default()
}

/// Reads the calendar at `url` for the days from today on.
fn read(url: &str) -> Result<Vec<Event>, String> {
    let text = crate::calendar_feed::fetch(url).map_err(|e| e.to_string())?;
    let today = Moment::now().midnight();
    Ok(ics::parse(&text).between(today, today.add_days(AHEAD_DAYS)))
}

/// Starts the thread; it posts `WM_CALENDAR` to `hwnd` after each read.
pub fn start(hwnd: HWND) {
    let target = hwnd.0 as isize;
    if link().is_some() {
        NUDGE.store(true, Ordering::Relaxed);
        if let Ok(mut s) = SNAPSHOT.lock() {
            s.status = Status::Loading;
        }
    }
    std::thread::spawn(move || {
        let mut last = std::time::Instant::now();
        loop {
            if NUDGE.swap(false, Ordering::Relaxed) || last.elapsed() >= Duration::from_secs(600) {
                last = std::time::Instant::now();
                if let Some(url) = link() {
                    let result = read(&url);
                    if let Ok(mut s) = SNAPSHOT.lock() {
                        *s = match result {
                            Ok(events) => Snapshot { status: Status::Ready, events },
                            // Keep what was shown if a later read fails.
                            Err(e) => Snapshot { status: Status::Failed(e), ..s.clone() },
                        };
                    }
                    unsafe {
                        let _ = PostMessageW(Some(HWND(target as *mut _)), WM_CALENDAR, WPARAM(0), LPARAM(0));
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

/// 0 for Monday, of a civil date.
pub fn weekday(year: i32, month: u32, day: u32) -> usize {
    // Sakamoto's method gives Sunday as 0.
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let d = (y + y / 4 - y / 100 + y / 400 + t[(month - 1) as usize] + day as i32).rem_euclid(7);
    ((d + 6) % 7) as usize
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// "Today", "Tomorrow" or "Fri 12 Dec" for a day `offset` days from `today`.
pub fn day_label(today: Moment, day: Moment) -> String {
    const NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let same = |a: Moment, b: Moment| (a.year, a.month, a.day) == (b.year, b.month, b.day);
    if same(day, today) {
        "Today".into()
    } else if same(day, today.add_days(1)) {
        "Tomorrow".into()
    } else {
        format!("{} {} {}", NAMES[weekday(day.year, day.month, day.day)], day.day, MONTHS[(day.month - 1) as usize])
    }
}

/// The events of one day, with all-day ones first.
pub fn on_day(events: &[Event], day: Moment) -> Vec<&Event> {
    let start = day.midnight();
    let end = start.add_days(1);
    events.iter().filter(|e| e.start < end && e.end > start).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weekdays_and_month_lengths() {
        assert_eq!(weekday(2026, 12, 9), 2, "a Wednesday");
        assert_eq!(weekday(2024, 2, 29), 3, "a Thursday");
        assert_eq!(weekday(2000, 1, 1), 5, "a Saturday");
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2100, 2), 28);
        assert_eq!(days_in_month(2026, 12), 31);
        assert_eq!(days_in_month(2026, 4), 30);
    }

    #[test]
    fn days_are_named_for_the_agenda() {
        let today = Moment::new(2026, 12, 9, 0, 0);
        assert_eq!(day_label(today, today), "Today");
        assert_eq!(day_label(today, today.add_days(1)), "Tomorrow");
        assert_eq!(day_label(today, today.add_days(3)), "Sat 12 Dec");
        assert_eq!(day_label(today, Moment::new(2027, 1, 1, 9, 0)), "Fri 1 Jan");
    }

    #[test]
    fn only_https_addresses_with_room_for_a_secret_count_as_links() {
        let good = "https://calendar.google.com/calendar/ical/me%40gmail.com/private-0123abcd4567/basic.ics";
        assert!(looks_like_link(good));
        assert!(looks_like_link(&format!("  {good}\n")));
        for bad in ["", "http://calendar.google.com/calendar/ical/x/private-aaaaaaaaaaaaaaaa/basic.ics", "https://x.y", "hello world this is not a link at all, really", "https://a.com/some thing with spaces/in it for sure"] {
            assert!(!looks_like_link(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_days_events_include_all_day_and_spanning_ones() {
        let ev = |sh: u32, eh: u32, all: bool, d: u32| Event { start: Moment::new(2026, 12, d, sh, 0), end: Moment::new(2026, 12, d, eh, 0), all_day: all, title: String::new(), location: String::new() };
        let events = vec![ev(9, 10, false, 9), ev(0, 0, true, 9), ev(9, 10, false, 10)];
        let mut fixed = events.clone();
        fixed[1].end = Moment::new(2026, 12, 10, 0, 0);
        let day = Moment::new(2026, 12, 9, 15, 0);
        assert_eq!(on_day(&fixed, day).len(), 2);
        assert_eq!(on_day(&fixed, day.add_days(1)).len(), 1);
        assert_eq!(on_day(&fixed, day.add_days(5)).len(), 0);
    }

    #[test]
    fn copied_text_is_told_apart() {
        let secret = "https://calendar.google.com/calendar/ical/me%40gmail.com/private-0123456789abcdef/basic.ics";
        assert_eq!(classify(&format!("  {secret}
")), Pasted::Link);
        assert_eq!(classify("https://example.org/feeds/work/ical/team"), Pasted::Link);
        assert_eq!(classify("https://calendar.google.com/calendar/u/0/r/settings/calendar/abcdefghijklmnop"), Pasted::WrongAddress);
        assert_eq!(classify("https://calendar.google.com/calendar/embed?src=me%40gmail.com&ctz=Europe"), Pasted::WrongAddress);
        assert_eq!(classify("hello there"), Pasted::Nothing);
        assert_eq!(classify(""), Pasted::Nothing);
    }
}
