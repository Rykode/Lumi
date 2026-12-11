//! Usage of the AI coding tools on this PC, read from the logs they keep: how many tokens the
//! last five hours, today and the last week used.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::json;

pub const HOUR_MS: i64 = 3_600_000;
pub const DAY_MS: i64 = 24 * HOUR_MS;
/// How far back the logs are read.
pub const HISTORY_DAYS: i64 = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Provider {
    ClaudeCode,
    OpenCode,
    Codex,
    Antigravity,
}

impl Provider {
    pub const ALL: [Provider; 4] = [Provider::ClaudeCode, Provider::OpenCode, Provider::Codex, Provider::Antigravity];

    /// The colour of the tool's brand: Claude's orange, OpenCode's near white, Codex's green, Google's blue.
    pub fn color(self) -> (f32, f32, f32) {
        match self {
            Provider::ClaudeCode => (0.851, 0.467, 0.341),
            Provider::OpenCode => (0.9, 0.9, 0.92),
            Provider::Codex => (0.063, 0.639, 0.498),
            Provider::Antigravity => (0.259, 0.522, 0.957),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Provider::ClaudeCode => "Claude Code",
            Provider::OpenCode => "OpenCode",
            Provider::Codex => "Codex",
            Provider::Antigravity => "Antigravity",
        }
    }
}

/// One answer from a model: when, and what it used.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Event {
    pub at_ms: i64,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// What the tool says it cost, when it says (0 otherwise).
    pub cost: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Totals {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub messages: u32,
    pub cost: f64,
}

impl Totals {
    fn add(&mut self, e: &Event) {
        self.input = self.input.saturating_add(e.input);
        self.output = self.output.saturating_add(e.output);
        self.cache_read = self.cache_read.saturating_add(e.cache_read);
        self.cache_write = self.cache_write.saturating_add(e.cache_write);
        self.cost += e.cost;
        self.messages += 1;
    }

    /// Tokens the model read fresh or wrote. Re-reading a cached prompt is far cheaper, so it is left out.
    pub fn tokens(&self) -> u64 {
        self.input + self.output + self.cache_write
    }
}

/// What one tool has used, ready to show.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Usage {
    pub last_5h: Totals,
    pub today: Totals,
    pub week: Totals,
    /// Tokens per day for the last seven days, today last.
    pub days: [u64; 7],
    pub last_at_ms: Option<i64>,
}

impl Usage {
    /// Whether the tool answered in the last five minutes.
    pub fn active(&self, now_ms: i64) -> bool {
        self.last_at_ms.is_some_and(|t| now_ms - t < 5 * 60_000)
    }
}

/// Adds the events up. `local_offset_ms` turns UTC into the PC's local time, so "today" starts at
/// local midnight.
pub fn summarize(events: &[Event], now_ms: i64, local_offset_ms: i64) -> Usage {
    let today_start = (now_ms + local_offset_ms).div_euclid(DAY_MS) * DAY_MS - local_offset_ms;
    let mut u = Usage::default();
    for e in events {
        if e.at_ms > now_ms {
            continue;
        }
        // How many local days back: 0 is today.
        let back = if e.at_ms >= today_start { 0 } else { (today_start - e.at_ms + DAY_MS - 1) / DAY_MS };
        if e.at_ms >= today_start {
            u.today.add(e);
        }
        if now_ms - e.at_ms < 5 * HOUR_MS {
            u.last_5h.add(e);
        }
        if back < 7 {
            let day = &mut u.days[6 - back as usize];
            *day = day.saturating_add(e.input.saturating_add(e.output).saturating_add(e.cache_write));
            u.week.add(e);
        }
        u.last_at_ms = Some(u.last_at_ms.map_or(e.at_ms, |t| t.max(e.at_ms)));
    }
    u
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// "2026-12-09T05:12:33.123Z" as milliseconds since 1970 (UTC). Offsets other than Z are applied.
pub fn parse_iso(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b' ') || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| text.get(r)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, s) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?, n(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let mut ms = 0;
    let mut i = 19;
    if b.get(i) == Some(&b'.') {
        let digits: String = text[i + 1..].chars().take_while(char::is_ascii_digit).collect();
        ms = format!("{digits:0<3}")[..3].parse().ok()?;
        i += 1 + digits.len();
    }
    let offset = match b.get(i) {
        Some(b'+') | Some(b'-') => {
            let sign = if b[i] == b'+' { 1 } else { -1 };
            let (oh, om) = (text.get(i + 1..i + 3)?.parse::<i64>().ok()?, text.get(i + 4..i + 6).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0));
            sign * (oh * 60 + om) * 60_000
        }
        _ => 0,
    };
    Some(((days_from_civil(y, mo, d) * 24 + h) * 60 + mi) * 60_000 + s * 1000 + ms - offset)
}

struct FileState {
    offset: u64,
    events: Vec<Event>,
    seen: HashSet<String>,
}

/// Reads a tool's session logs (`*.jsonl` under a folder), only what was added since the last
/// time, and only files touched within the history window. `parse` turns one log line into the
/// usage it holds and a key that is the same for repeats of the same answer.
pub struct LogScanner {
    files: HashMap<PathBuf, FileState>,
    parse: fn(&str) -> Option<(String, Event)>,
}

