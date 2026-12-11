//! Downloads in progress, for the notch: the unfinished files in the Downloads folder are watched once
//! a second: from browsers (`.crdownload` from Chrome, Edge and Brave, `.part` from Firefox,
//! `.opdownload` from Opera) and from download managers (`.fdmdownload` from Free Download Manager,
//! `.!qB`, `.!ut`, `.td`, `.bc!`), aria2's control files, and any other file in a watched folder that is
//! growing. The folders come from the browsers' own settings as well as Downloads. Only file names and
//! sizes are read, never the contents.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const WM_DOWNLOAD: u32 = WM_APP + 8;

/// The endings browsers give a file while it is still arriving.
const PARTIAL: [&str; 13] = [".crdownload", ".part", ".download", ".opdownload", ".partial", ".fdmdownload", ".!qb", ".!ut", ".!bt", ".td", ".bc!", ".xltd", ".downloading"];
/// A file with no such ending counts as a download once it is this big and has grown between two looks.
const GROWING_MIN: u64 = 1_000_000;
/// A partial file that has not been written to for this long is a leftover, not a download.
const STALE_AFTER: Duration = Duration::from_secs(20);
/// A download that shows no sign of life for this long is over (or stopped).
const GRACE: Duration = Duration::from_secs(20);
/// A download that has not moved for this long is paused.
const PAUSE_AFTER: Duration = Duration::from_secs(6);
/// A paused download is kept in view this long before it is let go.
const PAUSE_KEEP: Duration = Duration::from_secs(600);
/// A download whose file has gone missing (and is not finished) is kept in view this long, in case it comes back.
const MISS_KEEP: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// Tells it from the others, even when two come from different sources under one name.
    pub key: String,
    pub name: String,
    /// What has arrived (an estimate for a download manager that reserves the whole file at once).
    pub bytes: u64,
    /// The size of the whole file, when it is known.
    pub total: Option<u64>,
    /// Bytes per second, smoothed.
    pub speed: f64,
    /// It has not moved for a while.
    pub paused: bool,
}

impl Item {
    /// The partial file it comes from: the key is that path, then the name it is becoming.
    pub fn path(&self) -> &str {
        self.key.split('\u{0}').next().unwrap_or(&self.key)
    }

    /// How far along it is, 0 to 1, when the total is known.
    pub fn fraction(&self) -> Option<f32> {
        self.total.filter(|t| *t > 0).map(|t| (self.bytes as f64 / t as f64).clamp(0.0, 1.0) as f32)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    pub name: String,
    pub bytes: u64,
    /// Where the finished file is.
    pub path: PathBuf,
}

/// What file name a partial file is on its way to be, if it is a partial file.
pub fn final_name(file: &str) -> Option<String> {
    let lower = file.to_lowercase();
    PARTIAL.iter().find(|ext| lower.ends_with(*ext)).map(|ext| file[..file.len() - ext.len()].to_string()).filter(|n| !n.is_empty())
}

/// The name to show: Chrome's "Unconfirmed 123456" placeholder is just "Download".
pub fn display_name(name: &str) -> String {
    if name.starts_with("Unconfirmed ") { "Download".to_string() } else { name.to_string() }
}

/// "812 KB", "12.4 MB", "1.3 GB".
pub fn bytes_text(bytes: u64) -> String {
    let b = bytes as f64;
    if b < 1_000.0 {
        format!("{bytes} B")
    } else if b < 999_500.0 {
        format!("{:.0} KB", b / 1_000.0)
    } else if b < 999_950_000.0 {
        format!("{:.1} MB", b / 1_000_000.0)
    } else {
        format!("{:.1} GB", b / 1_000_000_000.0)
    }
}

/// One partial file as seen on a scan.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    /// The name it is becoming.
    pub name: String,
    pub bytes: u64,
    /// Whether it was written to recently.
    pub fresh: bool,
    /// The program that writes files with this ending, if it is a download manager that reserves
    /// the whole file when it starts (so the file's size says nothing about progress).
    pub manager: Option<&'static str>,
    /// Where the file is, to see how much of it has been filled in.
    pub path: PathBuf,
    /// Not a partial file at all, only a file that was seen growing.
    pub generic: bool,
    /// The browsers that write files with this ending, to tell whether one of them is running.
    pub browsers: &'static [&'static str],
}

impl Seen {
    /// Where it is and what it is becoming: one per download, whoever writes it.
    pub fn key(&self) -> String {
        format!("{}\u{0}{}", self.path.display(), self.name)
    }
}

/// The browsers whose unfinished files look like this one.
pub fn browsers_of(file: &str) -> &'static [&'static str] {
    let lower = file.to_lowercase();
    if lower.ends_with(".crdownload") {
        &["chrome.exe", "msedge.exe", "brave.exe", "vivaldi.exe", "opera.exe", "chromium.exe"]
    } else if lower.ends_with(".opdownload") {
        &["opera.exe"]
    } else if lower.ends_with(".part") {
        &["firefox.exe"]
    } else {
        &[]
    }
}

/// The program that writes partial files of this kind, for the ones that reserve their size up front.
pub fn manager_of(file: &str) -> Option<&'static str> {
    let lower = file.to_lowercase();
    [(".fdmdownload", "fdm.exe"), (".!qb", "qbittorrent.exe"), (".!ut", "utorrent.exe"), (".!bt", "bittorrent.exe"), (".bc!", "bitcomet.exe"), (".td", "thunder.exe"), (".xltd", "thunder.exe"), (".aria2", "aria2c.exe")]
        .into_iter()
        .find(|(ext, _)| lower.ends_with(ext))
        .map(|(_, exe)| exe)
}

struct Track {
    name: String,
    generic: bool,
    first_bytes: u64,
    last_bytes: u64,
    at: Instant,
    speed: f64,
    /// For a reserved file: what the manager had written in all at the last scan, and this file's share of what it has written since.
    io_last: u64,
    progress: u64,
    /// The size has changed since first seen, so it is growing like a browser's file after all.
    grew: bool,
    /// When something last showed it was alive: written to, grown, or its manager busy writing.
    active_at: Instant,
    /// What the manager had written in all at the last scan, whatever the file's state.
    io_seen: u64,
    /// When it last really moved: more arrived, or its progress went on.
    moved_at: Instant,
    shown: u64,
    /// It was paused at the last scan.
    paused: bool,
    /// The last thing shown for it, and since when its file has not been found.
    last: Option<Item>,
    missing: Option<Instant>,
}

type Exists = Box<dyn Fn(&str) -> bool + Send>;

/// Remembers what was seen, to work out speeds and progress and to notice what has finished.
#[derive(Default)]
pub struct Tracker {
    known: HashMap<String, Track>,
    /// Says whether a finished file of that name is there; without it, a file that is gone is finished.
    pub exists: Option<Exists>,
    /// Whether the first scan has been taken: what it finds was under way before the app started.
    seen_first: bool,
    /// The sizes of files that are not partial ones, to see which are growing.
    sizes: HashMap<String, u64>,
    /// Downloads the user sent away, with what had arrived: they stay out of sight until they move.
    dismissed: HashMap<String, u64>,
}

impl Tracker {
    /// Hides a download until it moves again (a leftover file that is not really a download any more).
    pub fn dismiss(&mut self, key: &str) {
        if let Some(t) = self.known.get(key) {
            self.dismissed.insert(key.to_string(), t.shown);
        }
    }

