//! The phone link: a small web server inside Lumi, for the local network only, that a phone opens from a QR code.
//! The page shows the files and texts sent from the PC (the Phone page of the island), and sends files and text back.
//! Every request needs the pairing token that is in the QR code and kept in `%APPDATA%\Lumi\phone.txt`, so the
//! pairing survives restarts. Nothing received is ever run: files land in a folder of their own, texts in the
//! clipboard history.

use std::collections::VecDeque;
use std::io::{BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const WM_PHONE: u32 = WM_APP + 12;
/// The first port tried; the next ones are used when it is taken.
const FIRST_PORT: u16 = 47821;
/// The most one file may be, and the free space that must be left on the disk after it.
const MAX_FILE: u64 = 5 * 1024 * 1024 * 1024;
const KEEP_FREE: u64 = 1024 * 1024 * 1024;
const MAX_TEXT: usize = 100 * 1024;
const MAX_HEAD: usize = 16 * 1024;
const MAX_CONNECTIONS: usize = 8;

/// A file parked on the PC that the phone may fetch.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
}

/// Something that came from the phone.
#[derive(Clone, Debug, PartialEq)]
pub enum Received {
    File(PathBuf),
    Text(String),
}

#[derive(Default)]
struct Shared {
    token: String,
    offers: Vec<Offer>,
    texts: Vec<(u64, String)>,
    inbox: VecDeque<Received>,
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);
pub(crate) static RUNNING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static PORT: AtomicU64 = AtomicU64::new(0);
static LAST_SEEN: AtomicU64 = AtomicU64::new(0);
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static BUSY: AtomicUsize = AtomicUsize::new(0);
static NEXT_TEXT: AtomicU64 = AtomicU64::new(1);

fn shared<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    let mut guard = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Shared::default))
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

// ---- Settings kept on disk --------------------------------------------------------------------

fn dir() -> Option<PathBuf> {
    Some(Path::new(&std::env::var_os("APPDATA")?).join("Lumi"))
}

fn file() -> Option<PathBuf> {
    dir().map(|d| d.join("phone.txt"))
}

/// Where what the phone sends is put: gone at the first start after the PC was shut down or restarted.
pub fn inbox_dir() -> PathBuf {
    let root = if cfg!(test) { format!("Lumi-test-{}", std::process::id()) } else { "Lumi".to_string() };
    std::env::temp_dir().join(root).join("phone")
}

/// The token (made on the first use) and whether the link is switched on.
fn read_file() -> (Option<String>, bool) {
    let text = file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    let token = lines.next().map(str::trim).filter(|t| valid_token(t)).map(str::to_string);
    let on = lines.next().is_some_and(|l| l.trim() == "on");
    (token, on)
}

fn write_file(token: &str, on: bool) {
    if cfg!(test) {
        return;
    }
    if let Some(f) = file() {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, format!("{token}\n{}\n", if on { "on" } else { "off" }));
    }
}

fn valid_token(t: &str) -> bool {
    t.len() == 32 && t.chars().all(|c| c.is_ascii_hexdigit())
}

fn new_token() -> String {
    let g = windows::core::GUID::new().unwrap_or_default();
    format!("{:08x}{:04x}{:04x}{:016x}", g.data1, g.data2, g.data3, u64::from_be_bytes(g.data4))
}

/// The pairing token, made and kept the first time.
pub fn token() -> String {
    if let Some(t) = shared(|s| Some(s.token.clone()).filter(|t| !t.is_empty())) {
        return t;
    }
    let (saved, on) = read_file();
    let token = saved.unwrap_or_else(new_token);
    write_file(&token, on);
    shared(|s| s.token = token.clone());
    token
}

/// Forgets the pairing: the phone has to scan the code again.
pub fn new_pairing() {
    let token = new_token();
    write_file(&token, enabled());
    shared(|s| s.token = token);
}

/// Whether the link was left switched on.
pub fn enabled() -> bool {
    read_file().1
}

pub fn set_enabled(on: bool, window: HWND) {
    write_file(&token(), on);
    if on {
        start(window);
    } else {
        stop();
    }
}

// ---- What the PC offers and holds -------------------------------------------------------------

fn offer_of(p: &Path) -> Option<Offer> {
    let meta = std::fs::metadata(p).ok().filter(|m| m.is_file())?;
    Some(Offer { path: p.to_path_buf(), name: p.file_name()?.to_string_lossy().into_owned(), size: meta.len() })
}

/// Adds files the phone may fetch (folders are left out, and so is a file that is already offered).
pub fn add_outgoing(paths: &[PathBuf]) {
    shared(|s| {
        for offer in paths.iter().filter_map(|p| offer_of(p)) {
            if !s.offers.iter().any(|o| o.path == offer.path) {
                s.offers.insert(0, offer);
            }
        }
        s.offers.truncate(50);
    });
}

