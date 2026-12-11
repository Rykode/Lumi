//! Answers the search row gives without opening anything: a sum, a conversion of units or money, a timer, a
//! command such as locking the PC. Each shows as a row above the apps and files; Enter on it copies the answer,
//! starts the timer or runs the command.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::launcher::catalog::{Entry, Kind};

/// The row's payload is kept in `Entry::target` as `tag SEP payload SEP detail`.
const SEP: char = '\u{1}';

pub(crate) fn row(tag: &str, title: String, payload: &str, detail: &str) -> Entry {
    Entry { name: title, target: format!("{tag}{SEP}{payload}{SEP}{detail}"), kind: Kind::Instant }
}

/// Splits what `row` joined: the tag, the payload and the words that go on the right of the row.
pub fn parts(target: &str) -> Option<(&str, &str, &str)> {
    let mut p = target.splitn(3, SEP);
    Some((p.next()?, p.next()?, p.next()?))
}

// ---- Sums -------------------------------------------------------------------------------------

struct Parser<'a> {
    chars: Vec<char>,
    at: usize,
    _text: &'a str,
}

impl Parser<'_> {
    fn peek(&mut self) -> Option<char> {
        while self.chars.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
        self.chars.get(self.at).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn expr(&mut self) -> Option<f64> {
        let mut v = self.term()?;
        loop {
            if self.eat('+') {
                v += self.term()?;
            } else if self.eat('-') {
                v -= self.term()?;
            } else {
                return Some(v);
            }
        }
    }

    fn term(&mut self) -> Option<f64> {
        let mut v = self.power()?;
        loop {
            match self.peek() {
                Some('*' | '\u{d7}') => {
                    self.at += 1;
                    v *= self.power()?;
                }
                Some('/' | '\u{f7}') => {
                    self.at += 1;
                    v /= self.power()?;
                }
                _ => return Some(v),
            }
        }
    }

    fn power(&mut self) -> Option<f64> {
        let base = self.unary()?;
        if self.eat('^') { Some(base.powf(self.power()?)) } else { Some(base) }
    }

    fn unary(&mut self) -> Option<f64> {
        if self.eat('-') {
            return Some(-self.unary()?);
        }
        if self.eat('+') {
            return self.unary();
        }
        let v = self.primary()?;
        // 50% is a half.
        if self.eat('%') { Some(v / 100.0) } else { Some(v) }
    }

    fn primary(&mut self) -> Option<f64> {
        if self.eat('(') {
            let v = self.expr()?;
            return self.eat(')').then_some(v);
        }
        let c = self.peek()?;
        if c.is_ascii_digit() || c == '.' {
            let start = self.at;
            while self.chars.get(self.at).is_some_and(|c| c.is_ascii_digit() || *c == '.' || *c == ',') {
                self.at += 1;
            }
            let text: String = self.chars[start..self.at].iter().filter(|c| **c != ',').collect();
            return text.parse().ok();
        }
        if c.is_ascii_alphabetic() {
            let start = self.at;
            while self.chars.get(self.at).is_some_and(|c| c.is_ascii_alphabetic()) {
                self.at += 1;
            }
            let name: String = self.chars[start..self.at].iter().collect::<String>().to_lowercase();
            match name.as_str() {
                "pi" => return Some(std::f64::consts::PI),
                "e" => return Some(std::f64::consts::E),
                _ => {}
            }
            if !self.eat('(') {
                return None;
            }
            let v = self.expr()?;
            if !self.eat(')') {
                return None;
            }
            return match name.as_str() {
                "sqrt" => Some(v.sqrt()),
                "abs" => Some(v.abs()),
                "sin" => Some(v.to_radians().sin()),
                "cos" => Some(v.to_radians().cos()),
                "tan" => Some(v.to_radians().tan()),
                "ln" => Some(v.ln()),
                "log" => Some(v.log10()),
                "round" => Some(v.round()),
                "floor" => Some(v.floor()),
                "ceil" => Some(v.ceil()),
                _ => None,
            };
        }
        None
    }
}

/// The value of a sum such as `12*(3+4)` or `2^10`, when what is typed is one.
pub fn calculate(text: &str) -> Option<f64> {
    let text = text.trim().trim_end_matches('=').trim();
    let has_digit = text.chars().any(|c| c.is_ascii_digit());
    // Something that does an operation, not a bare number, a date or a version.
    let works = text.chars().any(|c| "+-*/^%()\u{d7}\u{f7}".contains(c)) || text.contains("pi") || text.contains('(');
    let date = text.len() >= 8 && text.matches('-').count() == 2 && text.chars().all(|c| c.is_ascii_digit() || c == '-');
    if !has_digit || !works || date {
        return None;
    }
    let mut p = Parser { chars: text.chars().collect(), at: 0, _text: text };
    let v = p.expr()?;
    (p.peek().is_none() && v.is_finite()).then_some(v)
}

/// A number the way it is written out: no stray zeros, at most ten digits.
pub fn show_number(v: f64) -> String {
    show_digits(v, 10)
}

/// A number with at most `sig` significant digits.
pub fn show_digits(v: f64, sig: i32) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    if v.abs() >= 1e15 || v.abs() < 1e-9 {
        return format!("{v:e}");
    }
    let digits = (sig - (v.abs().log10().floor() as i32 + 1)).clamp(0, 12) as usize;
    let text = format!("{v:.digits$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
}

// ---- Units ------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Length,
    Mass,
    Volume,
    Data,
    Time,
    Speed,
    Area,
    Temperature,
}

