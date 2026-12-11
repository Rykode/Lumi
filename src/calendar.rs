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
/// How many days the agenda lists.
pub const AHEAD_DAYS: i64 = 14;
/// The days around today that are read, so the month grid can be browsed a few months each way.
const READ_BEHIND: i64 = 95;
const READ_AHEAD: i64 = 124;
/// How many months the grid can be moved from the current one.
pub const MONTHS_BACK: i32 = 2;
pub const MONTHS_AHEAD: i32 = 3;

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

/// Reads the calendar again now.
pub fn refresh() {
    if link().is_some() {
        NUDGE.store(true, Ordering::Relaxed);
    }
}

thread_local! {
    /// The month shown in the grid and the day picked in it (None: this month, today).
    static VIEW: std::cell::Cell<Option<(i32, u32)>> = const { std::cell::Cell::new(None) };
    static PICKED: std::cell::Cell<Option<(i32, u32, u32)>> = const { std::cell::Cell::new(None) };
}

fn today() -> (i32, u32, u32) {
    let now = Moment::now();
    (now.year, now.month, now.day)
}

/// `ym` moved by `delta` months.
pub fn shift_month((year, month): (i32, u32), delta: i32) -> (i32, u32) {
    let index = year * 12 + month as i32 - 1 + delta;
    (index.div_euclid(12), index.rem_euclid(12) as u32 + 1)
}

/// The month shown in the grid.
pub fn view() -> (i32, u32) {
    let (y, m, _) = today();
    VIEW.get().unwrap_or((y, m))
}

pub fn picked() -> Option<(i32, u32, u32)> {
    PICKED.get()
}

/// Moves the grid by `delta` months, within the browsable range.
pub fn step_month(delta: i32) {
    let (y, m, _) = today();
    let next = shift_month(view(), delta);
    let away = (next.0 * 12 + next.1 as i32) - (y * 12 + m as i32);
    if (-MONTHS_BACK..=MONTHS_AHEAD).contains(&away) {
        VIEW.set(Some(next));
    }
}

pub fn pick(day: u32) {
    let (y, m) = view();
    PICKED.set(Some((y, m, day)));
}

/// Back to this month with today's date.
pub fn go_today() {
    VIEW.set(None);
    PICKED.set(None);
}

pub fn month_name(month: u32) -> &'static str {
    const NAMES: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    NAMES[(month.clamp(1, 12) - 1) as usize]
}

/// "in 25 min", "in 2 h 10 min", "now".
pub fn until_text(minutes: i64) -> String {
    match minutes {
        ..=0 => "now".into(),
        1..60 => format!("in {minutes} min"),
        _ if minutes % 60 == 0 => format!("in {} h", minutes / 60),
        _ => format!("in {} h {} min", minutes / 60, minutes % 60),
    }
}

/// A timed event that has not ended and starts within a day, and the minutes until it starts.
pub fn next_up(events: &[Event], now: Moment) -> Option<(&Event, i64)> {
    events.iter().filter(|e| !e.all_day && e.end > now && now.minutes_until(e.start) < 1440).min_by_key(|e| e.start).map(|e| (e, now.minutes_until(e.start)))
}

/// How long an event lasts, like "45 min" or "1 h 30 min".
pub fn duration_text(minutes: i64) -> String {
    match minutes {
        ..60 => format!("{} min", minutes.max(1)),
        _ if minutes % 60 == 0 => format!("{} h", minutes / 60),
        _ => format!("{} h {} min", minutes / 60, minutes % 60),
    }
}

pub fn snapshot() -> Snapshot {
    SNAPSHOT.lock().map(|s| s.clone()).unwrap_or_default()
}

/// Reads the calendar at `url` for the days from today on.
fn read(url: &str) -> Result<Vec<Event>, String> {
    let text = crate::calendar_feed::fetch(url).map_err(|e| e.to_string())?;
    let today = Moment::now().midnight();
    Ok(ics::parse(&text).between(today.add_days(-READ_BEHIND), today.add_days(READ_AHEAD)))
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
                    // The link may have been removed or changed while this was being read.
                    if link().as_deref() != Some(url.as_str()) {
                        continue;
                    }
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

/// How many events there are in the `days` days from `from`.
pub fn on_range(events: &[Event], from: Moment, days: i64) -> usize {
    let (start, end) = (from.midnight(), from.midnight().add_days(days));
    events.iter().filter(|e| e.start < end && e.end > start).count()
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

    #[test]
    fn months_step_across_years_and_the_grid_stays_in_range() {
        assert_eq!(shift_month((2026, 12), 1), (2027, 1));
        assert_eq!(shift_month((2026, 1), -1), (2025, 12));
        assert_eq!(shift_month((2026, 6), -18), (2024, 12));
        let (y, m, _) = today();
        go_today();
        assert_eq!(view(), (y, m));
        for _ in 0..10 {
            step_month(1);
        }
        assert_eq!(view(), shift_month((y, m), MONTHS_AHEAD));
        for _ in 0..10 {
            step_month(-1);
        }
        assert_eq!(view(), shift_month((y, m), -MONTHS_BACK));
        pick(9);
        assert_eq!(picked(), Some((view().0, view().1, 9)));
        go_today();
        assert_eq!(picked(), None);
    }

    #[test]
    fn countdowns_and_the_next_event() {
        assert_eq!(until_text(0), "now");
        assert_eq!(until_text(25), "in 25 min");
        assert_eq!(until_text(120), "in 2 h");
        assert_eq!(until_text(130), "in 2 h 10 min");
        assert_eq!(duration_text(45), "45 min");
        assert_eq!(duration_text(90), "1 h 30 min");
        let at = |h, m| Moment::new(2026, 12, 9, h, m);
        let ev = |start: Moment, mins, all_day, title: &str| Event { start, end: start.add_minutes(mins), all_day, title: title.into(), location: String::new() };
        let events = [ev(at(8, 0), 60, false, "done"), ev(at(0, 0), 1440, true, "all day"), ev(at(15, 0), 30, false, "later"), ev(at(11, 30), 30, false, "soon")];
        let (e, mins) = next_up(&events, at(11, 0)).unwrap();
        assert_eq!((e.title.as_str(), mins), ("soon", 30));
        assert_eq!(next_up(&events, at(11, 45)).unwrap().0.title, "soon", "one that is under way counts");
        assert!(next_up(&events, at(16, 0)).is_none());
        assert!(next_up(&events, Moment::new(2026, 12, 7, 12, 0)).is_none(), "nothing within a day");
    }
}