#[cfg(test)]
pub fn offer(paths: &[PathBuf]) {
    let list: Vec<Offer> = paths.iter().filter_map(|p| offer_of(p)).collect();
    shared(|s| s.offers = list);
}

/// Something the PC has for the phone.
#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    Text(String),
    File { path: PathBuf, size: u64 },
}

/// What the PC has for the phone: the texts, newest first, then the files.
pub fn outgoing() -> Vec<Out> {
    shared(|s| s.texts.iter().map(|(_, t)| Out::Text(t.clone())).chain(s.offers.iter().map(|o| Out::File { path: o.path.clone(), size: o.size })).collect())
}

/// Takes row `i` of `outgoing()` back from the phone.
pub fn remove_outgoing(i: usize) {
    shared(|s| {
        if i < s.texts.len() {
            s.texts.remove(i);
        } else if i - s.texts.len() < s.offers.len() {
            let at = i - s.texts.len();
            s.offers.remove(at);
        }
    });
}

/// Texts sent from the PC to the phone: the newest 20 stay on its page.
pub fn send_text(text: &str) {
    let text: String = text.chars().take(MAX_TEXT).collect();
    if text.trim().is_empty() {
        return;
    }
    shared(|s| {
        s.texts.insert(0, (NEXT_TEXT.fetch_add(1, Ordering::Relaxed), text));
        s.texts.truncate(20);
    });
}

/// What has come from the phone since the last look.
pub fn take_received() -> Vec<Received> {
    shared(|s| s.inbox.drain(..).collect())
}

// ---- What the phone sent, kept for the Phone page ----------------------------------------------

thread_local! {
    /// The files and texts that came from the phone, newest first; read from `index.txt` the first time.
    static KEPT: std::cell::RefCell<Option<Vec<Received>>> = const { std::cell::RefCell::new(None) };
    /// How far the page's list is scrolled, in rows.
    static SCROLL: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn index_path() -> PathBuf {
    inbox_dir().with_file_name("phone_index.txt")
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "").replace('\t', "\\t")
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

fn index_text(list: &[Received]) -> String {
    list.iter()
        .map(|r| match r {
            Received::File(p) => format!("F\t{}\n", escape(&p.display().to_string())),
            Received::Text(t) => format!("T\t{}\n", escape(t)),
        })
        .collect()
}

fn parse_index(text: &str) -> Vec<Received> {
    text.lines()
        .filter_map(|l| {
            let (kind, rest) = l.split_once('\t')?;
            match kind {
                "F" => Some(PathBuf::from(unescape(rest))).filter(|p| p.is_file()).map(Received::File),
                "T" => Some(Received::Text(unescape(rest))),
                _ => None,
            }
        })
        .collect()
}

fn with_kept<R>(f: impl FnOnce(&mut Vec<Received>) -> R) -> R {
    KEPT.with(|k| {
        let mut k = k.borrow_mut();
        let list = k.get_or_insert_with(|| std::fs::read_to_string(index_path()).map(|t| parse_index(&t)).unwrap_or_default());
        f(list)
    })
}

fn save_kept(list: &[Received]) {
    let _ = std::fs::create_dir_all(inbox_dir());
    crate::atomic::write(&index_path(), &index_text(list));
}

/// Keeps what came from the phone, to be listed on the Phone page.
pub fn keep(item: Received) {
    with_kept(|list| {
        list.insert(0, item);
        for dropped in list.drain(100.min(list.len())..) {
            if let Received::File(path) = dropped {
                let _ = std::fs::remove_file(path);
            }
        }
        save_kept(list);
    });
}

/// What the phone has sent, newest first.
pub fn kept() -> Vec<Received> {
    with_kept(|list| list.clone())
}

/// Forgets row `i`, and deletes its file.
pub fn remove_kept(i: usize) {
    with_kept(|list| {
        if i < list.len() {
            if let Received::File(path) = list.remove(i) {
                let _ = std::fs::remove_file(path);
            }
            save_kept(list);
        }
    });
}

/// Forgets everything the phone sent, and deletes the files.
pub fn clear_kept() {
    with_kept(|list| {
        for item in list.drain(..) {
            if let Received::File(path) = item {
                let _ = std::fs::remove_file(path);
            }
        }
        save_kept(list);
    });
    SCROLL.set(0);
}

/// The first row on show for a list of `count`, held inside it after rows have gone.
pub fn first_row(count: usize, shown: usize) -> usize {
    SCROLL.get().min(count.saturating_sub(shown))
}

/// Moves the list by `rows`, staying inside `count`. Whether it moved.
pub fn scroll_by(rows: i32, count: usize, shown: usize) -> bool {
    let top = count.saturating_sub(shown);
    let now = (SCROLL.get() as i32 + rows).clamp(0, top as i32) as usize;
    SCROLL.replace(now) != now
}

pub fn running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

pub fn port() -> u16 {
    PORT.load(Ordering::SeqCst) as u16
}

/// Seconds since the phone last asked for anything, if it ever has.
pub fn seen_ago() -> Option<u64> {
    match LAST_SEEN.load(Ordering::Relaxed) {
        0 => None,
        t => Some(now_secs().saturating_sub(t)),
    }
}

/// The address of this PC on the local network: the one the system would use to reach the internet.
pub fn lan_address() -> Option<Ipv4Addr> {
    let probe = UdpSocket::bind("0.0.0.0:0").ok()?;
    // Nothing is sent: a connected socket only picks the route and so the address.
    probe.connect("192.0.2.1:9").ok()?;
    match probe.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

/// What the QR code says, when the link is on and the PC has an address.
pub fn pairing_url() -> Option<String> {
    (running() && port() != 0).then(|| lan_address().map(|ip| format!("http://{ip}:{}/?t={}", port(), token())))?
}

fn notify() {
    let hwnd = WINDOW.load(Ordering::Relaxed);
    if hwnd != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_PHONE, WPARAM(0), LPARAM(0));
        }
    }
}