/// Names a unit goes by, the group, how many of the group's base unit it is, and how it is shown.
const UNITS: &[(&[&str], Group, f64, &str)] = &[
    (&["mm", "millimeter", "millimeters", "millimetre", "millimetres"], Group::Length, 0.001, "mm"),
    (&["cm", "centimeter", "centimeters", "centimetre", "centimetres"], Group::Length, 0.01, "cm"),
    (&["m", "meter", "meters", "metre", "metres"], Group::Length, 1.0, "m"),
    (&["km", "kilometer", "kilometers", "kilometre", "kilometres"], Group::Length, 1000.0, "km"),
    (&["in", "inch", "inches"], Group::Length, 0.0254, "in"),
    (&["ft", "foot", "feet"], Group::Length, 0.3048, "ft"),
    (&["yd", "yard", "yards"], Group::Length, 0.9144, "yd"),
    (&["mi", "mile", "miles"], Group::Length, 1609.344, "mi"),
    (&["mg", "milligram", "milligrams"], Group::Mass, 1e-6, "mg"),
    (&["g", "gram", "grams"], Group::Mass, 0.001, "g"),
    (&["kg", "kilo", "kilos", "kilogram", "kilograms"], Group::Mass, 1.0, "kg"),
    (&["t", "tonne", "tonnes"], Group::Mass, 1000.0, "t"),
    (&["oz", "ounce", "ounces"], Group::Mass, 0.028349523125, "oz"),
    (&["lb", "lbs", "pound", "pounds"], Group::Mass, 0.45359237, "lb"),
    (&["ml", "milliliter", "milliliters", "millilitre", "millilitres"], Group::Volume, 0.001, "ml"),
    (&["l", "liter", "liters", "litre", "litres"], Group::Volume, 1.0, "l"),
    (&["tsp", "teaspoon", "teaspoons"], Group::Volume, 0.00492892159375, "tsp"),
    (&["tbsp", "tablespoon", "tablespoons"], Group::Volume, 0.01478676478125, "tbsp"),
    (&["cup", "cups"], Group::Volume, 0.2365882365, "cups"),
    (&["pt", "pint", "pints"], Group::Volume, 0.473176473, "pt"),
    (&["qt", "quart", "quarts"], Group::Volume, 0.946352946, "qt"),
    (&["gal", "gallon", "gallons"], Group::Volume, 3.785411784, "gal"),
    (&["byte", "bytes"], Group::Data, 1.0, "bytes"),
    (&["kb", "kilobyte", "kilobytes"], Group::Data, 1e3, "KB"),
    (&["mb", "megabyte", "megabytes"], Group::Data, 1e6, "MB"),
    (&["gb", "gigabyte", "gigabytes"], Group::Data, 1e9, "GB"),
    (&["tb", "terabyte", "terabytes"], Group::Data, 1e12, "TB"),
    (&["kib"], Group::Data, 1024.0, "KiB"),
    (&["mib"], Group::Data, 1_048_576.0, "MiB"),
    (&["gib"], Group::Data, 1_073_741_824.0, "GiB"),
    (&["tib"], Group::Data, 1_099_511_627_776.0, "TiB"),
    (&["ms", "millisecond", "milliseconds"], Group::Time, 0.001, "ms"),
    (&["s", "sec", "secs", "second", "seconds"], Group::Time, 1.0, "s"),
    (&["min", "mins", "minute", "minutes"], Group::Time, 60.0, "min"),
    (&["h", "hr", "hrs", "hour", "hours"], Group::Time, 3600.0, "h"),
    (&["day", "days"], Group::Time, 86_400.0, "days"),
    (&["week", "weeks", "wk"], Group::Time, 604_800.0, "weeks"),
    (&["m/s", "mps"], Group::Speed, 1.0, "m/s"),
    (&["km/h", "kph", "kmh", "kmph"], Group::Speed, 1.0 / 3.6, "km/h"),
    (&["mph", "mi/h"], Group::Speed, 0.44704, "mph"),
    (&["knot", "knots", "kn"], Group::Speed, 0.514444, "knots"),
    (&["sqm", "m2"], Group::Area, 1.0, "m\u{b2}"),
    (&["sqkm", "km2"], Group::Area, 1e6, "km\u{b2}"),
    (&["sqft", "ft2"], Group::Area, 0.09290304, "ft\u{b2}"),
    (&["acre", "acres"], Group::Area, 4046.8564224, "acres"),
    (&["ha", "hectare", "hectares"], Group::Area, 10_000.0, "ha"),
    (&["c", "\u{b0}c", "celsius"], Group::Temperature, 0.0, "\u{b0}C"),
    (&["f", "\u{b0}f", "fahrenheit"], Group::Temperature, 1.0, "\u{b0}F"),
    (&["k", "kelvin"], Group::Temperature, 2.0, "K"),
];

fn unit(name: &str) -> Option<&'static (&'static [&'static str], Group, f64, &'static str)> {
    let name = name.trim().to_lowercase();
    UNITS.iter().find(|u| u.0.contains(&name.as_str()))
}

fn to_celsius(v: f64, code: f64) -> f64 {
    match code as u8 {
        0 => v,
        1 => (v - 32.0) * 5.0 / 9.0,
        _ => v - 273.15,
    }
}

fn from_celsius(c: f64, code: f64) -> f64 {
    match code as u8 {
        0 => c,
        1 => c * 9.0 / 5.0 + 32.0,
        _ => c + 273.15,
    }
}

/// Splits `5 km to mi` into the number, the unit it is in and the unit asked for.
fn split_conversion(text: &str) -> Option<(f64, String, String)> {
    let text = text.trim().to_lowercase();
    let words: Vec<&str> = text.split_whitespace().collect();
    // "in" right after the number is the unit (5 in to cm), not the word between the two.
    let joiner = words.iter().enumerate().position(|(at, w)| at >= 1 && matches!(*w, "to" | "in" | "as" | "into" | "=") && !(*w == "in" && words[..at].iter().all(|x| x.parse::<f64>().is_ok())))?;
    let (left, right) = (&words[..joiner], &words[joiner + 1..]);
    if left.is_empty() || right.is_empty() {
        return None;
    }
    // The number comes first, with or without a space before the unit ("5 km", "5km").
    let left = left.join(" ");
    let end = left.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+'))).filter(|&e| e > 0)?;
    let value = left[..end].replace(',', "").parse::<f64>().ok()?;
    let from = left[end..].trim().to_string();
    if from.is_empty() {
        return None;
    }
    Some((value, from, right.join(" ")))
}

/// "5 km to mi" as "3.10686 mi".
pub fn convert_units(text: &str) -> Option<(String, String)> {
    let (value, from, to) = split_conversion(text)?;
    let (a, b) = (unit(&from)?, unit(&to)?);
    if a.1 != b.1 {
        return None;
    }
    let out = if a.1 == Group::Temperature { from_celsius(to_celsius(value, a.2), b.2) } else { value * a.2 / b.2 };
    Some((format!("{} {}", show_digits(out, 6), b.3), format!("{} {}", show_number(value), a.3)))
}

// ---- Time zones -------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Dst {
    None,
    Us,
    Eu,
}

/// Zone names with their standard offset from UTC in minutes. A name stands for the whole zone, so PST in the
/// summer means Pacific time as it is then.
const ZONES: &[(&[&str], i32, Dst)] = &[
    (&["pst", "pdt", "pt"], -480, Dst::Us),
    (&["mst", "mdt", "mt"], -420, Dst::Us),
    (&["cst", "cdt", "ct"], -360, Dst::Us),
    (&["est", "edt", "et"], -300, Dst::Us),
    (&["akst", "akdt"], -540, Dst::Us),
    (&["hst"], -600, Dst::None),
    (&["utc", "gmt", "z"], 0, Dst::None),
    (&["bst", "uk", "london"], 0, Dst::Eu),
    (&["cet", "cest"], 60, Dst::Eu),
    (&["eet", "eest"], 120, Dst::Eu),
    (&["wat"], 60, Dst::None),
    (&["sast", "cat"], 120, Dst::None),
    (&["msk", "eat"], 180, Dst::None),
    (&["gst", "uae", "dubai"], 240, Dst::None),
    (&["pkt", "karachi"], 300, Dst::None),
    (&["ist", "india"], 330, Dst::None),
    (&["bdt"], 360, Dst::None),
    (&["ict", "wib"], 420, Dst::None),
    (&["sgt", "hkt", "awst", "china", "singapore"], 480, Dst::None),
    (&["jst", "kst", "tokyo"], 540, Dst::None),
    (&["aest"], 600, Dst::None),
    (&["aedt"], 660, Dst::None),
    (&["nzst"], 720, Dst::None),
];

