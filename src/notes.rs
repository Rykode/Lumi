//! The note on the dashboard: one line of text kept in `%APPDATA%\Lumi\note.txt`, so it is still
//! there after the app or the PC restarts.

use std::cell::RefCell;

const MAX_CHARS: usize = 300;

fn dir() -> Option<std::path::PathBuf> {
    Some(std::path::Path::new(&std::env::var_os("APPDATA")?).join("Lumi"))
}

fn clean(text: &str) -> String {
    let line: String = text.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| !c.is_control()).take(MAX_CHARS).collect();
    line.trim().to_string()
}

/// The saved note; before the first save, the newest line of the older notes list if there is one.
fn load() -> String {
    let Some(dir) = dir() else {
        return String::new();
    };
    if let Ok(text) = std::fs::read_to_string(dir.join("note.txt")) {
        return clean(text.trim_start_matches('\u{feff}'));
    }
    std::fs::read_to_string(dir.join("quicknotes.txt")).ok().and_then(|t| t.lines().map(|l| clean(l.trim_start_matches('\u{feff}'))).find(|l| !l.is_empty())).unwrap_or_default()
}

thread_local! {
    static NOTE: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn get() -> String {
    NOTE.with(|n| n.borrow_mut().get_or_insert_with(load).clone())
}

/// The note as a list of zero or one lines, for drawing.
pub fn all() -> Vec<String> {
    Some(get()).filter(|n| !n.is_empty()).into_iter().collect()
}

/// Saves the note (an empty text clears it). The file is written whole and moved into place, so a
/// shutdown in the middle of a save cannot leave half a note.
pub fn set(text: &str) {
    let note = clean(text);
    NOTE.with(|n| *n.borrow_mut() = Some(note.clone()));
    let Some(dir) = dir() else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let (target, scratch) = (dir.join("note.txt"), dir.join("note.txt.tmp"));
    if std::fs::write(&scratch, format!("{note}\n")).is_ok() {
        let _ = std::fs::rename(&scratch, &target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_one_clean_line() {
        assert_eq!(clean("  buy\tmilk\r\nand eggs \u{7} "), "buy milk  and eggs");
        assert_eq!(clean(&"x".repeat(1000)).chars().count(), MAX_CHARS);
    }

    /// One test, because it points APPDATA at a scratch folder.
    #[test]
    fn the_note_survives_a_restart_and_the_old_list_seeds_it() {
        let _guard = crate::appdata_lock();
        let root = std::env::temp_dir().join(format!("lumi-note-{}", std::process::id()));
        let dir = root.join("Lumi");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&dir).unwrap();
        unsafe { std::env::set_var("APPDATA", &root) };
        let restart = || NOTE.with(|n| *n.borrow_mut() = None);

        std::fs::write(dir.join("quicknotes.txt"), "\n  newest old note \nolder\n").unwrap();
        restart();
        assert_eq!(get(), "newest old note");

        set("call the bank\ntomorrow");
        restart();
        assert_eq!(get(), "call the bank tomorrow");
        assert_eq!(all(), ["call the bank tomorrow"]);
        assert!(!dir.join("note.txt.tmp").exists());

        set("   ");
        restart();
        assert_eq!(get(), "", "a cleared note stays cleared, the old list does not come back");
        assert!(all().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
