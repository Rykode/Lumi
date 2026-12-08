#![allow(dead_code)]

//! Downloads a calendar's secret iCal address over HTTPS.

use std::ffi::c_void;
use std::fmt;

use windows::{Win32::Networking::WinHttp::*, core::*};

const MAX_BODY: usize = 5 * 1024 * 1024;
const TIMEOUT_MS: i32 = 10_000;

/// Never carries the URL: the address is the calendar's password.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchError {
    InvalidUrl,
    NotHttps,
    Network(String),
    Http(u32),
    TooLarge,
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FetchError::InvalidUrl => f.write_str("not a valid address"),
            FetchError::NotHttps => f.write_str("the address must start with https://"),
            FetchError::Network(why) => write!(f, "network error: {why}"),
            FetchError::Http(status) => write!(f, "server answered HTTP {status}"),
            FetchError::TooLarge => f.write_str("the calendar is larger than 5 MB"),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Url {
    host: String,
    port: u16,
    /// Path and query, always starting with a slash.
    target: String,
}

fn parse_url(url: &str) -> std::result::Result<Url, FetchError> {
    let url = url.trim();
    if !url.is_ascii() || url.chars().any(|c| c.is_ascii_whitespace() || c.is_ascii_control()) {
        return Err(FetchError::InvalidUrl);
    }
    let (scheme, rest) = url.split_once("://").ok_or(FetchError::InvalidUrl)?;
    if !scheme.eq_ignore_ascii_case("https") {
        return Err(FetchError::NotHttps);
    }
    let rest = rest.split('#').next().unwrap_or_default();
    let (authority, target) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    let authority = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, port.parse::<u16>().map_err(|_| FetchError::InvalidUrl)?),
        None => (authority, 443),
    };
    if host.is_empty() || port == 0 || host.contains(['[', ']', ':', '\\']) {
        return Err(FetchError::InvalidUrl);
    }
    let target = match target {
        "" => "/".to_string(),
        t if t.starts_with('?') => format!("/{t}"),
        t => t.to_string(),
    };
    Ok(Url { host: host.to_string(), port, target })
}

/// The calendar text, fetched with a blocking call: run it off the UI thread.
pub fn fetch(url: &str) -> std::result::Result<String, FetchError> {
    let url = parse_url(url)?;
    let body = get(&url)?;
    Ok(String::from_utf8_lossy(&unfold_bytes(&body)).into_owned())
}

/// Fetches `url` with extra request headers (`Name: value\r\n` lines) and returns the body as text.
pub fn fetch_with_headers(url: &str, headers: &str) -> std::result::Result<String, FetchError> {
    let url = parse_url(url)?;
    let body = get_with(&url, headers)?;
    Ok(String::from_utf8_lossy(&body).into_owned())
}

/// Joins folded lines before the bytes become text, so a fold inside a multi-byte character cannot break it.
fn unfold_bytes(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len());
    let mut i = 0;
    while i < body.len() {
        let newline = match body[i] {
            b'\r' if body.get(i + 1) == Some(&b'\n') => 2,
            b'\n' => 1,
            _ => 0,
        };
        if newline > 0 && matches!(body.get(i + newline), Some(b' ' | b'\t')) {
            i += newline + 1;
        } else {
            out.push(body[i]);
            i += 1;
        }
    }
    out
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

fn get(url: &Url) -> std::result::Result<Vec<u8>, FetchError> {
    get_with(url, "")
}