/// Days since 1970-01-01 to (year, month, day).
pub(crate) fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((yoe + era * 400) + i64::from(month <= 2), month, day)
}

pub(crate) fn days_from(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if month > 2 { month - 3 } else { month + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The day of the week, 0 for Sunday.
pub(crate) fn weekday(days: i64) -> i64 {
    (days + 4).rem_euclid(7)
}

/// The `n`th Sunday of a month (1 first), or the last when `n` is 0.
fn sunday(year: i64, month: u32, n: u32) -> i64 {
    if n == 0 {
        let next = if month == 12 { days_from(year + 1, 1, 1) } else { days_from(year, month + 1, 1) };
        return next - 1 - weekday(next - 1);
    }
    let first = days_from(year, month, 1);
    first + (7 - weekday(first)) % 7 + 7 * i64::from(n - 1)
}

/// Whether summer time is on in the zone's region on `day` (to the day).
fn summer(dst: Dst, day: i64) -> bool {
    let (year, _, _) = civil(day);
    match dst {
        Dst::None => false,
        Dst::Us => day >= sunday(year, 3, 2) && day < sunday(year, 11, 1),
        Dst::Eu => day >= sunday(year, 3, 0) && day < sunday(year, 10, 0),
    }
}

fn zone_offset(name: &str, day: i64) -> Option<i32> {
    let (_, std, dst) = ZONES.iter().find(|z| z.0.contains(&name))?;
    Some(std + if summer(*dst, day) { 60 } else { 0 })
}

/// "11am", "11:30", "9 pm" as minutes into the day and whether it was written with am or pm, taking the
/// words after it when the am or pm stands apart.
pub(crate) fn parse_clock<'a>(words: &'a [&'a str]) -> Option<(i32, bool, usize)> {
    let first = *words.first()?;
    let split = first.find(|c: char| !(c.is_ascii_digit() || c == ':')).unwrap_or(first.len());
    let (digits, mut suffix) = first.split_at(split);
    let mut used = 1;
    if suffix.is_empty() && matches!(words.get(1), Some(&"am" | &"pm")) {
        suffix = words[1];
        used = 2;
    }
    let (h, m) = match digits.split_once(':') {
        Some((h, m)) => (h.parse::<i32>().ok()?, m.parse::<i32>().ok()?),
        None => (digits.parse::<i32>().ok()?, 0),
    };
    let twelve = match suffix {
        "" => false,
        "am" | "pm" => true,
        _ => return None,
    };
    // A bare number is not a time of day: it needs the am or pm, or the colon.
    if !twelve && !digits.contains(':') {
        return None;
    }
    if m > 59 || if twelve { !(1..=12).contains(&h) } else { h > 23 } {
        return None;
    }
    let h = if twelve { h % 12 + if suffix == "pm" { 12 } else { 0 } } else { h };
    Some((h * 60 + m, twelve, used))
}

pub(crate) fn show_clock(minutes: i32, twelve: bool) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    if twelve {
        format!("{}:{m:02} {}", if h % 12 == 0 { 12 } else { h % 12 }, if h < 12 { "AM" } else { "PM" })
    } else {
        format!("{h:02}:{m:02}")
    }
}

/// "11 am pst in pkt" as the time there, with the day it falls on; "11 am pst" alone gives your own time.
pub fn convert_time(text: &str) -> Option<(String, String)> {
    let (secs, local) = (SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() as i64, local_offset());
    convert_time_on(text, secs.div_euclid(86_400), local)
}

/// Your offset from UTC now, in minutes.
pub(crate) fn local_offset() -> i32 {
    use windows::Win32::System::Time::GetTimeZoneInformation;
    let mut info = Default::default();
    let id = unsafe { GetTimeZoneInformation(&mut info) };
    // 2 is "daylight time in effect".
    -(info.Bias + if id == 2 { info.DaylightBias } else { info.StandardBias })
}

fn convert_time_on(text: &str, day: i64, local: i32) -> Option<(String, String)> {
    let lower = text.trim().to_lowercase();
    let mut words: Vec<&str> = lower.split_whitespace().collect();
    while matches!(words.first(), Some(&("what" | "time" | "is" | "convert" | "whats" | "what's"))) {
        words.remove(0);
    }
    let (clock, twelve, used) = parse_clock(&words)?;
    let rest = &words[used..];
    let (from, rest) = rest.split_first()?;
    let from_off = zone_offset(from, day)?;
    let (to_off, to_name) = match rest {
        [] => (local, "your time".to_string()),
        [join, to] if matches!(*join, "to" | "in" | "into" | "as" | "->" | "=") => {
            if matches!(*to, "local" | "here" | "me" | "mine") {
                (local, "your time".to_string())
            } else {
                (zone_offset(to, day)?, to.to_uppercase())
            }
        }
        _ => return None,
    };
    let there = clock - from_off + to_off;
    let shift = there.div_euclid(1440);
    let when = match shift {
        0 => "same day",
        1 => "next day",
        -1 => "previous day",
        _ => return None,
    };
    let answer = format!("{} {}", show_clock(there.rem_euclid(1440), twelve), if to_name == "your time" { String::new() } else { to_name.clone() }).trim().to_string();
    let was = format!("{} {}", show_clock(clock, twelve), from.to_uppercase());
    Some((answer, format!("{was} \u{b7} {when}")))
}

// ---- Money ------------------------------------------------------------------------------------

/// What one US dollar buys, by currency code, and when it was fetched.
static RATES: Mutex<Option<(u64, HashMap<String, f64>)>> = Mutex::new(None);
static LAST_TRY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FETCHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const FRESH: u64 = 12 * 3600;

fn rates_file() -> Option<std::path::PathBuf> {
    Some(std::path::Path::new(&std::env::var_os("APPDATA")?).join("Lumi").join("rates.txt"))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn parse_rates_file(text: &str) -> Option<(u64, HashMap<String, f64>)> {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    let stamp = lines.next()?.trim().parse().ok()?;
    let map: HashMap<String, f64> = lines.filter_map(|l| l.split_once(' ').and_then(|(k, v)| Some((k.to_string(), v.trim().parse().ok()?)))).collect();
    (!map.is_empty()).then_some((stamp, map))
}

fn parse_rates_json(body: &str) -> Option<HashMap<String, f64>> {
    let json = crate::json::parse(body)?;
    match json.get("rates")? {
        crate::json::Json::Obj(fields) => Some(fields.iter().filter_map(|(k, v)| Some((k.clone(), v.num()?))).collect()),
        _ => None,
    }
}

/// Makes sure the rates are loaded, and fetched again on a thread of their own when they are old.
fn ensure_rates() {
    if cfg!(test) {
        return;
    }
    let mut slot = RATES.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_none() {
        *slot = rates_file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| parse_rates_file(&t));
    }
    let stale = slot.as_ref().is_none_or(|(at, _)| now().saturating_sub(*at) > FRESH);
    // After a failed try nothing is asked again for a minute, however often the rows are drawn.
    let rested = now().saturating_sub(LAST_TRY.load(std::sync::atomic::Ordering::Relaxed)) >= 60;
    if stale && rested && !FETCHING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        LAST_TRY.store(now(), std::sync::atomic::Ordering::Relaxed);
        std::thread::spawn(|| {
            if let Ok(body) = crate::calendar_feed::fetch("https://open.er-api.com/v6/latest/USD")
                && let Some(map) = parse_rates_json(&body)
                && map.contains_key("EUR")
            {
                if let Some(file) = rates_file() {
                    let mut text = format!("{}\n", now());
                    for (k, v) in &map {
                        text.push_str(&format!("{k} {v}\n"));
                    }
                    let _ = std::fs::write(file, text);
                }
                *RATES.lock().unwrap_or_else(|e| e.into_inner()) = Some((now(), map));
                crate::launcher::state::wake();
            }
            FETCHING.store(false, std::sync::atomic::Ordering::SeqCst);
        });
    }
}

