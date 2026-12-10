//! What the search row holds: the entries to search, the text typed, which result is selected.
//! Lives on the interface thread; the app scan runs on its own thread and hands its list over.

use std::cell::{Cell, RefCell};
use std::sync::Mutex;

use super::catalog::{self, Entry, Kind};
use super::files::{self, Index};
use super::{launch, search, store};
use crate::dashboard::LAUNCH_ROWS;

/// A finished search: the list generation, the text, whether files were searched, and what was found.
type Found = (u64, String, bool, Vec<Entry>);

thread_local! {
    static ENTRIES: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
    static QUERY: RefCell<String> = const { RefCell::new(String::new()) };
    static SELECTED: Cell<usize> = const { Cell::new(0) };
    /// The last search: which list it ran on, for what text, and what it found. The pointer asks for the
    /// results on every move, so a search runs again only when one of those changes.
    static CACHE: RefCell<Option<Found>> = const { RefCell::new(None) };
    static FILES: RefCell<Index> = RefCell::new(Index::default());
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

/// The finished scan, waiting for the interface thread to pick it up.
static SCANNED: Mutex<Option<Vec<Entry>>> = Mutex::new(None);
static FILES_SCANNED: Mutex<Option<Index>> = Mutex::new(None);
static WALKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Lists the installed apps on a background thread, uses the file list saved last time right away,
/// and walks the drives again for a fresh one.
pub fn start_scan() {
    std::thread::spawn(|| {
        let apps = catalog::scan_apps();
        if let Ok(mut slot) = SCANNED.lock() {
            *slot = Some(apps);
        }
    });
    if let Some(saved) = files::load() {
        set_files(saved);
    }
    rebuild_files();
}

/// Walks the drives for file names on a background thread, at low priority; one walk at a time.
pub fn rebuild_files() {
    use std::sync::atomic::Ordering;
    if WALKING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
        let index = files::walk(&files::roots(), files::CAP);
        files::save(&index);
        if let Ok(mut slot) = FILES_SCANNED.lock() {
            *slot = Some(index);
        }
        WALKING.store(false, Ordering::SeqCst);
    });
}

fn adopt_scan() {
    if let Some(apps) = SCANNED.lock().ok().and_then(|mut s| s.take()) {
        set_entries(apps);
    }
    if let Some(index) = FILES_SCANNED.lock().ok().and_then(|mut s| s.take()) {
        set_files(index);
    }
}

pub fn set_files(index: Index) {
    FILES.with(|f| *f.borrow_mut() = index);
    GENERATION.set(GENERATION.get() + 1);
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
    let (query, generation, with_files) = (query(), GENERATION.get(), crate::settings::get().launcher_files);
    if let Some(found) = CACHE.with(|c| c.borrow().as_ref().filter(|(g, q, f, _)| *g == generation && *q == query && *f == with_files).map(|(_, _, _, r)| r.clone())) {
        return found;
    }
    let recents = store::recents();
    let mut found = ENTRIES.with(|e| search::scored(&e.borrow(), &recents, &query, LAUNCH_ROWS));
    if with_files {
        FILES.with(|f| {
            let f = f.borrow();
            for (score, i) in f.search(&query, LAUNCH_ROWS) {
                let entry = f.entry(i);
                let lift = search::recent_lift(&recents, &entry.target);
                found.push((score + lift, entry));
            }
        });
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    let found: Vec<Entry> = found.into_iter().take(LAUNCH_ROWS).map(|(_, e)| e).collect();
    CACHE.with(|c| *c.borrow_mut() = Some((generation, query, with_files, found.clone())));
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
    if let Some(entry) = results().get(i).filter(|e| e.kind == Kind::App) {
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

    fn file_index(name: &str, files: &[&str]) -> crate::launcher::files::Index {
        let root = std::env::temp_dir().join(format!("lumi-state-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        for f in files {
            std::fs::write(root.join(f), "x").unwrap();
        }
        let index = crate::launcher::files::walk(std::slice::from_ref(&root), 1000);
        let _ = std::fs::remove_dir_all(&root);
        index
    }

    #[test]
    fn file_results_rank_below_apps() {
        crate::settings::set_for_session(|s| s.launcher_files = true);
        set_entries(vec![app("Budget", "b.lnk")]);
        set_files(file_index("rank", &["Budget.xlsx", "Budget 2024 notes.txt"]));
        set_query("budget");
        let found = results();
        assert_eq!(found[0].target, "b.lnk", "the app comes first");
        assert!(found.len() >= 2 && found[1].kind == Kind::File);
    }

    #[test]
    fn files_fill_in_when_no_app_matches() {
        crate::settings::set_for_session(|s| s.launcher_files = true);
        set_entries(vec![app("Calculator", "c.lnk")]);
        set_files(file_index("fill", &["invoice-march.pdf"]));
        set_query("invoice");
        let found = results();
        assert_eq!(found.len(), 1);
        assert!(found[0].target.ends_with("invoice-march.pdf"));
    }

    #[test]
    fn files_off_hides_file_results() {
        set_entries(vec![]);
        set_files(file_index("off", &["invoice-march.pdf"]));
        set_query("invoice");
        crate::settings::set_for_session(|s| s.launcher_files = true);
        assert_eq!(results().len(), 1);
        crate::settings::set_for_session(|s| s.launcher_files = false);
        assert!(results().is_empty(), "switching it off applies at once");
        crate::settings::set_for_session(|s| s.launcher_files = true);
    }

    #[test]
    fn a_file_cannot_be_pinned() {
        crate::settings::set_for_session(|s| s.launcher_files = true);
        set_entries(vec![]);
        set_files(file_index("pin", &["report.docx"]));
        set_query("report");
        let target = results()[0].target.clone();
        toggle_pin(0);
        assert!(!store::is_pinned(&target));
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
