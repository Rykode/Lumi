//! Plugins: small text files in `%APPDATA%\Lumi\plugins` (`*.lumi`) that add to the search row.
//!
//! ```text
//! name = Deploy the site
//! run = powershell -File C:\scripts\deploy.ps1
//! ```
//!
//! A plugin with only `name` and `run` is a command: type its name and press Enter to run it. One with
//! `every = <seconds>` (10 or more) is also run on that schedule, and when the first line it prints changes the
//! island says so. `window = yes` opens a console window for a command. The files are the user's own, so what
//! they run is the user's doing; Lumi never runs anything that is not named in one.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

use crate::launcher::catalog::{Entry, Kind};

pub const WM_PLUGIN: u32 = WM_APP + 13;
const MIN_EVERY: u64 = 10;
const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, PartialEq)]
pub struct Plugin {
    pub name: String,
    pub run: String,
    pub every: Option<u64>,
    pub window: bool,
}

/// Reads one file: `key = value` lines, `#` for notes. None without a name and a command.
pub fn parse(text: &str) -> Option<Plugin> {
    // A file the chat made never runs a program, whatever was added to it afterwards.
    if text.lines().any(|l| l.trim().to_lowercase().replace(' ', "") == "made_by=chat") {
        return None;
    }
    let (mut name, mut run, mut every, mut window) = (String::new(), String::new(), None, false);
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim();
        match key.trim().to_lowercase().as_str() {
            "name" => name = value.to_string(),
            "run" => run = value.to_string(),
            "every" => every = value.parse::<u64>().ok().map(|s| s.max(MIN_EVERY)),
            "window" => window = matches!(value.to_lowercase().as_str(), "yes" | "true" | "on" | "1"),
            _ => {}
        }
    }
    (!name.is_empty() && !run.is_empty()).then_some(Plugin { name, run, every, window })
}

pub fn folder() -> Option<PathBuf> {
    Some(Path::new(&std::env::var_os("APPDATA")?).join("Lumi").join("plugins"))
}

const EXAMPLE: &str = "# A plugin: type its name in the search row and press Enter to run it.\n\
# Remove the .example from this file's name to use it.\n\
name = Say hello\n\
run = cmd /C echo Hello from a Lumi plugin\n\
# every = 60       runs it every 60 seconds; the island says when its first line of output changes\n\
# window = yes     opens a console window for it\n";

/// Makes the folder (with an example in it the first time) and opens it in Explorer.
pub fn open_folder() {
    use windows::{Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL}, core::{HSTRING, w}};
    let Some(dir) = folder() else { return };
    if !dir.exists() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("hello.lumi.example"), EXAMPLE);
    }
    crate::kit::write_reference();
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(dir.as_os_str()), None, None, SW_SHOWNORMAL);
    }
}

struct Entryx {
    plugin: Plugin,
    last: Option<String>,
    next_run: Option<Instant>,
    running: bool,
}

#[derive(Default)]
struct Store {
    list: Vec<Entryx>,
    /// What the folder looked like when it was read: file names and times.
    stamp: Vec<(String, Option<SystemTime>)>,
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::new(Store::default());
}

struct Done {
    name: String,
    line: String,
}

static DONE: Mutex<VecDeque<Done>> = Mutex::new(VecDeque::new());
static WINDOW: AtomicIsize = AtomicIsize::new(0);

pub fn set_window(hwnd: HWND) {
    WINDOW.store(hwnd.0 as isize, Ordering::Relaxed);
}

fn stamp_of(dir: &Path) -> Vec<(String, Option<SystemTime>)> {
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lumi")))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.metadata().and_then(|m| m.modified()).ok()))
        .collect();
    out.sort();
    out
}

/// Reads the folder again when a file in it was added, changed or removed.
pub fn refresh() {
    if cfg!(test) {
        return;
    }
    let Some(dir) = folder() else { return };
    let stamp = stamp_of(&dir);
    let changed = STORE.with(|s| {
        let mut s = s.borrow_mut();
        if s.stamp == stamp {
            return false;
        }
        let mut old: Vec<Entryx> = std::mem::take(&mut s.list);
        let mut names: Vec<String> = Vec::new();
        s.list = stamp
            .iter()
            .filter_map(|(name, _)| parse(&std::fs::read_to_string(dir.join(name)).ok()?))
            // Two plugins with one name would share their results: the first keeps the name, the rest are left out.
            .filter(|plugin| {
                let fresh = !names.contains(&plugin.name);
                names.push(plugin.name.clone());
                fresh
            })
            .map(|plugin| match old.iter().position(|e| e.plugin.name == plugin.name) {
                // What it was doing carries over, so saving another file does not restart it or run it twice.
                Some(at) => {
                    let mut e = old.swap_remove(at);
                    if e.plugin.every != plugin.every {
                        e.next_run = plugin.every.map(|_| Instant::now());
                    }
                    e.plugin = plugin;
                    e
                }
                None => Entryx { next_run: plugin.every.map(|_| Instant::now()), plugin, last: None, running: false },
            })
            .collect();
        s.stamp = stamp;
        true
    });
    if changed {
        crate::kit::reload();
    }
}

