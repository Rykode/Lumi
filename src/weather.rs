use std::ffi::c_void;
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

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
    /// Every hour of the forecast (today and tomorrow).
    pub hours: Vec<HourCell>,
    /// Which of them was the current hour when this was fetched, and how far into it.
    pub now_index: usize,
    pub minute: u32,
    /// The city's hour of the day at the fetch.
    pub hour: u32,
    /// Today's sunrise and sunset, in minutes after the city's midnight (none in polar day or night).
    pub sunrise: Option<u32>,
    pub sunset: Option<u32>,
    /// What it feels like, in Celsius.
    pub feels: i32,
    /// Relative humidity, percent.
    pub humidity: Option<u32>,
    /// Wind speed in km/h and the direction it blows from, in degrees.
    pub wind_kmh: Option<u32>,
    pub wind_from: Option<u32>,
    /// Sea level pressure, hPa.
    pub pressure: Option<u32>,
    /// Today's highest UV index and chance of rain, percent.
    pub uv: Option<f32>,
    pub rain_chance: Option<u32>,
    pub fetched: Instant,
}

impl Weather {
    /// Minutes after midnight in the city right now.
    pub fn city_minutes(&self) -> u32 {
        (self.hour * 60 + self.minute + (self.fetched.elapsed().as_secs() / 60) as u32) % 1440
    }

