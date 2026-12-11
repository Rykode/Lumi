//! Quick Claude chats: small conversations with Haiku, each one a real Claude Code session on this PC.
//! A message runs `claude -p --resume <id>` on a thread of its own with every tool, setting and MCP server
//! switched off (they cost tokens by the hundred thousand), and the reply comes back through a queue.
//! Chats are kept in `%APPDATA%\Lumi\chats`; one left alone for two hours without a pin is deleted, session
//! file included.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const WM_CHAT: u32 = WM_APP + 11;
pub const MODEL: &str = "claude-haiku-5-5";
/// How long an unpinned chat may sit untouched before it is deleted.
pub const IDLE: Duration = Duration::from_secs(2 * 3600);
/// How many chats there can be at once.
pub const MAX: usize = 5;
/// Messages kept per chat on disk and in memory.
const KEEP: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct Msg {
    pub user: bool,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chat {
    pub id: String,
    pub title: String,
    pub pinned: bool,
    /// Seconds since the Unix epoch of the last message.
    pub active: u64,
    /// Every token this chat has used, input and output.
    pub tokens: u64,
    pub cost: f64,
    pub msgs: Vec<Msg>,
    pub waiting: bool,
    /// What went wrong with the last message, until the next one.
    pub error: Option<String>,
    /// The folder its session runs in, kept so that changing the folder in Settings does not strand it.
    pub dir: String,
}

impl Chat {
    fn fresh() -> Chat {
        Chat { id: new_id(), title: "New chat".to_string(), pinned: false, active: now_secs(), tokens: 0, cost: 0.0, msgs: Vec::new(), waiting: false, error: None, dir: folder().display().to_string() }
    }

    /// The code in the newest answer, if there is some.
    pub fn code(&self) -> Option<String> {
        self.msgs.iter().rev().find(|m| !m.user).and_then(|m| last_code_block(&m.text))
    }

    /// The plugin in the newest answer, if there is one.
    pub fn plugin(&self) -> Option<String> {
        self.msgs.iter().rev().find(|m| !m.user).and_then(|m| crate::kit::plugin_in(&m.text))
    }

    /// Seconds before it deletes itself; none while it is pinned or waiting for a reply.
    pub fn countdown(&self, now: u64) -> Option<u64> {
        (!self.pinned && !self.waiting).then(|| (self.active + IDLE.as_secs()).saturating_sub(now))
    }
}

#[derive(Default)]
pub struct State {
    chats: Vec<Chat>,
    selected: usize,
    /// How many lines the message list is scrolled up from the newest.
    scroll: usize,
    loaded: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

struct Reply {
    id: String,
    result: Result<Answer, String>,
}

#[derive(Debug, PartialEq)]
pub struct Answer {
    pub text: String,
    pub tokens: u64,
    pub cost: f64,
}

static REPLIES: Mutex<VecDeque<Reply>> = Mutex::new(VecDeque::new());
/// The text of the answer being written, by chat id, as far as it has come.
static PARTIAL: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// What has come of the answer a chat is waiting for, if anything yet.
pub fn partial(id: &str) -> Option<String> {
    PARTIAL.lock().ok().and_then(|p| p.iter().find(|(i, _)| i == id).map(|(_, t)| t.clone())).filter(|t| !t.is_empty())
}

fn set_partial(id: &str, text: Option<&str>) {
    if let Ok(mut p) = PARTIAL.lock() {
        p.retain(|(i, _)| i != id);
        if let Some(text) = text {
            p.push((id.to_string(), text.to_string()));
        }
    }
}

/// Wakes the window, so the page draws what has come.
fn notify() {
    let hwnd = WINDOW.load(Ordering::Relaxed);
    if hwnd != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_CHAT, WPARAM(0), LPARAM(0));
        }
    }
}
static WINDOW: AtomicIsize = AtomicIsize::new(0);

pub fn set_window(hwnd: HWND) {
    WINDOW.store(hwnd.0 as isize, Ordering::Relaxed);
    load_height();
}

fn height_file() -> Option<PathBuf> {
    root().and_then(|r| r.parent().map(|p| p.join("chat_height.txt")))
}

/// Reads how tall the Chats page was left.
fn load_height() {
    if cfg!(test) {
        return;
    }
    if let Some(text) = height_file().and_then(|f| std::fs::read_to_string(f).ok())
        && let Ok(extra) = text.trim_start_matches('\u{feff}').trim().parse::<f32>()
    {
        crate::dashboard::set_chat_extra(extra);
    }
}

