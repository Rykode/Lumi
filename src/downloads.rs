//! Downloads in progress, for the notch: the unfinished files in the Downloads folder are watched once
//! a second: from browsers (`.crdownload` from Chrome, Edge and Brave, `.part` from Firefox,
//! `.opdownload` from Opera) and from download managers (`.fdmdownload` from Free Download Manager,
//! `.!qB`, `.!ut`, `.td`, `.bc!`). Only file names and sizes are read, never the contents.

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
const PARTIAL: [&str; 10] = [".crdownload", ".part", ".download", ".opdownload", ".partial", ".fdmdownload", ".!qb", ".!ut", ".td", ".bc!"];
/// A partial file that has not been written to for this long is a leftover, not a download.
const STALE_AFTER: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    pub bytes: u64,
    /// Bytes per second, smoothed.
    pub speed: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    pub name: String,
    pub bytes: u64,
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

/// One partial file as seen on a scan: the name it is becoming, its size, and whether it was written to recently.
pub type Seen = (String, u64, bool);

/// Remembers what was seen, to work out speeds and to notice what has finished.
#[derive(Default)]
pub struct Tracker {
    known: HashMap<String, (u64, Instant, f64)>,
}

impl Tracker {
    /// Takes a scan: the downloads under way, and the names that were under way but are no longer.
    pub fn update(&mut self, now: Instant, scan: &[Seen]) -> (Vec<Item>, Vec<String>) {
        let mut active = Vec::new();
        let mut gone: Vec<String> = Vec::new();
        for (name, bytes, fresh) in scan {
            if !fresh {
                continue;
            }
            let speed = match self.known.get(name) {
                Some((last, at, speed)) => {
                    let dt = now.duration_since(*at).as_secs_f64().max(0.05);
                    let instant = bytes.saturating_sub(*last) as f64 / dt;
                    // Smoothed, so a burst or a stall does not make it jump.
                    speed * 0.6 + instant * 0.4
                }
                None => 0.0,
            };
            self.known.insert(name.clone(), (*bytes, now, speed));
            active.push(Item { name: name.clone(), bytes: *bytes, speed });
        }
        self.known.retain(|name, _| {
            let still = active.iter().any(|i| &i.name == name);
            if !still {
                gone.push(name.clone());
            }
            still
        });
        (active, gone)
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

fn folder() -> Option<PathBuf> {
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

/// The partial files in `dir`.
fn scan(dir: &std::path::Path, now: SystemTime) -> Vec<Seen> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let name = final_name(&e.file_name().to_string_lossy())?;
            let meta = e.metadata().ok().filter(|m| m.is_file())?;
            let fresh = meta.modified().ok().and_then(|t| now.duration_since(t).ok()).is_none_or(|age| age < STALE_AFTER);
            Some((name, meta.len(), fresh))
        })
        .collect()
}

/// Starts the watcher; it posts `WM_DOWNLOAD` to `hwnd` while something is downloading and when it ends.
pub fn start(hwnd: HWND) {
    let target = hwnd.0 as isize;
    std::thread::spawn(move || {
        let mut tracker = Tracker::default();
        let mut was_active = false;
        loop {
            std::thread::sleep(Duration::from_millis(1000));
            if !ENABLED.load(Ordering::Relaxed) {
                tracker = Tracker::default();
                was_active = false;
                continue;
            }
            let Some(dir) = folder() else {
                continue;
            };
            let (mut active, gone) = tracker.update(Instant::now(), &scan(&dir, SystemTime::now()));
            active.sort_by_key(|i| std::cmp::Reverse(i.bytes));
            let mut news = !active.is_empty() || was_active;
            for name in gone {
                // It finished if the real file is there now; otherwise it was cancelled.
                if let Ok(meta) = std::fs::metadata(dir.join(&name))
                    && meta.is_file()
                    && let Ok(mut f) = FINISHED.lock()
                {
                    f.push(Finished { name, bytes: meta.len() });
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

    #[test]
    fn the_tracker_finds_speed_and_what_has_finished() {
        let mut t = Tracker::default();
        let t0 = Instant::now();
        let file = |bytes, fresh| vec![("a.zip".to_string(), bytes, fresh)];
        let (a, gone) = t.update(t0, &file(1_000_000, true));
        assert_eq!((a.len(), a[0].speed, gone.len()), (1, 0.0, 0));
        let (a, _) = t.update(t0 + Duration::from_secs(1), &file(3_000_000, true));
        assert!(a[0].speed > 700_000.0 && a[0].speed < 2_000_000.0, "{}", a[0].speed);
        let (a, _) = t.update(t0 + Duration::from_secs(2), &file(5_000_000, true));
        assert!(a[0].speed > 1_100_000.0, "it settles towards 2 MB/s: {}", a[0].speed);
        // A stale leftover is not a download.
        let (a, gone) = t.update(t0 + Duration::from_secs(3), &file(5_000_000, false));
        assert!(a.is_empty());
        assert_eq!(gone, ["a.zip"], "and what stopped counts as gone");
        let (_, gone) = t.update(t0 + Duration::from_secs(4), &[]);
        assert!(gone.is_empty(), "gone is reported once");
    }

    /// Scans the real Downloads folder: `cargo test live_downloads -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_downloads() {
        let dir = folder().unwrap();
        println!("{dir:?}: {:?}", scan(&dir, SystemTime::now()));
        assert!(dir.is_dir());
    }

    /// One test, because it makes a scratch folder: the scan sees partial files only.
    #[test]
    fn the_scan_lists_partial_files_with_their_sizes() {
        let dir = std::env::temp_dir().join(format!("lumi-dl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("big.iso.crdownload"), vec![0u8; 2048]).unwrap();
        std::fs::write(dir.join("done.pdf"), b"x").unwrap();
        let found = scan(&dir, SystemTime::now());
        assert_eq!(found, [("big.iso".to_string(), 2048, true)]);
        // An hour later the file has not been written to for an hour: a leftover.
        let later = SystemTime::now() + Duration::from_secs(3600);
        assert!(scan(&dir, later).iter().all(|s| !s.2));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
