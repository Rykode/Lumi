use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Instant, SystemTime};

use crate::notifications::Notice;

pub const CAP: usize = 200;
/// The rows the page draws.
const ROWS: usize = crate::dashboard::CLIP_ROWS;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub notice: Notice,
    pub at: Instant,
    pub wall: SystemTime,
}

/// The list generation and search a copy of the matches was made for, and the matches.
type Matches = (u64, String, Rc<Vec<Entry>>);

thread_local! {
    static LIST: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
    static QUERY: RefCell<String> = const { RefCell::new(String::new()) };
    static SCROLL: Cell<usize> = const { Cell::new(0) };
    /// Bumped whenever the list changes, so the filtered copy below is made again.
    static GENERATION: Cell<u64> = const { Cell::new(0) };
    /// The entries that match the search: the page asks for them many times a frame.
    static SHOWN: RefCell<Option<Matches>> = const { RefCell::new(None) };
}

/// Adds a notification at the top. The same toast listed again (Windows does that) replaces its old entry.
pub fn record(notice: Notice, now: Instant) {
    LIST.with(|l| {
        let mut l = l.borrow_mut();
        l.retain(|e| e.notice.id != notice.id);
        l.insert(0, Entry { notice, at: now, wall: SystemTime::now() });
        l.truncate(CAP);
    });
    GENERATION.set(GENERATION.get() + 1);
}

/// The newest notification, whatever the search says.
pub fn newest() -> Option<Entry> {
    LIST.with(|l| l.borrow().first().cloned())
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

/// What is typed in the page's search field.
pub fn query() -> String {
    QUERY.with(|q| q.borrow().clone())
}

pub fn set_query(text: &str) {
    QUERY.with(|q| *q.borrow_mut() = text.to_string());
    SCROLL.set(0);
}

/// How many entries match the search.
pub fn visible_count() -> usize {
    shown().len()
}

/// What matches the search, worked out again only when the list or the search changed.
fn shown() -> Rc<Vec<Entry>> {
    let (generation, query) = (GENERATION.get(), query());
    if let Some(found) = SHOWN.with(|s| s.borrow().as_ref().filter(|(g, q, _)| *g == generation && *q == query).map(|(_, _, f)| f.clone())) {
        return found;
    }
    let found = Rc::new(rows(&query));
    SHOWN.with(|s| *s.borrow_mut() = Some((generation, query, found.clone())));
    found
}

/// The first row drawn, kept inside the list.
pub fn scroll() -> usize {
    SCROLL.get().min(visible_count().saturating_sub(ROWS))
}

/// How many rows are drawn.
pub fn visible_rows() -> usize {
    visible_count().saturating_sub(scroll()).min(ROWS)
}

/// Scrolls by `rows`, staying inside the list. Whether it moved.
pub fn scroll_by(rows: i32) -> bool {
    let most = visible_count().saturating_sub(ROWS);
    let before = scroll();
    SCROLL.set((before as i32 + rows).clamp(0, most as i32) as usize);
    scroll() != before
}

/// The entry in drawn row `row`.
pub fn at(row: usize) -> Option<Entry> {
    shown().get(scroll() + row).cloned()
}

/// How many notifications are kept, whatever the search says.
pub fn count() -> usize {
    LIST.with(|l| l.borrow().len())
}

pub fn clear() {
    LIST.with(|l| l.borrow_mut().clear());
    GENERATION.set(GENERATION.get() + 1);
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

    fn fill(n: u32) {
        clear();
        set_query("");
        let now = Instant::now();
        for id in 0..n {
            record(notice(id, "App", &format!("n{id}"), ""), now);
        }
    }

    #[test]
    fn the_list_shows_a_page_of_rows_and_scrolls_to_the_ends() {
        let page = crate::dashboard::CLIP_ROWS;
        fill(10);
        assert_eq!((visible_count(), visible_rows(), scroll()), (10, page, 0));
        assert_eq!(at(0).unwrap().notice.title, "n9", "the newest first");
        assert!(scroll_by(3) && scroll() == 3);
        assert_eq!(at(0).unwrap().notice.title, "n6", "a row is what is drawn there, not what is at the top");
        assert!(scroll_by(100));
        assert_eq!(scroll(), 10 - page, "it stops when the last row is in view");
        assert!(!scroll_by(1), "and does not move further");
        assert!(scroll_by(-100) && scroll() == 0);
        fill(2);
        assert_eq!((visible_rows(), scroll_by(1)), (2, false), "a short list has nothing to scroll");
        assert!(at(5).is_none());
    }

    #[test]
    fn what_the_page_reads_stays_current_as_notifications_come_and_go() {
        fill(3);
        assert_eq!(visible_count(), 3);
        record(notice(99, "App", "late", ""), Instant::now());
        assert_eq!((visible_count(), at(0).unwrap().notice.title), (4, "late".to_string()), "a new one shows at once");
        set_query("late");
        assert_eq!(visible_count(), 1);
        record(notice(100, "App", "late again", ""), Instant::now());
        assert_eq!(visible_count(), 2, "a new one that matches joins the search");
        clear();
        assert_eq!(visible_count(), 0);
        set_query("");
    }

    #[test]
    fn a_new_search_starts_at_the_top_and_narrows_the_list() {
        fill(10);
        scroll_by(4);
        set_query("n7");
        assert_eq!((scroll(), visible_count()), (0, 1));
        assert_eq!(at(0).unwrap().notice.title, "n7");
        set_query("");
        assert_eq!(visible_count(), 10);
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