// ---- Clearing what was received once the PC has been restarted ---------------------------------

/// Empties the folder of received files if the PC was restarted or shut down since it was filled.
pub fn clear_after_restart() {
    if cfg!(test) {
        return;
    }
    let boot = now_secs().saturating_sub(unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } / 1000);
    let marker = dir().map(|d| d.join("phone_boot.txt"));
    let saved: Option<u64> = marker.as_ref().and_then(|m| std::fs::read_to_string(m).ok()).and_then(|t| t.trim().parse().ok());
    if saved.is_none_or(|s| s.abs_diff(boot) > 120) {
        let _ = std::fs::remove_dir_all(inbox_dir());
        let _ = std::fs::remove_file(index_path());
    }
    if let Some(m) = marker {
        if let Some(d) = m.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(m, boot.to_string());
    }
}

// ---- The server -------------------------------------------------------------------------------

/// Windows asks "allow this app on the network?" each time a program without a firewall rule starts listening.
/// Lumi adds the rule itself, once per location of the program, so that question does not come back.
#[cfg(not(test))]
mod firewall {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, Ordering};

    const NAME: &str = "Lumi phone link";
    const NO_WINDOW: u32 = 0x0800_0000;
    static ASKED: AtomicBool = AtomicBool::new(false);

    fn has_rule(exe: &str) -> bool {
        let out = Command::new("netsh").args(["advfirewall", "firewall", "show", "rule", &format!("name={NAME}"), "verbose"]).creation_flags(NO_WINDOW).output();
        out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains(&exe.to_lowercase()))
    }

    pub fn allow_this_program() {
        let Ok(exe) = std::env::current_exe() else { return };
        let exe = exe.display().to_string();
        // One question per run, whatever the answer.
        if has_rule(&exe) || ASKED.swap(true, Ordering::SeqCst) {
            return;
        }
        let steps = format!(
            "netsh advfirewall firewall delete rule name=\"{NAME}\" & netsh advfirewall firewall add rule name=\"{NAME}\" dir=in action=allow program=\"{exe}\" enable=yes profile=any protocol=TCP remoteip=localsubnet"
        );
        let script = format!("Start-Process cmd -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList '/c {}'", steps.replace('\'', "''"));
        let _ = Command::new("powershell").args(["-NoProfile", "-Command", &script]).creation_flags(NO_WINDOW).status();
    }
}

/// Starts the server on a thread of its own, if it is not running. `window` is told when something arrives.
pub fn start(window: HWND) {
    WINDOW.store(window.0 as isize, Ordering::Relaxed);
    if RUNNING.swap(true, Ordering::SeqCst) {
        // Switched off and on again before the server has stopped: it simply goes on.
        STOP.store(false, Ordering::SeqCst);
        return;
    }
    STOP.store(false, Ordering::SeqCst);
    let _ = token();
    #[cfg(not(test))]
    firewall::allow_this_program();
    let listener = (0..20).find_map(|k| TcpListener::bind(("0.0.0.0", FIRST_PORT + k)).ok());
    let Some(listener) = listener else {
        RUNNING.store(false, Ordering::SeqCst);
        return;
    };
    let _ = listener.set_nonblocking(true);
    PORT.store(u64::from(listener.local_addr().map_or(0, |a| a.port())), Ordering::SeqCst);
    std::thread::spawn(move || {
        while !STOP.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, peer)) => {
                    if BUSY.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                        BUSY.fetch_sub(1, Ordering::SeqCst);
                        continue;
                    }
                    std::thread::spawn(move || {
                        let _ = stream.set_nonblocking(false);
                        // A request that panics must not keep its place taken.
                        let _ = std::panic::catch_unwind(|| serve(stream, peer.ip()));
                        BUSY.fetch_sub(1, Ordering::SeqCst);
                    });
                }
                Err(_) => std::thread::sleep(Duration::from_millis(60)),
            }
        }
        RUNNING.store(false, Ordering::SeqCst);
        PORT.store(0, Ordering::SeqCst);
    });
}

