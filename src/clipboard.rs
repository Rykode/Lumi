//! Clipboard history: text copied while Lumi runs, newest first. Kept in memory only, so
//! copied passwords never reach the disk.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use windows::{
    Win32::{
        Foundation::*,
        System::{DataExchange::*, Memory::*, Threading::Sleep},
    },
    core::*,
};

/// Clipboard format id of Unicode text (CF_UNICODETEXT).
const TEXT: u32 = 13;
/// The longest text kept per entry; a pasted file or log is cut here.
const MAX_CHARS: usize = 20_000;
const CAPACITY: usize = 50;
const COPIED_FOR: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub text: String,
    pub at: Instant,
}

#[derive(Default)]
pub struct History {
    clips: Vec<Clip>,
}

impl History {
    /// Adds a copy at the front. A repeat of an older entry moves it up instead of doubling it.
    /// Returns whether anything changed.
    pub fn push(&mut self, text: &str, at: Instant) -> bool {
        if text.trim().is_empty() {
            return false;
        }
        let text: String = text.chars().take(MAX_CHARS).collect();
        if self.clips.first().is_some_and(|c| c.text == text) {
            return false;
        }
        self.clips.retain(|c| c.text != text);
        self.clips.insert(0, Clip { text, at });
        self.clips.truncate(CAPACITY);
        true
    }

    /// Moves entry `i` to the front, as if it had just been copied.
    pub fn promote(&mut self, i: usize, at: Instant) {
        if i < self.clips.len() {
            let mut clip = self.clips.remove(i);
            clip.at = at;
            self.clips.insert(0, clip);
        }
    }

    pub fn clear(&mut self) {
        self.clips.clear();
    }

    pub fn len(&self) -> usize {
        self.clips.len()
    }

    pub fn get(&self, i: usize) -> Option<&Clip> {
        self.clips.get(i)
    }

    pub fn clips(&self) -> &[Clip] {
        &self.clips
    }
}

/// The first line of a copy, squeezed to one line of single spaces, for a list row.
pub fn preview(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let mut out = String::new();
    for word in line.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
        if out.chars().count() > 160 {
            break;
        }
    }
    out.chars().take(160).collect()
}

/// "now", "40s", "5m", "3h", "2d".
pub fn ago(secs: u64) -> String {
    match secs {
        0..5 => "now".into(),
        5..60 => format!("{secs}s"),
        60..3600 => format!("{}m", secs / 60),
        3600..86400 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86400),
    }
}