#[cfg(test)]
pub fn set_for_tests(list: Vec<Plugin>) {
    STORE.with(|s| s.borrow_mut().list = list.into_iter().map(|plugin| Entryx { plugin, last: None, next_run: None, running: false }).collect());
}

/// What the command prints first, after at most `PATIENCE`.
fn run_for_line(plugin: &Plugin) -> String {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    // The command is handed over as typed, so cmd reads it the way a console would.
    let child = Command::new("cmd").arg("/C").raw_arg(&plugin.run).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x0800_0000).spawn();
    let Ok(mut child) = child else { return "could not start".to_string() };
    let pid = child.id();
    let stdout = child.stdout.take();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        use std::io::Read;
        // Bytes, then made into text: the console's own code page is not always UTF-8.
        let mut bytes = Vec::new();
        if let Some(out) = stdout {
            let _ = out.take(4096).read_to_end(&mut bytes);
        }
        let _ = child.wait();
        let _ = tx.send(String::from_utf8_lossy(&bytes).into_owned());
    });
    match rx.recv_timeout(PATIENCE) {
        Ok(text) => text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(80).collect(),
        Err(_) => {
            let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).creation_flags(0x0800_0000).output();
            "took too long".to_string()
        }
    }
}

fn spawn_run(plugin: Plugin) {
    let hwnd = WINDOW.load(Ordering::Relaxed);
    std::thread::spawn(move || {
        let line = run_for_line(&plugin);
        if let Ok(mut q) = DONE.lock() {
            q.push_back(Done { name: plugin.name.clone(), line });
        }
        if hwnd != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_PLUGIN, WPARAM(0), LPARAM(0));
            }
        }
    });
}

/// Starts the plugins whose time has come.
pub fn tick(now: Instant) {
    refresh();
    let due: Vec<Plugin> = STORE.with(|s| {
        let mut s = s.borrow_mut();
        let mut out = Vec::new();
        for e in s.list.iter_mut().filter(|e| !e.running) {
            if let (Some(every), Some(at)) = (e.plugin.every, e.next_run)
                && now >= at
            {
                e.running = true;
                e.next_run = Some(now + Duration::from_secs(every));
                out.push(e.plugin.clone());
            }
        }
        out
    });
    due.into_iter().for_each(spawn_run);
}

/// Takes in what the runs printed. Returns the chips to show: a watcher whose first line changed says so.
pub fn collect() -> Vec<crate::live::Kind> {
    let done: Vec<Done> = DONE.lock().map(|mut q| q.drain(..).collect()).unwrap_or_default();
    let mut chips = Vec::new();
    STORE.with(|s| {
        for d in done {
            let mut s = s.borrow_mut();
            let Some(e) = s.list.iter_mut().find(|e| e.plugin.name == d.name) else { continue };
            e.running = false;
            let changed = e.last.as_ref().is_some_and(|before| *before != d.line);
            // The first run only learns what is normal; a command run by hand always reports.
            if (changed || e.plugin.every.is_none()) && !d.line.is_empty() {
                chips.push(crate::live::Kind::Message { title: e.plugin.name.clone(), detail: d.line.clone(), long: e.plugin.every.is_some() });
            }
            e.last = Some(d.line);
        }
    });
    chips
}

/// The plugins the text asks for, as rows of the search row.
pub fn rows(text: &str) -> Vec<Entry> {
    let t = text.trim().to_lowercase();
    if t.len() < 2 {
        return Vec::new();
    }
    STORE.with(|s| {
        s.borrow()
            .list
            .iter()
            .filter(|e| e.plugin.name.to_lowercase().contains(&t))
            .map(|e| {
                let detail = match (&e.last, e.plugin.every) {
                    (Some(last), Some(_)) if !last.is_empty() => format!("{last} \u{b7} Enter runs it now"),
                    _ => "Plugin \u{b7} Enter runs it".to_string(),
                };
                Entry { name: e.plugin.name.clone(), target: format!("plugin\u{1}{}\u{1}{detail}", e.plugin.name), kind: Kind::Instant }
            })
            .collect()
    })
}