/// Keeps how tall the Chats page has been dragged.
pub fn save_height() {
    if cfg!(test) {
        return;
    }
    if let Some(file) = height_file() {
        let _ = std::fs::write(file, crate::dashboard::chat_extra().round().to_string());
    }
}

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn new_id() -> String {
    let g = windows::core::GUID::new().unwrap_or_default();
    format!("{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}", g.data1, g.data2, g.data3, g.data4[0], g.data4[1], g.data4[2], g.data4[3], g.data4[4], g.data4[5], g.data4[6], g.data4[7])
}

fn root() -> Option<PathBuf> {
    Some(Path::new(&std::env::var_os("APPDATA")?).join("Lumi").join("chats"))
}

/// The folder the chats run in: the one chosen in Settings, else a scratch folder of Lumi's, so the sessions
/// do not mix with the histories of the user's own projects.
pub fn folder() -> PathBuf {
    let chosen = root().and_then(|r| r.parent().map(|p| p.join("chat_folder.txt"))).and_then(|f| std::fs::read_to_string(f).ok());
    match chosen.map(|t| t.trim_start_matches('\u{feff}').trim().to_string()).filter(|t| !t.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => root().map_or_else(|| PathBuf::from("."), |r| r.join("scratch")),
    }
}

pub fn set_folder(path: &Path) {
    if cfg!(test) {
        return;
    }
    if let Some(file) = root().and_then(|r| r.parent().map(|p| p.join("chat_folder.txt"))) {
        let _ = std::fs::write(file, path.display().to_string());
    }
}

/// The last piece of code in a text: what lies between a pair of triple-backtick fences, without the language line.
pub fn last_code_block(text: &str) -> Option<String> {
    let fence = "```";
    let mut blocks = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find(fence) {
        let after = &rest[open + fence.len()..];
        // The language name, if there is one, is on the rest of the opening line.
        let body_start = after.find('\n').map_or(0, |n| n + 1);
        let Some(close) = after[body_start..].find(fence) else { break };
        blocks.push(after[body_start..body_start + close].trim_end_matches('\n').to_string());
        rest = &after[body_start + close + fence.len()..];
    }
    blocks.pop().filter(|b| !b.trim().is_empty())
}

thread_local! {
    static CODE_COPIED: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// Remembers that the code was just copied, so the button can say so for a moment.
pub fn note_code_copied() {
    CODE_COPIED.set(Some(std::time::Instant::now()));
}

pub fn code_just_copied() -> bool {
    CODE_COPIED.get().is_some_and(|t| t.elapsed() < Duration::from_millis(1800))
}

/// The code in the newest answer of the chat on show, for the Copy code button.
pub fn code_on_show() -> Option<String> {
    with(|s| s.selected().and_then(Chat::code))
}

/// Makes sure the chat on show is an empty one to type a question in: starts one unless the chat on show is empty
/// already (or there is no room, and then the chat on show stays).
pub fn fresh_for_asking() {
    let empty = with(|s| s.selected().is_some_and(|c| c.msgs.is_empty() && !c.waiting));
    if !empty {
        new_chat();
    }
}

/// What a copied text can be asked about: the words in the list, and the request sent with the text.
pub const PROMPTS: [(&str, &str); 6] = [
    ("Explain this", "Explain this in plain words."),
    ("Summarize", "Summarize this in a few lines."),
    ("Rewrite politely", "Rewrite this to sound polite and clear, keeping the meaning."),
    ("Fix spelling and grammar", "Fix the spelling and grammar of this and give me only the corrected text."),
    ("Translate to English", "Translate this to English."),
    ("Make it shorter", "Make this shorter without losing the point."),
];

/// How much of a text is sent along.
const ASK_MAX: usize = 6000;

/// Opens the list of requests at the pointer. The request picked, if any.
pub fn choose_prompt() -> Option<&'static str> {
    use crate::picker::{self, Item, Mark};
    let items = PROMPTS.iter().map(|(label, _)| Item::new(*label, Mark::None, true)).collect();
    picker::choose("Ask Claude about it", items).and_then(|at| PROMPTS.get(at).map(|p| p.1))
}

/// Sends `text` with a request about it in a chat of its own (the one on show when it is still empty). Whether
/// anything was sent.
pub fn ask_about(request: &str, text: &str) -> bool {
    let reusable = with(|s| s.selected().is_some_and(|c| c.msgs.is_empty() && !c.waiting));
    if !reusable && !new_chat() && with(|s| s.selected().is_none_or(|c| c.waiting)) {
        return false;
    }
    let body: String = text.chars().take(ASK_MAX).collect();
    send(&format!("{request}\n\n{body}"))
}