pub fn stop() {
    STOP.store(true, Ordering::SeqCst);
}

/// Whether an address is on a private network or this PC: the only ones that are answered.
pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_loopback() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback() || (v6.segments()[0] & 0xfe00) == 0xfc00 || (v6.segments()[0] & 0xffc0) == 0xfe80,
    }
}

struct Head {
    method: String,
    path: String,
    query: Vec<(String, String)>,
    length: u64,
}

fn percent_decode(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                // Read as bytes: the two after the percent sign may be the start of a multi-byte character.
                let hex = |c: u8| (c as char).to_digit(16);
                match (hex(b[i + 1]), hex(b[i + 2])) {
                    (Some(hi), Some(lo)) => {
                        out.push((hi * 16 + lo) as u8);
                        i += 3;
                    }
                    _ => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_head(raw: &str) -> Option<Head> {
    let mut lines = raw.split("\r\n");
    let first = lines.next()?;
    let mut parts = first.split(' ');
    let (method, target) = (parts.next()?.to_string(), parts.next()?);
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let query = query.split('&').filter(|q| !q.is_empty()).map(|q| q.split_once('=').map_or((q.to_string(), String::new()), |(k, v)| (percent_decode(k), percent_decode(v)))).collect();
    let mut length = 0;
    for line in lines {
        if let Some((k, v)) = line.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            length = v.trim().parse().ok()?;
        }
    }
    Some(Head { method, path: path.to_string(), query, length })
}

/// A file name that is safe to create: no folders, no characters Windows refuses, no reserved names.
pub fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let mut clean: String = base.chars().filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c)).collect();
    clean = clean.trim().trim_end_matches('.').trim().to_string();
    let stem = clean.split('.').next().unwrap_or("").to_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit()));
    if clean.is_empty() || reserved {
        clean = format!("file-{}", now_secs());
    }
    clean.chars().take(120).collect()
}

fn same_token(given: &str, token: &str) -> bool {
    // Compared in full whatever the first difference, so the time taken tells nothing.
    given.len() == token.len() && given.bytes().zip(token.bytes()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8], extra: &str) -> std::io::Result<()> {
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n{extra}\r\n", body.len())?;
    stream.write_all(body)
}

fn json_escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn state_json() -> String {
    shared(|s| {
        let files: Vec<String> = s.offers.iter().map(|o| format!("{{\"id\":\"{}\",\"name\":\"{}\",\"size\":{}}}", offer_id(&o.path), json_escape(&o.name), o.size)).collect();
        let texts: Vec<String> = s.texts.iter().map(|(id, t)| format!("{{\"id\":{id},\"text\":\"{}\"}}", json_escape(t))).collect();
        format!("{{\"files\":[{}],\"texts\":[{}]}}", files.join(","), texts.join(","))
    })
}

fn offer_id(path: &Path) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut h);
    format!("{:x}", h.finish())
}

/// The request head as text with CRLF line ends. None when it is too long, too slow or cut off.
fn read_head(reader: &mut impl Read) -> Option<String> {
    let started = std::time::Instant::now();
    let mut bytes: Vec<u8> = Vec::new();
    let mut one = [0u8; 1];
    loop {
        if bytes.len() >= MAX_HEAD || started.elapsed() > Duration::from_secs(15) {
            return None;
        }
        if reader.read(&mut one).ok()? == 0 {
            return None;
        }
        if one[0] != b'\r' {
            bytes.push(one[0]);
        }
        if bytes.ends_with(b"\n\n") {
            break;
        }
    }
    Some(String::from_utf8_lossy(&bytes).replace('\n', "\r\n"))
}