thread_local! {
    static HISTORY: RefCell<History> = RefCell::new(History::default());
    static COPIED: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The last text seen on the clipboard, and a fresh copy nobody has been told about yet.
    static LAST: RefCell<String> = const { RefCell::new(String::new()) };
    static FRESH: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn with_history<R>(f: impl FnOnce(&mut History) -> R) -> R {
    HISTORY.with(|h| f(&mut h.borrow_mut()))
}

pub fn count() -> usize {
    with_history(|h| h.len())
}

pub fn snapshot() -> Vec<Clip> {
    with_history(|h| h.clips().to_vec())
}

/// Whether the last copy-back is recent enough to say so.
pub fn just_copied() -> bool {
    COPIED.get().is_some_and(|t| t.elapsed() < COPIED_FOR)
}

pub fn clear() {
    with_history(History::clear);
}

/// Starts listening: `hwnd` gets WM_CLIPBOARDUPDATE after every change. The first copy that
/// was already on the clipboard is taken in too.
pub fn start(hwnd: HWND) {
    unsafe {
        let _ = AddClipboardFormatListener(hwnd);
    }
    on_update(hwnd);
    // What was already there is not news.
    take_fresh();
}

/// Another program holds the clipboard for a moment while it copies, so try a few times.
fn open(hwnd: HWND) -> bool {
    for _ in 0..6 {
        if unsafe { OpenClipboard(Some(hwnd)) }.is_ok() {
            return true;
        }
        unsafe { Sleep(5) };
    }
    false
}

/// Formats that password managers and similar apps set to keep a copy out of history.
fn private_copy() -> bool {
    unsafe {
        let named = |name: PCWSTR| RegisterClipboardFormatW(name);
        if IsClipboardFormatAvailable(named(w!("ExcludeClipboardContentFromMonitorProcessing"))).is_ok() {
            return true;
        }
        // 0 in this one means "keep out of history"; 1 means the app allows it.
        let allow = named(w!("CanIncludeInClipboardHistory"));
        if IsClipboardFormatAvailable(allow).is_ok()
            && let Ok(handle) = GetClipboardData(allow)
        {
            let global = HGLOBAL(handle.0);
            let p = GlobalLock(global) as *const u32;
            if !p.is_null() {
                let value = if GlobalSize(global) >= 4 { *p } else { 1 };
                let _ = GlobalUnlock(global);
                return value == 0;
            }
        }
        false
    }
}

/// Reads the clipboard's text, if it holds some.
/// The clipboard's text, for pasting into a text field.
pub fn text(hwnd: HWND) -> Option<String> {
    read_text(hwnd)
}

fn read_text(hwnd: HWND) -> Option<String> {
    if !open(hwnd) {
        return None;
    }
    unsafe {
        let text = if IsClipboardFormatAvailable(TEXT).is_ok() && !private_copy() {
            GetClipboardData(TEXT).ok().and_then(|handle| {
                let global = HGLOBAL(handle.0);
                let p = GlobalLock(global) as *const u16;
                if p.is_null() {
                    return None;
                }
                let units = GlobalSize(global) / 2;
                let slice = std::slice::from_raw_parts(p, units);
                let end = slice.iter().position(|&u| u == 0).unwrap_or(units);
                let s = String::from_utf16_lossy(&slice[..end]);
                let _ = GlobalUnlock(global);
                Some(s)
            })
        } else {
            None
        };
        let _ = CloseClipboard();
        text
    }
}

/// Whether `text` is a copy worth announcing: not blank, and not what was there before.
fn is_new_copy(last: &str, text: &str) -> bool {
    !text.trim().is_empty() && text != last
}

/// A fresh copy that has not been announced yet, once.
pub fn take_fresh() -> Option<String> {
    FRESH.with(|f| f.borrow_mut().take())
}

/// A clipboard change: remember the new text (if the history is on), and note it as fresh,
/// unless Lumi itself put it there.
pub fn on_update(hwnd: HWND) {
    if unsafe { GetClipboardOwner() }.is_ok_and(|owner| owner == hwnd) {
        return;
    }
    let Some(text) = read_text(hwnd) else {
        return;
    };
    if crate::settings::get().clipboard {
        with_history(|h| h.push(&text, Instant::now()));
    }
    let fresh = LAST.with(|last| {
        let mut last = last.borrow_mut();
        let fresh = is_new_copy(&last, &text);
        if fresh {
            last.clone_from(&text);
        }
        fresh
    });
    if fresh {
        FRESH.with(|f| *f.borrow_mut() = Some(text));
    }
}

/// Puts `text` on the clipboard. Lumi's own write is not announced and not added twice.
pub fn put_text(hwnd: HWND, text: &str) -> bool {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    units.push(0);
    // Everything that can fail is done before the clipboard is emptied, so a failure keeps what was on it.
    let global = unsafe {
        let Ok(global) = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2) else {
            return false;
        };
        let p = GlobalLock(global) as *mut u16;
        if p.is_null() {
            let _ = GlobalFree(Some(global));
            return false;
        }
        std::ptr::copy_nonoverlapping(units.as_ptr(), p, units.len());
        let _ = GlobalUnlock(global);
        global
    };
    if !open(hwnd) {
        unsafe {
            let _ = GlobalFree(Some(global));
        }
        return false;
    }
    let done = unsafe {
        let _ = EmptyClipboard();
        // The clipboard owns the memory after a successful call.
        let ok = SetClipboardData(TEXT, Some(HANDLE(global.0))).is_ok();
        if !ok {
            let _ = GlobalFree(Some(global));
        }
        let _ = CloseClipboard();
        ok
    };
    if done {
        LAST.with(|last| last.borrow_mut().clone_from(&text.to_string()));
        COPIED.set(Some(Instant::now()));
    }
    done
}