    /// Takes a scan: the downloads under way, and the names that were under way but are no longer.
    /// `written` says how many bytes a program has written in all so far.
    /// `filled` says how much of a reserved file has been written, 0 to 1, if it can tell.
    pub fn update(&mut self, now: Instant, scan: &[Seen], written: &dyn Fn(&str) -> Option<u64>, filled: &dyn Fn(&Seen) -> Option<f32>) -> (Vec<Item>, Vec<String>) {
        let mut active: Vec<Item> = Vec::new();
        let initial = !std::mem::replace(&mut self.seen_first, true);
        // A file counts while it shows signs of life: a recent write, a changed size, or its manager
        // busy writing. A directory listing can lag behind a file that is open for writing, so one
        // quiet moment does not end it; a leftover from long ago never starts.
        let mut fresh: Vec<&Seen> = Vec::new();
        let mut growing: Vec<String> = Vec::new();
        let mut sizes: HashMap<String, u64> = HashMap::new();
        for seen in scan.iter().filter(|s| s.generic) {
            if self.sizes.get(&seen.key()).is_some_and(|before| seen.bytes > *before) && seen.bytes >= GROWING_MIN {
                growing.push(seen.key());
            }
            sizes.insert(seen.key(), seen.bytes);
        }
        self.sizes = sizes;
        for seen in scan {
            let io = seen.manager.and_then(written);
            let alive = match self.known.get_mut(&seen.key()) {
                Some(t) => {
                    if (seen.fresh && !seen.generic) || seen.bytes != t.last_bytes || io.is_some_and(|i| i > t.io_seen) {
                        t.active_at = now;
                    }
                    t.io_seen = io.unwrap_or(t.io_seen);
                    // A file that only grew has no pause: it is a download until it stops.
                    now.duration_since(t.active_at) < GRACE || (!seen.generic && now.duration_since(t.moved_at) < PAUSE_KEEP)
                }
                // A file the app has not met (it was just restarted, or a torrent whose file is not touched
                // on disk) counts when its manager is running and the file is part-filled: under way, or paused.
                None if seen.generic => growing.contains(&seen.key()),
                None => {
                    // A browser's unfinished file that is not being written, with the browser still open, is paused.
                    let browser_open = seen.bytes > 0 && seen.browsers.iter().any(|b| written(b).is_some());
                    seen.fresh || browser_open || (io.is_some() && filled(seen).is_some_and(|f| f > 0.0 && f < 0.995))
                }
            };
            if alive {
                fresh.push(seen);
            }
        }
        let still: Vec<String> = self.known.iter().filter(|(_, t)| t.paused).map(|(n, _)| n.clone()).collect();
        for seen in &fresh {
            let io = seen.manager.and_then(written);
            let t = self.known.entry(seen.key()).or_insert(Track { name: seen.name.clone(), generic: seen.generic, first_bytes: seen.bytes, last_bytes: seen.bytes, at: now, speed: 0.0, io_last: io.unwrap_or(0), progress: 0, grew: false, active_at: now, io_seen: io.unwrap_or(0), moved_at: if (seen.fresh && !initial) || seen.generic { now } else { now.checked_sub(PAUSE_AFTER).unwrap_or(now) }, shown: 0, paused: false, last: None, missing: None });
            let dt = now.duration_since(t.at).as_secs_f64().max(0.05);
            if seen.bytes != t.first_bytes {
                t.grew = true;
            }
            // Downloads of the same manager share what it writes.
            // Only the ones that are going count: a paused one writes nothing.
            let sharing = fresh.iter().filter(|o| o.manager == seen.manager && o.manager.is_some() && !still.contains(&o.key())).count().max(1) as u64;
            // Alone in its manager, a file is the one whose writes the manager shows, paused or not.
            let alone = fresh.iter().filter(|o| o.manager == seen.manager && o.manager.is_some()).count() <= 1;
            let was_paused = t.paused && !alone;
            let reserved = seen.manager.is_some() && io.is_some() && !t.grew;
            let mut moved = seen.bytes != t.last_bytes;
            let (bytes, total, instant) = if reserved {
                let now_io = io.unwrap_or(0);
                // What the manager wrote since the last look, split between its downloads.
                let delta = if was_paused { 0 } else { now_io.saturating_sub(t.io_last) / sharing };
                // Alone in its manager, whatever the manager writes is this file's.
                moved |= sharing == 1 && delta > 0 && !was_paused;
                t.io_last = now_io;
                // Looking at the file itself tells how far it is whenever Lumi looks, even after a restart;
                // what the manager writes is the fallback, and always gives the speed.
                match filled(seen) {
                    Some(fraction) => t.progress = t.progress.max((f64::from(fraction) * seen.bytes as f64) as u64),
                    None => t.progress += delta,
                }
                // Never quite the whole of it until the file is renamed.
                (t.progress.min(seen.bytes.saturating_sub(seen.bytes / 100)), Some(seen.bytes), delta as f64 / dt)
            } else {
                (seen.bytes, None, seen.bytes.saturating_sub(t.last_bytes) as f64 / dt)
            };
            // Smoothed, so a burst or a stall does not make it jump.
            t.speed = if t.speed == 0.0 && instant > 0.0 && t.at == now { instant } else { t.speed * 0.6 + instant * 0.4 };
            moved |= bytes > t.shown && t.shown > 0;
            t.shown = bytes;
            if moved {
                t.moved_at = now;
            }
            let paused = !t.generic && now.duration_since(t.moved_at) >= PAUSE_AFTER;
            if paused {
                t.speed = 0.0;
            }
            t.paused = paused;
            t.last_bytes = seen.bytes;
            t.at = now;
            let item = Item { key: seen.key(), name: seen.name.clone(), bytes, total, speed: t.speed, paused };
            t.last = Some(item.clone());
            t.missing = None;
            active.push(item);
        }
        let mut gone: Vec<String> = Vec::new();
        let exists = &self.exists;
        let mut ghosts: Vec<Item> = Vec::new();
        self.known.retain(|name, t| {
            if active.iter().any(|i| &i.key == name) {
                return true;
            }
            // A file that is not finished may only be out of sight for a moment (a pause can do that): keep
            // showing it, paused, for a little while before letting it go.
            let finished = exists.as_ref().is_none_or(|f| f(&t.name));
            if !finished {
                let since = *t.missing.get_or_insert(now);
                if now.duration_since(since) < MISS_KEEP
                    && let Some(mut item) = t.last.clone()
                {
                    item.paused = true;
                    item.speed = 0.0;
                    ghosts.push(item);
                    return true;
                }
            }
            gone.push(t.name.clone());
            false
        });
        active.extend(ghosts);
        // What was sent away stays away until it has moved or the file is gone (it can drop out of the list for a
        // while, and must not come back as new).
        self.dismissed.retain(|key, at| active.iter().any(|i| &i.key == key && i.bytes == *at) || scan.iter().any(|s| &s.key() == key && s.bytes == *at));
        let hidden = &self.dismissed;
        active.retain(|i| !hidden.contains_key(&i.key));
        (active, gone)
    }
}