/// Sends a question in a chat of its own (the one on show when it is still empty). Whether anything was sent.
pub fn ask_fresh(question: &str) -> bool {
    let reusable = with(|s| s.selected().is_some_and(|c| c.msgs.is_empty() && !c.waiting));
    if !reusable && !new_chat() && with(|s| s.selected().is_none_or(|c| c.waiting)) {
        return false;
    }
    send(question)
}

/// Asks for the folder the chats run in and keeps the answer.
pub fn choose_folder(owner: HWND) {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
    use windows::Win32::UI::Shell::{FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
    unsafe {
        let Ok(dialog) = CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) else { return };
        let Ok(options) = dialog.GetOptions() else { return };
        if dialog.SetOptions(options | FOS_PICKFOLDERS).is_err() || dialog.Show(Some(owner)).is_err() {
            return;
        }
        let Ok(item) = dialog.GetResult() else { return };
        if let Ok(name) = item.GetDisplayName(SIGDN_FILESYSPATH) {
            if let Ok(path) = name.to_string() {
                set_folder(Path::new(&path));
            }
            CoTaskMemFree(Some(name.0 as *const _));
        }
    }
}

// ---- Saving -----------------------------------------------------------------------------------

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t").replace('\r', "")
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
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// The index file: one chat a line, `id TAB pinned TAB active TAB tokens TAB cost TAB folder TAB title`.
fn index_text(chats: &[Chat]) -> String {
    chats.iter().map(|c| format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\n", c.id, u8::from(c.pinned), c.active, c.tokens, c.cost, escape(&c.dir), escape(&c.title))).collect()
}

fn parse_index(text: &str) -> Vec<Chat> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| {
            let mut f = line.splitn(7, '\t');
            let id = f.next().filter(|id| is_id(id))?.to_string();
            let pinned = f.next()? == "1";
            let (active, tokens, cost) = (f.next()?.parse().ok()?, f.next()?.parse().ok()?, f.next()?.parse().ok()?);
            // An index from before the folder was kept has the title where the folder is now.
            let (a, b) = (f.next()?, f.next());
            let (dir, title) = match b {
                Some(title) => (unescape(a), unescape(title)),
                None => (String::new(), unescape(a)),
            };
            Some(Chat { id, title, pinned, active, tokens, cost, msgs: Vec::new(), waiting: false, error: None, dir })
        })
        .take(MAX)
        .collect()
}

/// A session id is only letters, digits and dashes: it names files, so nothing else is let through.
fn is_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn transcript_text(msgs: &[Msg]) -> String {
    let skip = msgs.len().saturating_sub(KEEP);
    msgs[skip..].iter().map(|m| format!("{}\t{}\n", if m.user { 'U' } else { 'A' }, escape(&m.text))).collect()
}

fn parse_transcript(text: &str) -> Vec<Msg> {
    text.lines()
        .filter_map(|line| {
            let (who, body) = line.split_once('\t')?;
            Some(Msg { user: who == "U", text: unescape(body) })
        })
        .collect()
}

fn save(state: &State) {
    if cfg!(test) {
        return;
    }
    let Some(dir) = root() else { return };
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("index.txt"), index_text(&state.chats));
    for chat in &state.chats {
        let _ = std::fs::write(dir.join(format!("{}.txt", chat.id)), transcript_text(&chat.msgs));
    }
}

fn load_into(state: &mut State) {
    if state.loaded {
        return;
    }
    state.loaded = true;
    if cfg!(test) {
        return;
    }
    let Some(dir) = root() else { return };
    state.chats = std::fs::read_to_string(dir.join("index.txt")).map(|t| parse_index(&t)).unwrap_or_default();
    for chat in &mut state.chats {
        chat.msgs = std::fs::read_to_string(dir.join(format!("{}.txt", chat.id))).map(|t| parse_transcript(&t)).unwrap_or_default();
    }
    state.selected = 0;
}

/// Removes the chat's saved transcript and the Claude Code session file it made.
fn forget(id: &str) {
    if cfg!(test) || !is_id(id) {
        return;
    }
    if let Some(dir) = root() {
        let _ = std::fs::remove_file(dir.join(format!("{id}.txt")));
    }
    let Some(projects) = std::env::var_os("USERPROFILE").map(|h| Path::new(&h).join(".claude").join("projects")) else {
        return;
    };
    // The folder is named after the working directory, so look in every one for this session's file.
    if let Ok(entries) = std::fs::read_dir(projects) {
        for entry in entries.flatten() {
            let _ = std::fs::remove_file(entry.path().join(format!("{id}.jsonl")));
        }
    }
}