    /// The current hour and the next seven, moved on as time passes since the fetch.
    pub fn upcoming(&self) -> &[HourCell] {
        let passed = ((u64::from(self.minute) * 60 + self.fetched.elapsed().as_secs()) / 3600) as usize;
        let start = (self.now_index + passed).min(self.hours.len().saturating_sub(1));
        &self.hours[start..(start + 8).min(self.hours.len())]
    }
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
        let mut last_good: Option<(SystemTime, Weather, String)> = None;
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
                    last_good = Some((SystemTime::now(), weather.clone(), used.clone().unwrap_or_default()));
                    (Report::Ready(weather), FRESH_FOR)
                }
                Some(Err(FetchError::NotFound)) => (Report::UnknownCity, FRESH_FOR),
                Some(Err(FetchError::Failed)) => {
                    failures += 1;
                    // Keep the last good report until it is old.
                    let report = match &last_good {
                        Some((at, w, was)) if at.elapsed().is_ok_and(|age| age <= STALE_AFTER) && used.as_deref() == Some(was.as_str()) => Report::Ready(w.clone()),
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
        "/v1/forecast?latitude={}&longitude={}&current=temperature_2m,weather_code,is_day,apparent_temperature,relative_humidity_2m,wind_speed_10m,wind_direction_10m,pressure_msl&daily=temperature_2m_max,temperature_2m_min,sunrise,sunset,uv_index_max,precipitation_probability_max&hourly=temperature_2m,weather_code,is_day&forecast_days=2&timezone=auto&temperature_unit=celsius",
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
    let code = number_after(current, "weather_code")? as u8;
    let is_day = number_after(current, "is_day")? != 0.0;
    // The city's own date and time, from the same response, so "now" is right in any time zone.
    let reported = string_after(current, "time").unwrap_or_default();
    let minute: u32 = reported.get(14..16).and_then(|m| m.parse().ok()).unwrap_or(0);
    let (hours, now_index) = hourly_cells(body, reported.get(..13).unwrap_or(""), temp, code, is_day);
    Some(Weather {
        temp,
        code,
        is_day,
        city: city.to_string(),
        high: today("temperature_2m_max").max(temp),
        low: today("temperature_2m_min").min(temp),
        hours,
        now_index,
        minute,
        hour: reported.get(11..13).and_then(|h| h.parse().ok()).unwrap_or(0),
        feels: number_after(current, "apparent_temperature").map_or(temp, |v| v.round() as i32),
        humidity: number_after(current, "relative_humidity_2m").map(|v| v.round().max(0.0) as u32),
        wind_kmh: number_after(current, "wind_speed_10m").map(|v| v.round().max(0.0) as u32),
        wind_from: number_after(current, "wind_direction_10m").map(|v| v.round().rem_euclid(360.0) as u32),
        pressure: number_after(current, "pressure_msl").map(|v| v.round().max(0.0) as u32),
        uv: daily.and_then(|d| first_of_array(d, "uv_index_max")).map(|v| v as f32),
        rain_chance: daily.and_then(|d| first_of_array(d, "precipitation_probability_max")).map(|v| v.round().clamp(0.0, 100.0) as u32),
        sunrise: daily.and_then(|d| clock_in_array(d, "sunrise")),
        sunset: daily.and_then(|d| clock_in_array(d, "sunset")),
        fetched: Instant::now(),
    })
}

/// The time of day of the first entry of `"key":["2026-12-08T07:44",...]`, in minutes.
fn clock_in_array(json: &str, key: &str) -> Option<u32> {
    let first = array_after(json, key)?.split(',').next()?.trim().trim_matches('"');
    let (h, m) = (first.get(11..13)?.parse::<u32>().ok()?, first.get(14..16)?.parse::<u32>().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// The compass point (N, NE, ...) the wind blows from.
pub fn compass(degrees: u32) -> &'static str {
    const POINTS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    POINTS[((degrees % 360 + 22) / 45 % 8) as usize]
}

/// The UV index in words.
pub fn uv_label(uv: f32) -> &'static str {
    match uv {
        v if v < 3.0 => "Low",
        v if v < 6.0 => "Moderate",
        v if v < 8.0 => "High",
        v if v < 11.0 => "Very high",
        _ => "Extreme",
    }
}

/// How high the sun is at `minute` of the day, as a wave: 0 at sunrise and sunset, 1 at solar noon,
/// below 0 (and shallower, to about -0.5) at night.
pub fn sun_height(minute: f32, sunrise: f32, sunset: f32) -> f32 {
    let w = std::f32::consts::TAU / 1440.0;
    let noon = (sunrise + sunset) / 2.0;
    let edge = (w * (sunset - sunrise) / 2.0).cos();
    let f = ((w * (minute - noon)).cos() - edge) / (1.0 - edge).max(0.05);
    if f >= 0.0 { f.min(1.0) } else { 0.5 * (f / 1.2).tanh() }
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

/// Every hour of the hourly forecast, and the index of the hour that `stamp` ("2026-12-08T15",
/// the city's current date and hour) falls in. The first matching hour takes the current conditions.
/// Without a forecast or a match there is one cell: now.
fn hourly_cells(body: &str, stamp: &str, temp: i32, code: u8, is_day: bool) -> (Vec<HourCell>, usize) {
    let now = || (vec![HourCell { label: "Now".into(), temp, code, is_day }], 0);
    let Some(hourly) = body.find("\"hourly\":{").map(|i| &body[i..]) else {
        return now();
    };
    let (temps, codes, days) = (numbers_in(hourly, "temperature_2m"), numbers_in(hourly, "weather_code"), numbers_in(hourly, "is_day"));
    let times: Vec<&str> = array_after(hourly, "time").map(|a| a.split(',').map(|t| t.trim().trim_matches('"')).collect()).unwrap_or_default();
    let count = times.len().min(temps.len()).min(codes.len()).min(days.len());
    let Some(now_index) = times[..count].iter().position(|t| t.get(..13) == Some(stamp)) else {
        return now();
    };
    let cells = (0..count)
        .map(|i| {
            // A null in the forecast becomes NaN; show such an hour as the previous one rather than as clear sky.
            let ok = !(temps[i].is_nan() || codes[i].is_nan() || days[i].is_nan());
            if i == now_index || !ok {
                let hour: u16 = times[i].get(11..13).and_then(|h| h.parse().ok()).unwrap_or(0);
                return HourCell { label: crate::clock::hour_label(hour), temp, code, is_day };
            }
            let hour: u16 = times[i].get(11..13).and_then(|h| h.parse().ok()).unwrap_or(0);
            HourCell { label: crate::clock::hour_label(hour), temp: temps[i].round() as i32, code: codes[i] as u8, is_day: days[i] != 0.0 }
        })
        .collect();
    (cells, now_index)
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
        assert_eq!((w.temp, w.code, w.is_day, w.high, w.low), (9, 3, true, 11, 6));
        assert_eq!(w.city, "London");
        // This sample has no hourly block, so there is one cell for now.
        assert_eq!(w.upcoming(), [HourCell { label: "Now".into(), temp: 9, code: 3, is_day: true }]);
    }

    fn hourly_body(now: &str) -> String {
        let times: Vec<String> = (0..24).map(|h| format!("\"2026-12-08T{h:02}:00\"")).collect();
        let temps: Vec<String> = (0..24).map(|h| format!("{}.4", h)).collect();
        format!(
            r#"{{"current":{{"time":"{now}","temperature_2m":9.4,"weather_code":61,"is_day":0}},"hourly_units":{{"temperature_2m":"C"}},"hourly":{{"time":[{}],"temperature_2m":[{}],"weather_code":[{}],"is_day":[{}]}}}}"#,
            times.join(","),
            temps.join(","),
            vec!["3"; 24].join(","),
            vec!["1"; 24].join(","),
        )
    }

    #[test]
    fn now_is_the_cities_hour_taken_from_the_same_response() {
        // The city is at 22:10 whatever this PC's clock says.
        let w = parse_current(&hourly_body("2026-12-08T22:10"), "Paris").unwrap();
        assert_eq!((w.now_index, w.minute), (22, 10));
        let cells = w.upcoming();
        assert_eq!(cells.len(), 2, "only 22:00 and 23:00 are left of the forecast");
        // The current hour shows the current conditions, not the hourly guess.
        assert_eq!((cells[0].temp, cells[0].code, cells[0].is_day), (9, 61, false));
        assert_eq!((cells[1].temp, cells[1].code), (23, 3));
    }

    #[test]
    fn upcoming_moves_on_as_the_forecast_ages() {
        let mut w = parse_current(&hourly_body("2026-12-08T10:50"), "Paris").unwrap();
        assert_eq!(w.upcoming().len(), 8);
        assert_eq!(w.upcoming()[1].temp, 11);
        // 20 minutes later the hour has rolled over; two hours later it is two further on.
        w.fetched = Instant::now() - Duration::from_secs(20 * 60);
        assert_eq!(w.upcoming()[1].temp, 12);
        w.fetched = Instant::now() - Duration::from_secs(2 * 3600);
        assert_eq!(w.upcoming()[1].temp, 13);
        w.fetched = Instant::now() - Duration::from_secs(100 * 3600);
        assert_eq!(w.upcoming().len(), 1, "far past the forecast it keeps the last hour");
    }

    #[test]
    fn a_missing_match_or_a_null_does_not_invent_weather() {
        let (cells, i) = hourly_cells(&hourly_body("2026-12-08T10:00"), "2030-01-01T00", 5, 2, true);
        assert_eq!((cells.len(), i, cells[0].label.as_str()), (1, 0, "Now"));
        let nulled = hourly_body("2026-12-08T10:00").replacen("\"weather_code\":[3,", "\"weather_code\":[null,", 1);
        let (cells, _) = hourly_cells(&nulled, "2026-12-08T10", 9, 61, false);
        assert_eq!(cells[0].code, 61, "an unreadable hour keeps the current conditions");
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

    #[test]
    fn the_sun_wave_crosses_the_horizon_at_sunrise_and_sunset() {
        let (rise, set) = (524.0, 996.0);
        assert!(sun_height(rise, rise, set).abs() < 1e-4 && sun_height(set, rise, set).abs() < 1e-4);
        assert!((sun_height(760.0, rise, set) - 1.0).abs() < 1e-4, "highest at solar noon");
        assert!(sun_height(700.0, rise, set) > 0.0 && sun_height(300.0, rise, set) < 0.0);
        for t in 0..1440 {
            let h = sun_height(t as f32, rise, set);
            assert!((-0.5..=1.0).contains(&h), "{t}: {h}");
        }
        // A long summer day too.
        assert!(sun_height(60.0, 240.0, 1200.0) < 0.0 && sun_height(720.0, 240.0, 1200.0) > 0.9);
    }

    #[test]
    fn sunrise_and_sunset_are_read_from_the_daily_block() {
        let body = r#"{"daily":{"time":["2026-12-08"],"sunrise":["2026-12-08T07:44","2026-12-09T07:46"],"sunset":["2026-12-08T15:53","2026-12-09T15:52"]}}"#;
        let daily = &body[body.find("\"daily\":{").unwrap()..];
        assert_eq!(clock_in_array(daily, "sunrise"), Some(7 * 60 + 44));
        assert_eq!(clock_in_array(daily, "sunset"), Some(15 * 60 + 53));
        assert_eq!(clock_in_array(daily, "moonrise"), None);
        assert_eq!(clock_in_array(r#""sunrise":[null]"#, "sunrise"), None);
    }

    #[test]
    fn the_details_are_read_and_missing_ones_stay_empty() {
        let body = r#"{"current":{"time":"2026-12-08T15:00","temperature_2m":9.4,"weather_code":3,"is_day":1,"apparent_temperature":7.6,"relative_humidity_2m":81,"wind_speed_10m":14.4,"wind_direction_10m":315,"pressure_msl":1016.3},"daily":{"time":["2026-12-08"],"temperature_2m_max":[10.6],"temperature_2m_min":[5.8],"uv_index_max":[1.9],"precipitation_probability_max":[40]}}"#;
        let w = parse_current(body, "x").unwrap();
        assert_eq!((w.feels, w.humidity, w.wind_kmh, w.wind_from, w.pressure), (8, Some(81), Some(14), Some(315), Some(1016)));
        assert_eq!((w.uv, w.rain_chance), (Some(1.9), Some(40)));
        let bare = parse_current(r#"{"current":{"temperature_2m":4.0,"weather_code":1,"is_day":1}}"#, "x").unwrap();
        assert_eq!((bare.feels, bare.humidity, bare.wind_kmh, bare.uv, bare.rain_chance), (4, None, None, None, None));
    }

    #[test]
    fn compass_points_and_uv_words() {
        assert_eq!([compass(0), compass(22), compass(23), compass(90), compass(180), compass(315), compass(350), compass(359)], ["N", "N", "NE", "E", "S", "NW", "N", "N"]);
        assert_eq!([uv_label(0.0), uv_label(2.9), uv_label(3.0), uv_label(7.9), uv_label(10.0), uv_label(12.0)], ["Low", "Low", "Moderate", "High", "Very high", "Extreme"]);
    }
}