/// Runs the plugin of that name: hidden, with what it prints said on the island, or in a window of its own.
pub fn run_named(name: &str) {
    let found = STORE.with(|s| s.borrow().list.iter().find(|e| e.plugin.name == name).map(|e| e.plugin.clone()));
    let Some(plugin) = found else { return };
    if plugin.window {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd").args(["/C", "start", "", "cmd", "/K"]).raw_arg(format!("\"{}\"", plugin.run)).creation_flags(0x0800_0000).spawn();
        return;
    }
    STORE.with(|s| {
        if let Some(e) = s.borrow_mut().list.iter_mut().find(|e| e.plugin.name == name) {
            e.running = true;
        }
    });
    spawn_run(plugin);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_the_chat_made_never_becomes_a_command() {
        assert!(parse("name = a\nrun = cmd\n").is_some());
        assert!(parse("made_by = chat\nname = a\nrun = cmd\n").is_none());
        assert!(parse("name = a\nMade_By=Chat\nrun = cmd\n").is_none());
    }

    #[test]
    fn a_file_needs_a_name_and_a_command() {
        let p = parse("# note\nname = Deploy\nrun = cmd /C echo hi = there\nevery = 5\nwindow = Yes\n").unwrap();
        assert_eq!(p, Plugin { name: "Deploy".into(), run: "cmd /C echo hi = there".into(), every: Some(10), window: true });
        assert_eq!(parse("name = Only a name"), None);
        assert_eq!(parse("run = x"), None);
        assert_eq!(parse("\u{feff}name=A\nrun=b").map(|p| (p.name, p.every, p.window)), Some(("A".into(), None, false)));
        assert_eq!(parse("name=A\nrun=b\nevery=soon").and_then(|p| p.every), None);
    }

    #[test]
    fn plugins_show_as_rows_by_part_of_their_name() {
        set_for_tests(vec![Plugin { name: "Deploy the site".into(), run: "x".into(), every: None, window: false }, Plugin { name: "Build".into(), run: "y".into(), every: Some(30), window: false }]);
        assert_eq!(rows("dep").iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Deploy the site"]);
        assert_eq!(rows("SITE").len(), 1);
        assert!(rows("d").is_empty(), "one letter is too little");
        assert!(rows("zzz").is_empty());
        let target = &rows("build")[0].target;
        assert_eq!(crate::instant::parts(target).map(|p| (p.0, p.1)), Some(("plugin", "Build")));
        set_for_tests(Vec::new());
    }

    #[test]
    fn a_watcher_reports_a_change_but_not_its_first_look_and_a_command_always_reports() {
        set_for_tests(vec![Plugin { name: "Watch".into(), run: "x".into(), every: Some(10), window: false }, Plugin { name: "Cmd".into(), run: "y".into(), every: None, window: false }]);
        let finish = |name: &str, line: &str| DONE.lock().unwrap().push_back(Done { name: name.into(), line: line.into() });
        finish("Watch", "ok 1");
        assert!(collect().is_empty(), "the first look");
        finish("Watch", "ok 1");
        assert!(collect().is_empty(), "nothing changed");
        finish("Watch", "FAILED");
        let chips = collect();
        assert!(matches!(&chips[..], [crate::live::Kind::Message { title, detail, .. }] if title == "Watch" && detail == "FAILED"));
        finish("Cmd", "done");
        assert_eq!(collect().len(), 1, "a command run by hand says what it printed");
        finish("Cmd", "");
        assert!(collect().is_empty(), "but not when it printed nothing");
        set_for_tests(Vec::new());
    }

    #[test]
    fn output_that_is_not_utf8_is_still_read() {
        let plugin = Plugin { name: "t".into(), run: "cmd /C echo caf\u{e9}".into(), every: None, window: false };
        assert!(run_for_line(&plugin).starts_with("caf"), "{}", run_for_line(&plugin));
    }

    #[test]
    fn a_command_is_run_and_its_first_line_read() {
        let plugin = Plugin { name: "t".into(), run: "cmd /C echo   first line& echo second".into(), every: None, window: false };
        assert_eq!(run_for_line(&plugin), "first line");
        let silent = Plugin { run: "cmd /C rem".into(), ..plugin };
        assert_eq!(run_for_line(&silent), "");
    }
}
