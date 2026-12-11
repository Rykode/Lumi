//! Looking for a newer Lumi on GitHub and fetching it. The newest published release of `REPO` is read from
//! the GitHub API; its `Lumi-Setup.exe` is the installer the update runs (see `setup.rs`).

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Networking::WinHttp::*,
        UI::WindowsAndMessaging::{PostMessageW, WM_APP},
    },
    core::{Error, HSTRING, PCWSTR, w},
};

use crate::json;

pub const WM_UPDATE: u32 = WM_APP + 9;
pub const REPO: &str = "Rykode/Lumi";
pub const ASSET: &str = "Lumi-Setup.exe";
/// The installer is a few MB; anything bigger than this is not it.
const MAX_BYTES: u64 = 200 * 1024 * 1024;

pub fn current() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// `1.2.3` or `v1.2.3` (anything after a `-` or `+` is ignored) as numbers to compare.
pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let core = text.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let mut next = || parts.next()?.parse::<u32>().ok();
    let version = (next()?, next()?, next()?);
    parts.next().is_none().then_some(version)
}

/// Whether `text` carries a pre-release part (`1.4.0-rc1`): it comes before the plain `1.4.0`.
fn is_pre_release(text: &str) -> bool {
    text.trim().split('+').next().is_some_and(|core| core.contains('-'))
}

