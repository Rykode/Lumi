use std::ffi::c_void;
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Networking::WinHttp::*,
        UI::WindowsAndMessaging::{PostMessageW, WM_APP},
    },
    core::*,
};

/// Posted to the window when a new report is ready.
pub const WM_WEATHER: u32 = WM_APP + 1;

#[derive(Clone, Debug, PartialEq)]
pub struct Weather {
    pub temp: i32,
    pub code: u8,
    pub is_day: bool,
    pub city: String,
    /// Today's highest and lowest temperature.
    pub high: i32,
    pub low: i32,
    /// The current hour and the ones after it.
    pub hours: Vec<HourCell>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HourCell {
    pub label: String,
    pub temp: i32,
    pub code: u8,
    pub is_day: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Report {
    Loading,
    NoCity,
    UnknownCity,
    Offline,
    Ready(Weather),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Storm,
}

pub fn kind(code: u8) -> Kind {
    match code {
        0 | 1 => Kind::Clear,
        2 => Kind::PartlyCloudy,
        45 | 48 => Kind::Fog,
        51..=67 | 80..=82 => Kind::Rain,
        71..=77 | 85 | 86 => Kind::Snow,
        95..=99 => Kind::Storm,
        _ => Kind::Cloudy,
    }
}

pub fn label(code: u8) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51..=57 => "Drizzle",
        61..=67 => "Rain",
        71..=77 => "Snow",
        80..=82 => "Showers",
        85 | 86 => "Snow showers",
        95..=99 => "Thunderstorm",
        _ => "Cloudy",
    }
}

static LATEST: Mutex<Report> = Mutex::new(Report::Loading);

pub fn current() -> Report {
    LATEST.lock().map(|r| r.clone()).unwrap_or(Report::Offline)
}

/// Returns whether the report changed.
fn publish(report: Report) -> bool {
    match LATEST.lock() {
        Ok(mut latest) if *latest != report => {
            *latest = report;
            true
        }
        _ => false,
    }
}

static NUDGE: OnceLock<Sender<()>> = OnceLock::new();

/// Fetches again right away, e.g. after the city changed.
pub fn refresh() {
    if let Some(tx) = NUDGE.get() {
        let _ = tx.send(());
    }
}

enum FetchError {
    NotFound,
    Failed,
}

impl From<String> for FetchError {
    fn from(_: String) -> Self {
        FetchError::Failed
    }
}

const POLL: Duration = Duration::from_secs(60);
const FRESH_FOR: Duration = Duration::from_secs(30 * 60);
const STALE_AFTER: Duration = Duration::from_secs(3 * 60 * 60);

pub fn start(hwnd: HWND) {
    let target = hwnd.0 as isize;
    let (tx, rx) = mpsc::channel();
    let _ = NUDGE.set(tx);
    let notify = move || unsafe {
        let _ = PostMessageW(Some(HWND(target as *mut c_void)), WM_WEATHER, WPARAM(0), LPARAM(0));
    };

    std::thread::spawn(move || {
        let mut place: Option<Place> = None;
        let mut failures = 0u32;
        let mut last_good: Option<(SystemTime, Weather)> = None;
        let mut show_loading = false;
        loop {
            if show_loading && publish(Report::Loading) {
                notify();
            }
            let used = city();
            let (report, wait) = match used.as_deref().map(|c| fetch_city(c, &mut place)) {
                None => (Report::NoCity, FRESH_FOR),
                Some(Ok(weather)) => {
                    failures = 0;
                    last_good = Some((SystemTime::now(), weather.clone()));
                    (Report::Ready(weather), FRESH_FOR)
                }
                Some(Err(FetchError::NotFound)) => (Report::UnknownCity, FRESH_FOR),
                Some(Err(FetchError::Failed)) => {
                    failures += 1;
                    // Keep the last good report until it is old.
                    let report = match &last_good {
                        Some((at, w)) if at.elapsed().is_ok_and(|age| age <= STALE_AFTER) => Report::Ready(w.clone()),
                        _ => Report::Offline,
                    };
                    (report, backoff(failures))
                }
            };
            if publish(report) {
                notify();
            }

            // Wall-clock check each minute: it also notices a resume from sleep or an edited city file.
            let started = SystemTime::now();
            loop {
                let nudged = rx.recv_timeout(POLL).is_ok();
                let waited = started.elapsed().unwrap_or(wait);
                let changed = city() != used;
                if nudged || waited >= wait || changed {
                    // A new city shows "Loading"; a plain retry or resume keeps the old report.
                    show_loading = changed;
                    break;
                }
            }
            while rx.try_recv().is_ok() {}
        }
    });
}