pub fn claude_root() -> Option<PathBuf> {
    let base = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| std::env::var_os("USERPROFILE").map(|h| Path::new(&h).join(".claude")))?;
    Some(base.join("projects"))
}

fn jsonl_files(dir: &Path, depth: u32, out: &mut Vec<(PathBuf, u64, std::time::SystemTime)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() && depth < 4 {
            jsonl_files(&path, depth + 1, out);
        } else if meta.is_file() && path.extension().is_some_and(|e| e == "jsonl") {
            out.push((path, meta.len(), meta.modified().unwrap_or(std::time::UNIX_EPOCH)));
        }
    }
}

/// The usage in one log line, if it is an assistant answer that carries some.
fn claude_event(line: &str) -> Option<(String, Event)> {
    if !line.contains("\"usage\"") || !line.contains("\"assistant\"") {
        return None;
    }
    let j = json::parse(line)?;
    let at_ms = parse_iso(j.get("timestamp")?.str()?)?;
    let message = j.get("message")?;
    let usage = message.get("usage")?;
    let n = |k: &str| usage.get(k).and_then(json::Json::num).unwrap_or(0.0).max(0.0) as u64;
    let e = Event { at_ms, input: n("input_tokens"), output: n("output_tokens"), cache_read: n("cache_read_input_tokens"), cache_write: n("cache_creation_input_tokens"), cost: 0.0 };
    // A streamed answer is logged once per content block with the same id; count it once.
    let id = message.get("id").and_then(json::Json::str).unwrap_or_default().to_string();
    Some((id, e))
}

/// Codex's session logs: a `token_count` event after each answer, with that answer's usage.
fn codex_event(line: &str) -> Option<(String, Event)> {
    if !line.contains("token_count") {
        return None;
    }
    let j = json::parse(line)?;
    let at_ms = parse_iso(j.get("timestamp")?.str()?)?;
    let payload = j.get("payload")?;
    if payload.get("type")?.str()? != "token_count" {
        return None;
    }
    let info = payload.get("info")?;
    let last = info.get("last_token_usage")?;
    let n = |k: &str| last.get(k).and_then(json::Json::num).unwrap_or(0.0).max(0.0) as u64;
    let cached = n("cached_input_tokens");
    let e = Event { at_ms, input: n("input_tokens").saturating_sub(cached), output: n("output_tokens"), cache_read: cached, cache_write: 0, cost: 0.0 };
    let total = info.path("total_token_usage.total_tokens").and_then(json::Json::num).unwrap_or(0.0);
    Some((format!("{at_ms}:{total}"), e))
}

pub fn codex_root() -> Option<PathBuf> {
    let home = std::env::var_os("CODEX_HOME").map(PathBuf::from).or_else(|| std::env::var_os("USERPROFILE").map(|h| Path::new(&h).join(".codex")))?;
    Some(home.join("sessions"))
}

pub fn opencode_db() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("USERPROFILE").map(|h| Path::new(&h).join(".local").join("share")))?;
    Some(data.join("opencode").join("opencode.db"))
}

/// OpenCode keeps every message in a SQLite database; the assistant's carry the tokens and cost.
pub fn opencode_events(db: &Path, since_ms: i64) -> Result<Vec<Event>, String> {
    let db = crate::sqlite::Db::open_read(&db.to_string_lossy())?;
    let mut events = Vec::new();
    let sql = "SELECT time_created, ifnull(json_extract(data,'$.tokens.input'),0), ifnull(json_extract(data,'$.tokens.output'),0) + ifnull(json_extract(data,'$.tokens.reasoning'),0), ifnull(json_extract(data,'$.tokens.cache.read'),0), ifnull(json_extract(data,'$.tokens.cache.write'),0), ifnull(json_extract(data,'$.cost'),0.0) FROM session_message WHERE type = 'assistant' AND time_created >= ?1";
    db.query(sql, since_ms, 5, 1, |i, d| {
        let n = |v: i64| v.max(0) as u64;
        events.push(Event { at_ms: i[0], input: n(i[1]), output: n(i[2]), cache_read: n(i[3]), cache_write: n(i[4]), cost: d[0] });
    })?;
    Ok(events)
}

impl LogScanner {
    pub fn claude() -> Self {
        Self { files: HashMap::new(), parse: claude_event }
    }

    pub fn codex() -> Self {
        Self { files: HashMap::new(), parse: codex_event }
    }