// ---- The state, for the page ------------------------------------------------------------------

/// Runs `f` on the chats, loading them from disk the first time.
pub fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        load_into(&mut s);
        f(&mut s)
    })
}

impl State {
    pub fn chats(&self) -> &[Chat] {
        &self.chats
    }

    pub fn selected(&self) -> Option<&Chat> {
        self.chats.get(self.selected)
    }

    pub fn selected_index(&self) -> usize {
        self.selected
    }

    pub fn scroll(&self) -> usize {
        self.scroll
    }

    /// Keeps the scroll inside what there is to scroll.
    pub fn clamp_scroll(&mut self, max: usize) {
        self.scroll = self.scroll.min(max);
    }
}

pub fn count() -> usize {
    with(|s| s.chats.len())
}

pub fn select(i: usize) {
    with(|s| {
        if i < s.chats.len() {
            s.selected = i;
            s.scroll = 0;
        }
    });
}

/// Starts an empty chat and shows it. False when there are already `MAX`.
pub fn new_chat() -> bool {
    with(|s| {
        if s.chats.len() >= MAX {
            return false;
        }
        s.chats.push(Chat::fresh());
        s.selected = s.chats.len() - 1;
        s.scroll = 0;
        save(s);
        true
    })
}

pub fn toggle_pin() {
    with(|s| {
        let at = s.selected;
        if let Some(chat) = s.chats.get_mut(at) {
            chat.pinned = !chat.pinned;
            chat.active = now_secs();
        }
        save(s);
    });
}

pub fn delete_selected() {
    with(|s| {
        if s.selected < s.chats.len() {
            let gone = s.chats.remove(s.selected);
            forget(&gone.id);
        }
        s.selected = s.selected.min(s.chats.len().saturating_sub(1));
        s.scroll = 0;
        save(s);
    });
}

/// Moves the message list up (positive) or down by `lines`. Whether it moved.
pub fn scroll_by(lines: i32) -> bool {
    with(|s| {
        let at = s.scroll;
        s.scroll = (s.scroll as i32 + lines).max(0) as usize;
        s.scroll != at
    })
}

/// Deletes the unpinned chats left alone for `IDLE`. Whether any went.
pub fn expire(now: u64) -> bool {
    with(|s| {
        let before = s.chats.len();
        let selected_id = s.chats.get(s.selected).map(|c| c.id.clone());
        let (keep, gone): (Vec<Chat>, Vec<Chat>) = std::mem::take(&mut s.chats).into_iter().partition(|c| c.countdown(now) != Some(0));
        s.chats = keep;
        for chat in &gone {
            forget(&chat.id);
        }
        s.selected = selected_id.and_then(|id| s.chats.iter().position(|c| c.id == id)).unwrap_or(0).min(s.chats.len().saturating_sub(1));
        if s.chats.len() != before {
            save(s);
        }
        s.chats.len() != before
    })
}

