//! Reminders that go by the wall clock, kept in `%APPDATA%\Lumi\reminders.txt` so they survive a restart. One
//! that came due while Lumi was closed is told once on the next start (if it is less than a day old).

use std::cell::RefCell;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq)]
pub struct Reminder {
    pub id: u64,
    pub at: u64,
    pub text: String,
}

thread_local! {
    static LIST: RefCell<Option<Vec<Reminder>>> = const { RefCell::new(None) };
}

const LATE: u64 = 90;
const STALE: u64 = 24 * 3600;

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn path() -> Option<std::path::PathBuf> {
    Some(std::path::Path::new(&std::env::var_os("APPDATA")?).join("Lumi").join("reminders.txt"))
}

fn text_of(list: &[Reminder]) -> String {
    list.iter().map(|r| format!("{}\t{}\t{}\n", r.id, r.at, r.text.replace(['\t', '\n', '\r'], " "))).collect()
}

fn parse(text: &str) -> Vec<Reminder> {
    text.lines()
        .filter_map(|l| {
            let mut p = l.splitn(3, '\t');
            Some(Reminder { id: p.next()?.parse().ok()?, at: p.next()?.parse().ok()?, text: p.next()?.to_string() })
        })
        .collect()
}

fn with<R>(f: impl FnOnce(&mut Vec<Reminder>) -> R) -> R {
    LIST.with(|l| {
        let mut l = l.borrow_mut();
        let list = l.get_or_insert_with(|| path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| parse(t.trim_start_matches('\u{feff}'))).unwrap_or_default());
        f(list)
    })
}

fn save(list: &[Reminder]) {
    if let Some(p) = path() {
        crate::atomic::write(&p, &text_of(list));
    }
}

/// Adds a reminder. False when there are as many as are kept already.
pub fn add(at: u64, text: &str) -> bool {
    with(|list| {
        if list.len() >= 200 {
            return false;
        }
        let id = list.iter().map(|r| r.id).max().unwrap_or(0) + 1;
        list.push(Reminder { id, at, text: text.trim().to_string() });
        list.sort_by_key(|r| r.at);
        save(list);
        true
    })
}

pub fn cancel(id: u64) {
    with(|list| {
        list.retain(|r| r.id != id);
        save(list);
    });
}

pub fn pending() -> Vec<Reminder> {
    with(|list| list.clone())
}

/// The reminders whose time has come at `now`, each with whether it is late (told after its time), removed.
/// One more than a day late is dropped without a word.
pub fn due(now: u64) -> Vec<(Reminder, bool)> {
    with(|list| {
        if !list.iter().any(|r| r.at <= now) {
            return Vec::new();
        }
        let (gone, rest): (Vec<Reminder>, Vec<Reminder>) = std::mem::take(list).into_iter().partition(|r| r.at <= now);
        *list = rest;
        save(list);
        gone.into_iter().filter(|r| now - r.at <= STALE).map(|r| (r.clone(), now - r.at > LATE)).collect()
    })
}

/// What `remind ...` asks for: when (unix seconds), what, and how the time reads.
pub fn parse_ask(text: &str, now: u64, local_offset_min: i32) -> Option<(u64, String, String)> {
    let lower = text.trim();
    let rest = lower.strip_prefix("remind").or_else(|| lower.strip_prefix("Remind"))?;
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let mut words: Vec<&str> = rest.split_whitespace().collect();
    if words.first().is_some_and(|w| w.eq_ignore_ascii_case("me")) {
        words.remove(0);
    }
    if words.first().is_some_and(|w| w.eq_ignore_ascii_case("to")) {
        words.remove(0);
    }
    if words.len() < 2 {
        return None;
    }
    split_when(&words, true, now, local_offset_min)
}

/// Finds the time in `words`: at the front when `leading` allows it ("15m call mom"), or at the end after the word
/// "in", "at" or "tomorrow" ("call mom in 15 min"). Gives when, what is left, and how the time reads.
pub fn split_when(words: &[&str], leading: bool, now: u64, local_offset_min: i32) -> Option<(u64, String, String)> {
    let when = |w: &[&str]| resolve(w, now, local_offset_min);
    // The time first ("in 15 min call mom", "at 5pm call mom"): the longest that reads as one.
    for k in (1..=4.min(words.len().saturating_sub(1))).rev().filter(|_| leading) {
        if let Some((at, label)) = when(&words[..k]) {
            return Some((at, words[k..].join(" "), label));
        }
    }
    // Or last ("call mom in 15 min", "call mom tomorrow at 9am"): it must start with a word that says so.
    for k in (1..=4.min(words.len().saturating_sub(1))).rev() {
        let tail = &words[words.len() - k..];
        if matches!(tail[0].to_lowercase().as_str(), "in" | "at" | "tomorrow")
            && let Some((at, label)) = when(tail)
        {
            return Some((at, words[..words.len() - k].join(" "), label));
        }
    }
    None
}