/// Money with the rates given: `amount` of `from` in `to`.
fn money_with(rates: &HashMap<String, f64>, amount: f64, from: &str, to: &str) -> Option<f64> {
    Some(amount / rates.get(&from.to_uppercase())? * rates.get(&to.to_uppercase())?)
}

/// "250 usd to pkr" as "69,550 PKR".
pub fn convert_money(text: &str) -> Option<(String, String)> {
    let (value, from, to) = split_conversion(text)?;
    let is_code = |c: &str| c.len() == 3 && c.chars().all(|x| x.is_ascii_alphabetic());
    if !is_code(&from) || !is_code(&to) || unit(&from).is_some() || unit(&to).is_some() {
        return None;
    }
    ensure_rates();
    let slot = RATES.lock().unwrap_or_else(|e| e.into_inner());
    let (_, rates) = slot.as_ref()?;
    let out = money_with(rates, value, &from, &to)?;
    let shown = if out.abs() >= 100.0 { format!("{}", out.round() as i64) } else { format!("{out:.2}") };
    Some((format!("{shown} {}", to.to_uppercase()), format!("{} {}", show_number(value), from.to_uppercase())))
}

// ---- Timers -----------------------------------------------------------------------------------

/// How long a typed length is, in seconds: `10m`, `1h30m`, `90s`, `25` (minutes), `1.5h`.
pub fn parse_length(text: &str) -> Option<u64> {
    let text = text.trim().to_lowercase().replace(' ', "");
    if text.is_empty() {
        return None;
    }
    let (mut total, mut number, mut any) = (0.0f64, String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() || c == '.' {
            number.push(c);
            continue;
        }
        let mut word = c.to_string();
        while let Some(n) = chars.peek().filter(|n| n.is_ascii_alphabetic()) {
            word.push(*n);
            chars.next();
        }
        let n: f64 = number.parse().ok()?;
        number.clear();
        total += n * match word.as_str() {
            "h" | "hr" | "hrs" | "hour" | "hours" => 3600.0,
            "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
            "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
            _ => return None,
        };
        any = true;
    }
    if !number.is_empty() {
        // A bare number is minutes.
        total += number.parse::<f64>().ok()? * if any { 1.0 } else { 60.0 };
    }
    (1.0..=24.0 * 3600.0).contains(&total).then_some(total.round() as u64)
}

/// What a typed text asks of the timers.
#[derive(Debug, PartialEq)]
pub enum TimerAsk {
    Start { secs: u64, label: String },
    List,
}

pub fn parse_timer(text: &str) -> Option<TimerAsk> {
    let t = text.trim().to_lowercase();
    if t == "timers" {
        return Some(TimerAsk::List);
    }
    if t == "pomodoro" || t == "focus" {
        return Some(TimerAsk::Start { secs: 25 * 60, label: "Focus".to_string() });
    }
    // "focus 45", "pomodoro 1h": a focus of the length asked.
    if let Some(length) = t.strip_prefix("focus ").or_else(|| t.strip_prefix("pomodoro ")) {
        return parse_length(length).filter(|s| *s >= 60).map(|secs| TimerAsk::Start { secs, label: "Focus".to_string() });
    }
    let t = t.strip_prefix("set ").unwrap_or(&t);
    let length = t.strip_prefix("timer").or_else(|| t.strip_suffix("timer")).map(str::trim)?;
    let secs = parse_length(length)?;
    Some(TimerAsk::Start { secs, label: String::new() })
}

pub struct Timer {
    pub id: u64,
    pub ends: Instant,
    pub label: String,
    pub secs: u64,
}

thread_local! {
    static TIMERS: std::cell::RefCell<Vec<Timer>> = const { std::cell::RefCell::new(Vec::new()) };
    static NEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
}

pub fn start_timer(secs: u64, label: &str, at: Instant) {
    let id = NEXT.get();
    NEXT.set(id + 1);
    TIMERS.with(|t| t.borrow_mut().push(Timer { id, ends: at + Duration::from_secs(secs), label: label.to_string(), secs }));
}

pub fn cancel_timer(id: u64) {
    TIMERS.with(|t| t.borrow_mut().retain(|x| x.id != id));
}

/// The timers that have run out, taken off the list.
pub fn due(at: Instant) -> Vec<Timer> {
    TIMERS.with(|t| {
        let mut t = t.borrow_mut();
        let (done, running): (Vec<Timer>, Vec<Timer>) = std::mem::take(&mut *t).into_iter().partition(|x| x.ends <= at);
        *t = running;
        done
    })
}

fn running(at: Instant) -> Vec<(u64, String, u64)> {
    TIMERS.with(|t| t.borrow().iter().map(|x| (x.id, x.label.clone(), x.ends.saturating_duration_since(at).as_secs())).collect())
}

/// "1 h 30 min", "10 min", "45 s".
pub fn length_words(secs: u64) -> String {
    match (secs / 3600, secs / 60 % 60, secs % 60) {
        (0, 0, s) => format!("{s} s"),
        (0, m, 0) => format!("{m} min"),
        (0, m, s) => format!("{m} min {s} s"),
        (h, 0, 0) => format!("{h} h"),
        (h, m, _) => format!("{h} h {m} min"),
    }
}