/// "1:42:10" for a number of seconds.
pub fn clock_text(secs: u64) -> String {
    format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

/// "12.4k" or "830" for a token count.
pub fn tokens_text(tokens: u64) -> String {
    match tokens {
        0..=999 => tokens.to_string(),
        1000..=999_999 => format!("{:.1}k", tokens as f64 / 1000.0),
        _ => format!("{:.2}M", tokens as f64 / 1_000_000.0),
    }
}

// ---- Talking to Claude ------------------------------------------------------------------------

/// The arguments of one message: the first starts the session under its id, later ones resume it.
pub fn args(id: &str, first: bool) -> Vec<String> {
    let mut a: Vec<String> = ["-p", "--model", MODEL, "--output-format", "stream-json", "--include-partial-messages", "--verbose", "--tools", "", "--setting-sources", "", "--strict-mcp-config", "--disable-slash-commands"].iter().map(|s| (*s).to_string()).collect();
    a.push(if first { "--session-id" } else { "--resume" }.to_string());
    a.push(id.to_string());
    a
}

/// Reads what `claude -p --output-format json` printed.
pub fn parse_reply(stdout: &str) -> Result<Answer, String> {
    let json = crate::json::parse(stdout.trim()).ok_or_else(|| "Claude answered with something unreadable".to_string())?;
    let text = json.get("result").and_then(|r| r.str()).unwrap_or_default().trim().to_string();
    if json.get("is_error").is_some_and(|e| *e == crate::json::Json::Bool(true)) {
        return Err(if text.is_empty() { "Claude reported an error".to_string() } else { text });
    }
    let used = |key: &str| json.path(&format!("usage.{key}")).and_then(|n| n.num()).unwrap_or(0.0);
    let tokens = (used("input_tokens") + used("output_tokens") + used("cache_creation_input_tokens") + used("cache_read_input_tokens")) as u64;
    let cost = json.get("total_cost_usd").and_then(|n| n.num()).unwrap_or(0.0);
    Ok(Answer { text, tokens, cost })
}

/// One try at a message, then one more the other way when Claude says the session is not there (a first message
/// that failed before it made one, or a new chat folder) or already is.
fn ask(id: &str, first: bool, text: &str, dir: &str) -> Result<Answer, String> {
    match run(id, first, text, dir) {
        Err(why) if !first && why.to_lowercase().contains("no conversation found") => run(id, true, text, dir),
        Err(why) if first && why.to_lowercase().contains("already in use") => run(id, false, text, dir),
        other => other,
    }
}

/// The command that starts Claude Code: `claude.exe` where the PATH has it, else the `claude.cmd` an npm install
/// makes (which only `cmd` can run).
fn claude() -> std::process::Command {
    let found = |name: &str| std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(name)).find(|f| f.is_file()));
    if let Some(exe) = found("claude.exe") {
        return std::process::Command::new(exe);
    }
    match found("claude.cmd") {
        Some(cmd) => {
            let mut c = std::process::Command::new("cmd");
            c.arg("/C").arg(cmd);
            c
        }
        None => std::process::Command::new("claude"),
    }
}

/// How long one answer may take before it is given up.
const PATIENCE: Duration = Duration::from_secs(240);

fn run(id: &str, first: bool, text: &str, dir: &str) -> Result<Answer, String> {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let dir = if dir.is_empty() { folder() } else { PathBuf::from(dir) };
    let _ = std::fs::create_dir_all(&dir);
    let mut child = claude()
        .args(args(id, first))
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // No console window flashing up.
        .creation_flags(0x0800_0000)
        .spawn()
        .map_err(|_| "Claude Code was not found: is `claude` on the PATH?".to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        // The text goes in through stdin, so a message starting with a dash is not read as an option.
        let _ = stdin.write_all(text.as_bytes());
    }
    // The answer is read as it is written, on threads of their own, so a hung process can be given up on.
    let pid = child.id();
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    let (tx, rx) = std::sync::mpsc::channel();
    let chat = id.to_string();
    std::thread::spawn(move || {
        use std::io::{BufRead, BufReader};
        let mut result_line = None;
        let mut written = String::new();
        for line in BufReader::new(stdout.unwrap()).lines().map_while(Result::ok) {
            match stream_event(&line) {
                Event::Text(piece) => {
                    written.push_str(&piece);
                    set_partial(&chat, Some(&written));
                    notify();
                }
                Event::Result => result_line = Some(line),
                Event::Other => {}
            }
        }
        let said = stderr.map(|mut e| {
            let mut s = String::new();
            let _ = std::io::Read::read_to_string(&mut e, &mut s);
            s
        });
        let _ = tx.send((result_line, said.unwrap_or_default(), child.wait().map(|s| s.success()).unwrap_or(false)));
    });
    let outcome = rx.recv_timeout(PATIENCE);
    let (result_line, said, success) = match outcome {
        Ok(done) => done,
        Err(_) => {
            let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).creation_flags(0x0800_0000).output();
            // The reader may add a last piece as the process dies, so this is cleared after it has ended.
            std::thread::sleep(Duration::from_millis(300));
            set_partial(id, None);
            return Err("Claude took too long and was stopped".to_string());
        }
    };
    set_partial(id, None);
    match result_line.map(|l| parse_reply(&l)) {
        Some(Ok(answer)) => Ok(answer),
        // Claude's own words about what went wrong come in its last line, whatever the exit code was.
        Some(Err(why)) => Err(why),
        None if success => Err("Claude answered with nothing".to_string()),
        None => Err(said.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("Claude stopped with an error").to_string()),
    }
}

enum Event {
    /// A piece of the answer.
    Text(String),
    /// The last line, with the whole answer and what it cost.
    Result,
    Other,
}