fn serve(mut stream: TcpStream, peer: IpAddr) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(8)))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    if !is_private(peer) {
        return respond(&mut stream, "403 Forbidden", "text/plain", b"This address is not on the local network.", "");
    }
    let mut reader = BufReader::new(stream.try_clone()?);
    // The head, a byte at a time up to its blank line, within a size and a time that cannot be stretched.
    let Some(raw) = read_head(&mut reader) else {
        return Ok(());
    };
    let Some(head) = parse_head(raw.trim_end_matches("\r\n")) else {
        return respond(&mut stream, "400 Bad Request", "text/plain", b"Bad request", "");
    };
    if head.method == "GET" && head.path == "/" {
        return respond(&mut stream, "200 OK", "text/html; charset=utf-8", PAGE.as_bytes(), "");
    }
    let given = head.query.iter().find(|(k, _)| k == "t").map_or("", |(_, v)| v.as_str());
    if !same_token(given, &token()) {
        return respond(&mut stream, "401 Unauthorized", "application/json", b"{\"error\":\"unpaired\"}", "");
    }
    LAST_SEEN.store(now_secs(), Ordering::Relaxed);
    match (head.method.as_str(), head.path.as_str()) {
        ("GET", "/api/state") => respond(&mut stream, "200 OK", "application/json", state_json().as_bytes(), ""),
        ("GET", p) if p.starts_with("/api/file/") => {
            let id = &p["/api/file/".len()..];
            let found = shared(|s| s.offers.iter().find(|o| offer_id(&o.path) == id).cloned());
            let Some(offer) = found else {
                return respond(&mut stream, "404 Not Found", "text/plain", b"Gone", "");
            };
            let Ok(mut f) = std::fs::File::open(&offer.path) else {
                return respond(&mut stream, "404 Not Found", "text/plain", b"Gone", "");
            };
            let name = safe_name(&offer.name).replace('"', "");
            // The size now, not when it was parked: the file may have changed since.
            let size = f.metadata()?.len();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {size}\r\nContent-Disposition: attachment; filename=\"{name}\"\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n")?;
            std::io::copy(&mut Read::take(&mut f, size), &mut stream).map(|_| ())
        }
        ("POST", "/api/text") => {
            if head.length > MAX_TEXT as u64 {
                return respond(&mut stream, "413 Payload Too Large", "text/plain", b"Too long", "");
            }
            let mut body = vec![0u8; head.length as usize];
            reader.read_exact(&mut body)?;
            let text = String::from_utf8_lossy(&body).into_owned();
            if !text.trim().is_empty() {
                shared(|s| s.inbox.push_back(Received::Text(text)));
                notify();
            }
            respond(&mut stream, "200 OK", "application/json", b"{\"ok\":true}", "")
        }
        ("POST", "/api/upload") => {
            let name = safe_name(head.query.iter().find(|(k, _)| k == "name").map_or("", |(_, v)| v.as_str()));
            if head.length > MAX_FILE {
                return respond(&mut stream, "413 Payload Too Large", "text/plain", b"Larger than 5 GB", "");
            }
            let folder = inbox_dir();
            std::fs::create_dir_all(&folder)?;
            if free_space(&folder).is_some_and(|free| free < head.length.saturating_add(KEEP_FREE)) {
                return respond(&mut stream, "507 Insufficient Storage", "text/plain", b"Not enough free space on the PC", "");
            }
            let (mut out, target) = create_unique(&folder, &name)?;
            let copied = std::io::copy(&mut reader.by_ref().take(head.length), &mut out);
            drop(out);
            if copied.as_ref().map_or(true, |n| *n != head.length) {
                let _ = std::fs::remove_file(&target);
                return respond(&mut stream, "400 Bad Request", "text/plain", b"The upload was cut short", "");
            }
            shared(|s| s.inbox.push_back(Received::File(target)));
            notify();
            respond(&mut stream, "200 OK", "application/json", b"{\"ok\":true}", "")
        }
        _ => respond(&mut stream, "404 Not Found", "text/plain", b"Not found", ""),
    }
}

/// Creates the file for an upload, with a number added to the name if it is taken: two uploads of one name each
/// get a file of their own, because the creation fails when the file is already there.
fn create_unique(folder: &Path, name: &str) -> std::io::Result<(std::fs::File, PathBuf)> {
    for attempt in 0..10_000 {
        let path = if attempt == 0 { folder.join(name) } else { unique_name(folder, name, attempt + 1) };
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((file, path)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("no free name"))
}

fn unique_name(folder: &Path, name: &str, n: u32) -> PathBuf {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => folder.join(format!("{stem} ({n}).{ext}")),
        _ => folder.join(format!("{name} ({n})")),
    }
}

#[cfg(test)]
fn unique_path(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    (2..10_000).map(|n| folder.join(format!("{stem} ({n}){ext}"))).find(|p| !p.exists()).unwrap_or_else(|| folder.join(format!("{stem}-{}{ext}", now_secs())))
}

/// Free bytes on the disk `path` is on.
fn free_space(path: &Path) -> Option<u64> {
    use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::HSTRING};
    let mut free = 0u64;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(path.as_os_str()), Some(&mut free), None, None).ok()? };
    Some(free)
}

