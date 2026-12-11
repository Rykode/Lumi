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

use crate::clip_image::{self, Image};

/// Clipboard format id of Unicode text (CF_UNICODETEXT).
const TEXT: u32 = 13;
/// The longest text kept per entry; a pasted file or log is cut here.
const MAX_CHARS: usize = 20_000;
const CAPACITY: usize = 50;
/// Most that can be pinned: the rest of the room is for what is copied, so copying never stops.
const MAX_PINS: usize = CAPACITY - 10;
/// Pictures are big, so only this many are held at once.
const MAX_IMAGES: usize = 6;
const COPIED_FOR: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    /// Empty for a picture.
    pub text: String,
    pub at: Instant,
    pub pinned: bool,
    pub image: Option<Image>,
}

impl Clip {
    /// What a list row says: the text's first line, or the size of the picture.
    pub fn title(&self) -> String {
        match &self.image {
            Some(img) => img.label(),
            None => preview(&self.text),
        }
    }
}

#[derive(Default)]
pub struct History {
    clips: Vec<Clip>,
}

impl History {
    fn pinned_count(&self) -> usize {
        self.clips.iter().take_while(|c| c.pinned).count()
    }

    /// Puts a clip at the top of its group (pinned ones stay above the rest) and drops what is over the limits.
    fn insert_top(&mut self, clip: Clip) {
        let at = if clip.pinned { 0 } else { self.pinned_count() };
        self.clips.insert(at, clip);
        while self.clips.len() > CAPACITY {
            let last = self.clips.iter().rposition(|c| !c.pinned).unwrap_or(self.clips.len() - 1);
            self.clips.remove(last);
        }
        while self.clips.iter().filter(|c| c.image.is_some()).count() > MAX_IMAGES {
            // Unpinned pictures go first; once only pinned ones are left, the oldest of those.
            let last = self.clips.iter().rposition(|c| c.image.is_some() && !c.pinned).or_else(|| self.clips.iter().rposition(|c| c.image.is_some()));
            if let Some(last) = last {
                self.clips.remove(last);
            }
        }
    }

    /// Adds a copy at the top. A repeat of an older entry moves it up instead of doubling it.
    /// Returns whether anything changed.
    pub fn push(&mut self, text: &str, at: Instant) -> bool {
        if text.trim().is_empty() {
            return false;
        }
        let text: String = text.chars().take(MAX_CHARS).collect();
        self.add(Clip { text, at, pinned: false, image: None })
    }

    pub fn push_image(&mut self, image: Image, at: Instant) -> bool {
        self.add(Clip { text: String::new(), at, pinned: false, image: Some(image) })
    }

    fn add(&mut self, mut clip: Clip) -> bool {
        let same = |c: &Clip| c.text == clip.text && c.image.as_ref().map(|i| i.key) == clip.image.as_ref().map(|i| i.key);
        if let Some(i) = self.clips.iter().position(same) {
            // Already at the top of its group: nothing to do.
            if i == self.pinned_count() || self.clips[i].pinned {
                return false;
            }
            clip.pinned = self.clips.remove(i).pinned;
        }
        self.insert_top(clip);
        true
    }

    /// Moves entry `i` to the top of its group, as if it had just been copied.
    pub fn promote(&mut self, i: usize, at: Instant) {
        if i < self.clips.len() {
            let mut clip = self.clips.remove(i);
            clip.at = at;
            self.insert_top(clip);
        }
    }

    /// Pins entry `i` (it moves above the unpinned ones) or lets it go again.
    pub fn toggle_pin(&mut self, i: usize) {
        if i < self.clips.len() {
            // Pinning stops at the limit; letting one go always works.
            if !self.clips[i].pinned && self.pinned_count() >= MAX_PINS {
                return;
            }
            let mut clip = self.clips.remove(i);
            clip.pinned = !clip.pinned;
            self.insert_top(clip);
        }
    }