/// 1, 2, 4, 8, 16 minutes, then 30.
fn backoff(failures: u32) -> Duration {
    const MINUTES: [u64; 6] = [1, 2, 4, 8, 16, 30];
    Duration::from_secs(60 * MINUTES[failures.clamp(1, 6) as usize - 1])
}

struct Place {
    query: String,
    lat: f64,
    lon: f64,
    name: String,
}

pub fn city_path() -> Option<std::path::PathBuf> {
    Some(std::path::Path::new(&std::env::var_os("APPDATA")?).join("Lumi").join("city.txt"))
}

pub fn city() -> Option<String> {
    let text = std::fs::read_to_string(city_path()?).ok()?;
    let city = text.lines().next()?.trim().trim_start_matches('\u{feff}').trim();
    (!city.is_empty()).then(|| city.to_string())
}

/// Saves the city (an empty name clears it) and refetches.
pub fn set_city(text: &str) {
    let Some(path) = city_path() else {
        return;
    };
    let name: String = text.chars().filter(|c| !c.is_control()).collect();
    let name = name.trim();
    if name.is_empty() {
        let _ = std::fs::remove_file(&path);
    } else {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&path, format!("{name}\n"));
    }
    refresh();
}

fn fetch_city(query: &str, place: &mut Option<Place>) -> std::result::Result<Weather, FetchError> {
    if place.as_ref().is_none_or(|p| p.query != query) {
        let path = format!("/v1/search?count=1&name={}", encode(query));
        let body = get("geocoding-api.open-meteo.com", &path)?;
        let found = (|| {
            let results = &body[body.find("\"results\"")?..];
            Some(Place {
                query: query.to_string(),
                name: string_after(results, "name")?,
                lat: number_after(results, "latitude")?,
                lon: number_after(results, "longitude")?,
            })
        })();
        *place = Some(found.ok_or(FetchError::NotFound)?);
    }
    let p = place.as_ref().ok_or(FetchError::NotFound)?;
    let path = format!(
        "/v1/forecast?latitude={}&longitude={}&current=temperature_2m,weather_code,is_day&daily=temperature_2m_max,temperature_2m_min&hourly=temperature_2m,weather_code,is_day&forecast_days=2&timezone=auto&temperature_unit=celsius",
        p.lat, p.lon
    );
    let body = get("api.open-meteo.com", &path)?;
    parse_current(&body, &p.name).ok_or(FetchError::Failed)
}

fn parse_current(body: &str, city: &str) -> Option<Weather> {
    let current = &body[body.find("\"current\":{")?..];
    let temp = number_after(current, "temperature_2m")?.round() as i32;
    // `daily_units` repeats the key names, so start at the data block.
    let daily = body.find("\"daily\":{").map(|i| &body[i..]);
    let today = |key: &str| daily.and_then(|d| first_of_array(d, key)).map_or(temp, |v| v.round() as i32);
    Some(Weather {
        temp,
        code: number_after(current, "weather_code")? as u8,
        is_day: number_after(current, "is_day")? != 0.0,
        city: city.to_string(),
        high: today("temperature_2m_max").max(temp),
        low: today("temperature_2m_min").min(temp),
        hours: next_hours(body, temp, number_after(current, "weather_code")? as u8, number_after(current, "is_day")? != 0.0),
    })
}

fn number_after(json: &str, key: &str) -> Option<f64> {
    let start = json.find(&format!("\"{key}\":"))? + key.len() + 3;
    let rest = json[start..].trim_start();
    let end = rest.find(|c: char| !matches!(c, '-' | '+' | '.' | 'e' | 'E' | '0'..='9')).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// The text between the brackets of `"key":[...]`.
fn array_after<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let start = json.find(&format!("\"{key}\":["))? + key.len() + 4;
    let rest = &json[start..];
    Some(&rest[..rest.find(']')?])
}