/// A small page for the phone: what the PC offers, and boxes to send files and text.
const PAGE: &str = r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Lumi</title><style>
:root{color-scheme:dark}body{margin:0;font:16px system-ui,sans-serif;background:#0b0b0d;color:#eee}
main{max-width:560px;margin:0 auto;padding:18px}h1{font-size:20px;margin:0 0 4px}p.sub{margin:0 0 18px;color:#999;font-size:14px}
section{background:#16161a;border-radius:14px;padding:14px;margin-bottom:14px}h2{font-size:13px;letter-spacing:.04em;text-transform:uppercase;color:#8a8a94;margin:0 0 10px}
.row{display:flex;align-items:center;gap:10px;padding:8px 0;border-top:1px solid #23232a}.row:first-of-type{border-top:0}
.row a,.row button{color:#9ec1ff}.row .n{flex:1;overflow-wrap:anywhere}.row .s{color:#888;font-size:13px}
button,.pick{background:#23232b;color:#eee;border:0;border-radius:10px;padding:10px 14px;font:inherit}
textarea{width:100%;box-sizing:border-box;background:#0f0f12;color:#eee;border:1px solid #2a2a33;border-radius:10px;padding:10px;font:inherit;min-height:80px}
.bar{height:6px;border-radius:3px;background:#23232b;margin-top:8px;overflow:hidden}.bar i{display:block;height:100%;width:0;background:#9ec1ff}
.empty{color:#777;font-size:14px}#msg{color:#f99;margin-bottom:10px}
</style></head><body><main><h1>Lumi</h1><p class="sub">Your PC and this phone, on the same Wi-Fi.</p><div id="msg"></div>
<section><h2>From your PC</h2><div id="files"></div><div id="texts"></div></section>
<section><h2>Send files to the PC</h2><label class="pick"><input id="pick" type="file" multiple hidden>Choose files</label><div id="up"></div></section>
<section><h2>Send text to the PC</h2><textarea id="t" placeholder="Type or paste here"></textarea><p><button id="send">Send</button></p></section>
</main><script>
const q=new URLSearchParams(location.search);let T=q.get('t');if(T)localStorage.setItem('lumi',T);else T=localStorage.getItem('lumi')||'';
if(q.has('t'))history.replaceState(null,'','/');
const $=id=>document.getElementById(id);const size=n=>n>1e9?(n/1e9).toFixed(1)+' GB':n>1e6?(n/1e6).toFixed(1)+' MB':Math.max(1,Math.round(n/1e3))+' KB';
const esc=s=>s.replace(/[&<>]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;'}[c]));
async function poll(){try{const r=await fetch('/api/state?t='+T);if(r.status==401){$('msg').textContent='Not paired: scan the code in Lumi again.';return}
$('msg').textContent='';const s=await r.json();
$('files').innerHTML=s.files.length?s.files.map(f=>`<div class="row"><span class="n">${esc(f.name)}</span><span class="s">${size(f.size)}</span><a href="/api/file/${f.id}?t=${T}" download>Get</a></div>`).join(''):'<div class="empty">Nothing parked on the PC. Drop files on Lumi\'s Files page.</div>';
$('texts').innerHTML=s.texts.map(x=>`<div class="row"><span class="n">${esc(x.text)}</span><button data-i="${x.id}">Copy</button></div>`).join('');
document.querySelectorAll('#texts button').forEach(b=>b.onclick=()=>{const t=s.texts.find(x=>x.id==b.dataset.i).text;(navigator.clipboard?navigator.clipboard.writeText(t):Promise.reject()).catch(()=>{const a=document.createElement('textarea');a.value=t;document.body.appendChild(a);a.select();document.execCommand('copy');a.remove()});b.textContent='Copied'})
}catch(e){$('msg').textContent='Cannot reach the PC.'}}
setInterval(poll,2000);poll();
$('send').onclick=async()=>{const v=$('t').value;if(!v.trim())return;const r=await fetch('/api/text?t='+T,{method:'POST',body:v});if(r.ok){$('t').value='';$('send').textContent='Sent';setTimeout(()=>$('send').textContent='Send',1200)}};
$('pick').onchange=e=>{for(const f of e.target.files){const d=document.createElement('div');d.className='row';d.innerHTML='<span class="n">'+esc(f.name)+'</span><span class="s">0%</span><div class="bar" style="flex-basis:100%"><i></i></div>';d.style.flexWrap='wrap';$('up').appendChild(d);
const x=new XMLHttpRequest();x.open('POST','/api/upload?t='+T+'&name='+encodeURIComponent(f.name));x.upload.onprogress=p=>{const c=Math.round(p.loaded/p.total*100);d.querySelector('.s').textContent=c+'%';d.querySelector('i').style.width=c+'%'};
x.onload=()=>d.querySelector('.s').textContent=x.status==200?'Sent':'Failed: '+x.responseText;x.onerror=()=>d.querySelector('.s').textContent='Failed';x.send(f)}e.target.value=''};
</script></body></html>"#;

#[cfg(test)]
mod tests {
    use super::*;

    /// A server on a port of its own for a test, with a known token.
    fn serve_on_loopback() -> u16 {
        shared(|s| s.token = "0123456789abcdef0123456789abcdef".to_string());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || {
                    let _ = serve(stream, IpAddr::V4(Ipv4Addr::LOCALHOST));
                });
            }
        });
        port
    }

    fn ask(port: u16, request: &[u8]) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.write_all(request).unwrap();
        // A client that is done sending says so, which is also how a cut-short upload looks.
        let _ = s.shutdown(std::net::Shutdown::Write);
        let mut out = Vec::new();
        let _ = s.read_to_end(&mut out);
        String::from_utf8_lossy(&out).into_owned()
    }

    const T: &str = "t=0123456789abcdef0123456789abcdef";

    #[test]
    fn only_private_addresses_are_answered() {
        for ok in ["192.168.1.5", "10.0.0.2", "172.16.4.4", "127.0.0.1", "169.254.3.3", "::1", "fd00::1", "fe80::2"] {
            assert!(is_private(ok.parse().unwrap()), "{ok}");
        }
        for no in ["8.8.8.8", "172.32.0.1", "203.0.113.9", "2001:db8::1"] {
            assert!(!is_private(no.parse().unwrap()), "{no}");
        }
    }

    #[test]
    fn names_from_the_phone_cannot_leave_the_folder_or_be_reserved() {
        assert_eq!(safe_name("holiday.jpg"), "holiday.jpg");
        assert_eq!(safe_name("..\\..\\Windows\\evil.exe"), "evil.exe");
        assert_eq!(safe_name("a/b/c.txt"), "c.txt");
        assert_eq!(safe_name("we<ir>d:na\"me?.txt"), "weirdname.txt");
        for bad in ["", "..", "CON", "nul.txt", "com1", "LPT9.log", "   ."] {
            assert!(safe_name(bad).starts_with("file-"), "{bad:?} -> {}", safe_name(bad));
        }
        assert_eq!(safe_name(&"x".repeat(300)).len(), 120);
    }

    #[test]
    fn the_head_is_read_with_its_query_and_length() {
        let h = parse_head("POST /api/upload?t=abc&name=my%20file%2B1.txt HTTP/1.1\r\nHost: x\r\nContent-Length: 42").unwrap();
        assert_eq!((h.method.as_str(), h.path.as_str(), h.length), ("POST", "/api/upload", 42));
        assert_eq!(h.query, [("t".to_string(), "abc".to_string()), ("name".to_string(), "my file+1.txt".to_string())]);
        assert!(parse_head("garbage").is_none() || parse_head("garbage").is_some_and(|h| h.path.is_empty()));
    }

    #[test]
    fn a_request_without_the_token_is_refused_and_with_it_gets_the_state() {
        let port = serve_on_loopback();
        assert!(ask(port, b"GET /api/state HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 401"));
        assert!(ask(port, b"GET /api/state?t=0123456789abcdef0123456789abcdee HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 401"), "one character off");
        let ok = ask(port, format!("GET /api/state?{T} HTTP/1.1\r\n\r\n").as_bytes());
        assert!(ok.starts_with("HTTP/1.1 200") && ok.contains("\"files\""), "{ok}");
        assert!(ask(port, b"GET / HTTP/1.1\r\n\r\n").contains("<title>Lumi</title>"), "the page itself needs no token");
        assert!(ask(port, format!("GET /nothing?{T} HTTP/1.1\r\n\r\n").as_bytes()).starts_with("HTTP/1.1 404"));
    }

    #[test]
    fn text_and_files_come_in_and_parked_files_go_out() {
        let _guard = crate::appdata_lock();
        let port = serve_on_loopback();
        let _ = std::fs::remove_dir_all(inbox_dir());
        let _ = take_received();
        let said = ask(port, format!("POST /api/text?{T} HTTP/1.1\r\nContent-Length: 5\r\n\r\nhello").as_bytes());
        assert!(said.starts_with("HTTP/1.1 200"), "{said}");
        let body = b"file body";
        let mut request = format!("POST /api/upload?{T}&name=..%5C..%5Cnote.txt HTTP/1.1\r\nContent-Length: {}\r\n\r\n", body.len()).into_bytes();
        request.extend_from_slice(body);
        assert!(ask(port, &request).starts_with("HTTP/1.1 200"));
        let got = take_received();
        assert_eq!(got[0], Received::Text("hello".into()));
        let Received::File(path) = &got[1] else { panic!("{got:?}") };
        assert_eq!(path.file_name().unwrap(), "note.txt", "the folders in the name were dropped");
        assert_eq!(std::fs::read(path).unwrap(), body);
        assert!(path.starts_with(inbox_dir()));
        // A short upload is not kept.
        let cut = format!("POST /api/upload?{T}&name=cut.bin HTTP/1.1\r\nContent-Length: 100\r\n\r\nonly a little");
        assert!(ask(port, cut.as_bytes()).starts_with("HTTP/1.1 400"));
        assert!(take_received().is_empty() && !inbox_dir().join("cut.bin").exists());
        // Too big a file is refused before a byte is read.
        let huge = format!("POST /api/upload?{T}&name=big.bin HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_FILE + 1);
        assert!(ask(port, huge.as_bytes()).starts_with("HTTP/1.1 413"));
        // A parked file is offered and can be fetched; one that is gone is a 404.
        offer(&[path.clone(), PathBuf::from("C:\\no\\such\\file.txt")]);
        let state = ask(port, format!("GET /api/state?{T} HTTP/1.1\r\n\r\n").as_bytes());
        assert!(state.contains("note.txt") && !state.contains("such"), "folders and missing files are not offered: {state}");
        let id = offer_id(path);
        let fetched = ask(port, format!("GET /api/file/{id}?{T} HTTP/1.1\r\n\r\n").as_bytes());
        assert!(fetched.starts_with("HTTP/1.1 200") && fetched.ends_with("file body") && fetched.contains("attachment; filename=\"note.txt\""));
        assert!(ask(port, format!("GET /api/file/zzzz?{T} HTTP/1.1\r\n\r\n").as_bytes()).starts_with("HTTP/1.1 404"));
        let _ = std::fs::remove_dir_all(inbox_dir().parent().unwrap());
        offer(&[]);
    }

    #[test]
    fn texts_for_the_phone_are_kept_newest_first_and_escaped() {
        shared(|s| s.texts.clear());
        send_text("first");
        send_text("say \"hi\"\nnow");
        send_text("   ");
        let json = state_json();
        assert!(json.find("say \\\"hi\\\"\\nnow").unwrap() < json.find("first").unwrap());
        assert!(crate::json::parse(&json).is_some(), "it is valid JSON: {json}");
        shared(|s| s.texts.clear());
    }

    #[test]
    fn the_kept_list_survives_the_index_and_drops_files_that_are_gone() {
        let file = std::env::temp_dir().join(format!("lumi_kept_{}.txt", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        let list = vec![Received::Text("a\tb\nc\\d".to_string()), Received::File(file.clone()), Received::File(file.with_extension("gone"))];
        let back = parse_index(&index_text(&list));
        assert_eq!(back, list[..2].to_vec());
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn an_upload_with_the_same_name_gets_a_number() {
        let dir = std::env::temp_dir().join(format!("lumi-phone-unique-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        assert_eq!(unique_path(&dir, "a.txt"), dir.join("a (2).txt"));
        assert_eq!(unique_path(&dir, "b.txt"), dir.join("b.txt"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_request_cannot_make_the_server_panic_or_hold_it_for_ever() {
        assert_eq!(percent_decode("%aé"), "%aé", "a percent sign before a multi-byte character is left alone");
        assert_eq!(percent_decode("%e4%b8%ad"), "\u{4e2d}");
        assert_eq!(percent_decode("100%"), "100%");
        let port = serve_on_loopback();
        assert!(ask(port, "GET /api/state?x=%aé HTTP/1.1\r\n\r\n".as_bytes()).starts_with("HTTP/1.1 401"));
        // A head with no end is dropped at the size limit, not read for ever.
        let long = format!("GET /{} HTTP/1.1", "a".repeat(MAX_HEAD * 2));
        assert_eq!(ask(port, long.as_bytes()), "");
        assert!(read_head(&mut "GET / HTTP/1.1\r\nHost: x\r\n\r\n".as_bytes()).is_some());
        assert!(read_head(&mut "GET / HTTP/1.1\r\n".as_bytes()).is_none(), "cut off");
    }

    #[test]
    fn two_uploads_of_one_name_get_two_files() {
        let dir = std::env::temp_dir().join(format!("lumi-phone-create-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (_a, first) = create_unique(&dir, "image.jpg").unwrap();
        let (_b, second) = create_unique(&dir, "image.jpg").unwrap();
        let (_c, third) = create_unique(&dir, "noext").unwrap();
        let (_d, fourth) = create_unique(&dir, "noext").unwrap();
        assert_eq!((first.file_name().unwrap(), second.file_name().unwrap()), ("image.jpg".as_ref(), "image (2).jpg".as_ref()));
        assert_eq!((third.file_name().unwrap(), fourth.file_name().unwrap()), ("noext".as_ref(), "noext (2)".as_ref()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_token_is_long_hex_and_compared_whole() {
        assert!(valid_token(&new_token()) && new_token() != new_token());
        assert!(same_token("abc", "abc") && !same_token("abc", "abd") && !same_token("abc", "abcd"));
        assert!(!valid_token("short") && !valid_token(&"g".repeat(32)));
    }
}
