//! How much of the Claude plan's five-hour and weekly limits are used, asked of Anthropic with
//! the login Claude Code already keeps on this PC. Off unless switched on in Settings. The token
//! is only ever sent to api.anthropic.com, and is never printed or stored by Lumi.

use std::path::PathBuf;

use crate::agents::parse_iso;
use crate::json::{self, Json};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    /// Percent of the limit used, 0 to 100 (it can pass 100 when over).
    pub used: f32,
    pub resets_at_ms: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Limits {
    pub five_hour: Option<Window>,
    pub week: Option<Window>,
    /// When these were read (ms since 1970), so a stale answer can say how old it is.
    pub at_ms: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// No Claude Code login on this PC.
    NoLogin,
    /// The login has expired: opening Claude Code renews it.
    Expired,
    Failed(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NoLogin => f.write_str("Not signed in to Claude Code"),
            Error::Expired => f.write_str("Claude login expired: open Claude Code"),
            Error::Failed(e) => f.write_str(e),
        }
    }
}

fn credentials_path() -> Option<PathBuf> {
    let base = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".claude")))?;
    Some(base.join(".credentials.json"))
}

/// The access token from Claude Code's login file, if there is a live one.
fn token(now_ms: i64) -> Result<String, Error> {
    let text = std::fs::read_to_string(credentials_path().ok_or(Error::NoLogin)?).map_err(|_| Error::NoLogin)?;
    token_from(&text, now_ms)
}

fn token_from(text: &str, now_ms: i64) -> Result<String, Error> {
    let j = json::parse(text).ok_or(Error::NoLogin)?;
    let login = j.get("claudeAiOauth").ok_or(Error::NoLogin)?;
    let token = login.get("accessToken").and_then(Json::str).filter(|t| !t.is_empty()).ok_or(Error::NoLogin)?;
    if login.get("expiresAt").and_then(Json::num).is_some_and(|at| (at as i64) <= now_ms) {
        return Err(Error::Expired);
    }
    Ok(token.to_string())
}

fn window(j: Option<&Json>) -> Option<Window> {
    let j = j?;
    let used = j.get("utilization").and_then(Json::num)? as f32;
    let resets_at_ms = j.get("resets_at").and_then(Json::str).and_then(parse_iso);
    Some(Window { used, resets_at_ms })
}

fn parse(body: &str) -> Option<Limits> {
    let j = json::parse(body)?;
    let limits = Limits { five_hour: window(j.get("five_hour")), week: window(j.get("seven_day")), at_ms: 0 };
    (limits.five_hour.is_some() || limits.week.is_some()).then_some(limits)
}

/// What is kept between runs: the last answer and how much the tool had been used when it was read,
/// so Anthropic is only asked again when the use has changed (or on a reload).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cache {
    pub limits: Limits,
    pub mark: u64,
}

fn cache_path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Lumi").join("claude_limits.txt"))
}

fn window_text(w: Option<Window>) -> String {
    w.map_or("-".into(), |w| format!("{},{}", w.used, w.resets_at_ms.map_or("-".to_string(), |t| t.to_string())))
}

fn window_from(text: &str) -> Option<Window> {
    let (used, resets) = text.split_once(',')?;
    Some(Window { used: used.parse().ok()?, resets_at_ms: resets.parse().ok() })
}