    /// The events since `since_ms` in every log under `root`.
    pub fn scan(&mut self, root: &Path, since_ms: i64) -> Vec<Event> {
        let mut found = Vec::new();
        jsonl_files(root, 0, &mut found);
        let cutoff = std::time::UNIX_EPOCH + std::time::Duration::from_millis(since_ms.max(0) as u64);
        let live: HashSet<PathBuf> = found.iter().filter(|(_, _, m)| *m >= cutoff).map(|(p, _, _)| p.clone()).collect();
        self.files.retain(|p, _| live.contains(p));
        for (path, _, _) in found.into_iter().filter(|(p, _, _)| live.contains(p)) {
            let state = self.files.entry(path.clone()).or_insert_with(|| FileState { offset: 0, events: Vec::new(), seen: HashSet::new() });
            let Ok(mut file) = File::open(&path) else {
                continue;
            };
            // The size from the open handle: a directory listing lags behind a file that is being written.
            let len = file.metadata().map_or(0, |m| m.len());
            if len < state.offset {
                *state = FileState { offset: 0, events: Vec::new(), seen: HashSet::new() };
            }
            if len == state.offset || file.seek(SeekFrom::Start(state.offset)).is_err() {
                continue;
            }
            let mut reader = BufReader::with_capacity(1 << 20, file);
            let mut buf = Vec::new();
            loop {
                buf.clear();
                let Ok(n) = reader.read_until(b'\n', &mut buf) else {
                    break;
                };
                // A last line without its newline is still being written: leave it for next time.
                if n == 0 || buf.last() != Some(&b'\n') {
                    break;
                }
                state.offset += n as u64;
                if let Some((id, e)) = std::str::from_utf8(&buf).ok().and_then(self.parse)
                    && e.at_ms >= since_ms
                    && (id.is_empty() || state.seen.insert(id))
                {
                    state.events.push(e);
                }
            }
            state.events.retain(|e| e.at_ms >= since_ms);
        }
        self.files.values().flat_map(|s| s.events.iter().copied()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_796_000_000_000; // 2026-11-30T..Z, a point to build the tests around

    fn e(ago_ms: i64, input: u64, output: u64) -> Event {
        Event { at_ms: NOW - ago_ms, input, output, ..Default::default() }
    }

    #[test]
    fn the_tool_written_to_last_is_the_one_working_and_only_while_it_counts() {
        use std::time::{Duration as D, UNIX_EPOCH};
        let now = UNIX_EPOCH + D::from_secs(1_000_000);
        let seen = |ago: u64, counts: u64| Some(Seen { at: now - D::from_secs(ago), counts_for: D::from_secs(counts) });
        let all = bit(Provider::ClaudeCode) | bit(Provider::OpenCode) | bit(Provider::Codex) | bit(Provider::Antigravity);
        assert_eq!(pick_working(&[seen(3, 8), seen(1, 8), None, None], all, now), Some(Provider::OpenCode), "the newest wins");
        assert_eq!(pick_working(&[seen(40, 8), None, None, None], all, now), None, "an unclear log counts for a few seconds");
        assert_eq!(pick_working(&[seen(40, 120), None, None, None], all, now), Some(Provider::ClaudeCode), "a turn in progress counts for longer");
        assert_eq!(pick_working(&[seen(3, 8), seen(1, 8), None, None], bit(Provider::ClaudeCode), now), Some(Provider::ClaudeCode), "a tool that is not read does not count");
        assert_eq!(pick_working(&[Some(Seen { at: now + D::from_secs(5), counts_for: D::from_secs(8) }), None, None, None], all, now), None, "a clock that ran back is not activity");
    }

    #[test]
    fn a_claude_log_says_whether_the_turn_is_over() {
        let done = r#"{"type":"assistant","message":{"role":"assistant","stop_reason":"end_turn","content":[]}}"#;
        let tool = r#"{"type":"assistant","message":{"role":"assistant","stop_reason":"tool_use","content":[]}}"#;
        let asked = r#"{"type":"user","message":{"role":"user","content":"fix the build"}}"#;
        let result = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"ok"}]}}"#;
        let stopped = r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user]"}]}}"#;
        let other = r#"{"type":"file-history-snapshot","messageId":"x"}"#;
        assert_eq!(claude_turn_finished(&format!("{asked}\n{done}\n")), Some(true));
        assert_eq!(claude_turn_finished(&format!("{done}\n{asked}\n")), Some(false), "a new question starts a turn");
        assert_eq!(claude_turn_finished(&format!("{asked}\n{tool}\n")), Some(false), "a tool is running");
        assert_eq!(claude_turn_finished(&format!("{tool}\n{result}\n")), Some(false), "the tool's result goes back to the model");
        assert_eq!(claude_turn_finished(&format!("{tool}\n{stopped}\n")), Some(true), "interrupted");
        assert_eq!(claude_turn_finished(&format!("{done}\n{other}\n")), Some(true), "lines of other kinds are skipped");
        assert_eq!(claude_turn_finished("not json\n"), None);
    }

    #[test]
    fn a_codex_log_says_whether_the_turn_is_over() {
        let line = |kind: &str| format!(r#"{{"timestamp":"2026-12-09T05:00:00Z","type":"event_msg","payload":{{"type":"{kind}"}}}}"#);
        assert_eq!(codex_turn_finished(&format!("{}\n{}\n", line("agent_message"), line("task_complete"))), Some(true));
        assert_eq!(codex_turn_finished(&format!("{}\n{}\n{}\n", line("task_complete"), line("token_count"), line("token_count"))), Some(true), "token counts say nothing");
        assert_eq!(codex_turn_finished(&format!("{}\n{}\n", line("task_complete"), line("task_started"))), Some(false));
        assert_eq!(codex_turn_finished(&format!("{}\n", line("turn_aborted"))), Some(true));
    }

    #[test]
    fn iso_times_become_milliseconds() {
        assert_eq!(parse_iso("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_iso("1970-01-01T00:00:01.5Z"), Some(1500));
        assert_eq!(parse_iso("2000-03-01T00:00:00.123456Z"), Some(951_868_800_123));
        assert_eq!(parse_iso("2026-12-09T05:00:00+05:00"), parse_iso("2026-12-09T00:00:00Z"));
        assert_eq!(parse_iso("2026-12-09 05:00:00-01:30"), parse_iso("2026-12-09T06:30:00Z"));
        for bad in ["", "yesterday", "2026-13-01T00:00:00Z", "2026-12-09T25:00:00Z", "2026/12/09T00:00:00Z"] {
            assert_eq!(parse_iso(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn totals_cover_five_hours_today_and_the_week() {
        // Local midnight is exactly 2 h before NOW (offset chosen so).
        let offset = -((NOW.rem_euclid(DAY_MS)) - 2 * HOUR_MS);
        let events = [e(HOUR_MS, 10, 5), e(3 * HOUR_MS, 20, 0), e(6 * HOUR_MS, 7, 0), e(2 * DAY_MS, 100, 0), e(10 * DAY_MS, 999, 0)];
        let u = summarize(&events, NOW, offset);
        assert_eq!(u.last_5h.tokens(), 35, "the 1 h and 3 h old ones");
        assert_eq!(u.today.tokens(), 15, "only the one since local midnight");
        assert_eq!(u.week.messages, 4, "10 days ago is out");
        assert_eq!(u.days[6], 15);
        assert_eq!(u.days[4], 100, "two days ago");
        assert_eq!(u.last_at_ms, Some(NOW - HOUR_MS));
        assert!(u.active(NOW - HOUR_MS + 60_000) && !u.active(NOW));
    }

    #[test]
    fn nothing_in_the_future_counts() {
        let u = summarize(&[e(-HOUR_MS, 5, 5)], NOW, 0);
        assert_eq!(u, Usage::default());
    }

    fn line(id: &str, ts: &str, input: u64, output: u64) -> String {
        format!(
            "{{\"type\":\"assistant\",\"timestamp\":\"{ts}\",\"message\":{{\"id\":\"{id}\",\"role\":\"assistant\",\"usage\":{{\"input_tokens\":{input},\"output_tokens\":{output},\"cache_creation_input_tokens\":3,\"cache_read_input_tokens\":1000}}}}}}\n"
        )
    }

    #[test]
    fn claude_logs_are_read_once_per_answer_and_only_what_is_new() {
        let dir = std::env::temp_dir().join(format!("lumi-agents-{}", std::process::id()));
        let project = dir.join("proj");
        std::fs::create_dir_all(&project).unwrap();
        let log = project.join("a.jsonl");
        let ts = "2026-12-09T05:00:00.000Z";
        let at = parse_iso(ts).unwrap();
        let old = parse_iso("2026-11-01T00:00:00Z").unwrap();
        let mut text = String::new();
        // The same streamed answer logged three times, a second answer, a user line, junk, an old answer.
        text += &line("msg_1", ts, 10, 20);
        text += &line("msg_1", ts, 10, 20);
        text += &line("msg_1", ts, 10, 20);
        text += &line("msg_2", ts, 1, 2);
        text += "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"hi\"}}\nnot json at all \"usage\" \"assistant\"\n";
        text += &line("msg_0", "2026-11-01T00:00:00Z", 500, 500);
        std::fs::write(&log, &text).unwrap();

        let mut scanner = LogScanner::claude();
        let since = at - DAY_MS;
        let events = scanner.scan(&dir, since);
        assert_eq!(events.len(), 2, "{events:?}");
        let sum: u64 = events.iter().map(|e| e.input + e.output).sum();
        assert_eq!(sum, 33);
        assert!(events.iter().all(|e| e.cache_read == 1000 && e.cache_write == 3 && e.at_ms == at));
        assert!(old < since);

        // A half-written last line waits; once finished and followed by another answer, both arrive.
        let mut more = line("msg_3", ts, 4, 4);
        let half = more.split_off(more.len() / 2);
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
        f.write_all(more.as_bytes()).unwrap();
        assert_eq!(scanner.scan(&dir, since).len(), 2, "an unfinished line is not counted");
        f.write_all(half.as_bytes()).unwrap();
        f.write_all(line("msg_4", ts, 6, 6).as_bytes()).unwrap();
        let now_events = scanner.scan(&dir, since);
        assert_eq!(now_events.len(), 4, "{now_events:?}");

        // The log shrinking (rewritten) starts it over.
        std::fs::write(&log, line("msg_9", ts, 1, 1)).unwrap();
        assert_eq!(scanner.scan(&dir, since).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn codex_token_counts_split_cached_input_and_ignore_other_lines() {
        let line = r#"{"timestamp":"2026-12-09T05:00:00.000Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":900},"last_token_usage":{"input_tokens":1000,"cached_input_tokens":700,"output_tokens":50,"reasoning_output_tokens":20,"total_tokens":1050}}}}"#;
        let (key, e) = codex_event(line).unwrap();
        assert_eq!((e.input, e.cache_read, e.output), (300, 700, 50));
        assert_eq!(e.at_ms, parse_iso("2026-12-09T05:00:00Z").unwrap());
        assert!(key.ends_with(":900"));
        let nothing = r#"{"timestamp":"2026-12-09T05:00:00Z","type":"event_msg","payload":{"type":"token_count","info":null}}"#;
        assert_eq!(codex_event(nothing), None, "no usage yet");
        assert_eq!(codex_event(r#"{"timestamp":"2026-12-09T05:00:00Z","type":"response_item","payload":{"type":"message"}}"#), None);
    }

    #[test]
    fn opencode_messages_come_out_of_its_database() {
        let path = std::env::temp_dir().join(format!("lumi-opencode-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let db = crate::sqlite::Db::create(&path.to_string_lossy()).expect("create");
            db.exec("CREATE TABLE session_message (id text, type text, time_created integer, data text)").unwrap();
            let msg = |id: &str, kind: &str, at: i64, data: &str| format!("INSERT INTO session_message VALUES ('{id}','{kind}',{at},'{data}')");
            let tokens = r#"{"cost":0.25,"tokens":{"input":100,"output":40,"reasoning":10,"cache":{"read":500,"write":7}}}"#;
            db.exec(&msg("a", "assistant", 2000, tokens)).unwrap();
            db.exec(&msg("b", "assistant", 500, tokens)).unwrap();
            db.exec(&msg("c", "user", 2500, "{}")).unwrap();
            db.exec(&msg("d", "assistant", 3000, r#"{"cost":0,"tokens":{"input":1,"output":1}}"#)).unwrap();
        }
        let events = opencode_events(&path, 1000).expect("query");
        let _ = std::fs::remove_file(&path);
        assert_eq!(events.len(), 2, "the old one and the user's are left out: {events:?}");
        assert_eq!(events[0], Event { at_ms: 2000, input: 100, output: 50, cache_read: 500, cache_write: 7, cost: 0.25 });
        assert_eq!((events[1].input, events[1].cache_read), (1, 0), "missing numbers are zero");
    }

    /// Reads OpenCode's real database: `cargo test live_opencode -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_opencode() {
        let db = opencode_db().expect("a home folder");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let events = opencode_events(&db, now - HISTORY_DAYS * DAY_MS).expect("query");
        let u = summarize(&events, now, 5 * HOUR_MS);
        println!("{} events; 5h {:?}; today {:?}; days {:?}", events.len(), u.last_5h, u.today, u.days);
    }

    /// What the newest Claude Code log on this PC says: `cargo test live_working -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_working() {
        let mut watch = Watch::new(Provider::ClaudeCode);
        let seen = watch.seen();
        let newest = watch.files.first().cloned();
        println!("newest log {newest:?}; seen {seen:?}");
        if let Some(path) = watch.files.first() {
            let tail = tail_text(path).unwrap_or_default();
            println!("finished: {:?}", claude_turn_finished(&tail));
        }
    }

    /// Reads this PC's real logs: `cargo test live_claude -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_claude() {
        let root = claude_root().expect("a home folder");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let started = std::time::Instant::now();
        let mut scanner = LogScanner::claude();
        let events = scanner.scan(&root, now - HISTORY_DAYS * DAY_MS);
        println!("{} events in {:?}", events.len(), started.elapsed());
        let u = summarize(&events, now, 5 * HOUR_MS);
        println!("5h {:?}\ntoday {:?}\ndays {:?}", u.last_5h, u.today, u.days);
        let again = std::time::Instant::now();
        let n = scanner.scan(&root, now - HISTORY_DAYS * DAY_MS).len();
        println!("second scan {n} events in {:?}", again.elapsed());
    }
}

/// What the Agents page shows for one tool.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Ready,
    /// The tool has no logs on this PC.
    Missing,
    /// The tool keeps no usage on disk that Lumi can read.
    Unsupported,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub provider: Provider,
    pub state: State,
    pub usage: Usage,
    /// The plan's limits, for Claude Code when asked for: the numbers or why there are none.
    pub limits: Option<Result<crate::claude_usage::Limits, String>>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Snapshot {
    pub rows: Vec<Row>,
    pub at_ms: i64,
}

impl Snapshot {
    /// The tools that have something to show: the ones installed or explained, not the missing.
    pub fn visible(&self) -> Vec<&Row> {
        self.rows.iter().filter(|r| r.state != State::Missing).collect()
    }
}

/// "1.2M", "340K", "512".
pub fn format_tokens(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..9_950 => format!("{:.1}K", n as f64 / 1e3),
        9_950..10_000 => "10K".to_string(),
        10_000..1_000_000 => format!("{}K", n / 1_000),
        1_000_000..9_950_000 => format!("{:.1}M", n as f64 / 1e6),
        9_950_000..10_000_000 => "10M".to_string(),
        10_000_000..1_000_000_000 => format!("{}M", n / 1_000_000),
        _ => format!("{:.1}B", n as f64 / 1e9),
    }
}

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const WM_AGENTS: u32 = WM_APP + 5;

static SNAPSHOT: Mutex<Option<Snapshot>> = Mutex::new(None);
/// Which tools to read, one bit per `Provider`.
static ENABLED: AtomicU8 = AtomicU8::new(0);
/// The page is showing, so look more often.
static WATCHING: AtomicBool = AtomicBool::new(false);
static NUDGE: AtomicBool = AtomicBool::new(false);
/// Whether to ask Anthropic for the Claude plan's limits.
static LIMITS: AtomicBool = AtomicBool::new(false);
static RELOAD: AtomicBool = AtomicBool::new(false);
static FETCHING: AtomicBool = AtomicBool::new(false);

/// Ask for the plan's limits again now (from the reload button).
pub fn reload_limits() {
    RELOAD.store(true, Ordering::Relaxed);
    NUDGE.store(true, Ordering::Relaxed);
}

/// Whether the limits are being asked for right now.
pub fn fetching() -> bool {
    FETCHING.load(Ordering::Relaxed)
}

pub fn set_limits(on: bool) {
    if LIMITS.swap(on, Ordering::Relaxed) != on {
        NUDGE.store(true, Ordering::Relaxed);
    }
}

fn bit(p: Provider) -> u8 {
    1 << Provider::ALL.iter().position(|&q| q == p).unwrap_or(0)
}

/// Chooses which tools are read and asks for a fresh look.
pub fn set_enabled(which: &[Provider]) {
    let mask = which.iter().fold(0, |m, &p| m | bit(p));
    if ENABLED.swap(mask, Ordering::Relaxed) != mask {
        NUDGE.store(true, Ordering::Relaxed);
    }
}

/// The Agents page is on screen: read every 15 seconds instead of every five minutes.
pub fn set_watching(on: bool) {
    if WATCHING.swap(on, Ordering::Relaxed) != on && on {
        NUDGE.store(true, Ordering::Relaxed);
    }
}

pub fn snapshot() -> Option<Snapshot> {
    SNAPSHOT.lock().ok().and_then(|s| s.clone())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// How far the PC's local time is ahead of UTC right now.
fn local_offset_ms() -> i64 {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let t = unsafe { GetLocalTime() };
    let local_of_day = (t.wHour as i64 * 3600 + t.wMinute as i64 * 60 + t.wSecond as i64) * 1000;
    let utc_of_day = now_ms().rem_euclid(DAY_MS);
    let mut diff = (local_of_day - utc_of_day).rem_euclid(DAY_MS);
    if diff > DAY_MS / 2 {
        diff -= DAY_MS;
    }
    // The sub-second part differs between the two readings; offsets are whole quarter hours.
    (diff as f64 / 900_000.0).round() as i64 * 900_000
}

fn build(mask: u8, claude: &mut LogScanner, codex: &mut LogScanner, limits: Option<Result<crate::claude_usage::Limits, String>>) -> Snapshot {
    let now = now_ms();
    let since = now - HISTORY_DAYS * DAY_MS;
    let offset = local_offset_ms();
    let mut rows = Vec::new();
    for provider in Provider::ALL {
        if mask & bit(provider) == 0 {
            continue;
        }
        let (state, events) = match provider {
            Provider::ClaudeCode => match claude_root().filter(|r| r.is_dir()) {
                Some(root) => (State::Ready, claude.scan(&root, since)),
                None => (State::Missing, Vec::new()),
            },
            Provider::Codex => match codex_root().filter(|r| r.is_dir()) {
                Some(root) => (State::Ready, codex.scan(&root, since)),
                None => (State::Missing, Vec::new()),
            },
            Provider::OpenCode => match opencode_db().filter(|p| p.is_file()) {
                Some(db) => match opencode_events(&db, since) {
                    Ok(events) => (State::Ready, events),
                    Err(e) => (State::Failed(e), Vec::new()),
                },
                None => (State::Missing, Vec::new()),
            },
            Provider::Antigravity => (State::Unsupported, Vec::new()),
        };
        let limits = if provider == Provider::ClaudeCode { limits.clone() } else { None };
        rows.push(Row { provider, state, usage: summarize(&events, now, offset), limits });
    }
    Snapshot { rows, at_ms: now }
}

/// When a tool's logs were last written to while it was in the middle of something, and how long that counts
/// for: a long while when the log says a turn is still going (a build can run for a minute without writing),
/// a few seconds when the log cannot say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub at: std::time::SystemTime,
    pub counts_for: Duration,
}

/// How long a write counts when the log does not say whether the tool has finished.
const UNKNOWN_FOR: Duration = Duration::from_secs(8);
/// How long a write counts when the log says the tool is in the middle of a turn.
const MID_TURN_FOR: Duration = Duration::from_secs(120);

/// What was seen of each tool, by `Provider::ALL` order. A tool whose last turn has ended is not in it.
static ACTIVITY: Mutex<[Option<Seen>; 4]> = Mutex::new([None; 4]);

/// The tool that is working at `now`: of the enabled ones, the one written to last, if that still counts.
pub fn pick_working(seen: &[Option<Seen>; 4], enabled: u8, now: std::time::SystemTime) -> Option<Provider> {
    Provider::ALL
        .into_iter()
        .zip(seen)
        .filter(|(p, _)| enabled & bit(*p) != 0)
        .filter_map(|(p, s)| s.map(|s| (p, s)))
        .filter(|(_, s)| now.duration_since(s.at).is_ok_and(|ago| ago < s.counts_for))
        .max_by_key(|(_, s)| s.at)
        .map(|(p, _)| p)
}

/// The tool that is working right now, if any of the ones being read is.
pub fn working() -> Option<Provider> {
    let seen = *ACTIVITY.lock().ok()?;
    pick_working(&seen, ENABLED.load(Ordering::Relaxed), std::time::SystemTime::now())
}

/// Whether the last turn in the end of a Claude Code log is over: `Some(true)` once the assistant stopped
/// for good or the user interrupted it, `Some(false)` while it is answering or running a tool, `None` when
/// the text shows neither.
pub fn claude_turn_finished(tail: &str) -> Option<bool> {
    for line in tail.lines().rev() {
        let Some(j) = json::parse(line) else { continue };
        match j.get("type").and_then(json::Json::str) {
            Some("assistant") => {
                let stop = j.path("message.stop_reason").and_then(json::Json::str);
                return Some(matches!(stop, Some("end_turn" | "stop_sequence" | "max_tokens" | "refusal")));
            }
            Some("user") => {
                let content = j.path("message.content");
                let text = match content {
                    Some(json::Json::Str(t)) => Some(t.as_str()),
                    Some(json::Json::Arr(items)) => items.iter().find_map(|i| i.get("text").and_then(json::Json::str)),
                    _ => None,
                };
                return Some(text.is_some_and(|t| t.starts_with("[Request interrupted")));
            }
            _ => {}
        }
    }
    None
}

/// The same for a Codex log: its `task_complete` or `turn_aborted` ends a turn, and what comes after is a new one.
pub fn codex_turn_finished(tail: &str) -> Option<bool> {
    for line in tail.lines().rev() {
        let Some(j) = json::parse(line) else { continue };
        let kind = j.get("type").and_then(json::Json::str);
        let inner = j.path("payload.type").and_then(json::Json::str);
        match (kind, inner) {
            // Counting tokens carries no news about the turn.
            (Some("event_msg"), Some("token_count")) => {}
            (Some("event_msg"), Some("task_complete" | "turn_aborted")) => return Some(true),
            (Some("event_msg" | "response_item"), _) => return Some(false),
            _ => {}
        }
    }
    None
}

/// The last 64 KB of a file as text (its first, cut line left out).
fn tail_text(path: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(64 * 1024);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Some(if start > 0 { text.split_once('\n').map(|(_, rest)| rest.to_string()).unwrap_or_default() } else { text })
}

/// How a tool's logs are looked at for activity: a few of the newest files, checked often, and the whole
/// folder listed again now and then to find new ones.
struct Watch {
    provider: Provider,
    files: Vec<PathBuf>,
    listed: Option<std::time::Instant>,
}

impl Watch {
    fn new(provider: Provider) -> Self {
        Self { provider, files: Vec::new(), listed: None }
    }

    fn relist(&mut self) {
        self.listed = Some(std::time::Instant::now());
        self.files = match self.provider {
            Provider::ClaudeCode | Provider::Codex => {
                let root = if self.provider == Provider::ClaudeCode { claude_root() } else { codex_root() };
                let mut found = Vec::new();
                if let Some(root) = root {
                    jsonl_files(&root, 0, &mut found);
                }
                found.sort_by_key(|(_, _, m)| std::cmp::Reverse(*m));
                found.into_iter().take(6).map(|(p, _, _)| p).collect()
            }
            // OpenCode writes to its database, and to the log beside it that the database keeps.
            Provider::OpenCode => opencode_db().map(|db| vec![db.with_extension("db-wal"), db]).unwrap_or_default(),
            // Antigravity keeps nothing on disk that can be read.
            Provider::Antigravity => Vec::new(),
        };
    }

    /// What the newest of the watched files shows: when it was written to and how long that counts, or nothing
    /// when its last turn is over. The file is asked, not its folder, because a folder listing lags behind a
    /// file that is open for writing.
    fn seen(&mut self) -> Option<Seen> {
        if self.listed.is_none_or(|t| t.elapsed() >= Duration::from_secs(20)) {
            self.relist();
        }
        let (path, at) = self.files.iter().filter_map(|p| Some((p, std::fs::metadata(p).ok()?.modified().ok()?))).max_by_key(|(_, m)| *m)?;
        let finished = match self.provider {
            Provider::ClaudeCode => tail_text(path).and_then(|t| claude_turn_finished(&t)),
            Provider::Codex => tail_text(path).and_then(|t| codex_turn_finished(&t)),
            _ => None,
        };
        match finished {
            Some(true) => None,
            Some(false) => Some(Seen { at, counts_for: MID_TURN_FOR }),
            None => Some(Seen { at, counts_for: UNKNOWN_FOR }),
        }
    }
}

/// Watches the logs of the tools being read and tells `hwnd` (`WM_AGENTS`) when one starts or stops working.
fn watch_activity(target: isize) {
    std::thread::spawn(move || {
        let mut watches: Vec<Watch> = Provider::ALL.into_iter().map(Watch::new).collect();
        let mut before = None;
        loop {
            let mask = ENABLED.load(Ordering::Relaxed);
            let mut seen = [None; 4];
            for (i, w) in watches.iter_mut().enumerate() {
                if mask & bit(w.provider) != 0 {
                    seen[i] = w.seen();
                }
            }
            if let Ok(mut shared) = ACTIVITY.lock() {
                *shared = seen;
            }
            let now = working();
            if now != before {
                before = now;
                unsafe {
                    let _ = PostMessageW(Some(HWND(target as *mut _)), WM_AGENTS, WPARAM(0), LPARAM(0));
                }
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

/// Starts the reader thread. It posts `WM_AGENTS` to `hwnd` after each look.
pub fn start(hwnd: HWND) {
    let target = hwnd.0 as isize;
    watch_activity(target);
    std::thread::spawn(move || {
        let (mut claude, mut codex) = (LogScanner::claude(), LogScanner::codex());
        let mut last = std::time::Instant::now() - Duration::from_secs(3600);
        // The plan's limits are read once and kept (also on disk), and only asked for again when the
        // tool's use has changed since or on a reload, never just because the page was opened.
        let cache = crate::claude_usage::Cache::load();
        let mut limits_good: Option<crate::claude_usage::Limits> = cache.map(|c| c.limits);
        let mut limits_mark: Option<u64> = cache.map(|c| c.mark);
        let mut limits_err: Option<String> = None;
        let mut limits_failures = 0u32;
        let mut limits_tried: Option<std::time::Instant> = None;
        loop {
            let every = if WATCHING.load(Ordering::Relaxed) { Duration::from_secs(15) } else { Duration::from_secs(300) };
            let mask = ENABLED.load(Ordering::Relaxed);
            if mask != 0 && (NUDGE.swap(false, Ordering::Relaxed) || last.elapsed() >= every) {
                let on = LIMITS.load(Ordering::Relaxed);
                let show = |good: Option<crate::claude_usage::Limits>, err: &Option<String>| if on { good.map(Ok).or_else(|| err.clone().map(Err)) } else { None };
                let mut snap = build(mask, &mut claude, &mut codex, show(limits_good, &limits_err));
                if on {
                    let mark = snap.rows.iter().find(|r| r.provider == Provider::ClaudeCode).map_or(0, |r| r.usage.today.tokens() + r.usage.last_5h.tokens());
                    let since = limits_tried.map(|t| t.elapsed());
                    let reload = RELOAD.swap(false, Ordering::Relaxed) && since.is_none_or(|s| s >= Duration::from_secs(20));
                    let never = limits_good.is_none() && limits_tried.is_none();
                    let changed = limits_mark != Some(mark) && since.is_none_or(|s| s >= Duration::from_secs(600).max(crate::claude_usage::wait_after(limits_failures, true)));
                    if reload || never || changed {
                        FETCHING.store(true, Ordering::Relaxed);
                        match crate::claude_usage::fetch(now_ms()) {
                            Ok(mut l) => {
                                l.at_ms = now_ms();
                                crate::claude_usage::Cache { limits: l, mark }.save();
                                (limits_good, limits_mark, limits_err, limits_failures) = (Some(l), Some(mark), None, 0);
                            }
                            Err(e) => {
                                limits_failures += 1;
                                limits_err = Some(e.to_string());
                            }
                        }
                        FETCHING.store(false, Ordering::Relaxed);
                        limits_tried = Some(std::time::Instant::now());
                        let shown = show(limits_good, &limits_err);
                        if let Some(row) = snap.rows.iter_mut().find(|r| r.provider == Provider::ClaudeCode) {
                            row.limits = shown;
                        }
                    }
                } else {
                    (limits_err, limits_failures, limits_tried) = (None, 0, None);
                    RELOAD.store(false, Ordering::Relaxed);
                }
                if let Ok(mut shared) = SNAPSHOT.lock() {
                    *shared = Some(snap);
                }
                last = std::time::Instant::now();
                unsafe {
                    let _ = PostMessageW(Some(HWND(target as *mut _)), WM_AGENTS, WPARAM(0), LPARAM(0));
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

#[cfg(test)]
mod format_tests {
    use super::*;

    #[test]
    fn token_counts_read_short() {
        assert_eq!(format_tokens(0), "0");
        assert_eq!(format_tokens(999), "999");
        assert_eq!(format_tokens(1_234), "1.2K");
        assert_eq!(format_tokens(12_345), "12K");
        assert_eq!(format_tokens(1_234_567), "1.2M");
        assert_eq!(format_tokens(45_678_901), "45M");
        assert_eq!(format_tokens(3_200_000_000), "3.2B");
    }

    #[test]
    fn the_local_offset_is_a_sane_whole_quarter_hour() {
        let o = local_offset_ms();
        assert!(o.abs() <= 14 * HOUR_MS && o % 900_000 == 0, "{o}");
    }
}