/// "9:41" or "1:02:05".
pub fn countdown_text(secs: u64) -> String {
    if secs >= 3600 { format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60) } else { format!("{}:{:02}", secs / 60, secs % 60) }
}

// ---- Commands ---------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Command {
    Lock,
    Sleep,
    ToggleMute,
    ToggleDark,
    EmptyBin,
}

/// A command, its name, what it does, and the words that find it.
pub const COMMANDS: &[(Command, &str, &str, &[&str])] = &[
    (Command::Lock, "lock", "Lock the PC", &["lock"]),
    (Command::Sleep, "sleep", "Put the PC to sleep", &["sleep", "suspend"]),
    (Command::ToggleMute, "mute", "Mute or unmute the sound", &["mute", "unmute", "silence"]),
    (Command::ToggleDark, "dark mode", "Switch between dark and light mode", &["dark", "light", "theme", "night"]),
    (Command::EmptyBin, "empty recycle bin", "Empty the recycle bin", &["empty", "recycle", "bin", "trash"]),
];

impl Command {
    fn key(self) -> &'static str {
        match self {
            Command::Lock => "lock",
            Command::Sleep => "sleep",
            Command::ToggleMute => "mute",
            Command::ToggleDark => "dark",
            Command::EmptyBin => "bin",
        }
    }

    pub fn from_key(key: &str) -> Option<Command> {
        COMMANDS.iter().map(|c| c.0).find(|c| c.key() == key)
    }

    /// Whether it cannot be undone, so the first Enter only asks.
    pub fn asks_first(self) -> bool {
        matches!(self, Command::EmptyBin | Command::Sleep)
    }
}

/// The commands a text asks for: what is typed starts the command's name or one of the words that find it. The
/// words of the description do not count, or a word like "the" would match them all.
fn commands_for(text: &str) -> Vec<(Command, &'static str)> {
    let t = text.trim().to_lowercase();
    if t.len() < 3 {
        return Vec::new();
    }
    COMMANDS.iter().filter(|(_, name, _, words)| {
            // Every word typed starts a word of the name or one of the words that find the command.
            name.starts_with(&t) || t.split_whitespace().all(|typed| words.iter().copied().any(|w| w == typed || (typed.len() >= 4 && w.starts_with(typed))))
        }).map(|(c, _, about, _)| (*c, *about)).collect()
}

/// The rows for commands. They go under the apps and files, so a command is never what Enter picks when an app
/// has the name that was typed.
pub fn command_rows(text: &str) -> Vec<Entry> {
    let mut rows = crate::quick::tail(text);
    rows.extend(crate::sysops::rows(text));
    rows.extend(crate::kit::rows(text));
    rows.extend(commands_for(text).into_iter().map(|(command, about)| row("command", about.to_string(), command.key(), if command.asks_first() { "Press Enter twice" } else { "Enter runs it" })));
    rows
}

fn toggle_dark() {
    use windows::Win32::System::Registry::*;
    use windows::core::{PCWSTR, w};
    unsafe {
        let path = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        let mut key = HKEY::default();
        if RegCreateKeyExW(HKEY_CURRENT_USER, path, None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_READ | KEY_WRITE, None, &mut key, None).is_err() {
            return;
        }
        let mut value = 1u32;
        let mut size = 4u32;
        let mut kind = REG_VALUE_TYPE::default();
        let _ = RegQueryValueExW(key, w!("AppsUseLightTheme"), None, Some(&mut kind), Some(&mut value as *mut u32 as *mut u8), Some(&mut size));
        let flipped = u32::from(value == 0).to_le_bytes();
        for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            let _ = RegSetValueExW(key, name, None, REG_DWORD, Some(&flipped));
        }
        let _ = RegCloseKey(key);
        // Tells running apps the colours changed.
        use windows::Win32::{Foundation::{HWND, LPARAM, WPARAM}, UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE}};
        let setting = windows::core::HSTRING::from("ImmersiveColorSet");
        let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(setting.as_ptr() as isize), SMTO_ABORTIFHUNG, 1000, None);
        let _ = HWND::default();
    }
}

/// Runs a command.
pub fn run(command: Command) {
    if cfg!(test) {
        return;
    }
    match command {
        Command::Lock => unsafe {
            let _ = windows::Win32::System::Shutdown::LockWorkStation();
        },
        Command::Sleep => unsafe {
            let _ = windows::Win32::System::Power::SetSuspendState(0, 0, 0);
        },
        Command::ToggleMute => {
            if let Some(master) = crate::audio::master()
                && let Some((_, muted)) = crate::audio::master_state(&master)
            {
                unsafe {
                    let _ = master.SetMute(!muted, std::ptr::null());
                }
            }
        }
        Command::ToggleDark => toggle_dark(),
        Command::EmptyBin => unsafe {
            use windows::Win32::UI::Shell::{SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW};
            let _ = SHEmptyRecycleBinW(None, windows::core::PCWSTR::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND);
        },
    }
}