fn numbers_in(json: &str, key: &str) -> Vec<f64> {
    array_after(json, key).map(|a| a.split(',').map(|n| n.trim().parse().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}

/// The current hour and the following ones from the hourly forecast, 8 cells.
/// Falls back to just the current conditions if the forecast is missing.
fn next_hours(body: &str, temp: i32, code: u8, is_day: bool) -> Vec<HourCell> {
    let now = || HourCell { label: "Now".into(), temp, code, is_day };
    let Some(hourly) = body.find("\"hourly\":{").map(|i| &body[i..]) else {
        return vec![now()];
    };
    let (temps, codes, days) = (numbers_in(hourly, "temperature_2m"), numbers_in(hourly, "weather_code"), numbers_in(hourly, "is_day"));
    // "2026-12-08T15:00": the hour is the two digits after the T.
    let hours: Vec<u16> = array_after(hourly, "time")
        .map(|a| a.split(',').filter_map(|t| t.trim().trim_matches('"').get(11..13)?.parse().ok()).collect())
        .unwrap_or_default();
    // Start at the cell for the current hour, which is the last hour that is not ahead of now.
    let this_hour = crate::clock::current_hour();
    let start = hours.iter().position(|&h| h == this_hour).unwrap_or(0);
    let cells: Vec<HourCell> = (start..hours.len().min(temps.len()).min(codes.len()).min(days.len()))
        .filter(|&i| !temps[i].is_nan())
        .take(8)
        .map(|i| HourCell {
            label: if i == start { "Now".into() } else { crate::clock::hour_label(hours[i]) },
            temp: temps[i].round() as i32,
            code: codes[i] as u8,
            is_day: days[i] != 0.0,
        })
        .collect();
    if cells.is_empty() { vec![now()] } else { cells }
}

/// The first number of `"key":[1.5,2.5]`.
fn first_of_array(json: &str, key: &str) -> Option<f64> {
    let start = json.find(&format!("\"{key}\":["))? + key.len() + 4;
    let rest = &json[start..];
    let end = rest.find(|c: char| !matches!(c, '-' | '+' | '.' | 'e' | 'E' | '0'..='9')).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

fn string_after(json: &str, key: &str) -> Option<String> {
    let start = json.find(&format!("\"{key}\":\""))? + key.len() + 4;
    let mut out = String::new();
    let mut chars = json[start..].chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => out.push(chars.next()?),
            c => out.push(c),
        }
    }
    None
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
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

fn get(host: &str, path: &str) -> std::result::Result<String, String> {
    let fail = |e: Error| e.message();
    unsafe {
        let session = Handle(WinHttpOpen(w!("WinHTTP"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
        if session.0.is_null() {
            return Err("WinHttpOpen failed".into());
        }
        WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 10000).map_err(fail)?;

        let host = HSTRING::from(host);
        let connection = Handle(WinHttpConnect(session.0, PCWSTR(host.as_ptr()), 443, 0));
        if connection.0.is_null() {
            return Err("connect failed".into());
        }
        let path = HSTRING::from(path);
        let request = Handle(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            return Err("request failed".into());
        }

        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(fail)?;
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
            return Err(format!("HTTP {status}"));
        }

        let mut body = Vec::new();
        loop {
            let mut available = 0u32;
            WinHttpQueryDataAvailable(request.0, &mut available).map_err(fail)?;
            if available == 0 || body.len() > 256 * 1024 {
                break;
            }
            let mut chunk = vec![0u8; available.min(64 * 1024) as usize];
            let mut read = 0u32;
            WinHttpReadData(request.0, chunk.as_mut_ptr() as *mut c_void, chunk.len() as u32, &mut read).map_err(fail)?;
            body.extend_from_slice(&chunk[..read as usize]);
        }
        String::from_utf8(body).map_err(|_| "bad encoding".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORECAST: &str = r#"{"latitude":51.49,"current_units":{"time":"iso8601","temperature_2m":"°C","weather_code":"wmo code","is_day":""},"current":{"time":"2026-12-08T15:00","interval":900,"temperature_2m":9.4,"weather_code":3,"is_day":1},"daily_units":{"time":"iso8601","temperature_2m_max":"°C","temperature_2m_min":"°C"},"daily":{"time":["2026-12-08"],"temperature_2m_max":[10.6,12.0],"temperature_2m_min":[5.8,4.0]}}"#;

    /// Talks to the real service: `cargo test -- --ignored live`.
    #[test]
    #[ignore]
    fn live_fetch() {
        let mut place = None;
        let w = fetch_city("Paris", &mut place).ok().expect("fetch failed");
        println!("{w:?}");
        assert_eq!(w.city, "Paris");
        assert!((-40..=130).contains(&w.temp));
    }

    #[test]
    fn reads_the_current_block_not_the_units() {
        let w = parse_current(FORECAST, "London").unwrap();
        assert_eq!(w, Weather { temp: 9, code: 3, is_day: true, city: "London".into(), high: 11, low: 6, hours: vec![HourCell { label: "Now".into(), temp: 9, code: 3, is_day: true }] });
    }

    #[test]
    fn the_hourly_forecast_becomes_cells_from_the_current_hour() {
        let hour = crate::clock::current_hour();
        let times: Vec<String> = (0..10).map(|i| format!("\"2026-12-08T{:02}:00\"", (hour + i) % 24)).collect();
        let body = format!(
            r#"{{"current":{{"temperature_2m":9.4,"weather_code":3,"is_day":1}},"hourly_units":{{"temperature_2m":"C"}},"hourly":{{"time":[{}],"temperature_2m":[9.4,10.2,11.6,12.0,-1.4,3.0,4.0,5.0,6.0,7.0],"weather_code":[3,3,61,61,0,0,1,2,3,3],"is_day":[1,1,1,0,0,0,0,0,0,1]}}}}"#,
            times.join(",")
        );
        let cells = next_hours(&body, 9, 3, true);
        assert_eq!(cells.len(), 8);
        assert_eq!((cells[0].label.as_str(), cells[0].temp, cells[0].code), ("Now", 9, 3));
        assert_eq!((cells[2].temp, cells[2].code), (12, 61));
        assert_eq!((cells[4].temp, cells[4].is_day), (-1, false));
    }

    #[test]
    fn negative_and_rounded_temperatures() {
        let body = r#"{"current":{"temperature_2m":-3.6,"weather_code":71,"is_day":0}}"#;
        let w = parse_current(body, "Oslo").unwrap();
        assert_eq!((w.temp, w.is_day), (-4, false));
    }

    #[test]
    fn reads_the_first_geocoding_result() {
        let body = r#"{"results":[{"id":1,"name":"Paris","latitude":48.85341,"longitude":-2.3488,"country":"France"}]}"#;
        let results = &body[body.find("\"results\"").unwrap()..];
        assert_eq!(string_after(results, "name").as_deref(), Some("Paris"));
        assert_eq!(number_after(results, "latitude"), Some(48.85341));
        assert_eq!(number_after(results, "longitude"), Some(-2.3488));
    }

    #[test]
    fn strings_keep_escaped_quotes() {
        assert_eq!(string_after(r#"{"name":"a\"b"}"#, "name").as_deref(), Some("a\"b"));
        assert_eq!(string_after(r#"{"name":"open"#, "name"), None);
    }

    #[test]
    fn missing_fields_are_none() {
        assert!(parse_current(r#"{"current":{"temperature_2m":1.0}}"#, "x").is_none());
        assert!(parse_current("{}", "x").is_none());
    }

    #[test]
    fn city_names_are_percent_encoded() {
        assert_eq!(encode("São Paulo"), "S%C3%A3o%20Paulo");
        assert_eq!(encode("York-1"), "York-1");
    }

    #[test]
    fn backoff_doubles_up_to_thirty_minutes() {
        let mins: Vec<u64> = (1..=8).map(|f| backoff(f).as_secs() / 60).collect();
        assert_eq!(mins, [1, 2, 4, 8, 16, 30, 30, 30]);
    }

    #[test]
    fn codes_map_to_icons_and_labels() {
        assert_eq!(kind(0), Kind::Clear);
        assert_eq!(kind(63), Kind::Rain);
        assert_eq!(kind(73), Kind::Snow);
        assert_eq!(kind(96), Kind::Storm);
        assert_eq!(kind(3), Kind::Cloudy);
        assert_eq!(label(2), "Partly cloudy");
        assert_eq!(label(200), "Cloudy");
    }
}