impl Cache {
    pub fn encode(&self) -> String {
        format!("at={}
mark={}
five={}
week={}
", self.limits.at_ms, self.mark, window_text(self.limits.five_hour), window_text(self.limits.week))
    }

    pub fn decode(text: &str) -> Option<Cache> {
        let field = |key: &str| text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=')).map(str::trim);
        let limits = Limits {
            at_ms: field("at")?.parse().ok()?,
            five_hour: field("five").and_then(window_from),
            week: field("week").and_then(window_from),
        };
        (limits.five_hour.is_some() || limits.week.is_some()).then_some(Cache { limits, mark: field("mark")?.parse().ok()? })
    }

    pub fn load() -> Option<Cache> {
        Self::decode(&std::fs::read_to_string(cache_path()?).ok()?)
    }

    pub fn save(&self) {
        let Some(path) = cache_path() else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let scratch = path.with_extension("txt.tmp");
        if std::fs::write(&scratch, self.encode()).is_ok() {
            let _ = std::fs::rename(scratch, path);
        }
    }
}

/// How long to wait before asking again. The endpoint is strict about how often it is asked, so
/// it is every five minutes while the page shows and fifteen otherwise, and after a failure
/// (rate limits especially) the wait doubles from five minutes up to half an hour.
pub fn wait_after(failures: u32, page_showing: bool) -> std::time::Duration {
    let secs = if failures == 0 { if page_showing { 300 } else { 900 } } else { (300u64 << (failures - 1).min(3)).min(1800) };
    std::time::Duration::from_secs(secs)
}

/// Asks Anthropic. Blocking: run it off the UI thread.
pub fn fetch(now_ms: i64) -> Result<Limits, Error> {
    let token = token(now_ms)?;
    let headers = format!("Authorization: Bearer {token}\r\nanthropic-beta: oauth-2025-04-20\r\nAccept: application/json\r\nUser-Agent: lumi\r\n");
    let body = crate::calendar_feed::fetch_with_headers("https://api.anthropic.com/api/oauth/usage", &headers).map_err(|e| match e {
        crate::calendar_feed::FetchError::Http(401) | crate::calendar_feed::FetchError::Http(403) => Error::Expired,
        crate::calendar_feed::FetchError::Http(429) => Error::Failed("Anthropic asked Lumi to slow down; trying again later".into()),
        other => Error::Failed(other.to_string()),
    })?;
    parse(&body).ok_or_else(|| Error::Failed("Unexpected answer from Anthropic".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_token_comes_from_the_login_file_unless_it_is_missing_or_expired() {
        let login = |expires: i64| format!(r#"{{"claudeAiOauth":{{"accessToken":"tok-123","refreshToken":"r","expiresAt":{expires}}}}}"#);
        assert_eq!(token_from(&login(2_000), 1_000).as_deref(), Ok("tok-123"));
        assert_eq!(token_from(&login(1_000), 1_000), Err(Error::Expired));
        assert_eq!(token_from("{}", 0), Err(Error::NoLogin));
        assert_eq!(token_from("not json", 0), Err(Error::NoLogin));
        assert_eq!(token_from(r#"{"claudeAiOauth":{"accessToken":""}}"#, 0), Err(Error::NoLogin));
        assert!(token_from(r#"{"claudeAiOauth":{"accessToken":"x"}}"#, 5).is_ok(), "no expiry given");
    }

    #[test]
    fn the_answer_gives_both_windows_and_tolerates_missing_ones() {
        let body = r#"{"five_hour":{"utilization":37.5,"resets_at":"2026-12-09T10:00:00.123456+00:00"},"seven_day":{"utilization":12.0,"resets_at":null},"seven_day_opus":null}"#;
        let l = parse(body).unwrap();
        assert_eq!(l.five_hour.unwrap().used, 37.5);
        assert_eq!(l.five_hour.unwrap().resets_at_ms, parse_iso("2026-12-09T10:00:00Z").map(|t| t + 123));
        assert_eq!(l.week, Some(Window { used: 12.0, resets_at_ms: None }));
        assert_eq!(parse(r#"{"five_hour":null,"seven_day":null}"#), None);
        assert_eq!(parse("nope"), None);
    }

    #[test]
    fn the_cache_round_trips_and_rejects_rubbish() {
        let cache = Cache {
            limits: Limits {
                five_hour: Some(Window { used: 37.5, resets_at_ms: Some(1_800_000_000_000) }),
                week: Some(Window { used: 12.0, resets_at_ms: None }),
                at_ms: 1_799_999_000_000,
            },
            mark: 4_500_000,
        };
        assert_eq!(Cache::decode(&cache.encode()), Some(cache));
        assert_eq!(Cache::decode(""), None);
        assert_eq!(Cache::decode("at=1
mark=2
five=-
week=-
"), None, "nothing in it");
        assert_eq!(Cache::decode("at=x
mark=2
five=1,2
"), None);
    }

    #[test]
    fn asking_is_spaced_out_and_backs_off_after_failures() {
        let secs = |f, showing| wait_after(f, showing).as_secs();
        assert_eq!((secs(0, true), secs(0, false)), (300, 900));
        assert_eq!([secs(1, true), secs(2, true), secs(3, true), secs(4, true), secs(9, false)], [300, 600, 1200, 1800, 1800]);
    }

    #[test]
    fn errors_read_as_advice_and_never_hold_the_token() {
        assert!(Error::Expired.to_string().contains("Claude Code"));
        assert!(!format!("{:?}", Error::Failed("HTTP 500".into())).contains("tok"));
    }

    /// Asks Anthropic with the real login and prints only percentages:
    /// `cargo test live_limits -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_limits() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        match fetch(now) {
            Ok(l) => println!("five_hour {:?}\nweek {:?}", l.five_hour, l.week),
            Err(e) => println!("error: {e}"),
        }
    }
}