/// How much of a file that was reserved at its full size has been filled in, 0 to 1, by looking at a
/// couple of hundred small places spread evenly over it: a place never written to still reads as zeros.
/// Nothing is kept or sent anywhere; the bytes are only checked for being zero.
pub fn written_fraction(path: &std::path::Path, size: u64) -> Option<f32> {
    use std::io::{Read, Seek, SeekFrom};
    const PLACES: u64 = 1000;
    const LOOK: usize = 4096;
    if size == 0 {
        return None;
    }
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; LOOK];
    let mut filled = 0u64;
    for i in 0..PLACES {
        // The middle of each of the equal parts, on a 4 KB boundary.
        let at = ((size as f64 * (i as f64 + 0.5) / PLACES as f64) as u64) & !4095;
        file.seek(SeekFrom::Start(at)).ok()?;
        let got = file.read(&mut buf).ok()?;
        if buf[..got].iter().any(|b| *b != 0) {
            filled += 1;
        }
    }
    Some(filled as f32 / PLACES as f32)
}

/// How many bytes the programs called `exe` have written in all (every running copy together).
fn written_by(exe: &str) -> Option<u64> {
    use windows::Win32::{
        Foundation::CloseHandle,
        System::{
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
            Threading::{GetProcessIoCounters, IO_COUNTERS, OpenProcess, PROCESS_QUERY_INFORMATION},
        },
    };
    let mut total = None;
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case(exe)
                && let Ok(process) = OpenProcess(PROCESS_QUERY_INFORMATION, false, entry.th32ProcessID)
            {
                let mut counters = IO_COUNTERS::default();
                if GetProcessIoCounters(process, &mut counters).is_ok() {
                    *total.get_or_insert(0u64) += counters.WriteTransferCount;
                }
                let _ = CloseHandle(process);
            }
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    total
}

static DISMISSED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Sends a download away from the notch until it moves again.
pub fn dismiss(key: &str) {
    if let Ok(mut d) = DISMISSED.lock() {
        d.push(key.to_string());
    }
    if let Ok(mut a) = ACTIVE.lock() {
        a.retain(|i| i.key != key);
    }
}

static ENABLED: AtomicBool = AtomicBool::new(true);
static ACTIVE: Mutex<Vec<Item>> = Mutex::new(Vec::new());
static FINISHED: Mutex<Vec<Finished>> = Mutex::new(Vec::new());

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

/// The downloads under way as last seen, biggest first.
pub fn active() -> Vec<Item> {
    ACTIVE.lock().map(|a| a.clone()).unwrap_or_default()
}

/// The next download that has finished and not been shown yet.
pub fn take_finished() -> Option<Finished> {
    FINISHED.lock().ok().and_then(|mut f| if f.is_empty() { None } else { Some(f.remove(0)) })
}

fn downloads_folder() -> Option<PathBuf> {
    use windows::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    };
    unsafe {
        if let Ok(path) = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None) {
            let text = path.to_string().ok();
            CoTaskMemFree(Some(path.0 as *const _));
            if let Some(text) = text {
                return Some(PathBuf::from(text));
            }
        }
    }
    std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join("Downloads"))
}

static EXTRA: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn extra_path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Lumi").join("download_folders.txt"))
}

fn parse_folders(text: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        if !line.is_empty() && !out.iter().any(|p| p.as_os_str().eq_ignore_ascii_case(line)) {
            out.push(PathBuf::from(line));
        }
    }
    out
}

/// The folders the user added, besides Downloads.
pub fn extra_folders() -> Vec<PathBuf> {
    EXTRA.lock().map(|e| e.clone()).unwrap_or_default()
}

/// Reads the saved folders; the watcher uses them from then on.
pub fn load_folders() {
    let text = extra_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    if let Ok(mut e) = EXTRA.lock() {
        *e = parse_folders(&text);
    }
}

/// Adds the folder, or takes it out again if it was there, and saves the list.
pub fn toggle_folder(dir: &std::path::Path) {
    let Ok(mut e) = EXTRA.lock() else {
        return;
    };
    match e.iter().position(|p| same_dir(p, dir)) {
        Some(at) => {
            e.remove(at);
        }
        None => e.push(dir.to_path_buf()),
    }
    if let Some(path) = extra_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let scratch = path.with_extension("txt.tmp");
        if std::fs::write(&scratch, e.iter().map(|p| format!("{}\n", p.display())).collect::<String>()).is_ok() {
            let _ = std::fs::rename(scratch, path);
        }
    }
}

/// Whether two paths are the same folder, whatever the slashes, case or trailing separator.
fn same_dir(a: &std::path::Path, b: &std::path::Path) -> bool {
    let norm = |p: &std::path::Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    norm(a) == norm(b)
}

static AUTO: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// The folders other programs save into, as far as their own settings say: the browsers' download folders
/// and where Free Download Manager last put a file.
pub fn auto_folders() -> Vec<PathBuf> {
    AUTO.lock().map(|a| a.clone()).unwrap_or_default()
}

/// The folder paths that a Chrome-family `Preferences` file or Firefox `prefs.js` gives for downloads.
fn pref_folders(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    // Chrome, Edge, Brave, Vivaldi, Opera: "default_directory":"C:\path". Firefox: "browser.download.dir", "C:\path".
    for key in ["\"default_directory\":\"", "\"browser.download.dir\", \""] {
        let mut rest = text;
        while let Some(at) = rest.find(key) {
            rest = &rest[at + key.len()..];
            let mut value = String::new();
            let mut chars = rest.chars();
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' => match chars.next() {
                        Some('/') => value.push('/'),
                        Some('\\') => value.push('\\'),
                        Some(other) => value.push(other),
                        None => break,
                    },
                    c => value.push(c),
                }
            }
            if !value.is_empty() && !out.contains(&value) {
                out.push(value);
            }
        }
    }
    out
}

/// Looks for the folders other programs download into. Reads settings files only.
fn find_auto_folders() -> Vec<PathBuf> {
    let mut candidates: Vec<String> = Vec::new();
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
    let mut files: Vec<PathBuf> = Vec::new();
    if let Some(local) = &local {
        for base in ["Google/Chrome", "Microsoft/Edge", "BraveSoftware/Brave-Browser", "Vivaldi", "Chromium"] {
            let data = local.join(base).join("User Data");
            files.push(data.join("Default").join("Preferences"));
            if let Ok(entries) = std::fs::read_dir(&data) {
                files.extend(entries.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("Profile ")).map(|e| e.path().join("Preferences")));
            }
        }
    }
    if let Some(roaming) = &roaming {
        files.push(roaming.join("Opera Software").join("Opera Stable").join("Preferences"));
        files.push(roaming.join("Opera Software").join("Opera GX Stable").join("Preferences"));
        if let Ok(entries) = std::fs::read_dir(roaming.join("Mozilla").join("Firefox").join("Profiles")) {
            files.extend(entries.flatten().map(|e| e.path().join("prefs.js")));
        }
    }
    for file in files {
        if let Ok(text) = std::fs::read_to_string(&file) {
            candidates.extend(pref_folders(&text));
        }
    }
    if let Some(local) = &local
        && let Ok(text) = std::fs::read_to_string(local.join("Softdeluxe").join("Free Download Manager").join("settings.ini"))
        && let Some(line) = text.lines().find_map(|l| l.strip_prefix("lastMovePath="))
    {
        candidates.push(line.trim().trim_start_matches("file:///").to_string());
    }
    let mut out: Vec<PathBuf> = Vec::new();
    for c in candidates {
        let path = PathBuf::from(c);
        if path.is_dir() && !out.iter().any(|p| same_dir(p, &path)) {
            out.push(path);
        }
    }
    out
}

