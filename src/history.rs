use std::cell::RefCell;
use std::time::{Instant, SystemTime};

use crate::notifications::Notice;

pub const CAP: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub notice: Notice,
    pub at: Instant,
    pub wall: SystemTime,
}

thread_local! {
    static LIST: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
}

/// Adds a notification at the top. The same toast listed again (Windows does that) replaces its old entry.
pub fn record(notice: Notice, now: Instant) {
    LIST.with(|l| {
        let mut l = l.borrow_mut();
        l.retain(|e| e.notice.id != notice.id);
        l.insert(0, Entry { notice, at: now, wall: SystemTime::now() });
        l.truncate(CAP);
    });
}

/// The entries that contain `query` in the app, title or message, newest first; a blank query lists all.
pub fn rows(query: &str) -> Vec<Entry> {
    let query = query.trim().to_lowercase();
    LIST.with(|l| {
        l.borrow()
            .iter()
            .filter(|e| query.is_empty() || [&e.notice.app, &e.notice.title, &e.notice.body].iter().any(|t| t.to_lowercase().contains(&query)))
            .cloned()
            .collect()
    })
}

pub fn count() -> usize {
    LIST.with(|l| l.borrow().len())
}

pub fn clear() {
    LIST.with(|l| l.borrow_mut().clear());
}

/// "now", "5 min", "2 h", "3 d".
pub fn age_text(secs: u64) -> String {
    match secs {
        0..60 => "now".to_string(),
        60..3600 => format!("{} min", secs / 60),
        3600..86_400 => format!("{} h", secs / 3600),
        _ => format!("{} d", secs / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(id: u32, app: &str, title: &str, body: &str) -> Notice {
        Notice { app: app.into(), title: title.into(), body: body.into(), id, aumid: String::new() }
    }

    fn titles(query: &str) -> Vec<String> {
        rows(query).into_iter().map(|e| e.notice.title).collect()
    }

    #[test]
    fn newest_first() {
        clear();
        let now = Instant::now();
        record(notice(1, "Mail", "first", ""), now);
        record(notice(2, "Mail", "second", ""), now);
        assert_eq!(titles(""), ["second", "first"]);
        assert_eq!(count(), 2);
    }

    #[test]
    fn the_same_toast_listed_again_is_one_entry_moved_to_the_top() {
        clear();
        let now = Instant::now();
        record(notice(1, "Mail", "a", ""), now);
        record(notice(2, "Mail", "b", ""), now);
        record(notice(1, "Mail", "a again", ""), now);
        assert_eq!(titles(""), ["a again", "b"]);
    }

    #[test]
    fn the_oldest_go_past_the_cap() {
        clear();
        let now = Instant::now();
        for id in 0..(CAP as u32 + 25) {
            record(notice(id, "App", &format!("n{id}"), ""), now);
        }
        assert_eq!(count(), CAP);
        let all = titles("");
        assert_eq!(all[0], format!("n{}", CAP + 24));
        assert_eq!(all.last().unwrap(), "n25");
    }

    #[test]
    fn search_matches_app_title_and_message_without_regard_to_case() {
        clear();
        let now = Instant::now();
        record(notice(1, "Slack", "Standup", "at ten"), now);
        record(notice(2, "Mail", "Invoice", "Due on (Friday)"), now);
        assert_eq!(titles("slack"), ["Standup"]);
        assert_eq!(titles("INVOICE"), ["Invoice"]);
        assert_eq!(titles("at TEN"), ["Standup"]);
        assert_eq!(titles("(friday"), ["Invoice"], "characters like brackets are plain text");
        assert!(titles("zzz").is_empty());
        assert_eq!(titles("  ").len(), 2, "a blank search lists everything");
    }

    #[test]
    fn clear_empties_it() {
        record(notice(9, "App", "x", ""), Instant::now());
        clear();
        assert_eq!(count(), 0);
        assert!(rows("").is_empty());
    }

    #[test]
    fn ages_read_in_the_largest_unit() {
        assert_eq!(age_text(4), "now");
        assert_eq!(age_text(59), "now");
        assert_eq!(age_text(60), "1 min");
        assert_eq!(age_text(59 * 60), "59 min");
        assert_eq!(age_text(3600), "1 h");
        assert_eq!(age_text(5 * 3600 + 20), "5 h");
        assert_eq!(age_text(86_400), "1 d");
        assert_eq!(age_text(3 * 86_400), "3 d");
    }
}
