//! Quick notes: short one-line jottings, newest first, kept in `%APPDATA%\Lumi\quicknotes.txt`.

use std::cell::RefCell;

const MAX_NOTES: usize = 200;
const MAX_CHARS: usize = 300;

fn path() -> Option<std::path::PathBuf> {
    Some(std::path::Path::new(&std::env::var_os("APPDATA")?).join("Lumi").join("quicknotes.txt"))
}

fn parse(text: &str) -> Vec<String> {
    text.lines().map(|l| l.trim_start_matches('\u{feff}').trim()).filter(|l| !l.is_empty()).map(String::from).collect()
}

thread_local! {
    static NOTES: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

fn with_notes<R>(f: impl FnOnce(&mut Vec<String>) -> R) -> R {
    NOTES.with(|n| {
        let mut n = n.borrow_mut();
        let notes = n.get_or_insert_with(|| path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| parse(&t)).unwrap_or_default());
        f(notes)
    })
}

fn save(notes: &[String]) {
    let Some(path) = path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, notes.join("\n") + "\n");
}

/// The notes, newest first.
pub fn all() -> Vec<String> {
    with_notes(|n| n.clone())
}

/// Adds a note at the top. Returns whether anything was added.
pub fn add(text: &str) -> bool {
    let line: String = text.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| !c.is_control()).take(MAX_CHARS).collect();
    let line = line.trim().to_string();
    if line.is_empty() {
        return false;
    }
    with_notes(|n| {
        n.insert(0, line);
        n.truncate(MAX_NOTES);
        save(n);
    });
    true
}

pub fn remove(index: usize) {
    with_notes(|n| {
        if index < n.len() {
            n.remove(index);
            save(n);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_are_one_clean_line_each_and_keep_their_order() {
        assert_eq!(parse("\u{feff}first\n\n  second  \r\nthird\n"), ["first", "second", "third"]);
    }

    /// One test, because it points APPDATA at a scratch folder.
    #[test]
    fn adding_and_removing_is_saved_to_the_file() {
        let _guard = crate::appdata_lock();
        let dir = std::env::temp_dir().join(format!("lumi-notes-{}", std::process::id()));
        unsafe { std::env::set_var("APPDATA", &dir) };
        NOTES.with(|n| *n.borrow_mut() = None);

        assert!(!add("   \n "));
        assert!(add("buy milk"));
        assert!(add("call\tthe bank\n"));
        assert_eq!(all(), ["call the bank", "buy milk"]);
        let saved = std::fs::read_to_string(dir.join("Lumi").join("quicknotes.txt")).unwrap();
        assert_eq!(parse(&saved), ["call the bank", "buy milk"]);
        remove(0);
        remove(9);
        assert_eq!(all(), ["buy milk"]);
        assert!(add(&"x".repeat(1000)));
        assert_eq!(all()[0].chars().count(), MAX_CHARS);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