fn refresh_auto_folders() {
    let found = find_auto_folders();
    if let Ok(mut a) = AUTO.lock() {
        *a = found;
    }
}

/// Every folder watched: Downloads, the ones the browsers and managers use, then the ones that were added.
fn watched() -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = downloads_folder().into_iter().collect();
    for dir in auto_folders().into_iter().chain(extra_folders()) {
        if !all.iter().any(|p| same_dir(p, &dir)) {
            all.push(dir);
        }
    }
    all
}

/// Asks for a folder with the system's folder picker.
fn browse(owner: HWND) -> Option<PathBuf> {
    use windows::{
        Win32::{
            System::Com::CoTaskMemFree,
            UI::Shell::{BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW, SHGetPathFromIDListW},
        },
        core::{PWSTR, w},
    };
    unsafe {
        let mut shown = [0u16; 260];
        let info = BROWSEINFOW {
            hwndOwner: owner,
            pszDisplayName: PWSTR(shown.as_mut_ptr()),
            lpszTitle: w!("Choose a folder to watch for downloads"),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
            ..Default::default()
        };
        let pidl = SHBrowseForFolderW(&info);
        if pidl.is_null() {
            return None;
        }
        let mut path = [0u16; 260];
        let ok = SHGetPathFromIDListW(pidl, &mut path);
        CoTaskMemFree(Some(pidl as *const _));
        let len = path.iter().position(|&c| c == 0).unwrap_or(path.len());
        ok.as_bool().then(|| PathBuf::from(String::from_utf16_lossy(&path[..len]))).filter(|p| p.is_dir())
    }
}

/// Shows the watched folders at the pointer: Downloads (always), the added ones to take off again, and
/// "Add a folder". Returns whether the list changed.
pub fn choose_folders(owner: HWND) -> bool {
    use crate::picker::{self, Item, Mark};
    let extra = extra_folders();
    let downloads = downloads_folder().map_or_else(|| "Downloads".to_string(), |d| d.display().to_string());
    let mut items = vec![Item::new(downloads, Mark::Check, false)];
    items.extend(auto_folders().into_iter().map(|dir| Item::new(format!("{} (found)", dir.display()), Mark::Check, false)));
    let first_extra = items.len();
    items.extend(extra.iter().map(|dir| Item::new(dir.display().to_string(), Mark::Check, true)));
    items.push(Item::rule());
    items.push(Item::new("Add a folder…", Mark::Plus, true));
    let add = items.len() - 1;
    let chosen = picker::choose("Folders watched for downloads", items);
    match chosen {
        Some(n) if n == add => browse(owner).is_some_and(|dir| {
            toggle_folder(&dir);
            true
        }),
        Some(n) if n >= first_extra => extra.get(n - first_extra).is_some_and(|dir| {
            toggle_folder(dir);
            true
        }),
        _ => false,
    }
}

/// What is arriving in `dir`: partial files, aria2's files, and any other file that might be growing.
fn scan(dir: &std::path::Path, now: SystemTime) -> Vec<Seen> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let age_ok = |meta: &std::fs::Metadata| meta.modified().ok().and_then(|t| now.duration_since(t).ok()).is_none_or(|age| age < STALE_AFTER);
    let mut found = Vec::new();
    // Every partial file and every aria2 control file is looked at; the cap is for the ordinary files (which only
    // matter while they grow), so a download is never missed for sorting late in a big folder.
    let mut ordinary = 0usize;
    for entry in entries.flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        let lower = file.to_lowercase();
        if final_name(&file).is_none() && !lower.ends_with(".aria2") {
            ordinary += 1;
            if ordinary > 3000 {
                continue;
            }
        }
        // The listing's own size and time lag behind a file that is open for writing, so ask the file.
        let seen = if let Some(name) = final_name(&file) {
            std::fs::metadata(entry.path()).ok().filter(|m| m.is_file()).map(|meta| Seen { name, bytes: meta.len(), fresh: age_ok(&meta), manager: manager_of(&file), path: entry.path(), generic: false, browsers: browsers_of(&file) })
        } else if let Some(real) = lower.strip_suffix(".aria2").map(|_| file[..file.len() - 6].to_string()).filter(|r| !r.is_empty()) {
            // aria2 keeps a control file beside the file it is filling, which is named as it will stay.
            let path = dir.join(&real);
            std::fs::metadata(&path).ok().filter(|m| m.is_file()).map(|meta| Seen { name: real, bytes: meta.len(), fresh: age_ok(&meta), manager: manager_of(&file), path, generic: false, browsers: &[] })
        } else if lower == "desktop.ini" || file.starts_with("~$") || file.starts_with('.') {
            None
        } else {
            std::fs::metadata(entry.path()).ok().filter(|m| m.is_file()).map(|meta| Seen { name: file.clone(), bytes: meta.len(), fresh: age_ok(&meta), manager: None, path: entry.path(), generic: true, browsers: &[] })
        };
        found.extend(seen);
    }
    // aria2's file is also seen on its own as a file of unknown kind: the control file wins.
    let claimed: Vec<PathBuf> = found.iter().filter(|s| !s.generic).map(|s| s.path.clone()).collect();
    found.retain(|s| !s.generic || !claimed.contains(&s.path));
    found
}

fn new_tracker() -> Tracker {
    Tracker { exists: Some(Box::new(|name| watched().iter().any(|d| d.join(name).is_file()))), ..Tracker::default() }
}

