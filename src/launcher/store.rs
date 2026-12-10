//! The pinned apps and the recent launches, kept as one target per line in `%APPDATA%\Lumi`.
//! Tests keep everything in memory.

use std::cell::RefCell;
use std::thread::LocalKey;

const RECENT_CAP: usize = 30;

type Cell = LocalKey<RefCell<Option<Vec<String>>>>;

/// Lines of a saved list: trimmed, without blanks or repeats, in order.
pub fn parse_lines(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let item = line.trim_start_matches('\u{feff}').trim();
        if !item.is_empty() && !out.iter().any(|o| o == item) {
            out.push(item.to_string());
        }
    }
    out
}

fn with_front(list: &[String], item: &str, cap: usize) -> Vec<String> {
    let mut out = vec![item.to_string()];
    out.extend(list.iter().filter(|l| l.as_str() != item).cloned());
    out.truncate(cap);
    out
}

fn without(list: &[String], item: &str) -> Vec<String> {
    list.iter().filter(|l| l.as_str() != item).cloned().collect()
}

fn path(name: &str) -> Option<std::path::PathBuf> {
    Some(std::path::Path::new(&std::env::var_os("APPDATA")?).join("Lumi").join(name))
}

fn load(name: &str) -> Vec<String> {
    if cfg!(test) {
        return Vec::new();
    }
    path(name).and_then(|p| std::fs::read_to_string(p).ok()).map(|t| parse_lines(&t)).unwrap_or_default()
}

fn save(name: &str, list: &[String]) {
    if cfg!(test) {
        return;
    }
    if let Some(p) = path(name) {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, list.join("\n"));
    }
}

thread_local! {
    static PINS: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    static RECENTS: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

fn edit(cell: &'static Cell, name: &str, change: impl FnOnce(&[String]) -> Vec<String>) {
    cell.with(|c| {
        let mut c = c.borrow_mut();
        let next = change(c.get_or_insert_with(|| load(name)));
        save(name, &next);
        *c = Some(next);
    });
}

fn read(cell: &'static Cell, name: &str) -> Vec<String> {
    cell.with(|c| c.borrow_mut().get_or_insert_with(|| load(name)).clone())
}

pub fn pins() -> Vec<String> {
    read(&PINS, "pins.txt")
}

pub fn pin_count() -> usize {
    PINS.with(|c| c.borrow_mut().get_or_insert_with(|| load("pins.txt")).len())
}

pub fn is_pinned(target: &str) -> bool {
    pins().iter().any(|p| p == target)
}

/// The most pinned apps; the dashboard has room for this many icons.
const MAX_PINNED: usize = crate::dashboard::MAX_PINNED;

pub fn pin(target: &str) {
    if !is_pinned(target) && pins().len() < MAX_PINNED {
        edit(&PINS, "pins.txt", |l| {
            let mut out = l.to_vec();
            out.push(target.to_string());
            out
        });
    }
}

pub fn unpin(target: &str) {
    edit(&PINS, "pins.txt", |l| without(l, target));
}

pub fn recents() -> Vec<String> {
    read(&RECENTS, "recent.txt")
}

pub fn note_launched(target: &str) {
    edit(&RECENTS, "recent.txt", |l| with_front(l, target, RECENT_CAP));
}

pub fn clear_recents() {
    edit(&RECENTS, "recent.txt", |_| Vec::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parse_drops_blank_and_duplicates() {
        assert_eq!(parse_lines("a\n\n  \nb\na\n"), v(&["a", "b"]));
    }

    #[test]
    fn parse_strips_bom() {
        assert_eq!(parse_lines("\u{feff}a\nb"), v(&["a", "b"]));
    }

    #[test]
    fn with_front_moves_existing_and_caps() {
        let list = with_front(&v(&["a", "b"]), "b", 3);
        assert_eq!(list, v(&["b", "a"]));
        let list = with_front(&with_front(&with_front(&list, "c", 3), "d", 3), "e", 3);
        assert_eq!(list, v(&["e", "d", "c"]));
    }

    #[test]
    fn without_removes_only_that_item() {
        assert_eq!(without(&v(&["a", "b", "c"]), "b"), v(&["a", "c"]));
    }

    #[test]
    fn pin_count_matches_the_list_without_copying_it() {
        assert_eq!(pin_count(), 0);
        pin("a");
        pin("b");
        assert_eq!(pin_count(), 2);
    }

    #[test]
    fn pin_stops_at_six() {
        for n in 0..9 {
            pin(&format!("app{n}"));
        }
        assert_eq!(pins().len(), 6);
        assert!(!is_pinned("app8"));
    }

    #[test]
    fn clear_recents_empties_the_list() {
        note_launched("a");
        note_launched("b");
        assert_eq!(recents(), v(&["b", "a"]));
        clear_recents();
        assert!(recents().is_empty());
    }

    #[test]
    fn pins_keep_order_and_ignore_repeats() {
        pin("x");
        pin("y");
        pin("x");
        assert_eq!(pins(), v(&["x", "y"]));
        unpin("x");
        assert!(!is_pinned("x"));
    }
}