    /// Texts that were pinned in an earlier run, kept above everything else.
    pub fn load_pins(&mut self, texts: &[String]) {
        for text in texts.iter().take(MAX_PINS).rev() {
            if !text.trim().is_empty() && !self.clips.iter().any(|c| c.text == *text) {
                self.insert_top(Clip { text: text.chars().take(MAX_CHARS).collect(), at: Instant::now(), pinned: true, image: None });
            }
        }
    }

    /// The pinned texts, in order, for saving.
    pub fn pinned_texts(&self) -> Vec<String> {
        self.clips.iter().filter(|c| c.pinned && c.image.is_none()).map(|c| c.text.clone()).collect()
    }

    /// Forgets everything that is not pinned.
    pub fn clear(&mut self) {
        self.clips.retain(|c| c.pinned);
    }

    /// Positions of the entries that match a search, in list order. A picture matches "image" or its size.
    pub fn filtered(&self, query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        (0..self.clips.len())
            .filter(|&i| {
                let clip = &self.clips[i];
                q.is_empty()
                    || match &clip.image {
                        Some(_) => clip.title().to_lowercase().contains(&q),
                        None => clip.text.to_lowercase().contains(&q),
                    }
            })
            .collect()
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
    static QUERY: RefCell<String> = const { RefCell::new(String::new()) };
    /// How many rows the list is scrolled down.
    static SCROLL: Cell<usize> = const { Cell::new(0) };
}

pub fn with_history<R>(f: impl FnOnce(&mut History) -> R) -> R {
    HISTORY.with(|h| f(&mut h.borrow_mut()))
}

pub fn count() -> usize {
    with_history(|h| h.len())
}

/// The entries that match the search, for drawing.
pub fn snapshot() -> Vec<Clip> {
    let query = query();
    with_history(|h| h.filtered(&query).into_iter().map(|i| h.clips()[i].clone()).collect())
}

pub fn query() -> String {
    QUERY.with(|q| q.borrow().clone())
}

pub fn set_query(text: &str) {
    QUERY.with(|q| *q.borrow_mut() = text.to_string());
    SCROLL.set(0);
}

pub fn scroll() -> usize {
    SCROLL.get().min(visible_count().saturating_sub(crate::dashboard::CLIP_ROWS))
}

/// How many entries the history holds, whatever the search says.
pub fn total_count() -> usize {
    with_history(|h| h.len())
}

/// How many entries match the search.
pub fn visible_count() -> usize {
    let query = query();
    with_history(|h| h.filtered(&query).len())
}

/// How many list rows are drawn.
pub fn visible_rows() -> usize {
    visible_count().saturating_sub(scroll()).min(crate::dashboard::CLIP_ROWS)
}

/// Scrolls the list by `rows`, staying inside it.
/// Returns whether the list moved.
pub fn scroll_by(rows: i32) -> bool {
    let most = visible_count().saturating_sub(crate::dashboard::CLIP_ROWS);
    let before = scroll();
    SCROLL.set((before as i32 + rows).clamp(0, most as i32) as usize);
    scroll() != before
}

/// The history position of the list row `row` as drawn.
pub fn resolve(row: usize) -> Option<usize> {
    let query = query();
    // The scroll is worked out first: it looks at the history itself.
    let first = scroll();
    with_history(|h| h.filtered(&query).get(first + row).copied())
}

/// The texts that are pinned, newest first, for the snippets of the search row.
pub fn pinned_texts() -> Vec<String> {
    with_history(|h| h.pinned_texts())
}

/// The text of history entry `i`, if it is a text.
pub fn text_of(i: usize) -> Option<String> {
    with_history(|h| h.get(i).filter(|c| c.image.is_none()).map(|c| c.text.clone()))
}

/// Keeps typed text as a pinned snippet, at the top of the list. False for blank text or a text that is one already.
pub fn add_snippet(text: &str) -> bool {
    let text: String = text.trim().chars().take(MAX_CHARS).collect();
    if text.is_empty() {
        return false;
    }
    // With the history off nothing is kept, pins included.
    if !crate::settings::get().clipboard {
        return false;
    }
    with_history(|h| {
        if h.clips.iter().any(|c| c.pinned && c.text == text) || h.pinned_count() >= MAX_PINS {
            return false;
        }
        h.insert_top(Clip { text, at: Instant::now(), pinned: true, image: None });
        save_pins(&h.pinned_texts());
        true
    })
}

pub fn toggle_pin(i: usize) {
    with_history(|h| {
        h.toggle_pin(i);
        save_pins(&h.pinned_texts());
    });
}

fn pins_path() -> Option<std::path::PathBuf> {
    Some(std::path::Path::new(&std::env::var_os("APPDATA")?).join("Lumi").join("pins.txt"))
}

/// One pin per line, with backslash and line breaks escaped.
fn encode_pins(texts: &[String]) -> String {
    texts.iter().map(|t| t.replace('\\', "\\\\").replace('\r', "\\r").replace('\n', "\\n") + "\n").collect()
}

fn decode_pins(file: &str) -> Vec<String> {
    file.lines()
        .map(|l| l.trim_start_matches('\u{feff}'))
        .filter(|l| !l.is_empty())
        .map(|l| {
            let mut out = String::new();
            let mut chars = l.chars();
            while let Some(c) = chars.next() {
                if c != '\\' {
                    out.push(c);
                } else if let Some(next) = chars.next() {
                    out.push(match next {
                        'n' => '\n',
                        'r' => '\r',
                        other => other,
                    });
                }
            }
            out
        })
        .collect()
}

fn save_pins(texts: &[String]) {
    let Some(path) = pins_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Written whole, then moved into place, so a shutdown mid-save cannot cut the pins short.
    let scratch = path.with_extension("txt.tmp");
    if std::fs::write(&scratch, encode_pins(texts)).is_ok() {
        let _ = std::fs::rename(scratch, path);
    }
}

/// Whether the last copy-back is recent enough to say so.
pub fn just_copied() -> bool {
    COPIED.get().is_some_and(|t| t.elapsed() < COPIED_FOR)
}

pub fn clear() {
    with_history(History::clear);
}

/// Forgets everything, pinned entries too (history turned off).
pub fn forget_all() {
    with_history(|h| {
        *h = History::default();
        if !pins_file_empty() {
            save_pins(&[]);
        }
    });
}

fn pins_file_empty() -> bool {
    pins_path().and_then(|p| std::fs::metadata(p).ok()).is_none_or(|m| m.len() == 0)
}

/// Starts listening: `hwnd` gets WM_CLIPBOARDUPDATE after every change. The first copy that
/// was already on the clipboard is taken in too.
pub fn start(hwnd: HWND) {
    if crate::settings::get().clipboard
        && let Some(file) = pins_path().and_then(|p| std::fs::read_to_string(p).ok())
    {
        with_history(|h| h.load_pins(&decode_pins(&file)));
    }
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
    match read_content(hwnd, false) {
        Some(Content::Text(t)) => Some(t),
        _ => None,
    }
}

enum Content {
    Text(String),
    Image(Image),
}

/// What the clipboard holds: text if there is any, otherwise a picture (when `pictures` is set).
fn read_content(hwnd: HWND, pictures: bool) -> Option<Content> {
    if !open(hwnd) {
        return None;
    }
    let content = unsafe {
        if private_copy() {
            // What a password manager put there is left out of the history and cleared after a while.
            PRIVATE.set(Some((GetClipboardSequenceNumber(), Instant::now())));
            None
        } else if IsClipboardFormatAvailable(TEXT).is_ok() {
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
                Some(Content::Text(s))
            })
        } else if pictures && IsClipboardFormatAvailable(clip_image::DIB).is_ok() {
            GetClipboardData(clip_image::DIB).ok().and_then(|handle| {
                let global = HGLOBAL(handle.0);
                let size = GlobalSize(global);
                if size > clip_image::MAX_BYTES {
                    return None;
                }
                let p = GlobalLock(global) as *const u8;
                if p.is_null() {
                    return None;
                }
                let image = clip_image::from_dib(std::slice::from_raw_parts(p, size));
                let _ = GlobalUnlock(global);
                image.map(Content::Image)
            })
        } else {
            None
        }
    };
    unsafe {
        let _ = CloseClipboard();
    }
    content
}