pub fn is_newer(candidate: &str, than: &str) -> bool {
    match (parse_version(candidate), parse_version(than)) {
        (Some(a), Some(b)) if a != b => a > b,
        // The same numbers: the release is newer than its own pre-release, and nothing else is newer.
        (Some(_), Some(_)) => is_pre_release(than) && !is_pre_release(candidate),
        _ => false,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub size: u64,
    /// The hash GitHub states for the file, or the address of a `.sha256` file published beside it.
    pub sha256: Option<String>,
    pub sha_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Status {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Failed(String),
}

static STATE: Mutex<Status> = Mutex::new(Status::Idle);

pub fn status() -> Status {
    STATE.lock().map(|s| s.clone()).unwrap_or_default()
}

pub fn available() -> Option<Release> {
    match status() {
        Status::Available(release) => Some(release),
        _ => None,
    }
}

fn set(status: Status) {
    if let Ok(mut state) = STATE.lock() {
        *state = status;
    }
}

static WINDOW: AtomicIsize = AtomicIsize::new(0);

/// The island's window, which is told when a check has finished.
pub fn init(hwnd: HWND) {
    WINDOW.store(hwnd.0 as isize, Ordering::Relaxed);
}

/// Asks GitHub on a thread; `WM_UPDATE` is posted to the island's window when the answer is in.
pub fn start_check() {
    if matches!(status(), Status::Checking) {
        return;
    }
    set(Status::Checking);
    let target = WINDOW.load(Ordering::Relaxed);
    std::thread::spawn(move || {
        let result = check();
        set(match result {
            Ok(Some(release)) => Status::Available(release),
            Ok(None) => Status::UpToDate,
            Err(e) => Status::Failed(e),
        });
        unsafe {
            let _ = PostMessageW(Some(HWND(target as *mut c_void)), WM_UPDATE, WPARAM(0), LPARAM(0));
        }
    });
}

pub fn check() -> std::result::Result<Option<Release>, String> {
    match fetch(&format!("https://api.github.com/repos/{REPO}/releases/latest")) {
        // No release has been published yet.
        Err(Failure::Status(404)) => Ok(None),
        Err(e) => Err(e.to_string()),
        Ok(body) => parse_release(&String::from_utf8_lossy(&body), current()),
    }
}

/// The release described by GitHub's JSON, if it is newer than `now` and carries the installer.
pub fn parse_release(text: &str, now: &str) -> std::result::Result<Option<Release>, String> {
    let root = json::parse(text).ok_or("unreadable answer")?;
    let tag = root.get("tag_name").and_then(|t| t.str()).ok_or("no version in the answer")?;
    if parse_version(tag).is_none() {
        return Err(format!("odd version {tag}"));
    }
    if !is_newer(tag, now) {
        return Ok(None);
    }
    let assets = match root.get("assets") {
        Some(json::Json::Arr(list)) => list.as_slice(),
        _ => &[],
    };
    let named = |name: &str| assets.iter().find(|a| a.get("name").and_then(|n| n.str()).is_some_and(|n| n.eq_ignore_ascii_case(name)));
    let installer = named(ASSET).ok_or("the release has no installer")?;
    let url = installer.get("browser_download_url").and_then(|u| u.str()).ok_or("the installer has no address")?;
    let size = installer.get("size").and_then(|s| s.num()).unwrap_or(0.0) as u64;
    let sha256 = installer.get("digest").and_then(|d| d.str()).and_then(|d| d.strip_prefix("sha256:")).map(str::to_lowercase);
    let sha_url = named(&format!("{ASSET}.sha256")).and_then(|a| a.get("browser_download_url")).and_then(|u| u.str()).map(str::to_string);
    if sha256.is_none() && sha_url.is_none() {
        return Err("the release has no checksum".into());
    }
    Ok(Some(Release { version: tag.trim_start_matches(['v', 'V']).to_string(), url: url.to_string(), size, sha256, sha_url }))
}

/// The hash in a `.sha256` file: the first word, whatever follows it.
pub fn hash_from(text: &str) -> Option<String> {
    let word = text.split_whitespace().next()?.to_lowercase();
    (word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit())).then_some(word)
}

/// Runs the updater in a window of its own, from a copy of this program so the installed one can be replaced.
pub fn install_now() {
    // Only the installed copy updates itself: from another folder the update would install beside it and leave
    // the copy that is running as it was.
    if !crate::setup::running_from(&crate::setup::Target::real()) {
        return;
    }
    if available().is_some() {
        // A name of its own each time, so one still open from before cannot be in the way.
        crate::setup::run_from_temp(&format!("lumi-updater-{}.exe", std::process::id()), "--update");
    }
}

/// Removes what earlier updates left in the temp folder (what is still open stays).
pub fn tidy() {
    if let Ok(entries) = std::fs::read_dir(update_dir()) {
        for entry in entries.flatten() {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

pub fn update_dir() -> PathBuf {
    std::env::temp_dir().join("Lumi-Update")
}

/// Downloads the installer of `release` and checks it against the published hash. `progress` gets
/// (bytes so far, bytes in all); returning false from `go_on` stops it.
pub fn download(release: &Release, progress: &mut dyn FnMut(u64, u64), go_on: &dyn Fn() -> bool) -> std::result::Result<PathBuf, String> {
    use std::io::Write;
    let want = match (&release.sha256, &release.sha_url) {
        (Some(hash), _) => hash.clone(),
        (None, Some(url)) => {
            let body = fetch(url).map_err(|e| e.to_string())?;
            hash_from(&String::from_utf8_lossy(&body)).ok_or("the checksum file is unreadable")?
        }
        (None, None) => return Err("no checksum to check against".into()),
    };
    let dir = update_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("Lumi-Setup-{}.exe", release.version));
    let mut file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut got = 0u64;
    let mut write_error = None;
    let total = release.size;
    let result = stream(&release.url, &mut |chunk| {
        if !go_on() {
            return false;
        }
        if let Err(e) = file.write_all(chunk) {
            write_error = Some(e.to_string());
            return false;
        }
        got += chunk.len() as u64;
        progress(got, total.max(got));
        got <= MAX_BYTES
    });
    drop(file);
    if let Some(e) = write_error {
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    if let Err(e) = result {
        let _ = std::fs::remove_file(&path);
        return Err(e.to_string());
    }
    if !go_on() {
        let _ = std::fs::remove_file(&path);
        return Err("cancelled".into());
    }
    match crate::sha256::of_file(&path) {
        Ok(hash) if hash == want => Ok(path),
        _ => {
            let _ = std::fs::remove_file(&path);
            Err("the download does not match its checksum".into())
        }
    }
}

#[derive(Debug)]
enum Failure {
    Status(u32),
    Other(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Status(code) => write!(f, "HTTP {code}"),
            Failure::Other(text) => f.write_str(text),
        }
    }
}

impl From<Error> for Failure {
    fn from(e: Error) -> Self {
        Failure::Other(e.message())
    }
}

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

/// A small answer in full (the release's JSON, a checksum file).
fn fetch(url: &str) -> std::result::Result<Vec<u8>, Failure> {
    let mut body = Vec::new();
    stream(url, &mut |chunk| {
        body.extend_from_slice(chunk);
        body.len() < 1024 * 1024
    })?;
    Ok(body)
}

/// Reads `url` chunk by chunk into `sink`, which says whether to go on. Redirects are followed.
fn stream(url: &str, sink: &mut dyn FnMut(&[u8]) -> bool) -> std::result::Result<(), Failure> {
    let rest = url.strip_prefix("https://").ok_or_else(|| Failure::Other("only https addresses are used".into()))?;
    let (host, path) = rest.split_once('/').map_or((rest, "/".to_string()), |(h, p)| (h, format!("/{p}")));
    unsafe {
        let session = Handle(WinHttpOpen(w!("Lumi-updater"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
        if session.0.is_null() {
            return Err(Failure::Other("could not start".into()));
        }
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000)?;
        let host = HSTRING::from(host);
        let connection = Handle(WinHttpConnect(session.0, PCWSTR(host.as_ptr()), 443, 0));
        if connection.0.is_null() {
            return Err(Failure::Other("could not connect".into()));
        }
        let path = HSTRING::from(path);
        let request = Handle(WinHttpOpenRequest(connection.0, w!("GET"), PCWSTR(path.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE));
        if request.0.is_null() {
            return Err(Failure::Other("could not ask".into()));
        }
        let headers: Vec<u16> = "Accept: application/vnd.github+json\r\n".encode_utf16().collect();
        WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;

        let mut status = 0u32;
        let mut size = size_of::<u32>() as u32;
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut u32 as *mut c_void), &mut size, std::ptr::null_mut())?;
        if status != 200 {
            return Err(Failure::Status(status));
        }
        loop {
            let mut available = 0u32;
            WinHttpQueryDataAvailable(request.0, &mut available)?;
            if available == 0 {
                return Ok(());
            }
            let mut chunk = vec![0u8; available.min(64 * 1024) as usize];
            let mut read = 0u32;
            WinHttpReadData(request.0, chunk.as_mut_ptr() as *mut c_void, chunk.len() as u32, &mut read)?;
            if read == 0 {
                return Ok(());
            }
            if !sink(&chunk[..read as usize]) {
                return Err(Failure::Other("stopped".into()));
            }
        }
    }
}

/// Where the installer for this update is kept while it runs, so the installed exe can be replaced.
pub fn temp_copy_of_self(name: &str) -> std::io::Result<PathBuf> {
    let dir = update_dir();
    std::fs::create_dir_all(&dir)?;
    let target = dir.join(name);
    std::fs::copy(std::env::current_exe()?, &target)?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATEST: &str = r#"{"tag_name":"v1.2.0","draft":false,"body":"x","assets":[{"name":"Lumi-Setup.exe","size":4096,"browser_download_url":"https://github.com/Rykode/Lumi/releases/download/v1.2.0/Lumi-Setup.exe","digest":"sha256:ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef0123456789"},{"name":"Lumi-Setup.exe.sha256","size":90,"browser_download_url":"https://github.com/Rykode/Lumi/releases/download/v1.2.0/Lumi-Setup.exe.sha256"}]}"#;

    #[test]
    fn versions_compare_by_number_not_by_text() {
        assert_eq!(parse_version("v1.10.3"), Some((1, 10, 3)));
        assert_eq!(parse_version("1.0.0-rc1"), Some((1, 0, 0)));
        assert_eq!(parse_version("1.0"), None);
        assert_eq!(parse_version("1.0.0.1"), None);
        assert!(is_newer("v1.10.0", "1.9.9"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(is_newer("1.4.0", "1.4.0-rc1"), "the release comes after its pre-release");
        assert!(!is_newer("1.4.0-rc1", "1.4.0") && !is_newer("1.4.0-rc1", "1.4.0-rc1"));
        assert!(is_newer("1.4.1-rc1", "1.4.0"));
        assert!(!is_newer("0.9.0", "1.0.0"));
        assert!(!is_newer("junk", "1.0.0"));
    }

    #[test]
    fn a_newer_release_with_its_installer_is_offered() {
        let release = parse_release(LATEST, "1.1.0").unwrap().unwrap();
        assert_eq!(release.version, "1.2.0");
        assert_eq!(release.size, 4096);
        assert!(release.url.ends_with("/v1.2.0/Lumi-Setup.exe"));
        assert_eq!(release.sha256.as_deref(), Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789"));
        assert!(release.sha_url.is_some());
    }

    #[test]
    fn the_same_or_an_older_release_is_not() {
        assert_eq!(parse_release(LATEST, "1.2.0"), Ok(None));
        assert_eq!(parse_release(LATEST, "2.0.0"), Ok(None));
    }

    #[test]
    fn a_release_without_installer_or_checksum_is_an_error() {
        assert!(parse_release(r#"{"tag_name":"v2.0.0","assets":[]}"#, "1.0.0").is_err());
        let bare = r#"{"tag_name":"v2.0.0","assets":[{"name":"Lumi-Setup.exe","size":1,"browser_download_url":"https://x/y"}]}"#;
        assert_eq!(parse_release(bare, "1.0.0"), Err("the release has no checksum".into()));
        assert!(parse_release("not json", "1.0.0").is_err());
    }

    #[test]
    fn the_hash_is_the_first_word_of_a_checksum_file() {
        let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(hash_from(&format!("{hash}  Lumi-Setup.exe\n")).as_deref(), Some(hash));
        assert_eq!(hash_from(&format!("{}  x", hash.to_uppercase())).as_deref(), Some(hash));
        assert_eq!(hash_from("short x"), None);
    }

    /// Asks the real GitHub: `cargo test live_check -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_check() {
        println!("{:?}", check());
    }
}