/// What one line of `--output-format stream-json` is.
fn stream_event(line: &str) -> Event {
    let Some(json) = crate::json::parse(line.trim()) else { return Event::Other };
    if json.get("type").and_then(|t| t.str()) == Some("result") {
        return Event::Result;
    }
    match json.path("event.delta.text") {
        Some(text) if json.path("event.delta.type").and_then(|t| t.str()) == Some("text_delta") => Event::Text(text.str().unwrap_or_default().to_string()),
        _ => Event::Other,
    }
}

/// What is sent for a message: the text itself, or for `/plugin ...` the plugin reference first, then the request.
fn plugin_request(text: &str) -> String {
    let lower = text.to_lowercase();
    match lower.strip_prefix("/plugin") {
        Some(rest) if rest.is_empty() || rest.starts_with(char::is_whitespace) => {
            let request = text[7..].trim();
            // `/plugin` alone asks for ideas.
            let request = if request.is_empty() { "Suggest five plugins that would be useful to me, one line each, using only what Lumi offers. Do not suggest anything that Lumi already has (see Already in Lumi): think of new uses, like alerts, a custom dashboard of the values that matter to me, quick-action pages, or commands. Then ask which to build." } else { request };
            format!("{}\n---\nThe user's request: {}\n", crate::kit::context(), request)
        }
        _ => text.to_string(),
    }
}

#[cfg(test)]
pub fn plugin_request_for_tests(text: &str) -> String {
    plugin_request(text)
}

/// The plugin in the newest answer of the chat on show, if the answer has one.
pub fn plugin_on_show() -> Option<String> {
    with(|s| s.selected().and_then(Chat::plugin))
}

/// Sends a message in the selected chat and returns at once; the answer comes by `WM_CHAT`.
pub fn send(text: &str) -> bool {
    let text = text.trim().to_string();
    if text.is_empty() {
        return false;
    }
    // `/plugin what to make` sends the request with what plugins can use, so the assistant makes a plugin and
    // never anything else; what is shown in the chat is what was typed.
    let to_send = plugin_request(&text);

    with(|s| {
        let at = s.selected;
        let Some(chat) = s.chats.get_mut(at) else { return false };
        if chat.waiting {
            return false;
        }
        // The session exists once Claude has answered in it; until then the next message starts it.
        let first = !chat.msgs.iter().any(|m| !m.user);
        let titled = chat.msgs.is_empty();
        if titled {
            chat.title = text.chars().take(22).collect::<String>().trim().to_string();
        }
        chat.msgs.push(Msg { user: true, text: text.clone() });
        chat.waiting = true;
        chat.error = None;
        chat.active = now_secs();
        s.scroll = 0;
        let id = chat.id.clone();
        let dir = chat.dir.clone();
        save(s);
        std::thread::spawn(move || {
            // A test must never start Claude: that costs money.
            let result = if cfg!(test) { Err("tests do not start Claude".to_string()) } else { ask(&id, first, &to_send, &dir) };
            if let Ok(mut q) = REPLIES.lock() {
                q.push_back(Reply { id, result });
            }
            notify();
        });
        true
    })
}

/// Takes in the replies that have come. Whether anything changed.
pub fn apply_replies() -> bool {
    let mut any = false;
    while let Some(reply) = REPLIES.lock().ok().and_then(|mut q| q.pop_front()) {
        any = true;
        with(|s| {
            // The chat may have been deleted while it was waiting.
            let Some(chat) = s.chats.iter_mut().find(|c| c.id == reply.id) else {
                forget(&reply.id);
                return;
            };
            chat.waiting = false;
            chat.active = now_secs();
            match reply.result {
                Ok(answer) => {
                    chat.tokens += answer.tokens;
                    chat.cost = answer.cost;
                    chat.msgs.push(Msg { user: false, text: if answer.text.is_empty() { "(no answer)".to_string() } else { answer.text } });
                }
                Err(why) => chat.error = Some(why),
            }
            save(s);
        });
    }
    any
}

/// Fills the chats with samples, for the preview pictures.
#[cfg(test)]
pub fn fill_for_preview(chats: Vec<Chat>, selected: usize) {
    STATE.with(|s| *s.borrow_mut() = State { chats, selected, scroll: 0, loaded: true });
}

#[cfg(test)]
pub fn sample_chat(title: &str, pinned: bool, waiting: bool, msgs: &[(bool, &str)]) -> Chat {
    Chat { id: new_id(), title: title.into(), pinned, active: now_secs() - 1_800, tokens: 12_400, cost: 0.0172, msgs: msgs.iter().map(|(user, text)| Msg { user: *user, text: (*text).into() }).collect(), waiting, error: None, dir: String::new() }
}