thread_local! {
    /// The change count of the clipboard when a password manager last filled it, and when.
    static PRIVATE: Cell<Option<(u32, Instant)>> = const { Cell::new(None) };
}

/// Empties the clipboard once a copy a password manager made has been there for `secs` seconds, unless something
/// else was copied since. 0 seconds means never.
pub fn clear_private_copy(hwnd: HWND, secs: u16, now: Instant) {
    let Some((seq, at)) = PRIVATE.get() else { return };
    if secs == 0 {
        PRIVATE.set(None);
        return;
    }
    if now.saturating_duration_since(at).as_secs() < u64::from(secs) {
        return;
    }
    PRIVATE.set(None);
    unsafe {
        if open(hwnd) {
            // Looked at once the clipboard is held, so nothing can be copied between the look and the wipe.
            if GetClipboardSequenceNumber() == seq {
                let _ = EmptyClipboard();
            }
            let _ = CloseClipboard();
        }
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
    let history = crate::settings::get().clipboard;
    // Pictures are only read when they will be kept.
    let Some(content) = read_content(hwnd, history) else {
        return;
    };
    // What the "Copied" chip says, and what tells this copy from the last one.
    let (said, marker) = match &content {
        Content::Text(t) => (t.clone(), t.clone()),
        Content::Image(i) => (i.label(), i.marker()),
    };
    if history {
        let now = Instant::now();
        with_history(|h| match content {
            Content::Text(t) => h.push(&t, now),
            Content::Image(i) => h.push_image(i, now),
        });
    }
    let fresh = LAST.with(|last| {
        let mut last = last.borrow_mut();
        let fresh = is_new_copy(&last, &marker);
        if fresh {
            last.clone_from(&marker);
        }
        fresh
    });
    if fresh {
        FRESH.with(|f| *f.borrow_mut() = Some(said));
    }
}

/// Puts `text` on the clipboard. Lumi's own write is not announced and not added twice.
pub fn put_text(hwnd: HWND, text: &str) -> bool {
    let mut bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    bytes.extend([0, 0]);
    put(hwnd, TEXT, &bytes, text)
}

fn put_image(hwnd: HWND, image: &Image) -> bool {
    put(hwnd, clip_image::DIB, &image.dib, &image.marker())
}

fn put(hwnd: HWND, format: u32, bytes: &[u8], marker: &str) -> bool {
    // Everything that can fail is done before the clipboard is emptied, so a failure keeps what was on it.
    let global = unsafe {
        let Ok(global) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else {
            return false;
        };
        let p = GlobalLock(global) as *mut u8;
        if p.is_null() {
            let _ = GlobalFree(Some(global));
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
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
        let ok = SetClipboardData(format, Some(HANDLE(global.0))).is_ok();
        if !ok {
            let _ = GlobalFree(Some(global));
        }
        let _ = CloseClipboard();
        ok
    };
    if done {
        LAST.with(|last| *last.borrow_mut() = marker.to_string());
        COPIED.set(Some(Instant::now()));
    }
    done
}

/// Puts entry `i` back on the clipboard and moves it to the top of its group.
/// Presses Ctrl+V a moment from now, in whatever window is in front: the island does not take the focus, so
/// that is the window the user was in. The pause lets the clipboard settle first.
pub fn paste_soon() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, SendInput, VK_CONTROL, VK_V};
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(120));
        for (key, up) in [(VK_CONTROL, false), (VK_V, false), (VK_V, true), (VK_CONTROL, true)] {
            let flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
            let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
            unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
        }
    });
}