fn get_with(url: &Url, headers: &str) -> std::result::Result<Vec<u8>, FetchError> {
    let fail = |e: Error| FetchError::Network(e.message());
    let refused = |what: &str| FetchError::Network(what.to_string());
    unsafe {
        let session = Handle(WinHttpOpen(w!("WinHTTP"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
        if session.0.is_null() {
            return Err(refused("WinHttpOpen failed"));
        }
        WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS).map_err(fail)?;

        let host = HSTRING::from(url.host.as_str());
        let connection = Handle(WinHttpConnect(session.0, PCWSTR(host.as_ptr()), url.port, 0));
        if connection.0.is_null() {
            return Err(refused("connect failed"));
        }
        // The default redirect policy follows redirects but never drops from https to http.
        let target = HSTRING::from(url.target.as_str());
        let request = Handle(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            return Err(refused("request failed"));
        }

        let headers: Vec<u16> = headers.encode_utf16().collect();
        WinHttpSendRequest(request.0, if headers.is_empty() { None } else { Some(&headers) }, None, 0, 0, 0).map_err(fail)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(fail)?;

        let mut status = 0u32;
        let mut size = size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut size,
            std::ptr::null_mut(),
        )
        .map_err(fail)?;
        if status != 200 {
            return Err(FetchError::Http(status));
        }

        let mut body = Vec::new();
        loop {
            let mut available = 0u32;
            WinHttpQueryDataAvailable(request.0, &mut available).map_err(fail)?;
            if available == 0 {
                return Ok(body);
            }
            let mut chunk = vec![0u8; available.min(64 * 1024) as usize];
            let mut read = 0u32;
            WinHttpReadData(request.0, chunk.as_mut_ptr() as *mut c_void, chunk.len() as u32, &mut read).map_err(fail)?;
            if body.len() + read as usize > MAX_BODY {
                return Err(FetchError::TooLarge);
            }
            body.extend_from_slice(&chunk[..read as usize]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOGLE: &str = "https://calendar.google.com/calendar/ical/me%40gmail.com/private-0123abcd4567/basic.ics";

    #[test]
    fn splits_a_google_address() {
        let url = parse_url(GOOGLE).unwrap();
        assert_eq!(url.host, "calendar.google.com");
        assert_eq!(url.port, 443);
        assert_eq!(url.target, "/calendar/ical/me%40gmail.com/private-0123abcd4567/basic.ics");
    }

    #[test]
    fn the_scheme_is_case_insensitive_and_whitespace_is_trimmed() {
        let url = parse_url(&format!("  HTTPS{}  \r\n", &GOOGLE[5..])).unwrap();
        assert_eq!(url.host, "calendar.google.com");
    }

    #[test]
    fn only_https_is_accepted() {
        assert_eq!(parse_url("http://example.com/a.ics"), Err(FetchError::NotHttps));
        assert_eq!(parse_url("webcal://example.com/a.ics"), Err(FetchError::NotHttps));
        assert_eq!(parse_url("ftp://example.com/a.ics"), Err(FetchError::NotHttps));
        assert_eq!(parse_url("example.com/a.ics"), Err(FetchError::InvalidUrl));
        assert_eq!(parse_url(""), Err(FetchError::InvalidUrl));
    }

    #[test]
    fn ports_queries_and_fragments() {
        let url = parse_url("https://example.com:8443/a/b.ics?token=x&y=1#frag").unwrap();
        assert_eq!((url.host.as_str(), url.port, url.target.as_str()), ("example.com", 8443, "/a/b.ics?token=x&y=1"));
        assert!(parse_url("https://example.com:99999/a").is_err());
        assert!(parse_url("https://example.com:0/a").is_err());
        assert!(parse_url("https://example.com:abc/a").is_err());
    }

    #[test]
    fn a_bare_host_gets_a_root_path() {
        assert_eq!(parse_url("https://example.com").unwrap().target, "/");
        assert_eq!(parse_url("https://example.com/").unwrap().target, "/");
        assert_eq!(parse_url("https://example.com?a=1").unwrap().target, "/?a=1");
        assert_eq!(parse_url("https://example.com#top").unwrap().target, "/");
    }

    #[test]
    fn userinfo_is_dropped_and_odd_hosts_are_refused() {
        assert_eq!(parse_url("https://user:pw@example.com/a").unwrap().host, "example.com");
        assert!(parse_url("https:///a.ics").is_err());
        assert!(parse_url("https://[::1]/a.ics").is_err());
        assert!(parse_url("https://exa mple.com/a.ics").is_err());
        assert!(parse_url("https://exämple.com/a.ics").is_err());
    }

    #[test]
    fn errors_never_contain_the_address() {
        let shown = [
            FetchError::InvalidUrl,
            FetchError::NotHttps,
            FetchError::Network("timed out".into()),
            FetchError::Http(404),
            FetchError::TooLarge,
        ]
        .map(|e| format!("{e} {e:?}"));
        assert!(shown.iter().all(|s| !s.contains("private-")));
    }

    #[test]
    fn folds_are_joined_in_the_raw_bytes() {
        let folded = "SUMMARY:Caf\r\n \u{e9} au lait\r\nLOCATION:x\n\ty\r\nEND:VEVENT\r\n";
        assert_eq!(String::from_utf8(unfold_bytes(folded.as_bytes())).unwrap(), "SUMMARY:Caf\u{e9} au lait\r\nLOCATION:xy\r\nEND:VEVENT\r\n");
        // A fold that splits a two-byte character stays intact.
        let split = [b"SUMMARY:Caf\xc3\r\n \xa9".as_slice(), b"\r\n"].concat();
        assert_eq!(String::from_utf8_lossy(&unfold_bytes(&split)), "SUMMARY:Caf\u{e9}\r\n");
    }

    /// Needs a real address: `LUMI_ICS_URL=... cargo test -- --ignored live`.
    #[test]
    #[ignore]
    fn live_fetch() {
        let url = std::env::var("LUMI_ICS_URL").expect("set LUMI_ICS_URL");
        let text = fetch(&url).expect("fetch failed");
        assert!(text.contains("BEGIN:VCALENDAR"));
    }
}