/// Starts the watcher; it posts `WM_DOWNLOAD` to `hwnd` while something is downloading and when it ends.
pub fn start(hwnd: HWND) {
    let target = hwnd.0 as isize;
    std::thread::spawn(move || {
        let mut tracker = new_tracker();
        let mut was_active = false;
        let mut recent: Vec<(String, Instant)> = Vec::new();
        let mut round = 0u32;
        loop {
            if round.is_multiple_of(60) {
                refresh_auto_folders();
            }
            round = round.wrapping_add(1);
            std::thread::sleep(Duration::from_millis(1000));
            if !ENABLED.load(Ordering::Relaxed) {
                tracker = new_tracker();
                was_active = false;
                // Nothing is shown while it is off, so no stale list is left to bring back.
                if let Ok(mut a) = ACTIVE.lock() {
                    a.clear();
                }
                continue;
            }
            let dirs = watched();
            let now = SystemTime::now();
            let seen: Vec<Seen> = dirs.iter().flat_map(|d| scan(d, now)).collect();
            if let Ok(mut sent) = DISMISSED.lock() {
                for key in sent.drain(..) {
                    tracker.dismiss(&key);
                }
            }
            // A program's counter is read once a scan however many files ask for it (each look is a walk of the
            // process list).
            let counters: std::cell::RefCell<HashMap<String, Option<u64>>> = std::cell::RefCell::new(HashMap::new());
            let written = |name: &str| *counters.borrow_mut().entry(name.to_string()).or_insert_with(|| written_by(name));
            let (mut active, gone) = tracker.update(Instant::now(), &seen, &written, &|seen: &Seen| written_fraction(&seen.path, seen.bytes));
            // The ones going come first, the biggest first, then the paused.
            active.sort_by_key(|i| (i.paused, std::cmp::Reverse(i.bytes)));
            let mut news = !active.is_empty() || was_active;
            // What was finished a moment ago is not announced twice (Firefox puts an empty file of the final name
            // beside its partial one, and that file is seen growing when the partial one is renamed over it).
            recent.retain(|(_, at)| at.elapsed() < Duration::from_secs(90));
            for name in gone {
                // Still listed as unfinished (a stalled download let go of after a long wait): not finished.
                if seen.iter().any(|s| !s.generic && s.name == name) || recent.iter().any(|(n, _)| *n == name) {
                    continue;
                }
                // It finished if the real file is there now; otherwise it was cancelled.
                let done = dirs.iter().find_map(|d| std::fs::metadata(d.join(&name)).ok().filter(|m| m.is_file()).map(|m| (d.join(&name), m)));
                if let Some((path, meta)) = done
                    && let Ok(mut f) = FINISHED.lock()
                {
                    recent.push((name.clone(), Instant::now()));
                    f.push(Finished { name, bytes: meta.len(), path });
                    news = true;
                }
            }
            was_active = !active.is_empty();
            if let Ok(mut a) = ACTIVE.lock() {
                *a = active;
            }
            if news {
                unsafe {
                    let _ = PostMessageW(Some(HWND(target as *mut _)), WM_DOWNLOAD, WPARAM(0), LPARAM(0));
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_item_knows_the_partial_file_it_comes_from() {
        let item = |key: &str| Item { key: key.into(), name: "a.zip".into(), bytes: 1, total: None, speed: 0.0, paused: false };
        assert_eq!(item("C:/dl/a.zip.crdownload\u{0}a.zip").path(), "C:/dl/a.zip.crdownload", "the key is the file, then the name it is becoming");
        assert_eq!(item("C:/dl/a.zip").path(), "C:/dl/a.zip", "a key without a name is the file itself");
    }

    use super::*;

    #[test]
    fn browsers_unfinished_files_are_told_from_the_rest() {
        assert_eq!(final_name("setup.zip.crdownload").as_deref(), Some("setup.zip"));
        assert_eq!(final_name("Movie.MKV.PART").as_deref(), Some("Movie.MKV"));
        assert_eq!(final_name("a.b.opdownload").as_deref(), Some("a.b"));
        assert_eq!(final_name("Unconfirmed 481516.crdownload").as_deref(), Some("Unconfirmed 481516"));
        // Download managers: Free Download Manager, qBittorrent, uTorrent, Thunder, BitComet.
        assert_eq!(final_name("Hotel Architect.zip.fdmdownload").as_deref(), Some("Hotel Architect.zip"));
        assert_eq!(final_name("movie.mkv.!qB").as_deref(), Some("movie.mkv"));
        assert_eq!(final_name("movie.mkv.!ut").as_deref(), Some("movie.mkv"));
        assert_eq!(final_name("report.pdf"), None);
        assert_eq!(final_name(".part"), None);
        assert_eq!(final_name("notes.parts"), None);
        assert_eq!(display_name("Unconfirmed 481516"), "Download");
        assert_eq!(display_name("setup.zip"), "setup.zip");
    }

    #[test]
    fn sizes_read_short() {
        assert_eq!(bytes_text(12), "12 B");
        assert_eq!(bytes_text(812_000), "812 KB");
        assert_eq!(bytes_text(12_400_000), "12.4 MB");
        assert_eq!(bytes_text(1_300_000_000), "1.3 GB");
    }

    fn no_look(_: &Seen) -> Option<f32> {
        None
    }

    #[test]
    fn how_much_of_a_reserved_file_is_filled_is_read_from_the_file_so_a_restart_loses_nothing() {
        // A 40 MB file whose first 40 % has been written (the rest still zeros), and one filled in 4 pieces.
        let dir = std::env::temp_dir().join(format!("lumi-fill-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let size = 40 * 1024 * 1024u64;
        let mut data = vec![0u8; size as usize];
        for (i, b) in data.iter_mut().enumerate().take((size as f64 * 0.4) as usize) {
            *b = (i % 251) as u8 + 1;
        }
        let first = dir.join("a.iso.fdmdownload");
        std::fs::write(&first, &data).unwrap();
        let fraction = written_fraction(&first, size).unwrap();
        assert!((fraction - 0.4).abs() < 0.02, "{fraction}");
        // Pieces written from four starting points at once, as a segmented download does.
        let mut data = vec![0u8; size as usize];
        for part in 0..4 {
            let from = (size / 4 * part) as usize;
            for b in data[from..from + (size / 4 / 4) as usize].iter_mut() {
                *b = 7;
            }
        }
        let second = dir.join("b.iso.fdmdownload");
        std::fs::write(&second, &data).unwrap();
        assert!((written_fraction(&second, size).unwrap() - 0.25).abs() < 0.02);
        assert_eq!(written_fraction(&dir.join("missing"), 10), None);
        assert_eq!(written_fraction(&first, 0), None);
        let _ = std::fs::remove_dir_all(&dir);

        // A tracker that has only just started (the app was restarted) shows where the file really is.
        let mut restarted = Tracker::default();
        let total = 8_000_000_000u64;
        let (a, _) = restarted.update(Instant::now(), &[seen("win.iso", total, true, Some("fdm.exe"))], &|_: &str| Some(5), &|_: &Seen| Some(0.4));
        assert_eq!(a[0].total, Some(total));
        assert!((a[0].fraction().unwrap() - 0.4).abs() < 0.001, "{:?}", a[0].fraction());
        // It never goes backwards, even if a look comes out lower.
        let (a, _) = restarted.update(Instant::now(), &[seen("win.iso", total, true, Some("fdm.exe"))], &|_: &str| Some(5), &|_: &Seen| Some(0.1));
        assert!((a[0].fraction().unwrap() - 0.4).abs() < 0.001);
    }

    #[test]
    fn a_part_filled_file_of_a_running_manager_is_found_though_its_time_is_old() {
        let t0 = Instant::now();
        let written = |_: &str| Some(100u64);
        let filled = |_: &Seen| Some(0.3);
        let files = [seen("arch.iso", 1_000_000, false, Some("fdm.exe")), seen("other.iso", 5_000_000, true, Some("fdm.exe"))];
        // After a restart both are there at once, the quiet one paused.
        let mut t = Tracker::default();
        let (a, _) = t.update(t0, &files, &written, &filled);
        assert_eq!(a.len(), 2);
        assert!(a.iter().any(|i| i.name == "arch.iso" && i.paused), "and the quiet one reads as paused at once");
        // A file that is whole, or a manager that is not running, brings nothing in.
        let (a, _) = Tracker::default().update(t0, &files[..1], &written, &|_: &Seen| Some(1.0));
        assert!(a.is_empty());
        let (a, _) = Tracker::default().update(t0, &files[..1], &|_: &str| None, &filled);
        assert!(a.is_empty());
    }

    #[test]
    fn a_file_that_goes_out_of_sight_is_kept_paused_for_a_moment() {
        let mut t = Tracker { exists: Some(Box::new(|_| false)), ..Tracker::default() };
        let t0 = Instant::now();
        let none = |_: &str| None;
        let (a, _) = t.update(t0, &[seen("a.zip", 1_000, true, None)], &none, &no_look);
        assert_eq!(a.len(), 1);
        let (a, gone) = t.update(t0 + Duration::from_secs(1), &[], &none, &no_look);
        assert!(a.len() == 1 && a[0].paused && gone.is_empty(), "missing for a second: still there, paused");
        let (a, _) = t.update(t0 + Duration::from_secs(2), &[seen("a.zip", 2_000, true, None)], &none, &no_look);
        assert!(a.len() == 1 && !a[0].paused, "and it carries on when it is back");
        let (a, gone) = t.update(t0 + Duration::from_secs(3), &[], &none, &no_look);
        assert_eq!(a.len(), 1);
        assert!(gone.is_empty());
        let (a, gone) = t.update(t0 + Duration::from_secs(30), &[], &none, &no_look);
        assert!(a.is_empty() && gone == ["a.zip"], "after a while it is let go");
        // With the finished file there, it is over at once.
        let mut t = Tracker { exists: Some(Box::new(|_| true)), ..Tracker::default() };
        t.update(t0, &[seen("a.zip", 1_000, true, None)], &none, &no_look);
        let (a, gone) = t.update(t0 + Duration::from_secs(1), &[], &none, &no_look);
        assert!(a.is_empty() && gone == ["a.zip"]);
    }

    #[test]
    fn one_paused_download_does_not_hold_back_the_other() {
        let mut t = Tracker::default();
        let t0 = Instant::now();
        let io = std::cell::Cell::new(0u64);
        let written = |_: &str| Some(io.get());
        let fill = std::cell::Cell::new(0.20f32);
        let filled = |s: &Seen| Some(if s.name == "run.iso" { fill.get() } else { 0.50 });
        let files = [seen("run.iso", 8_000_000_000, false, Some("fdm.exe")), seen("stop.iso", 4_000_000_000, false, Some("fdm.exe"))];
        let mut last = Vec::new();
        for sec in 0..12u64 {
            io.set(sec * 10_000_000);
            fill.set(0.20 + sec as f32 * 0.02);
            let (a, _) = t.update(t0 + Duration::from_secs(sec), &files, &written, &filled);
            last = a;
        }
        let run = last.iter().find(|i| i.name == "run.iso").unwrap();
        let stop = last.iter().find(|i| i.name == "stop.iso").unwrap();
        assert!(!run.paused, "the one that fills up keeps going");
        assert!(stop.paused && stop.speed == 0.0, "the one that does not is paused");
        assert!(run.speed > 7_000_000.0, "it has the manager's whole speed, not half: {}", run.speed);
        assert_eq!(last[0].name, "run.iso", "the going one comes first");
    }

    #[test]
    fn a_download_sent_away_stays_away_until_it_moves() {
        let mut t = Tracker::default();
        let t0 = Instant::now();
        let none = |_: &str| None;
        let file = |bytes| [seen("a.zip", bytes, true, None)];
        let (a, _) = t.update(t0, &file(1_000), &none, &no_look);
        t.dismiss(&a[0].key);
        let (a, _) = t.update(t0 + Duration::from_secs(1), &file(1_000), &none, &no_look);
        assert!(a.is_empty(), "hidden");
        let (a, _) = t.update(t0 + Duration::from_secs(30), &file(1_000), &none, &no_look);
        assert!(a.is_empty(), "and still hidden when it has only sat there");
        let (a, _) = t.update(t0 + Duration::from_secs(31), &file(5_000), &none, &no_look);
        assert_eq!(a.len(), 1, "it comes back once it moves");
        let (a, _) = t.update(t0 + Duration::from_secs(32), &file(6_000), &none, &no_look);
        assert_eq!(a.len(), 1, "and stays");
    }

    #[test]
    fn download_folders_come_out_of_browser_settings() {
        let chrome = r#"{"download":{"default_directory":"D:\\Stuff\\Dl","prompt":false},"savefile":{"default_directory":"D:\\Stuff\\Dl"}}"#;
        assert_eq!(pref_folders(chrome), [r"D:\Stuff\Dl"]);
        let firefox = r#"user_pref("browser.download.dir", "E:\\Fox");
user_pref("x", 1);"#;
        assert_eq!(pref_folders(firefox), [r"E:\Fox"]);
        assert!(pref_folders("{}").is_empty());
    }

    #[test]
    fn downloads_of_the_same_name_from_different_sources_are_each_followed() {
        let mut t = Tracker::default();
        let t0 = Instant::now();
        let none = |_: &str| None;
        let file = |dir: &str, name: &str, bytes: u64| {
            let mut s = seen(name, bytes, true, None);
            s.path = PathBuf::from(dir).join(format!("{name}.crdownload"));
            s
        };
        let a = |bytes| [file("C:/chrome", "movie.mkv", bytes), file("C:/edge", "movie.mkv", bytes * 2), file("C:/chrome", "other.zip", 5)];
        t.update(t0, &a(1_000), &none, &no_look);
        let (items, _) = t.update(t0 + Duration::from_secs(1), &a(3_000), &none, &no_look);
        assert_eq!(items.len(), 3, "three downloads, two with one name");
        let mut sizes: Vec<u64> = items.iter().filter(|i| i.name == "movie.mkv").map(|i| i.bytes).collect();
        sizes.sort();
        assert_eq!(sizes, [3_000, 6_000]);
        let keys: std::collections::HashSet<_> = items.iter().map(|i| i.key.clone()).collect();
        assert_eq!(keys.len(), 3);
    }

    #[test]
    fn an_unknown_kind_of_file_counts_once_it_is_seen_growing_and_ends_when_it_stops() {
        let mut t = Tracker::default();
        let t0 = Instant::now();
        let none = |_: &str| None;
        let file = |bytes: u64| {
            let mut s = seen("thing.bin", bytes, true, None);
            s.generic = true;
            [s]
        };
        let (a, _) = t.update(t0, &file(5_000_000), &none, &no_look);
        assert!(a.is_empty(), "a file seen once is just a file");
        let (a, _) = t.update(t0 + Duration::from_secs(1), &file(5_000_000), &none, &no_look);
        assert!(a.is_empty(), "and one that is not changing stays a file");
        let (a, _) = t.update(t0 + Duration::from_secs(2), &file(9_000_000), &none, &no_look);
        assert_eq!(a.len(), 1, "growing makes it a download");
        let (a, _) = t.update(t0 + Duration::from_secs(12), &file(9_000_000), &none, &no_look);
        assert!(a.len() == 1 && !a[0].paused, "a quiet moment is not a pause for these");
        let (a, gone) = t.update(t0 + Duration::from_secs(40), &file(9_000_000), &none, &no_look);
        assert!(a.is_empty() && gone == ["thing.bin"], "it is done once it stops");
        // Small files that grow, like logs, are left alone.
        let mut small = seen("log.txt", 100, true, None);
        small.generic = true;
        let mut t = Tracker::default();
        t.update(t0, std::slice::from_ref(&small), &none, &no_look);
        small.bytes = 900;
        assert!(t.update(t0 + Duration::from_secs(1), std::slice::from_ref(&small), &none, &no_look).0.is_empty());
    }

    #[test]
    fn the_scan_finds_aria2_files_and_growing_candidates() {
        let dir = std::env::temp_dir().join(format!("lumi-aria-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("game.iso"), vec![0u8; 4096]).unwrap();
        std::fs::write(dir.join("game.iso.aria2"), b"x").unwrap();
        std::fs::write(dir.join("notes.txt"), b"hello").unwrap();
        std::fs::write(dir.join("desktop.ini"), b"x").unwrap();
        let mut found = scan(&dir, SystemTime::now());
        found.sort_by(|a, b| a.name.cmp(&b.name));
        let found: Vec<_> = found.into_iter().map(|s| (s.name, s.manager, s.generic)).collect();
        assert_eq!(found, [("game.iso".to_string(), Some("aria2c.exe"), false), ("notes.txt".to_string(), None, true)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn downloads_that_were_there_before_a_restart_start_paused_and_wake_when_they_move() {
        let t0 = Instant::now();
        let none = |_: &str| None;
        // A browser's file with the browser open: there, and paused (without the browser, a leftover).
        let mut chrome = seen("a.zip", 5_000, false, None);
        chrome.browsers = &["chrome.exe"];
        let open = |exe: &str| (exe == "chrome.exe").then_some(1u64);
        let mut t = Tracker::default();
        let (a, _) = t.update(t0, std::slice::from_ref(&chrome), &open, &no_look);
        assert!(a.len() == 1 && a[0].paused);
        assert!(Tracker::default().update(t0, std::slice::from_ref(&chrome), &none, &no_look).0.is_empty());
        // Even a file that looks freshly written is paused at first: it is only moving if it keeps moving.
        let mut t = Tracker::default();
        let fresh = |bytes| [seen("b.zip", bytes, true, None)];
        let (a, _) = t.update(t0, &fresh(1_000), &none, &no_look);
        assert!(a[0].paused);
        let (a, _) = t.update(t0 + Duration::from_secs(1), &fresh(2_000), &none, &no_look);
        assert!(!a[0].paused, "and it wakes the moment it grows");
        // One that starts after the app is running is not paused.
        let (a, _) = t.update(t0 + Duration::from_secs(2), &[seen("b.zip", 3_000, true, None), seen("c.zip", 10, true, None)], &none, &no_look);
        assert!(a.iter().all(|i| !i.paused));
    }

    fn seen(name: &str, bytes: u64, fresh: bool, manager: Option<&'static str>) -> Seen {
        Seen { name: name.to_string(), bytes, fresh, manager, path: PathBuf::new(), generic: false, browsers: &[] }
    }

    #[test]
    fn the_tracker_finds_speed_and_what_has_finished() {
        let mut t = Tracker::default();
        let t0 = Instant::now();
        let none = |_: &str| None;
        let file = |bytes, fresh| vec![seen("a.zip", bytes, fresh, None)];
        let (a, gone) = t.update(t0, &file(1_000_000, true), &none, &no_look);
        assert_eq!((a.len(), a[0].speed, gone.len(), a[0].total), (1, 0.0, 0, None));
        let (a, _) = t.update(t0 + Duration::from_secs(1), &file(3_000_000, true), &none, &no_look);
        assert!(a[0].speed > 700_000.0 && a[0].speed < 2_000_000.0, "{}", a[0].speed);
        let (a, _) = t.update(t0 + Duration::from_secs(2), &file(5_000_000, true), &none, &no_look);
        assert!(a[0].speed > 1_100_000.0, "it settles towards 2 MB/s: {}", a[0].speed);
        // A file that stops growing but stays is paused, not gone, and speed reads 0.
        let (a, gone) = t.update(t0 + Duration::from_secs(30), &file(5_000_000, false), &none, &no_look);
        assert!(a[0].paused && a[0].speed == 0.0 && gone.is_empty());
        // Growing again, it carries on.
        let (a, _) = t.update(t0 + Duration::from_secs(31), &file(6_000_000, false), &none, &no_look);
        assert!(!a[0].paused);
        // Left alone for very long it is let go, once; and a leftover that was never fresh does not start.
        let (a, gone) = t.update(t0 + Duration::from_secs(900), &file(6_000_000, false), &none, &no_look);
        assert!(a.is_empty());
        assert_eq!(gone, ["a.zip"]);
        let (_, gone) = t.update(t0 + Duration::from_secs(901), &[], &none, &no_look);
        assert!(gone.is_empty(), "gone is reported once");
        let (a, _) = t.update(t0 + Duration::from_secs(910), &file(5_000_000, false), &none, &no_look);
        assert!(a.is_empty());
    }

    #[test]
    fn a_reserved_file_shows_progress_from_what_its_manager_writes() {
        let mut t = Tracker::default();
        let t0 = Instant::now();
        let total = 9_000_000_000u64;
        // The manager has written 500 MB for other things by the time the file shows up, then 25 MB/s.
        let io = std::cell::Cell::new(500_000_000u64);
        let written = |exe: &str| (exe == "fdm.exe").then(|| io.get());
        let file = || vec![seen("win.iso", total, true, Some("fdm.exe"))];
        let (a, _) = t.update(t0, &file(), &written, &no_look);
        assert_eq!((a[0].bytes, a[0].total), (0, Some(total)));
        for sec in 1..=4u64 {
            io.set(io.get() + 25_000_000);
            let (a, _) = t.update(t0 + Duration::from_secs(sec), &file(), &written, &no_look);
            assert_eq!(a[0].bytes, 25_000_000 * sec, "progress counts only what was written since it appeared");
            assert!(a[0].speed > 5_000_000.0 && a[0].speed < 30_000_000.0, "{}", a[0].speed);
            assert!((a[0].fraction().unwrap() - (25_000_000.0 * sec as f64 / total as f64) as f32).abs() < 1e-4);
        }
        // Two downloads share what the manager writes.
        let two = || vec![seen("win.iso", total, true, Some("fdm.exe")), seen("other.iso", 4_000_000_000, true, Some("fdm.exe"))];
        io.set(io.get() + 40_000_000);
        let (a, _) = t.update(t0 + Duration::from_secs(5), &two(), &written, &no_look);
        let first = a.iter().find(|i| i.name == "win.iso").unwrap();
        assert_eq!(first.bytes, 100_000_000 + 20_000_000, "the 40 MB is split between the two");
        // Without the manager running, or once the file grows, it is treated like a browser's.
        let mut t = Tracker::default();
        let (a, _) = t.update(t0, &[seen("x.zip", 1_000, true, Some("fdm.exe"))], &|_: &str| None, &no_look);
        assert_eq!(a[0].total, None);
        let mut t = Tracker::default();
        t.update(t0, &[seen("x.zip", 1_000, true, Some("fdm.exe"))], &written, &no_look);
        let (a, _) = t.update(t0 + Duration::from_secs(1), &[seen("x.zip", 5_000, true, Some("fdm.exe"))], &written, &no_look);
        assert_eq!((a[0].bytes, a[0].total), (5_000, None));
    }

    #[test]
    fn a_quiet_moment_does_not_end_a_download_but_a_long_one_does() {
        let mut t = Tracker::default();
        let t0 = Instant::now();
        let none = |_: &str| None;
        // It starts fresh; then the listing's time goes stale but its size still moves, then nothing moves.
        let (a, _) = t.update(t0, &[seen("a.zip", 1_000, true, None)], &none, &no_look);
        assert_eq!(a.len(), 1);
        let (a, _) = t.update(t0 + Duration::from_secs(5), &[seen("a.zip", 2_000, false, None)], &none, &no_look);
        assert_eq!(a.len(), 1, "a changed size is a sign of life");
        let (a, _) = t.update(t0 + Duration::from_secs(15), &[seen("a.zip", 2_000, false, None)], &none, &no_look);
        assert!(a.len() == 1 && a[0].paused, "ten quiet seconds are a pause, not the end");
        let (a, gone) = t.update(t0 + Duration::from_secs(30), &[seen("a.zip", 2_000, false, None)], &none, &no_look);
        assert!(a[0].paused && gone.is_empty(), "and it stays");
        let (a, gone) = t.update(t0 + Duration::from_secs(700), &[seen("a.zip", 2_000, false, None)], &none, &no_look);
        assert!(a.is_empty() && gone == ["a.zip"], "until it has been quiet very long");
        // A manager that is busy writing keeps its reserved file alive even if the file looks still.
        let mut t = Tracker::default();
        let io = std::cell::Cell::new(100u64);
        let written = |_: &str| Some(io.get());
        let file = || vec![seen("w.iso", 9_000, true, Some("fdm.exe"))];
        t.update(t0, &file(), &written, &no_look);
        for sec in 1..=6u64 {
            io.set(io.get() + 50);
            let quiet = vec![seen("w.iso", 9_000, false, Some("fdm.exe"))];
            let (a, _) = t.update(t0 + Duration::from_secs(sec * 10), &quiet, &written, &no_look);
            assert_eq!(a.len(), 1, "after {} s", sec * 10);
        }
    }

    #[test]
    fn the_writes_of_a_running_program_can_be_read() {
        // This test program writes to the console and files: its own count is there.
        let me = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        assert!(written_by(&me).is_some());
        assert_eq!(written_by("definitely-not-running.exe"), None);
    }

    /// Scans the real Downloads folder: `cargo test live_downloads -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_downloads() {
        let dir = downloads_folder().unwrap();
        println!("{dir:?}: {:?}", scan(&dir, SystemTime::now()));
        for s in scan(&dir, SystemTime::now()) {
            println!("{} io={:?} filled={:?}", s.name, s.manager.and_then(written_by), written_fraction(&s.path, s.bytes));
        }
        assert!(dir.is_dir());
    }

    /// Runs the real tracker over the real folders for a few seconds: `cargo test real_tracker -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_tracker() {
        refresh_auto_folders();
        println!("watched {:?}", watched());
        let mut t = new_tracker();
        for round in 0..6 {
            let seen: Vec<Seen> = watched().iter().flat_map(|d| scan(d, SystemTime::now())).collect();
            let (items, gone) = t.update(Instant::now(), &seen, &written_by, &|s: &Seen| written_fraction(&s.path, s.bytes));
            println!("round {round}: {} seen, items {:?}, gone {gone:?}", seen.len(), items.iter().map(|i| (i.name.clone(), i.paused, i.bytes)).collect::<Vec<_>>());
            std::thread::sleep(Duration::from_millis(1000));
        }
    }

    #[test]
    #[ignore]
    fn simulated_downloads() {
        let root = std::env::temp_dir().join("lumi-sim");
        let dl = root.join("dl");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&dl).unwrap();
        unsafe { std::env::set_var("APPDATA", &root) };
        toggle_folder(&dl);
        println!("watched {:?}", watched());
        let mut t = new_tracker();
        let (mut flow, mut live) = (crate::download_flow::Flow::new(Instant::now()), crate::live::Live::default());
        let grow = |name: &str, n: usize| {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dl.join(name)).unwrap();
            f.write_all(&vec![1u8; n]).unwrap();
        };
        for round in 0..14 {
            grow("Alpha.exe.crdownload", 4_000_000);
            if round < 8 {
                grow("Beta.mkv.part", 2_500_000);
            }
            if round >= 3 {
                grow("Gamma.bin", 3_000_000);
            }
            let seen: Vec<Seen> = watched().iter().flat_map(|d| scan(d, SystemTime::now())).collect();
            let (items, gone) = t.update(Instant::now(), &seen, &written_by, &|s: &Seen| written_fraction(&s.path, s.bytes));
            let mut items = items;
            items.sort_by_key(|i| (i.paused, std::cmp::Reverse(i.bytes)));
            flow.tick(&mut live, &items, Instant::now());
            let shown = match live.kind() {
                Some(crate::live::Kind::Download { name, count, paused, idle, .. }) if live.active(Instant::now()) => format!("chip: {name} count={count} paused={paused} idle={idle}"),
                _ if live.parked() => "button only".to_string(),
                _ => "plain notch".to_string(),
            };
            println!("round {round}: items {:?} gone {gone:?} => {shown}", items.iter().map(|i| (i.name.clone(), i.paused)).collect::<Vec<_>>());
            std::thread::sleep(Duration::from_millis(1000));
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_folder_list_ignores_blanks_and_repeats_and_is_saved_when_it_changes() {
        assert_eq!(parse_folders("\u{feff}D:/Dl\n\n  d:/dl \nE:/More\n"), [PathBuf::from("D:/Dl"), PathBuf::from("E:/More")]);
        let _guard = crate::appdata_lock();
        let root = std::env::temp_dir().join(format!("lumi-folders-{}", std::process::id()));
        let scratch = root.join("watched");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&scratch).unwrap();
        unsafe { std::env::set_var("APPDATA", &root) };
        if let Ok(mut e) = EXTRA.lock() {
            e.clear();
        }
        toggle_folder(&scratch);
        assert_eq!(extra_folders(), std::slice::from_ref(&scratch));
        // It is saved, comes back after a restart, and is watched besides Downloads.
        if let Ok(mut e) = EXTRA.lock() {
            e.clear();
        }
        load_folders();
        assert_eq!(extra_folders(), std::slice::from_ref(&scratch));
        assert!(watched().contains(&scratch) && watched().len() >= 2);
        std::fs::write(scratch.join("movie.mkv.fdmdownload"), b"x").unwrap();
        let seen: Vec<Seen> = watched().iter().flat_map(|d| scan(d, SystemTime::now())).collect();
        assert!(seen.iter().any(|s| s.name == "movie.mkv"), "a download in an added folder is found");
        // Choosing it again takes it off.
        toggle_folder(&scratch);
        assert!(extra_folders().is_empty());
        load_folders();
        assert!(extra_folders().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// One test, because it makes a scratch folder: the scan sees partial files only.
    #[test]
    fn the_scan_lists_partial_files_with_their_sizes() {
        let dir = std::env::temp_dir().join(format!("lumi-dl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("big.iso.crdownload"), vec![0u8; 2048]).unwrap();
        std::fs::write(dir.join("done.pdf"), b"x").unwrap();
        std::fs::write(dir.join("iso.fdmdownload"), b"x").unwrap();
        let mut found = scan(&dir, SystemTime::now());
        found.retain(|s| !s.generic);
        found.sort_by(|a, b| a.name.cmp(&b.name));
        let found: Vec<_> = found.into_iter().map(|s| (s.name, s.bytes, s.fresh, s.manager, s.path.file_name().map(|n| n.to_string_lossy().into_owned()))).collect();
        assert_eq!(
            found,
            [
                ("big.iso".to_string(), 2048, true, None, Some("big.iso.crdownload".to_string())),
                ("iso".to_string(), 1, true, Some("fdm.exe"), Some("iso.fdmdownload".to_string())),
            ]
        );
        // An hour later the file has not been written to for an hour: a leftover.
        let later = SystemTime::now() + Duration::from_secs(3600);
        assert!(scan(&dir, later).iter().all(|s| !s.fresh));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