#[cfg(test)]
pub fn reset_for_tests() {
    STATE.with(|s| *s.borrow_mut() = State { loaded: true, ..State::default() });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_request_carries_the_reference_and_the_assistant_still_has_no_tools() {
        let sent = plugin_request("/plugin a page with my cpu");
        assert!(sent.starts_with("# Making a Lumi plugin") && sent.ends_with("The user's request: a page with my cpu\n"));
        assert!(sent.contains("You have no tools"));
        assert_eq!(plugin_request("hello /plugin"), "hello /plugin");
        assert_eq!(plugin_request("/pluginx y"), "/pluginx y");
        // However it is asked, Claude gets no tools and none of the user's settings.
        let a = args("id", true);
        assert!(a.windows(2).any(|w| w == ["--tools", ""]) && a.windows(2).any(|w| w == ["--setting-sources", ""]));
        assert!(!a.iter().any(|x| x.contains("allowedTools") || x.contains("permission") || x.contains("add-dir") || x.contains("dangerously")));
    }

    #[test]
    fn a_chat_keeps_its_id_and_the_text_survives_the_files() {
        let chats = vec![
            Chat { id: new_id(), title: "What is\ta tab?".into(), pinned: true, active: 1_700_000_000, tokens: 1234, cost: 0.0041, msgs: Vec::new(), waiting: false, error: None, dir: String::new() },
            Chat { id: new_id(), title: "plain".into(), pinned: false, active: 5, tokens: 0, cost: 0.0, msgs: Vec::new(), waiting: false, error: None, dir: String::new() },
        ];
        assert!(chats[0].id != chats[1].id && is_id(&chats[0].id), "{}", chats[0].id);
        assert_eq!(parse_index(&index_text(&chats)), chats);
        assert_eq!(parse_index("abc\t1\t5\t7\t0.5\tOld title\n").first().map(|c| (c.title.clone(), c.dir.clone())), Some(("Old title".into(), String::new())), "an index from before the folder was kept still reads");
        let msgs = vec![Msg { user: true, text: "a\nb\\c\td".into() }, Msg { user: false, text: "x".into() }];
        assert_eq!(parse_transcript(&transcript_text(&msgs)), msgs);
        assert!(parse_index("../../evil\t1\t1\t1\t1\tt\nnonsense\n").is_empty(), "a name that is not an id is dropped");
    }

    #[test]
    fn only_an_unpinned_idle_chat_counts_down_and_it_ends_after_two_hours() {
        let mut c = Chat { id: "a".into(), title: String::new(), pinned: false, active: 1000, tokens: 0, cost: 0.0, msgs: Vec::new(), waiting: false, error: None, dir: String::new() };
        assert_eq!(c.countdown(1000), Some(7200));
        assert_eq!(c.countdown(1000 + 7000), Some(200));
        assert_eq!(c.countdown(1000 + 8000), Some(0));
        c.pinned = true;
        assert_eq!(c.countdown(1000 + 99_999), None);
        c.pinned = false;
        c.waiting = true;
        assert_eq!(c.countdown(1000 + 99_999), None, "never while it waits for an answer");
    }

    #[test]
    fn expiring_removes_only_what_is_due_and_keeps_the_selection() {
        reset_for_tests();
        for _ in 0..3 {
            assert!(new_chat());
        }
        with(|s| {
            s.chats[0].active = 0;
            s.chats[1].active = 0;
            s.chats[1].pinned = true;
            s.chats[2].active = 10_000;
            s.selected = 2;
        });
        assert!(expire(10_000 + 60));
        with(|s| {
            assert_eq!(s.chats.len(), 2, "the old unpinned one went");
            assert_eq!(s.selected().map(|c| c.active), Some(10_000), "the same chat is still selected");
        });
        assert!(!expire(10_000 + 60));
    }

    #[test]
    fn there_is_room_for_five_and_deleting_moves_the_selection() {
        reset_for_tests();
        for _ in 0..MAX {
            assert!(new_chat());
        }
        assert!(!new_chat());
        select(1);
        delete_selected();
        assert_eq!(count(), MAX - 1);
        select(MAX - 2);
        delete_selected();
        with(|s| assert_eq!(s.selected_index(), MAX - 3));
    }

    #[test]
    fn the_first_message_starts_the_session_and_later_ones_resume_it_with_everything_off() {
        let first = args("abc", true);
        assert!(first.windows(2).any(|w| w == ["--session-id", "abc"]));
        let later = args("abc", false);
        assert!(later.windows(2).any(|w| w == ["--resume", "abc"]));
        for a in [&first, &later] {
            assert!(a.windows(2).any(|w| w == ["--model", MODEL]));
            assert!(a.windows(2).any(|w| w == ["--tools", ""]) && a.windows(2).any(|w| w == ["--setting-sources", ""]));
            assert!(a.contains(&"--strict-mcp-config".to_string()) && a.contains(&"--disable-slash-commands".to_string()));
        }
    }

    #[test]
    fn a_reply_gives_text_tokens_and_cost_and_an_error_gives_its_message() {
        let ok = r#"{"type":"result","is_error":false,"result":" pong ","total_cost_usd":0.0004,"usage":{"input_tokens":10,"output_tokens":5,"cache_creation_input_tokens":100,"cache_read_input_tokens":20}}"#;
        assert_eq!(parse_reply(ok), Ok(Answer { text: "pong".into(), tokens: 135, cost: 0.0004 }));
        let bad = r#"{"is_error":true,"result":"Invalid API key"}"#;
        assert_eq!(parse_reply(bad), Err("Invalid API key".into()));
        assert!(parse_reply("not json").is_err());
    }

    #[test]
    fn a_stream_line_is_a_piece_of_the_answer_the_result_or_nothing() {
        let piece = r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"one, two"}}}"#;
        assert!(matches!(stream_event(piece), Event::Text(t) if t == "one, two"));
        assert!(matches!(stream_event(r#"{"type":"result","is_error":false,"result":"x","usage":{}}"#), Event::Result));
        assert!(matches!(stream_event(r#"{"type":"stream_event","event":{"type":"message_start"}}"#), Event::Other));
        assert!(matches!(stream_event("not json"), Event::Other));
        let thinking = r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"hm"}}}"#;
        assert!(matches!(stream_event(thinking), Event::Other), "only the text is shown");
    }

    #[test]
    fn asking_about_a_text_uses_the_empty_chat_on_show_or_starts_one() {
        reset_for_tests();
        assert!(ask_about("Explain this.", "some text"), "with no chat one is started");
        with(|s| {
            assert_eq!(s.chats().len(), 1);
            let chat = s.selected().unwrap();
            assert_eq!(chat.msgs.first().map(|m| m.text.as_str()), Some("Explain this.\n\nsome text"));
            assert!(chat.waiting);
        });
        // The chat on show now has a message in it, so the next question gets a chat of its own.
        let _ = apply_replies();
        assert!(!ask_about("Summarize this.", "more") || count() == 2);
        reset_for_tests();
    }

    #[test]
    fn the_quick_ask_key_gives_an_empty_chat_and_does_not_pile_them_up() {
        reset_for_tests();
        fresh_for_asking();
        fresh_for_asking();
        assert_eq!(count(), 1, "an empty chat is reused");
        assert!(send("hello"));
        fresh_for_asking();
        assert_eq!(count(), 2, "one that has a message is not");
        reset_for_tests();
    }

    #[test]
    fn the_last_fenced_block_of_an_answer_is_the_code_to_copy() {
        let answer = "Use this:\n```rust\nfn main() {}\n```\nor this:\n```\nlet x = 1;\nlet y = 2;\n```\nDone.";
        assert_eq!(last_code_block(answer).as_deref(), Some("let x = 1;\nlet y = 2;"));
        assert_eq!(last_code_block("```python\nprint(1)\n```").as_deref(), Some("print(1)"));
        assert_eq!(last_code_block("no code here"), None);
        assert_eq!(last_code_block("an open fence ```\nnever closed"), None);
        assert_eq!(last_code_block("```\n\n```"), None, "an empty block is nothing to copy");
    }

    #[test]
    fn counts_read_short() {
        assert_eq!((tokens_text(830), tokens_text(12_400), tokens_text(2_500_000)), ("830".into(), "12.4k".into(), "2.50M".into()));
        assert_eq!(clock_text(6130), "1:42:10");
    }

    /// Asks Haiku for real (about a thousandth of a cent): `cargo test live_chat -- --ignored`.
    #[test]
    #[ignore]
    fn live_chat() {
        let id = new_id();
        let first = ask(&id, true, "Reply with only the word pong.", "").expect("first");
        assert!(first.text.to_lowercase().contains("pong"), "{first:?}");
        let second = ask(&id, false, "What single word did I ask you to reply with?", "").expect("second");
        assert!(second.text.to_lowercase().contains("pong"), "it remembers: {second:?}");
        assert!(second.cost >= first.cost && second.tokens > 0);
        forget(&id);
    }
}
