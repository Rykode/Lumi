//! The files shelf: files and folders parked in the island until they are dragged out again.
//! Only their paths are kept (`%APPDATA%\Lumi\shelf.txt`), the files stay where they are.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

const MAX_ITEMS: usize = 40;

fn path() -> Option<PathBuf> {
    Some(Path::new(&std::env::var_os("APPDATA")?).join("Lumi").join("shelf.txt"))
}

thread_local! {
    static ITEMS: RefCell<Option<Vec<PathBuf>>> = const { RefCell::new(None) };
}

fn with_items<R>(f: impl FnOnce(&mut Vec<PathBuf>) -> R) -> R {
    ITEMS.with(|i| {
        let mut i = i.borrow_mut();
        let items = i.get_or_insert_with(|| {
            let text = path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
            // Whatever has been moved or deleted since is dropped.
            text.lines().map(|l| PathBuf::from(l.trim_start_matches('\u{feff}').trim())).filter(|p| !p.as_os_str().is_empty() && p.exists()).collect()
        });
        f(items)
    })
}

fn save(items: &[PathBuf]) {
    let Some(path) = path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let text: String = items.iter().map(|p| format!("{}\n", p.display())).collect();
    let _ = std::fs::write(path, text);
}

/// The parked items, newest first.
pub fn all() -> Vec<PathBuf> {
    with_items(|i| i.clone())
}

/// Parks `paths` at the top. Ones already there move up instead of doubling. Returns how many are new.
pub fn add(paths: &[PathBuf]) -> usize {
    with_items(|items| {
        let mut added = 0;
        for p in paths.iter().filter(|p| p.exists()) {
            if let Some(at) = items.iter().position(|q| q == p) {
                items.remove(at);
            } else {
                added += 1;
            }
            items.insert(0, p.clone());
        }
        items.truncate(MAX_ITEMS);
        save(items);
        added
    })
}

thread_local! {
    /// How many rows the list is scrolled down.
    static SCROLL: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn most_scroll() -> usize {
    with_items(|i| i.len()).saturating_sub(crate::dashboard::SHELF_ROWS)
}

pub fn scroll() -> usize {
    SCROLL.get().min(most_scroll())
}

/// Returns whether the list moved.
pub fn scroll_by(rows: i32) -> bool {
    let before = scroll();
    SCROLL.set((before as i32 + rows).clamp(0, most_scroll() as i32) as usize);
    scroll() != before
}

/// The position in the shelf of the row `row` as drawn.
pub fn resolve(row: usize) -> usize {
    scroll() + row
}

/// How many rows are drawn.
pub fn visible_rows() -> usize {
    with_items(|i| i.len()).saturating_sub(scroll()).min(crate::dashboard::SHELF_ROWS)
}

/// Takes everything off the shelf.
pub fn clear() {
    with_items(|items| {
        items.clear();
        save(items);
    });
}

pub fn remove(index: usize) {
    with_items(|items| {
        if index < items.len() {
            items.remove(index);
            save(items);
        }
    });
}

/// The name to show, and the folder it is in.
pub fn names(path: &Path) -> (String, String) {
    let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    let parent = path.parent().map(|p| p.display().to_string()).unwrap_or_default();
    (name, parent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_split_into_file_and_folder() {
        assert_eq!(names(Path::new(r"C:\Users\me\Report.pdf")), ("Report.pdf".to_string(), r"C:\Users\me".to_string()));
        assert_eq!(names(Path::new(r"C:\")).0, r"C:\");
    }

    /// One test, because it points APPDATA at a scratch folder.
    #[test]
    fn parking_moving_up_and_removing_survive_a_restart() {
        let _guard = crate::appdata_lock();
        let dir = std::env::temp_dir().join(format!("lumi-shelf-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("folder")).unwrap();
        let (a, b, gone) = (dir.join("a.txt"), dir.join("folder"), dir.join("missing.txt"));
        std::fs::write(&a, "x").unwrap();
        unsafe { std::env::set_var("APPDATA", &dir) };
        ITEMS.with(|i| *i.borrow_mut() = None);

        assert_eq!(add(&[a.clone(), b.clone(), gone]), 2, "a file and a folder, not the missing one");
        assert_eq!(all(), vec![b.clone(), a.clone()]);
        assert_eq!(add(std::slice::from_ref(&a)), 0, "already there");
        assert_eq!(all(), vec![a.clone(), b.clone()], "moved to the top");
        remove(5);
        remove(1);
        assert_eq!(all(), vec![a.clone()]);

        // A restart reads the file, and a file that has gone is left out.
        add(std::slice::from_ref(&b));
        std::fs::remove_file(&a).unwrap();
        ITEMS.with(|i| *i.borrow_mut() = None);
        assert_eq!(all(), vec![b]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
