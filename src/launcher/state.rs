//! What the search row holds: the entries to search, the text typed, which result is selected.
//! Lives on the interface thread; the app scan runs on its own thread and hands its list over.

use std::cell::{Cell, RefCell};
use std::sync::Mutex;

use super::catalog::{self, Entry};
use super::{launch, search, store};
use crate::dashboard::LAUNCH_ROWS;

thread_local! {
    static ENTRIES: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
    static QUERY: RefCell<String> = const { RefCell::new(String::new()) };
    static SELECTED: Cell<usize> = const { Cell::new(0) };
    /// The last search: which list it ran on, for what text, and what it found. The pointer asks for the
    /// results on every move, so a search runs again only when one of those changes.
    static CACHE: RefCell<Option<(u64, String, Vec<Entry>)>> = const { RefCell::new(None) };
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

/// The finished scan, waiting for the interface thread to pick it up.
static SCANNED: Mutex<Option<Vec<Entry>>> = Mutex::new(None);

/// Lists the installed apps on a background thread.
pub fn start_scan() {
    std::thread::spawn(|| {
        let apps = catalog::scan_apps();
        if let Ok(mut slot) = SCANNED.lock() {
            *slot = Some(apps);
        }
    });
}

fn adopt_scan() {
    if let Some(apps) = SCANNED.lock().ok().and_then(|mut s| s.take()) {
        set_entries(apps);
    }
}

pub fn set_entries(entries: Vec<Entry>) {
    ENTRIES.with(|e| *e.borrow_mut() = entries);
    GENERATION.set(GENERATION.get() + 1);
}

pub fn set_query(text: &str) {
    QUERY.with(|q| *q.borrow_mut() = text.to_string());
    SELECTED.set(0);
}

pub fn query() -> String {
    QUERY.with(|q| q.borrow().clone())
}

/// The best matches for what is typed, at most as many as the rows there are.
pub fn results() -> Vec<Entry> {
    adopt_scan();
    let (query, generation) = (query(), GENERATION.get());
    if let Some(found) = CACHE.with(|c| c.borrow().as_ref().filter(|(g, q, _)| *g == generation && *q == query).map(|(_, _, r)| r.clone())) {
        return found;
    }
    let found = ENTRIES.with(|e| search::search(&e.borrow(), &store::recents(), &query, LAUNCH_ROWS));
    CACHE.with(|c| *c.borrow_mut() = Some((generation, query, found.clone())));
    found
}

pub fn selected() -> usize {
    SELECTED.get()
}

pub fn move_selection(delta: i32) {
    let count = results().len() as i32;
    if count == 0 {
        SELECTED.set(0);
        return;
    }
    SELECTED.set((SELECTED.get() as i32 + delta).rem_euclid(count) as usize);
}

pub fn launch_result(i: usize) {
    if let Some(entry) = results().get(i) {
        launch::open(&entry.target);
        GENERATION.set(GENERATION.get() + 1);
        set_query("");
    }
}

pub fn launch_selected() {
    launch_result(selected());
}

/// Pins result `i`, or unpins it if it is pinned.
pub fn toggle_pin(i: usize) {
    if let Some(entry) = results().get(i) {
        if store::is_pinned(&entry.target) {
            store::unpin(&entry.target);
        } else {
            store::pin(&entry.target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::{catalog::Kind, store};

    fn app(name: &str, target: &str) -> Entry {
        Entry { name: name.into(), target: target.into(), kind: Kind::App }
    }

    fn some_apps() {
        set_entries(vec![app("Notepad", "n.lnk"), app("Notes", "no.lnk"), app("Calculator", "c.lnk")]);
    }

    #[test]
    fn results_follow_query() {
        some_apps();
        assert!(results().is_empty());
        set_query("not");
        let names: Vec<String> = results().into_iter().map(|e| e.name).collect();
        assert!(names.contains(&"Notepad".to_string()) && names.contains(&"Notes".to_string()) && !names.contains(&"Calculator".to_string()));
    }

    #[test]
    fn selection_wraps_and_resets_with_the_query() {
        some_apps();
        set_query("not");
        assert_eq!(selected(), 0);
        move_selection(-1);
        assert_eq!(selected(), results().len() - 1);
        move_selection(1);
        assert_eq!(selected(), 0);
        move_selection(1);
        set_query("note");
        assert_eq!(selected(), 0);
    }

    #[test]
    fn empty_results_selection_is_zero() {
        some_apps();
        set_query("zzz");
        move_selection(1);
        move_selection(-1);
        assert_eq!(selected(), 0);
        launch_selected();
        assert_eq!(query(), "zzz", "nothing to launch, the query stays");
    }

    #[test]
    fn launch_selected_clears_the_query_and_is_remembered() {
        some_apps();
        set_query("calc");
        launch_selected();
        assert_eq!(query(), "");
        assert_eq!(store::recents().first().map(String::as_str), Some("c.lnk"));
    }

    #[test]
    fn toggle_pin_flips_the_store() {
        some_apps();
        set_query("calc");
        toggle_pin(0);
        assert!(store::is_pinned("c.lnk"));
        toggle_pin(0);
        assert!(!store::is_pinned("c.lnk"));
    }
}