thread_local! {
    /// A command that asked to be confirmed, and when.
    static PENDING: std::cell::Cell<Option<(Command, Instant)>> = const { std::cell::Cell::new(None) };
    /// What to say on the island about what was just done; the main loop takes it.
    static CHIPS: std::cell::RefCell<Vec<crate::live::Kind>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Something another thread has to say or copy: the interface's thread does it at its next look.
enum Later {
    Say(String, String),
    Copy(String, String, String),
}

static LATER: Mutex<Vec<Later>> = Mutex::new(Vec::new());

pub fn say_later(title: &str, detail: &str) {
    if let Ok(mut l) = LATER.lock() {
        l.push(Later::Say(title.to_string(), detail.to_string()));
    }
}

/// Puts `text` on the clipboard from the interface's thread, then says `title` and `detail`.
pub fn copy_later(text: &str, title: &str, detail: &str) {
    if let Ok(mut l) = LATER.lock() {
        l.push(Later::Copy(text.to_string(), title.to_string(), detail.to_string()));
    }
}

pub fn say(title: &str, detail: &str, long: bool) {
    CHIPS.with(|c| c.borrow_mut().push(crate::live::Kind::Message { title: title.to_string(), detail: detail.to_string(), long }));
}

/// The lines waiting to be shown on the island.
pub fn take_chips() -> Vec<crate::live::Kind> {
    CHIPS.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

/// Does what an instant row says. Whether it is done (a command that asks first is not, until the second Enter).
pub fn dispatch(target: &str, at: Instant, hwnd: windows::Win32::Foundation::HWND) -> bool {
    let Some((tag, payload, _)) = parts(target) else { return true };
    match tag {
        "calc" | "emoji" | "swatch" => {
            let text = payload.split('\u{2}').next().unwrap_or(payload);
            if crate::clipboard::put_text(hwnd, text) {
                say("Copied", text, false);
            }
        }
        "secret" => {
            if crate::clipboard::put_text(hwnd, payload) {
                say("Copied", "The password is on the clipboard", false);
            }
        }
        "url" => crate::launcher::launch::open(payload),
        "timer" => {
            let (secs, label) = payload.split_once('\u{2}').unwrap_or((payload, ""));
            if let Ok(secs) = secs.parse() {
                start_timer(secs, label, at);
                if label == "Focus" {
                    crate::window::SNOOZE.set(Some(crate::quiet::Snooze::Focus(secs.div_ceil(60) as u32)));
                    say("Focus on", &format!("{} without interruptions", length_words(secs)), false);
                } else {
                    say("Timer set", &length_words(secs), false);
                }
            }
        }
        "remind" => {
            let (at, what) = payload.split_once('\u{2}').unwrap_or((payload, ""));
            if let Ok(at) = at.parse::<u64>() {
                if crate::schedule::add(at, what) {
                    say("Reminder set", &when_text(at), false);
                } else {
                    say("Too many reminders", "Remove some with: reminders", false);
                }
            }
        }
        "unremind" => {
            if let Ok(id) = payload.parse() {
                crate::schedule::cancel(id);
                say("Reminder removed", "", false);
            }
        }
        "cancel" => {
            if let Ok(id) = payload.parse() {
                if TIMERS.with(|t| t.borrow().iter().any(|x| x.id == id && x.label == "Focus")) {
                    crate::window::SNOOZE.set(Some(crate::quiet::Snooze::EndFocus));
                }
                cancel_timer(id);
                say("Timer cancelled", "", false);
            }
        }
        "snap" | "volume" | "radio" | "kill" | "temp" | "grab" => return crate::sysops::run(tag, payload, at),
        "ask" => {
            if crate::chats::ask_fresh(payload) {
                crate::window::with_island(|i| {
                    i.page = crate::dashboard::Page::Chats;
                    i.hovered = true;
                });
            } else {
                say("Chats are busy", "Close one or wait for its answer", false);
            }
        }
        "snippet" => {
            if crate::clipboard::put_text(hwnd, payload) {
                // The keyboard goes back to the window the user was in first, or the paste would land in Lumi's field.
                crate::window::release_keyboard();
                crate::clipboard::paste_soon();
            }
        }
        "plugin" => crate::plugins::run_named(payload),
        "kitcmd" => crate::kit::run_action(&crate::kit::fill(payload), hwnd),
        "unplug" => {
            if !crate::sysops::confirmed(&format!("unplug{payload}"), at) {
                say("Sure?", "Press Enter again to remove it", false);
                return false;
            }
            say(if crate::kit::remove(payload) { "Plugin removed" } else { "Could not remove it" }, payload, false);
        }
        "command" => {
            let Some(command) = Command::from_key(payload) else { return true };
            if command.asks_first() {
                let confirmed = PENDING.get().is_some_and(|(c, when)| c == command && at.saturating_duration_since(when) < Duration::from_secs(6));
                if !confirmed {
                    PENDING.set(Some((command, at)));
                    say("Sure?", "Press Enter again", false);
                    return false;
                }
                PENDING.set(None);
            }
            run(command);
        }
        _ => {}
    }
    true
}

/// When a reminder goes off, as a sentence: "today at 5:00 PM", "in 12 min".
fn when_text(at: u64) -> String {
    let now = crate::schedule::now();
    if at <= now + 3600 {
        return format!("in {}", length_words(at.saturating_sub(now).max(1)));
    }
    let off = i64::from(local_offset());
    let (day_of, today) = ((at as i64 + off * 60).div_euclid(86_400), (now as i64 + off * 60).div_euclid(86_400));
    let minutes = ((at as i64 + off * 60).rem_euclid(86_400) / 60) as i32;
    let when = match day_of - today {
        0 => "today".to_string(),
        1 => "tomorrow".to_string(),
        d => format!("in {d} days"),
    };
    format!("{when} at {}", show_clock(minutes, true))
}

/// The timers that have run out: each is said on the island, and a sound plays.
pub fn finish_timers(at: Instant, hwnd: windows::Win32::Foundation::HWND) {
    let later = LATER.lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default();
    for item in later {
        match item {
            Later::Say(title, detail) => say(&title, &detail, true),
            Later::Copy(text, title, detail) => {
                if crate::clipboard::put_text(hwnd, &text) {
                    say(&title, &detail, true);
                } else {
                    say("Could not copy", "The clipboard was busy", true);
                }
            }
        }
    }
    for task in crate::tasks::due_now(crate::schedule::now()) {
        say("Task due", &task.text, true);
        crate::sound::play(&crate::sound::Sound::Windows("Notification.Reminder"));
    }
    for (reminder, late) in crate::schedule::due(crate::schedule::now()) {
        say(&reminder.text, if late { "Reminder (while Lumi was closed)" } else { "Reminder" }, true);
        crate::sound::play(&crate::sound::Sound::Windows("Notification.Reminder"));
    }
    for timer in due(at) {
        crate::mascot::cheer();
        if timer.label == "Focus" {
            say("Focus done", "Notifications are back. Take a break", true);
        } else {
            let title = if timer.label.is_empty() { "Timer done" } else { &timer.label };
            say(title, &length_words(timer.secs), true);
        }
        crate::sound::play(&crate::sound::Sound::Windows("Notification.Reminder"));
    }
}

// ---- The rows ---------------------------------------------------------------------------------

/// The rows a text earns above the apps and files.
pub fn answers(text: &str, at: Instant) -> Vec<Entry> {
    let text = text.trim();
    if text.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(v) = calculate(text) {
        let shown = show_number(v);
        out.push(row("calc", shown.clone(), &shown, &format!("{text} \u{b7} Enter copies")));
    } else if let Some((answer, was)) = convert_units(text).or_else(|| convert_time(text)) {
        out.push(row("calc", answer.clone(), &answer, &format!("{was} \u{b7} Enter copies")));
    } else if let Some(quick) = Some(crate::quick::answers(text)).filter(|q| !q.is_empty()) {
        out.extend(quick);
    } else if let Some((answer, was)) = convert_money(text) {
        out.push(row("calc", answer.clone(), &answer, &format!("{was} \u{b7} Enter copies")));
    }
    if text.eq_ignore_ascii_case("reminders") {
        let list = crate::schedule::pending();
        if list.is_empty() {
            out.push(row("none", "No reminders".to_string(), "", "Type remind 15m call mom"));
        }
        for r in list.into_iter().take(crate::dashboard::LAUNCH_ROWS) {
            out.push(row("unremind", r.text.clone(), &r.id.to_string(), &format!("{} \u{b7} Enter removes it", when_text(r.at))));
        }
    } else if let Some((at, what, label)) = crate::schedule::parse_ask(text, crate::schedule::now(), local_offset()) {
        out.push(row("remind", format!("Remind {label}: {what}"), &format!("{at}\u{2}{what}"), "Enter sets it"));
    }
    match parse_timer(text) {
        Some(TimerAsk::Start { secs, label }) => {
            let name = if label.is_empty() { format!("Timer for {}", length_words(secs)) } else { format!("{label}: {}", length_words(secs)) };
            let detail = if label == "Focus" { "Enter starts it and holds notifications" } else { "Enter starts it" };
            out.push(row("timer", name, &format!("{secs}\u{2}{label}"), detail));
        }
        Some(TimerAsk::List) => {
            let list = running(at);
            if list.is_empty() {
                out.push(row("none", "No timers running".to_string(), "", "Type timer 10m"));
            }
            for (id, label, left) in list {
                let name = if label.is_empty() { format!("{} left", countdown_text(left)) } else { format!("{label}: {} left", countdown_text(left)) };
                out.push(row("cancel", name, &id.to_string(), "Enter cancels it"));
            }
        }
        None => {}
    }
    out.extend(crate::plugins::rows(text));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every parser that reads a shape of text, so two of them never answer the same line.
    fn claims(text: &str) -> Vec<&'static str> {
        let mut who = Vec::new();
        if calculate(text).is_some() {
            who.push("calc");
        }
        if convert_units(text).is_some() {
            who.push("units");
        }
        if convert_time(text).is_some() {
            who.push("time");
        }
        if !crate::quick::answers(text).is_empty() {
            who.push("quick");
        }
        if parse_timer(text).is_some() {
            who.push("timer");
        }
        who
    }

    /// Words that start an app's name get at most two rows under the apps, so the apps are still there.
    #[test]
    fn a_trigger_word_alone_leaves_room_for_the_apps() {
        for word in ["win", "window", "move", "snap", "ip", "kill", "temp", "empty", "vol", "volume", "wifi", "bt", "bluetooth", "ocr", "grab", "scan", "read", "end", "quit", "g", "yt", "gh", "w", "so", "upper", "lower", "title", "trim", "reverse", "uuid", "password", "pw", "lorem", "md5", "base64", "count", "words", "remind", "reminders", "focus", "timer"] {
            assert!(command_rows(word).len() <= 2, "{word} would crowd the apps out: {} rows", command_rows(word).len());
        }
    }

    #[test]
    fn no_two_answers_claim_the_same_text() {
        let corpus = [
            "84", "12*(3+4)", "2^10", "sqrt(144)", "50%*200", "5 km to mi", "100 f to c", "255 in hex", "0xff in dec", "20% of 85",
            "tip 18% 64", "split 120 by 4", "11 am pst in pkt", "11am pst", "14:30 est to utc", "days until dec 25", "today + 90 days",
            "what day is 2027-03-14", "#ff8800", "rgb(1,2,3)", ":fire", "timer 10m", "pomodoro", "25m", "1h30m", "12 in to cm",
            "git", "snap", "focus", "focus 45", "remind 15m call mom", "reminders", "word", "chrome", "notepad", "settings", "5", "10", "20%", "uuid", "password", "g cats", "upper",
        ];
        for text in corpus {
            let who = claims(text);
            assert!(who.len() <= 1, "{text:?} is claimed by {who:?}");
        }
        for app in ["git", "snap", "word", "chrome", "notepad", "settings", "uuid", "password", "upper", "slug", "count"] {
            assert!(claims(app).is_empty(), "{app} is an app's name");
        }
    }

    #[test]
    fn a_time_in_one_zone_is_told_in_another_or_in_yours() {
        let (winter, summer) = (days_from(2026, 12, 11), days_from(2026, 7, 1));
        let on = |text: &str, day: i64| convert_time_on(text, day, 300);
        assert_eq!(on("11 am pst in pkt", winter), Some(("12:00 AM PKT".to_string(), "11:00 AM PST \u{b7} next day".to_string())));
        // Pacific time is an hour closer in the summer, whatever the letters say.
        assert_eq!(on("11am pst to pkt", summer).map(|r| r.0), Some("11:00 PM PKT".to_string()));
        assert_eq!(on("11 am pst", winter).map(|r| r.0), Some("12:00 AM".to_string()));
        assert_eq!(on("what time is 3pm est in local", winter).map(|r| r.0), Some("1:00 AM".to_string()));
        assert_eq!(on("14:30 est to utc", winter).map(|r| r.0), Some("19:30 UTC".to_string()));
        assert_eq!(on("9am cet to ist", winter).map(|r| r.0), Some("1:30 PM IST".to_string()));
        assert_eq!(on("1 am pkt in pst", winter).map(|r| r.1), Some("1:00 AM PKT \u{b7} previous day".to_string()));
        for no in ["11 pst", "11 am", "5 km to mi", "25:00 pst in pkt", "11 am pst in nowhere", "13 pm pst to pkt", "11am pst pkt"] {
            assert_eq!(on(no, winter), None, "{no}");
        }
    }

    #[test]
    fn summer_time_starts_and_ends_on_the_right_sundays() {
        assert_eq!(civil(sunday(2026, 3, 2)), (2026, 3, 8));
        assert_eq!(civil(sunday(2026, 11, 1)), (2026, 11, 1));
        assert_eq!(civil(sunday(2026, 3, 0)), (2026, 3, 29));
        assert_eq!(civil(sunday(2026, 10, 0)), (2026, 10, 25));
        assert!(summer(Dst::Us, days_from(2026, 3, 8)) && !summer(Dst::Us, days_from(2026, 3, 7)) && !summer(Dst::Us, days_from(2026, 11, 1)));
    }

    fn calc(t: &str) -> Option<String> {
        calculate(t).map(show_number)
    }

    #[test]
    fn sums_are_worked_out_with_the_usual_order() {
        assert_eq!(calc("2+3*4").as_deref(), Some("14"));
        assert_eq!(calc("(2+3)*4").as_deref(), Some("20"));
        assert_eq!(calc("2^10").as_deref(), Some("1024"));
        assert_eq!(calc("2^3^2").as_deref(), Some("512"));
        assert_eq!(calc("-4+10/4").as_deref(), Some("-1.5"));
        assert_eq!(calc("1,200*2").as_deref(), Some("2400"));
        assert_eq!(calc("50%*200").as_deref(), Some("100"));
        assert_eq!(calc("sqrt(144)+abs(-3)").as_deref(), Some("15"));
        assert_eq!(calc("0.1+0.2").as_deref(), Some("0.3"));
        assert_eq!(calc("10/3").as_deref(), Some("3.333333333"));
        assert_eq!(calc("2*pi").as_deref(), Some("6.283185307"));
        assert_eq!(calc("12*7=").as_deref(), Some("84"));
    }

    #[test]
    fn what_is_not_a_sum_is_left_alone() {
        for t in ["", "5", "notepad", "7-zip", "2024-12-11", "1/0", "3+", "(3", "foo(2)", "visual studio 2022", "10.0.19045"] {
            assert_eq!(calc(t), None, "{t:?}");
        }
    }

    #[test]
    fn numbers_are_shown_short() {
        assert_eq!((show_number(3.0), show_number(-0.5), show_number(1234567.891)), ("3".into(), "-0.5".into(), "1234567.891".into()));
        assert_eq!(show_number(1e20), "1e20");
    }

    #[test]
    fn units_convert_within_their_group_only() {
        assert_eq!(convert_units("5 km to mi").map(|c| c.0), Some("3.10686 mi".into()));
        assert_eq!(convert_units("5km in mi").map(|c| c.0), Some("3.10686 mi".into()));
        assert_eq!(convert_units("100 f to c").map(|c| c.0), Some("37.7778 \u{b0}C".into()));
        assert_eq!(convert_units("0 c in k").map(|c| c.0), Some("273.15 K".into()));
        assert_eq!(convert_units("2 gb to mb").map(|c| c.0), Some("2000 MB".into()));
        assert_eq!(convert_units("1 gib to mib").map(|c| c.0), Some("1024 MiB".into()));
        assert_eq!(convert_units("90 min to h").map(|c| c.0), Some("1.5 h".into()));
        assert_eq!(convert_units("60 mph to km/h").map(|c| c.0), Some("96.5606 km/h".into()));
        assert_eq!(convert_units("5 in to cm").map(|c| c.0), Some("12.7 cm".into()), "in as the unit");
        assert_eq!(convert_units("12.7 cm in in").map(|c| c.0), Some("5 in".into()), "and as the word between");
        assert_eq!(convert_units("5 kg to km"), None, "a mass is not a length");
        assert_eq!(convert_units("hello to world"), None);
    }

    #[test]
    fn money_goes_through_the_dollar() {
        let rates: HashMap<String, f64> = [("USD", 1.0), ("EUR", 0.5), ("PKR", 280.0)].into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        assert_eq!(money_with(&rates, 250.0, "usd", "pkr"), Some(70000.0));
        assert_eq!(money_with(&rates, 10.0, "eur", "pkr"), Some(5600.0));
        assert_eq!(money_with(&rates, 1.0, "xyz", "usd"), None);
        let parsed = parse_rates_json(r#"{"result":"success","rates":{"USD":1,"EUR":0.85}}"#).unwrap();
        assert_eq!(parsed.get("EUR"), Some(&0.85));
        let saved = parse_rates_file("1700000000\nUSD 1\nEUR 0.9\n").unwrap();
        assert_eq!((saved.0, saved.1.len()), (1_700_000_000, 2));
        assert!(parse_rates_file("nonsense").is_none());
    }

    #[test]
    fn lengths_of_time_read_the_usual_ways() {
        for (text, secs) in [("10m", 600), ("1h30m", 5400), ("90s", 90), ("25", 1500), ("1.5h", 5400), ("2 hours", 7200), ("5 min", 300), ("1h 5m 10s", 3910)] {
            assert_eq!(parse_length(text), Some(secs), "{text}");
        }
        for text in ["", "abc", "0", "10x", "100h"] {
            assert_eq!(parse_length(text), None, "{text}");
        }
    }

    #[test]
    fn a_timer_is_asked_for_in_a_few_ways() {
        assert_eq!(parse_timer("timer 10m"), Some(TimerAsk::Start { secs: 600, label: String::new() }));
        assert_eq!(parse_timer("10 min timer"), Some(TimerAsk::Start { secs: 600, label: String::new() }));
        assert_eq!(parse_timer("set timer 1h"), Some(TimerAsk::Start { secs: 3600, label: String::new() }));
        assert_eq!(parse_timer("pomodoro"), Some(TimerAsk::Start { secs: 1500, label: "Focus".into() }));
        assert_eq!(parse_timer("focus 45"), Some(TimerAsk::Start { secs: 2700, label: "Focus".into() }));
        assert_eq!(parse_timer("pomodoro 1h"), Some(TimerAsk::Start { secs: 3600, label: "Focus".into() }));
        assert_eq!(parse_timer("focus 5s"), None);
        assert_eq!(parse_timer("timers"), Some(TimerAsk::List));
        assert_eq!(parse_timer("timer"), None);
        assert_eq!(parse_timer("timer abc"), None);
        assert_eq!(parse_timer("kitchen"), None);
    }

    #[test]
    fn timers_run_out_in_order_and_can_be_cancelled() {
        let t = Instant::now();
        start_timer(60, "tea", t);
        start_timer(120, "", t);
        assert!(due(t + Duration::from_secs(30)).is_empty());
        let first = due(t + Duration::from_secs(61));
        assert_eq!((first.len(), first[0].label.as_str()), (1, "tea"));
        let id = running(t + Duration::from_secs(61))[0].0;
        cancel_timer(id);
        assert!(due(t + Duration::from_secs(500)).is_empty());
        assert_eq!((length_words(600), length_words(5400), length_words(45), countdown_text(581), countdown_text(3725)), ("10 min".into(), "1 h 30 min".into(), "45 s".into(), "9:41".into(), "1:02:05".into()));
    }

    #[test]
    fn commands_match_the_start_of_a_word_and_the_risky_ones_ask() {
        assert_eq!(commands_for("loc").first().map(|c| c.0), Some(Command::Lock));
        assert_eq!(commands_for("dark").first().map(|c| c.0), Some(Command::ToggleDark));
        assert_eq!(commands_for("recycle").first().map(|c| c.0), Some(Command::EmptyBin));
        assert_eq!(commands_for("recycle bin").first().map(|c| c.0), Some(Command::EmptyBin), "several words");
        assert_eq!(commands_for("empty bin").first().map(|c| c.0), Some(Command::EmptyBin));
        assert!(commands_for("lock screen").is_empty() || commands_for("lock screen").iter().all(|c| c.0 != Command::EmptyBin));
        assert!(commands_for("lo").is_empty(), "two letters are not enough");
        for common in ["the", "and", "put", "mode", "switch", "between", "pc", "sound"] {
            assert!(commands_for(common).is_empty(), "{common} is not a command");
        }
        assert!(Command::EmptyBin.asks_first() && !Command::Lock.asks_first());
        assert_eq!(Command::from_key("dark"), Some(Command::ToggleDark));
    }

    #[test]
    fn the_rows_carry_what_enter_does() {
        let at = Instant::now();
        let rows = answers("12*7", at);
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].name.as_str(), rows[0].kind), ("84", Kind::Instant));
        assert_eq!(parts(&rows[0].target).map(|p| (p.0, p.1)), Some(("calc", "84")));
        let rows = answers("timer 10m", at);
        assert_eq!(parts(&rows[0].target).map(|p| p.0), Some("timer"));
        assert!(answers("notepad", at).is_empty());
        assert!(answers("", at).is_empty());
    }
}