/// Puts entry `i` back on the clipboard and moves it to the top of the list.
pub fn copy_back(hwnd: HWND, i: usize) -> bool {
    let Some(text) = with_history(|h| h.get(i).map(|c| c.text.clone())) else {
        return false;
    };
    let done = put_text(hwnd, &text);
    if done {
        with_history(|h| h.promote(i, Instant::now()));
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at() -> Instant {
        Instant::now()
    }

    fn hidden_window() -> HWND {
        use windows::Win32::UI::WindowsAndMessaging::*;
        unsafe {
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("clip test"), WS_POPUP, 0, 0, 1, 1, None, None, None, None)
                .unwrap()
        }
    }

    /// Touches the real clipboard (and puts its text back): `cargo test live_clipboard -- --ignored`.
    #[test]
    #[ignore]
    fn live_clipboard() {
        let (ours, theirs) = (hidden_window(), hidden_window());
        let before = read_text(theirs);
        with_history(History::clear);
        with_history(|h| h.push("lumi clipboard test é中", Instant::now()));
        assert!(copy_back(ours, 0));
        assert!(just_copied());
        assert_eq!(read_text(theirs).as_deref(), Some("lumi clipboard test é中"));

        // A change made by another window is taken in; one made by Lumi's own window is not doubled.
        with_history(History::clear);
        on_update(ours);
        assert_eq!(count(), 0, "our own copy is skipped");
        on_update(theirs);
        assert_eq!(count(), 1);

        if let Some(text) = before {
            with_history(|h| h.push(&text, Instant::now()));
            let _ = copy_back(ours, 0);
        }
    }

    #[test]
    fn only_new_non_blank_copies_are_announced() {
        assert!(is_new_copy("", "hello"));
        assert!(!is_new_copy("hello", "hello"));
        assert!(!is_new_copy("hello", "  \n"));
        assert!(is_new_copy("hello", "hello again"));
    }

    #[test]
    fn newest_copy_goes_first_and_repeats_move_up() {
        let mut h = History::default();
        assert!(h.push("one", at()));
        assert!(h.push("two", at()));
        assert!(h.push("three", at()));
        assert!(h.push("one", at()));
        let texts: Vec<_> = h.clips().iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["one", "three", "two"]);
        assert!(!h.push("one", at()), "the same copy twice in a row changes nothing");
    }

    #[test]
    fn blank_copies_are_ignored_and_long_ones_cut() {
        let mut h = History::default();
        assert!(!h.push("", at()));
        assert!(!h.push("  \n\t ", at()));
        assert!(h.push(&"x".repeat(MAX_CHARS + 500), at()));
        assert_eq!(h.get(0).unwrap().text.chars().count(), MAX_CHARS);
    }

    #[test]
    fn history_keeps_only_the_newest_entries() {
        let mut h = History::default();
        for i in 0..CAPACITY + 10 {
            h.push(&format!("copy {i}"), at());
        }
        assert_eq!(h.len(), CAPACITY);
        assert_eq!(h.get(0).unwrap().text, format!("copy {}", CAPACITY + 9));
    }

    #[test]
    fn promote_and_clear() {
        let mut h = History::default();
        h.push("a", at());
        h.push("b", at());
        h.push("c", at());
        h.promote(2, at());
        assert_eq!(h.get(0).unwrap().text, "a");
        h.promote(9, at());
        assert_eq!(h.len(), 3);
        h.clear();
        assert_eq!(h.len(), 0);
    }

    #[test]
    fn previews_are_one_short_line() {
        assert_eq!(preview("  hello   world \nsecond line"), "hello world");
        assert_eq!(preview("\n\n  third\n"), "third");
        assert_eq!(preview(""), "");
        assert!(preview(&"word ".repeat(100)).chars().count() <= 160);
    }

    #[test]
    fn ages_read_short() {
        assert_eq!(ago(0), "now");
        assert_eq!(ago(4), "now");
        assert_eq!(ago(5), "5s");
        assert_eq!(ago(59), "59s");
        assert_eq!(ago(60), "1m");
        assert_eq!(ago(3599), "59m");
        assert_eq!(ago(3600), "1h");
        assert_eq!(ago(86400 * 3), "3d");
    }
}