fn resolve(w: &[&str], now: u64, off: i32) -> Option<(u64, String)> {
    let low: Vec<String> = w.iter().map(|x| x.to_lowercase()).collect();
    let words: Vec<&str> = low.iter().map(String::as_str).collect();
    let (tomorrow, words) = match words.first() {
        Some(&"tomorrow") => (true, &words[1..]),
        _ => (false, &words[..]),
    };
    let words = match words.first() {
        Some(&"at") | Some(&"@") => &words[1..],
        _ => words,
    };
    if !tomorrow && words.first() == Some(&"in") {
        let length = words[1..].join("");
        // "in 3" alone is not a length of time: a unit has to say which.
        if !length.chars().any(|c| c.is_ascii_alphabetic()) {
            return None;
        }
        let secs = crate::instant::parse_length(&length)?;
        return Some((now + secs, format!("in {}", crate::instant::length_words(secs))));
    }
    if !tomorrow && w.first().is_some_and(|f| f.to_lowercase() != "at") && let Some(secs) = crate::instant::parse_length(&words.join("")).filter(|_| words.iter().any(|x| x.chars().any(|c| c.is_ascii_alphabetic()))) {
        return Some((now + secs, format!("in {}", crate::instant::length_words(secs))));
    }
    let (minutes, twelve, used) = crate::instant::parse_clock(words)?;
    if used != words.len() {
        return None;
    }
    let local = (now as i64 + i64::from(off) * 60).rem_euclid(86_400);
    let mut target = now as i64 + i64::from(minutes) * 60 - local;
    if tomorrow || target <= now as i64 {
        target += 86_400;
    }
    let day = if tomorrow || target - now as i64 > 20 * 3600 && i64::from(minutes) * 60 <= local { "tomorrow at " } else { "at " };
    Some((target as u64, format!("{day}{}", crate::instant::show_clock(minutes, twelve))))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000; // a fixed moment

    fn ask(t: &str) -> Option<(u64, String, String)> {
        parse_ask(t, NOW, 300)
    }

    #[test]
    fn reminders_read_the_time_first_or_last() {
        assert_eq!(ask("remind 15m call mom").map(|r| (r.0 - NOW, r.1)), Some((900, "call mom".to_string())));
        assert_eq!(ask("remind me to call mom in 2 hours").map(|r| (r.0 - NOW, r.1)), Some((7200, "call mom".to_string())));
        assert_eq!(ask("remind in 10 min stretch").map(|r| (r.0 - NOW, r.1)), Some((600, "stretch".to_string())));
        let local = (NOW as i64 + 300 * 60).rem_euclid(86_400);
        let at5 = ask("remind at 5pm call").unwrap();
        assert_eq!(at5.1, "call");
        assert_eq!((at5.0 as i64 + 300 * 60).rem_euclid(86_400), 17 * 3600);
        assert!(at5.0 > NOW && at5.0 - NOW <= 86_400, "{local}");
        let tomorrow = ask("remind tomorrow 9am standup").unwrap();
        assert_eq!((tomorrow.0 as i64 + 300 * 60).rem_euclid(86_400), 9 * 3600);
        assert!(tomorrow.0 - NOW > 0 && tomorrow.0 - NOW <= 2 * 86_400);
        assert_eq!(ask("remind call dad tomorrow at 9am").map(|r| r.1), Some("call dad".to_string()));
        for no in ["remind", "remind 15m", "remind me", "reminder 15m x", "remindx 10m a", "remind soon call"] {
            assert!(ask(no).is_none(), "{no}");
        }
    }

    #[test]
    fn what_is_due_goes_once_and_a_stale_one_goes_quietly() {
        let _guard = crate::appdata_lock();
        let dir = std::env::temp_dir().join(format!("lumi_sched_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        // SAFETY: tests that touch APPDATA hold the lock.
        unsafe { std::env::set_var("APPDATA", &dir) };
        LIST.with(|l| *l.borrow_mut() = None);
        add(NOW + 100, "later");
        add(NOW - 10, "just now");
        add(NOW - 600, "late");
        add(NOW - 3 * 86_400, "stale");
        let got: Vec<(String, bool)> = due(NOW).into_iter().map(|(r, late)| (r.text, late)).collect();
        assert_eq!(got, [("late".to_string(), true), ("just now".to_string(), false)]);
        assert_eq!(pending().len(), 1);
        LIST.with(|l| *l.borrow_mut() = None);
        assert_eq!(pending().len(), 1, "it was saved");
        cancel(pending()[0].id);
        assert!(pending().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
