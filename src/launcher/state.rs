//! What the search row holds: the entries to search, the text typed, which result is selected.
//! Lives on the interface thread; the app scan, the file walk and each file search run on their own
//! threads and hand their answers over.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

use super::catalog::{self, Entry, Kind};
use super::files::{self, Index};
use super::{launch, search, store};
use crate::dashboard::LAUNCH_ROWS;

/// Posted to the window when a file search has an answer, so it is drawn.
pub const WM_LAUNCHER: u32 = WM_APP + 10;

/// A finished search: the list generation, the text, whether files were searched, how many file answers had
/// arrived, and what was found.
type Found = (u64, String, bool, u64, Vec<Entry>);

/// What a file search found for one text on one version of the file list.
type FileAnswer = (u64, String, Vec<(i32, Entry)>);

/// The file list and the searches over it. A search over millions of names takes a while, so it runs on a
/// thread of its own and the answer is picked up on the next draw.
struct FileSearch {
    index: Arc<Index>,
    /// Counts the lists put here, so an answer about an older one is not used.
    index_gen: u64,
    found: Arc<Mutex<Option<FileAnswer>>>,
    /// Counts the searches started; one that finds it is no longer the latest gives up.
    latest: Arc<AtomicU64>,
    /// Counts the answers stored, to redo the cached results when one arrives.
    version: Arc<AtomicU64>,
    asked: Option<(u64, String)>,
}

thread_local! {
    static ENTRIES: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
    static QUERY: RefCell<String> = const { RefCell::new(String::new()) };
    static SELECTED: Cell<usize> = const { Cell::new(0) };
    /// The last search. The pointer asks for the results on every move, so a search runs again only when
    /// the list, the text, the file setting or the file answers change.
    static CACHE: RefCell<Option<Found>> = const { RefCell::new(None) };
    static GENERATION: Cell<u64> = const { Cell::new(0) };
    static LAST_SHOWN: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
    static FILE: RefCell<FileSearch> = RefCell::new(FileSearch {
        index: Arc::new(Index::default()),
        index_gen: 0,
        found: Arc::default(),
        latest: Arc::default(),
        version: Arc::default(),
        asked: None,
    });
}

/// The finished scans, waiting for the interface thread to pick them up.
static SCANNED: Mutex<Option<Vec<Entry>>> = Mutex::new(None);
static FILES_SCANNED: Mutex<Option<Index>> = Mutex::new(None);
static WALKING: AtomicBool = AtomicBool::new(false);
static WALKED: AtomicBool = AtomicBool::new(false);
/// The window to tell about a file answer.
static WAKE: AtomicIsize = AtomicIsize::new(0);

pub fn wake() {
    let at = WAKE.load(Ordering::SeqCst);
    if at != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(at as *mut _)), WM_LAUNCHER, WPARAM(0), LPARAM(0));
        }
    }
}

/// Lists the installed apps on a background thread and, if files are searched, starts the walk of the drives.
/// `window` is told when an answer is ready.
pub fn start_scan(window: HWND) {
    WAKE.store(window.0 as isize, Ordering::SeqCst);
    std::thread::spawn(|| {
        let apps = catalog::scan_apps();
        if let Ok(mut slot) = SCANNED.lock() {
            *slot = Some(apps);
        }
        wake();
    });
    if crate::settings::get().launcher_files {
        rebuild_files();
    }
}

/// Walks the drives for file names on a background thread, at low priority; one walk at a time. The list
/// saved by the last walk is used at once while the new one is made.
pub fn rebuild_files() {
    if WALKING.swap(true, Ordering::SeqCst) {
        return;
    }
    WALKED.store(true, Ordering::SeqCst);
    std::thread::spawn(|| {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
        // Background mode lowers the disk and memory priority too, which is what keeps a walk of a slow drive
        // from getting in the way of everything else.
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
        if let Some(saved) = files::load() {
            hand_over(saved);
        }
        let index = files::walk(&files::roots(), files::CAP);
        files::save(&index);
        hand_over(index);
        WALKING.store(false, Ordering::SeqCst);
    });
}