pub fn copy_back(hwnd: HWND, i: usize) -> bool {
    let Some(clip) = with_history(|h| h.get(i).cloned()) else {
        return false;
    };
    let done = match &clip.image {
        Some(image) => put_image(hwnd, image),
        None => put_text(hwnd, &clip.text),
    };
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

    /// Puts a picture on the real clipboard and reads it back (restores the text): `cargo test live_picture -- --ignored`.
    #[test]
    #[ignore]
    fn live_picture() {
        let (ours, theirs) = (hidden_window(), hidden_window());
        let before = read_text(theirs);
        let image = crate::clip_image::from_dib(&crate::clip_image::test_dib(30, 20, 32, false, |x, y| [x as u8, y as u8, 7])).unwrap();
        assert!(put_image(ours, &image));
        assert!(read_text(theirs).is_none(), "a picture is not text");
        match read_content(theirs, true) {
            Some(Content::Image(back)) => assert_eq!((back.key, back.width, back.height), (image.key, 30, 20)),
            _ => panic!("no picture on the clipboard"),
        }
        with_history(History::clear);
        on_update(theirs);
        assert_eq!(count(), 1);
        assert!(with_history(|h| h.get(0).unwrap().image.is_some()));
        if let Some(text) = before {
            let _ = put_text(ours, &text);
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

    fn picture(seed: u8) -> Image {
        crate::clip_image::from_dib(&crate::clip_image::test_dib(8, 8, 32, false, |x, _| [x as u8, seed, 0])).unwrap()
    }

    fn texts(h: &History) -> Vec<String> {
        h.clips().iter().map(|c| if c.image.is_some() { "[img]".into() } else { c.text.clone() }).collect()
    }

    #[test]
    fn pinned_entries_stay_on_top_and_survive_a_flood_and_clear() {
        let mut h = History::default();
        h.push("old", at());
        h.push("keep", at());
        h.push("new", at());
        h.toggle_pin(1);
        assert_eq!(texts(&h), ["keep", "new", "old"]);
        assert!(h.get(0).unwrap().pinned);
        h.push("newest", at());
        assert_eq!(texts(&h), ["keep", "newest", "new", "old"], "new copies go under the pins");
        h.push("keep", at());
        assert_eq!(h.len(), 4, "copying a pinned text again changes nothing");
        assert!(h.get(0).unwrap().pinned);
        h.promote(3, at());
        assert_eq!(texts(&h)[..2], ["keep", "old"]);
        for i in 0..CAPACITY + 5 {
            h.push(&format!("flood {i}"), at());
        }
        assert_eq!(h.len(), CAPACITY);
        assert_eq!(h.get(0).unwrap().text, "keep", "the pin was not pushed out");
        h.clear();
        assert_eq!(texts(&h), ["keep"]);
        h.toggle_pin(0);
        assert!(!h.get(0).unwrap().pinned);
        h.clear();
        assert_eq!(h.len(), 0);
    }

    #[test]
    fn pins_are_saved_and_loaded_with_line_breaks_and_backslashes_intact() {
        let pinned = vec!["plain".to_string(), "two\nlines".into(), "crlf\r\nbreak".into(), r"C:\temp\new".into(), "ends with \\".into()];
        let file = encode_pins(&pinned);
        assert_eq!(file.lines().count(), 5, "one line each");
        assert_eq!(decode_pins(&file), pinned);
        let mut h = History::default();
        h.push("already here", at());
        h.load_pins(&pinned);
        assert_eq!(h.pinned_texts(), pinned);
        assert_eq!(h.get(5).unwrap().text, "already here");
        h.load_pins(&pinned);
        assert_eq!(h.len(), 6, "loading twice does not double them");
    }

    #[test]
    fn pictures_are_kept_once_pinned_and_limited_in_number() {
        let mut h = History::default();
        assert!(h.push_image(picture(1), at()));
        assert!(!h.push_image(picture(1), at()), "the same picture again is not news");
        h.push("text", at());
        assert!(h.push_image(picture(1), at()), "it moves up past the text");
        assert_eq!(texts(&h), ["[img]", "text"]);
        for seed in 2..12 {
            h.push_image(picture(seed), at());
        }
        assert_eq!(h.clips().iter().filter(|c| c.image.is_some()).count(), MAX_IMAGES);
        assert!(h.pinned_texts().is_empty(), "a picture is never written to disk");
        h.toggle_pin(0);
        assert!(h.pinned_texts().is_empty());
        for seed in 20..30 {
            h.push_image(picture(seed), at());
        }
        assert!(h.get(0).unwrap().pinned && h.get(0).unwrap().image.is_some(), "a pinned picture stays");
    }

    #[test]
    fn search_matches_any_case_and_finds_pictures_by_name_or_size() {
        let mut h = History::default();
        h.push("Hello World", at());
        h.push("cargo build", at());
        h.push_image(picture(1), at());
        assert_eq!(h.filtered("").len(), 3);
        assert_eq!(h.filtered("  WORLD ").len(), 1);
        assert_eq!(h.get(h.filtered("world")[0]).unwrap().text, "Hello World");
        assert_eq!(h.filtered("o").len(), 2, "the picture is not named with an o");
        assert_eq!(h.filtered("image").len(), 1);
        assert_eq!(h.filtered("8 \u{d7} 8").len(), 1);
        assert!(h.filtered("zzz").is_empty());
    }

    #[test]
    fn a_drawn_row_is_found_in_the_history_even_when_scrolled_and_searched() {
        with_history(|h| *h = History::default());
        set_query("");
        for i in 0..8 {
            with_history(|h| h.push(&format!("copy {i}"), Instant::now()));
        }
        // Newest first: "copy 7" is row 0.
        let text_at = |row| resolve(row).and_then(|i| with_history(|h| h.get(i).map(|c| c.text.clone())));
        assert_eq!(text_at(0).as_deref(), Some("copy 7"));
        scroll_by(2);
        assert_eq!(text_at(0).as_deref(), Some("copy 5"), "a scrolled list counts from its first drawn row");
        set_query("copy 1");
        assert_eq!(text_at(0).as_deref(), Some("copy 1"));
        assert_eq!(text_at(1), None);
        set_query("");
    }

    #[test]
    fn the_scroll_follows_the_list_when_it_shrinks() {
        let rows = crate::dashboard::CLIP_ROWS;
        with_history(|h| *h = History::default());
        set_query("");
        for i in 0..rows + 6 {
            with_history(|h| h.push(&format!("copy {i}"), Instant::now()));
        }
        scroll_by(100);
        assert_eq!(scroll(), 6);
        with_history(History::clear);
        assert_eq!((scroll(), visible_rows()), (0, 0));
        with_history(|h| h.push("only", Instant::now()));
        assert_eq!((scroll(), visible_rows()), (0, 1));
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

    #[test]
    fn typed_text_is_kept_as_a_pinned_snippet_that_survives_a_restart() {
        let _guard = crate::appdata_lock();
        let root = std::env::temp_dir().join(format!("lumi-snippets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        unsafe { std::env::set_var("APPDATA", &root) };
        with_history(|h| *h = History::default());
        assert!(!add_snippet("   "), "blank text is not a snippet");
        assert!(add_snippet("  best regards,\nSaad "));
        assert!(!add_snippet("best regards,\nSaad"), "the same snippet is not added twice");
        with_history(|h| {
            assert_eq!(h.pinned_texts(), ["best regards,\nSaad"]);
            *h = History::default();
            h.load_pins(&decode_pins(&std::fs::read_to_string(pins_path().unwrap()).unwrap()));
            assert_eq!(h.pinned_texts(), ["best regards,\nSaad"], "read back after a restart");
            *h = History::default();
        });
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pinning_stops_short_of_the_whole_history_so_copying_goes_on() {
        let mut h = History::default();
        for n in 0..MAX_PINS + 5 {
            h.push(&format!("pin {n}"), at());
            let newest = h.pinned_count();
            h.toggle_pin(newest);
        }
        assert_eq!(h.pinned_count(), MAX_PINS, "the limit holds");
        h.push("fresh copy", at());
        assert!(h.clips.iter().any(|c| c.text == "fresh copy" && !c.pinned), "a new copy still lands");
        h.toggle_pin(0);
        assert_eq!(h.pinned_count(), MAX_PINS - 1, "letting one go always works");
    }
}