fn hand_over(index: Index) {
    if let Ok(mut slot) = FILES_SCANNED.lock() {
        *slot = Some(index);
    }
    wake();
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
    FILE.with(|f| {
        let mut f = f.borrow_mut();
        f.index = Arc::new(index);
        f.index_gen += 1;
        f.asked = None;
        *f.found.lock().unwrap_or_else(|e| e.into_inner()) = None;
    });
    refresh();
}

pub fn set_entries(entries: Vec<Entry>) {
    ENTRIES.with(|e| *e.borrow_mut() = entries);
    refresh();
}

/// Makes the next `results` search again, for when something it depends on changed.
pub fn refresh() {
    GENERATION.set(GENERATION.get() + 1);
}

pub fn set_query(text: &str) {
    QUERY.with(|q| *q.borrow_mut() = text.to_string());
    SELECTED.set(0);
}

pub fn query() -> String {
    QUERY.with(|q| q.borrow().clone())
}

/// Whether a file search is still out, so the results may be missing files for now.
#[cfg(test)]
pub fn pending() -> bool {
    FILE.with(|f| {
        let f = f.borrow();
        let Some(asked) = &f.asked else {
            return false;
        };
        let answered = f.found.lock().ok().is_some_and(|a| a.as_ref().is_some_and(|(g, q, _)| *g == asked.0 && *q == asked.1));
        !answered
    })
}

/// The file answer for `query`, asking for it on a thread of its own if it has not been asked for yet.
fn file_hits(query: &str) -> Vec<(i32, Entry)> {
    let query = query.trim();
    // One letter matches nearly every name.
    if query.chars().count() < 2 {
        return Vec::new();
    }
    // Files were switched on after the start: nothing has walked the drives yet.
    if !cfg!(test) && !WALKED.load(Ordering::SeqCst) {
        rebuild_files();
    }
    FILE.with(|f| {
        let mut f = f.borrow_mut();
        if f.index.is_empty() {
            return Vec::new();
        }
        let key = (f.index_gen, query.to_string());
        if let Some((_, _, hits)) = f.found.lock().ok().as_deref().and_then(|a| a.as_ref()).filter(|(g, q, _)| *g == key.0 && *q == key.1) {
            return hits.clone();
        }
        if f.asked.as_ref() != Some(&key) {
            let id = f.latest.fetch_add(1, Ordering::SeqCst) + 1;
            let (index, found, latest, version) = (f.index.clone(), f.found.clone(), f.latest.clone(), f.version.clone());
            let (generation, text) = key.clone();
            std::thread::spawn(move || {
                let stale = || latest.load(Ordering::SeqCst) != id;
                if let Some(hits) = index.search_until(&text, LAUNCH_ROWS, &stale) {
                    let list = hits.into_iter().map(|(score, i)| (score, index.entry(i))).collect();
                    if let Ok(mut slot) = found.lock() {
                        // A newer search may have started while this one finished: its answer wins.
                        if stale() {
                            return;
                        }
                        *slot = Some((generation, text, list));
                    }
                    version.fetch_add(1, Ordering::SeqCst);
                    wake();
                }
            });
            f.asked = Some(key);
        }
        Vec::new()
    })
}

/// The best matches for what is typed, at most as many as the rows there are. Files arrive a moment after
/// the apps.
pub fn results() -> Vec<Entry> {
    adopt_scan();
    let (query, generation, with_files) = (query(), GENERATION.get(), crate::settings::get().launcher_files);
    let version = FILE.with(|f| f.borrow().version.load(Ordering::SeqCst));
    if let Some(found) = CACHE.with(|c| c.borrow().as_ref().filter(|(g, q, f, v, _)| *g == generation && *q == query && *f == with_files && *v == version).map(|c| c.4.clone())) {
        // The instant rows are not in the cache, because they change with the clock.
        return with_instants(&query, found);
    }
    let recents = store::recents();
    let mut found = ENTRIES.with(|e| search::scored(&e.borrow(), &recents, &query, LAUNCH_ROWS));
    if with_files {
        for (score, entry) in file_hits(&query) {
            // A Start menu shortcut is both an app and a file on disk; it is listed once.
            if found.iter().any(|(_, e)| e.target.eq_ignore_ascii_case(&entry.target)) {
                continue;
            }
            found.push((score + search::recent_lift(&recents, &entry.target), entry));
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    // Answers, timers and commands go above the apps and files, and are worked out again every time: a countdown
    // changes with the clock.
    let found: Vec<Entry> = found.into_iter().take(LAUNCH_ROWS).map(|(_, e)| e).collect();
    // Kept under the version read before the search began: an answer that came in meanwhile makes the next look redo it.
    CACHE.with(|c| *c.borrow_mut() = Some((generation, query.clone(), with_files, version, found.clone())));
    with_instants(&query, found)
}

/// The rows for the text typed: answers, timers and plugins above what the search found, commands under it (each
/// keeps a place).
fn with_instants(query: &str, found: Vec<Entry>) -> Vec<Entry> {
    let mut all = crate::instant::answers(query, std::time::Instant::now());
    all.truncate(LAUNCH_ROWS);
    let commands: Vec<Entry> = crate::instant::command_rows(query).into_iter().take(LAUNCH_ROWS.saturating_sub(all.len())).collect();
    let room = LAUNCH_ROWS - all.len() - commands.len();
    all.extend(found.into_iter().take(room));
    all.extend(commands);
    all
}

/// What the rows show: the results while something is typed, and the last ones while the search is fading out,
/// so the rows do not empty before they are gone.
pub fn shown() -> Vec<Entry> {
    if query().trim().is_empty() {
        return LAST_SHOWN.with(|l| l.borrow().clone());
    }
    let found = results();
    LAST_SHOWN.with(|l| *l.borrow_mut() = found.clone());
    found
}

pub fn selected() -> usize {
    SELECTED.get()
}

/// The row Enter would open: the selection, kept inside the rows there are now (a timer ending or a file
/// answer arriving can make the list shorter without the text changing).
fn current_row(count: usize) -> usize {
    let at = SELECTED.get().min(count.saturating_sub(1));
    SELECTED.set(at);
    at
}

pub fn move_selection(delta: i32) {
    let count = results().len() as i32;
    if count == 0 {
        SELECTED.set(0);
        return;
    }
    let from = current_row(count as usize) as i32;
    SELECTED.set((from + delta).rem_euclid(count) as usize);
}

/// Opens result `i`. False when it only asked to be confirmed (a command that asks first keeps the text, so the
/// second Enter finds the same row and the field stays).
pub fn launch_result(i: usize) -> bool {
    if let Some(entry) = results().get(i) {
        if entry.kind == Kind::Instant {
            if crate::instant::dispatch(&entry.target, std::time::Instant::now(), HWND(WAKE.load(Ordering::SeqCst) as *mut _)) {
                refresh();
                set_query("");
                return true;
            }
            return false;
        }
        launch::open(&entry.target);
        refresh();
        set_query("");
    }
    true
}

pub fn launch_selected() -> bool {
    let count = results().len();
    launch_result(current_row(count))
}

/// Pins result `i`, or unpins it if it is pinned. Only apps are pinned.
pub fn toggle_pin(i: usize) {
    if let Some(entry) = results().get(i).filter(|e| e.kind == Kind::App) {
        if store::is_pinned(&entry.target) {
            store::unpin(&entry.target);
        } else {
            store::pin(&entry.target);
        }
    }
}

/// What the pin spot at the right of result `i` does: pins an app, and opens a file, which has no pin.
/// Whether it opened something.
pub fn pin_or_open(i: usize) -> bool {
    match results().get(i).map(|e| e.kind) {
        Some(Kind::File) => launch_result(i),
        Some(Kind::App) => {
            toggle_pin(i);
            false
        }
        Some(Kind::Instant) => launch_result(i),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::{catalog::Kind, store};

    fn app(name: &str, target: &str) -> Entry {
        Entry { name: name.into(), target: target.into(), kind: Kind::App }
    }

    /// The results once the background file search has answered.
    fn settled() -> Vec<Entry> {
        let _ = results();
        for _ in 0..1000 {
            if !pending() {
                return results();
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the file search never finished");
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
        let found = settled();
        assert_eq!(found[0].target, "b.lnk", "the app comes first");
        assert!(found.len() >= 2 && found[1].kind == Kind::File);
    }

    #[test]
    fn files_fill_in_when_no_app_matches() {
        crate::settings::set_for_session(|s| s.launcher_files = true);
        set_entries(vec![app("Calculator", "c.lnk")]);
        set_files(file_index("fill", &["invoice-march.pdf"]));
        set_query("invoice");
        let found = settled();
        assert_eq!(found.len(), 1);
        assert!(found[0].target.ends_with("invoice-march.pdf"));
    }

    #[test]
    fn files_off_hides_file_results() {
        set_entries(vec![]);
        set_files(file_index("off", &["invoice-march.pdf"]));
        set_query("invoice");
        crate::settings::set_for_session(|s| s.launcher_files = true);
        assert_eq!(settled().len(), 1);
        crate::settings::set_for_session(|s| s.launcher_files = false);
        assert!(settled().is_empty(), "switching it off applies at once");
        crate::settings::set_for_session(|s| s.launcher_files = true);
    }

    #[test]
    fn a_file_cannot_be_pinned() {
        crate::settings::set_for_session(|s| s.launcher_files = true);
        set_entries(vec![]);
        set_files(file_index("pin", &["report.docx"]));
        set_query("report");
        let target = settled()[0].target.clone();
        toggle_pin(0);
        assert!(!store::is_pinned(&target));
    }

    #[test]
    fn a_pin_click_on_a_file_row_opens_the_file_and_on_an_app_pins_it() {
        crate::settings::set_for_session(|s| s.launcher_files = true);
        set_entries(vec![app("Calculator", "c.lnk")]);
        set_files(file_index("pinopen", &["report.docx"]));
        set_query("report");
        let target = settled()[0].target.clone();
        assert!(pin_or_open(0), "a file is opened");
        assert_eq!(query(), "");
        assert_eq!(store::recents().first(), Some(&target));
        set_query("calc");
        assert!(!pin_or_open(0), "an app is pinned, not opened");
        assert!(store::is_pinned("c.lnk"));
        assert_eq!(query(), "calc");
    }

    #[test]
    fn a_start_menu_shortcut_is_listed_once() {
        crate::settings::set_for_session(|s| s.launcher_files = true);
        let index = file_index("dupe", &["Notepad.lnk"]);
        let path = index.entry((0..index.len()).find(|&i| index.name(i) == "Notepad.lnk").unwrap()).target;
        set_entries(vec![app("Notepad", &path)]);
        set_files(index);
        set_query("notepad");
        let found = settled();
        assert_eq!(found.iter().filter(|e| e.target == path).count(), 1, "{found:?}");
    }

    #[test]
    fn the_last_results_stay_on_show_while_the_search_fades_out() {
        some_apps();
        assert!(shown().is_empty());
        set_query("not");
        let typed = shown();
        assert!(!typed.is_empty());
        set_query("");
        assert_eq!(shown(), typed, "the rows keep their text while they fade away");
        set_query("zzz");
        assert!(shown().is_empty(), "a search that finds nothing shows nothing, not the old rows");
    }

    #[test]
    fn files_wait_for_two_characters() {
        crate::settings::set_for_session(|s| s.launcher_files = true);
        set_entries(vec![]);
        set_files(file_index("two", &["rrr.txt"]));
        set_query("r");
        assert!(settled().is_empty(), "one letter matches nearly everything");
        set_query("rr");
        assert_eq!(settled().len(), 1);
    }

    #[test]
    fn the_file_search_answers_in_the_background_and_a_newer_query_wins() {
        crate::settings::set_for_session(|s| s.launcher_files = true);
        set_entries(vec![]);
        set_files(file_index("bg", &["alpha.txt", "beta.txt"]));
        set_query("alpha");
        let _ = results();
        set_query("beta");
        let found = settled();
        assert_eq!(found.len(), 1);
        assert!(found[0].target.ends_with("beta.txt"));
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
