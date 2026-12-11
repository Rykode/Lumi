#![allow(dead_code)]

//! iCalendar (ICS) reading: VEVENTs, recurrence rules and the times they land on in this PC's zone.

use std::collections::HashMap;

/// A wall-clock time to the minute, in the PC's local zone unless stated otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Moment {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub start: Moment,
    /// Exclusive for all-day events: a one-day event ends at midnight of the next day.
    pub end: Moment,
    pub all_day: bool,
    pub title: String,
    pub location: String,
}

impl Moment {
    pub fn new(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> Self {
        Self { year, month, day, hour, minute }
    }

    pub fn now() -> Self {
        use windows::Win32::System::SystemInformation::GetLocalTime;
        let st = unsafe { GetLocalTime() };
        Self::new(i32::from(st.wYear), u32::from(st.wMonth), u32::from(st.wDay), u32::from(st.wHour), u32::from(st.wMinute))
    }

    pub fn midnight(self) -> Self {
        Self::new(self.year, self.month, self.day, 0, 0)
    }

    pub fn add_days(self, days: i64) -> Self {
        let (year, month, day) = civil_from_days(self.day_number() + days);
        Self::new(year, month, day, self.hour, self.minute)
    }

    /// Minutes from this moment to `later` (negative if it is earlier).
    pub fn minutes_until(self, later: Moment) -> i64 {
        later.total_minutes() - self.total_minutes()
    }

    pub fn add_minutes(self, minutes: i64) -> Self {
        Self::from_total_minutes(self.total_minutes() + minutes)
    }

    /// Days since 1970-01-01.
    fn day_number(self) -> i64 {
        days_from_civil(self.year, self.month, self.day)
    }

    fn total_minutes(self) -> i64 {
        self.day_number() * 1440 + i64::from(self.hour) * 60 + i64::from(self.minute)
    }

    fn from_total_minutes(total: i64) -> Self {
        let (year, month, day) = civil_from_days(total.div_euclid(1440));
        let rest = total.rem_euclid(1440);
        Self::new(year, month, day, (rest / 60) as u32, (rest % 60) as u32)
    }

    fn at_day(day: i64, hour: u32, minute: u32) -> Self {
        let (year, month, d) = civil_from_days(day);
        Self::new(year, month, d, hour, minute)
    }
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((i64::from(month) + 9) % 12) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((yoe + era * 400 + i64::from(month <= 2)) as i32, month, day)
}

/// Monday is 0.
fn weekday(days: i64) -> u32 {
    (days + 3).rem_euclid(7) as u32
}

fn add_months(year: i32, month: u32, months: i64) -> (i32, u32) {
    let total = i64::from(year) * 12 + i64::from(month) - 1 + months;
    (total.div_euclid(12) as i32, total.rem_euclid(12) as u32 + 1)
}

/// Converts a wall-clock time between two zones. "" is the PC's local zone, anything else a TZID.
type Converter = fn(Moment, &str, &str) -> Moment;

#[derive(Clone, Debug, PartialEq)]
struct Stamp {
    at: Moment,
    /// "" for floating times and dates, "UTC" for a trailing Z, otherwise the TZID.
    zone: String,
    date_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Clone, Debug)]
struct Rule {
    freq: Freq,
    interval: u32,
    count: Option<u32>,
    until: Option<Stamp>,
    /// Occurrence number (0 for every one) and weekday, Monday is 0.
    by_day: Vec<(i32, u32)>,
    by_month_day: Vec<i32>,
    by_month: Vec<u32>,
    by_set_pos: Vec<i32>,
    week_start: u32,
}

#[derive(Clone, Debug)]
struct Raw {
    uid: String,
    start: Stamp,
    end: Option<Stamp>,
    /// DURATION, in minutes.
    duration: Option<i64>,
    title: String,
    location: String,
    rule: Option<Rule>,
    exdates: Vec<Stamp>,
    recurrence_id: Option<Stamp>,
    cancelled: bool,
}

#[derive(Clone, Debug)]
pub struct Calendar {
    events: Vec<Raw>,
    convert: Converter,
}

/// Reads the text of an .ics file. Anything it cannot make sense of is skipped.
pub fn parse(text: &str) -> Calendar {
    parse_with(text, tz::convert)
}

fn parse_with(text: &str, convert: Converter) -> Calendar {
    let mut events = Vec::new();
    let mut draft: Option<Draft> = None;
    let mut in_alarm = false;
    for line in unfold(text) {
        let Some((name, params, value)) = split_property(&line) else {
            continue;
        };
        match (name.as_str(), value.to_ascii_uppercase().as_str()) {
            ("BEGIN", "VEVENT") => draft = Some(Draft::default()),
            ("BEGIN", "VALARM") => in_alarm = draft.is_some(),
            ("END", "VALARM") => in_alarm = false,
            ("END", "VEVENT") => {
                events.extend(draft.take().and_then(Draft::finish));
                in_alarm = false;
            }
            _ if in_alarm => {}
            _ => {
                if let Some(d) = draft.as_mut() {
                    d.apply(&name, &params, &value);
                }
            }
        }
    }
    Calendar { events, convert }
}

fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.trim_start_matches('\u{feff}').split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.strip_prefix([' ', '\t']) {
            if let Some(last) = lines.last_mut() {
                last.push_str(rest);
            }
        } else if !line.is_empty() {
            lines.push(line.to_string());
        }
    }
    lines
}

type Params = Vec<(String, String)>;

/// Splits `NAME;PARAM=x:value` into its three parts. Colons and semicolons inside quotes do not count.
fn split_property(line: &str) -> Option<(String, Params, String)> {
    let mut quoted = false;
    let colon = line.char_indices().find_map(|(i, c)| {
        match c {
            '"' => quoted = !quoted,
            ':' if !quoted => return Some(i),
            _ => {}
        }
        None
    })?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut parts: Vec<&str> = Vec::new();
    let (mut from, mut quoted) = (0, false);
    for (i, c) in head.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => {
                parts.push(&head[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&head[from..]);
    let name = parts[0].trim().to_ascii_uppercase();
    let params = parts[1..]
        .iter()
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            Some((k.trim().to_ascii_uppercase(), v.trim().trim_matches('"').to_string()))
        })
        .collect();
    Some((name, params, value.to_string()))
}

fn param<'a>(params: &'a [(String, String)], key: &str) -> Option<&'a str> {
    params.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// Titles and places are shown on one line.
fn one_line(text: &str) -> String {
    text.split(['\n', '\r']).map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
}

fn parse_stamp(params: &[(String, String)], value: &str) -> Option<Stamp> {
    let value = value.trim();
    let utc = value.ends_with(['Z', 'z']);
    let value = value.trim_end_matches(['Z', 'z']);
    let (date, time) = match value.split_once(['T', 't']) {
        Some((d, t)) => (d, Some(t)),
        None => (value, None),
    };
    if date.len() != 8 || !date.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let year: i32 = date[..4].parse().ok()?;
    let month: u32 = date[4..6].parse().ok()?;
    let day: u32 = date[6..].parse().ok()?;
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    let (hour, minute) = match time {
        None => (0, 0),
        Some(t) => {
            if t.len() < 4 || !t.as_bytes()[..4].iter().all(u8::is_ascii_digit) {
                return None;
            }
            let (h, m): (u32, u32) = (t[..2].parse().ok()?, t[2..4].parse().ok()?);
            if h > 23 || m > 59 {
                return None;
            }
            (h, m)
        }
    };
    let date_only = time.is_none();
    let zone = if date_only {
        String::new()
    } else if utc {
        "UTC".to_string()
    } else {
        param(params, "TZID").unwrap_or("").to_string()
    };
    Some(Stamp { at: Moment::new(year, month, day, hour, minute), zone, date_only })
}

/// ISO 8601 duration such as `PT1H30M`, `P1D` or `P2W`, in minutes. Seconds are dropped.
fn parse_duration(text: &str) -> Option<i64> {
    let text = text.trim();
    let (negative, text) = match text.as_bytes().first()? {
        b'-' => (true, &text[1..]),
        b'+' => (false, &text[1..]),
        _ => (false, text),
    };
    let text = text.strip_prefix(['P', 'p'])?;
    let (mut seconds, mut number, mut in_time) = (0i64, String::new(), false);
    for c in text.chars() {
        match c.to_ascii_uppercase() {
            '0'..='9' => number.push(c),
            'T' => in_time = true,
            unit @ ('W' | 'D' | 'H' | 'M' | 'S') => {
                let n: i64 = number.parse().ok()?;
                number.clear();
                let unit_seconds: i64 = match (unit, in_time) {
                    ('W', false) => 604_800,
                    ('D', false) => 86_400,
                    ('H', true) => 3600,
                    ('M', true) => 60,
                    ('S', true) => 1,
                    _ => return None,
                };
                seconds = seconds.checked_add(n.checked_mul(unit_seconds)?)?;
            }
            _ => return None,
        }
    }
    if !number.is_empty() {
        return None;
    }
    let minutes = seconds / 60;
    Some(if negative { -minutes } else { minutes })
}

fn weekday_code(code: &str) -> Option<u32> {
    ["MO", "TU", "WE", "TH", "FR", "SA", "SU"].iter().position(|c| code.eq_ignore_ascii_case(c)).map(|i| i as u32)
}

/// `MO`, `1MO`, `-1FR`.
fn parse_day_spec(spec: &str) -> Option<(i32, u32)> {
    let spec = spec.trim();
    let split = spec.len().checked_sub(2).filter(|&i| spec.is_char_boundary(i))?;
    let weekday = weekday_code(&spec[split..])?;
    let n = &spec[..split];
    Some((if n.is_empty() { 0 } else { n.trim_start_matches('+').parse().ok()? }, weekday))
}

fn int_list(text: &str) -> Vec<i32> {
    text.split(',').filter_map(|n| n.trim().parse().ok()).collect()
}

impl Rule {
    /// None when the frequency is missing or one this module does not expand (HOURLY and finer).
    fn parse(text: &str) -> Option<Rule> {
        let mut rule = Rule {
            freq: Freq::Daily,
            interval: 1,
            count: None,
            until: None,
            by_day: Vec::new(),
            by_month_day: Vec::new(),
            by_month: Vec::new(),
            by_set_pos: Vec::new(),
            week_start: 0,
        };
        let mut freq = None;
        for part in text.split(';') {
            let Some((key, value)) = part.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim().to_ascii_uppercase().as_str() {
                "FREQ" => {
                    freq = match value.to_ascii_uppercase().as_str() {
                        "DAILY" => Some(Freq::Daily),
                        "WEEKLY" => Some(Freq::Weekly),
                        "MONTHLY" => Some(Freq::Monthly),
                        "YEARLY" => Some(Freq::Yearly),
                        _ => None,
                    }
                }
                "INTERVAL" => rule.interval = value.parse().ok().filter(|&n| n >= 1).unwrap_or(1),
                "COUNT" => rule.count = value.parse().ok(),
                "UNTIL" => rule.until = parse_stamp(&[], value),
                "BYDAY" => rule.by_day = value.split(',').filter_map(parse_day_spec).collect(),
                "BYMONTHDAY" => rule.by_month_day = int_list(value).into_iter().filter(|&d| d != 0 && d.abs() <= 31).collect(),
                "BYMONTH" => rule.by_month = int_list(value).into_iter().filter(|m| (1..=12).contains(m)).map(|m| m as u32).collect(),
                "BYSETPOS" => rule.by_set_pos = int_list(value).into_iter().filter(|&p| p != 0).collect(),
                "WKST" => rule.week_start = weekday_code(value).unwrap_or(0),
                _ => {}
            }
        }
        rule.freq = freq?;
        Some(rule)
    }
}

#[derive(Default)]
struct Draft {
    uid: String,
    start: Option<Stamp>,
    end: Option<Stamp>,
    duration: Option<i64>,
    title: String,
    location: String,
    rule: Option<Rule>,
    exdates: Vec<Stamp>,
    recurrence_id: Option<Stamp>,
    cancelled: bool,
}

impl Draft {
    fn apply(&mut self, name: &str, params: &[(String, String)], value: &str) {
        match name {
            "UID" => self.uid = value.trim().to_string(),
            "SUMMARY" => self.title = one_line(&unescape(value)),
            "LOCATION" => self.location = one_line(&unescape(value)),
            "DTSTART" => self.start = parse_stamp(params, value),
            "DTEND" => self.end = parse_stamp(params, value),
            "DURATION" => self.duration = parse_duration(value),
            "RRULE" => self.rule = Rule::parse(value),
            "EXDATE" => self.exdates.extend(value.split(',').filter_map(|v| parse_stamp(params, v))),
            "RECURRENCE-ID" => self.recurrence_id = parse_stamp(params, value),
            "STATUS" => self.cancelled = value.trim().eq_ignore_ascii_case("CANCELLED"),
            _ => {}
        }
    }

    fn finish(self) -> Option<Raw> {
        Some(Raw {
            uid: self.uid,
            start: self.start?,
            end: self.end,
            duration: self.duration,
            title: self.title,
            location: self.location,
            rule: self.rule,
            exdates: self.exdates,
            recurrence_id: self.recurrence_id,
            cancelled: self.cancelled,
        })
    }
}

/// More periods than any calendar needs; stops a runaway rule.
const MAX_PERIODS: i64 = 100_000;

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Month,
    Year,
}

fn week_start_day(day: i64, week_start: u32) -> i64 {
    day - i64::from((weekday(day) + 7 - week_start) % 7)
}

/// Whether the date is on a BYDAY entry; numbered entries (1MO, -1FR) count within the month or year.
fn by_day_matches(rule: &Rule, year: i32, month: u32, day: u32, scope: Scope) -> bool {
    let number = days_from_civil(year, month, day);
    let wd = weekday(number);
    let (index, total) = match scope {
        Scope::Month => (day as i64, i64::from(days_in_month(year, month))),
        Scope::Year => (number - days_from_civil(year, 1, 1) + 1, if is_leap(year) { 366 } else { 365 }),
    };
    let (from_start, from_end) = ((index - 1) / 7 + 1, (total - index) / 7 + 1);
    rule.by_day.iter().any(|&(n, w)| {
        w == wd
            && match n {
                0 => true,
                n if n > 0 => i64::from(n) == from_start,
                n => i64::from(-n) == from_end,
            }
    })
}

/// Days of a month that the rule selects, as day numbers.
fn month_days(rule: &Rule, year: i32, month: u32, default_day: u32, scope: Scope) -> Vec<i64> {
    if !rule.by_month.is_empty() && !rule.by_month.contains(&month) {
        return Vec::new();
    }
    let dim = days_in_month(year, month);
    let mut days: Vec<u32> = if !rule.by_month_day.is_empty() {
        rule.by_month_day
            .iter()
            .filter_map(|&d| {
                let d = if d < 0 { dim as i32 + 1 + d } else { d };
                (1..=dim as i32).contains(&d).then_some(d as u32)
            })
            .collect()
    } else if !rule.by_day.is_empty() {
        (1..=dim).collect()
    } else if default_day <= dim {
        vec![default_day]
    } else {
        Vec::new()
    };
    if !rule.by_day.is_empty() {
        days.retain(|&d| by_day_matches(rule, year, month, d, scope));
    }
    days.sort_unstable();
    days.dedup();
    days.into_iter().map(|d| days_from_civil(year, month, d)).collect()
}

/// Whether a single day passes the filters of a DAILY or WEEKLY rule.
fn day_passes(rule: &Rule, day: i64, check_weekday: bool) -> bool {
    let (_, month, dom) = civil_from_days(day);
    let dim = days_in_month(civil_from_days(day).0, month) as i32;
    (rule.by_month.is_empty() || rule.by_month.contains(&month))
        && (rule.by_month_day.is_empty() || rule.by_month_day.iter().any(|&d| d == dom as i32 || d == dom as i32 - dim - 1))
        && (!check_weekday || rule.by_day.is_empty() || rule.by_day.iter().any(|&(_, w)| w == weekday(day)))
}

fn pick_set_positions(days: Vec<i64>, positions: &[i32]) -> Vec<i64> {
    if positions.is_empty() {
        return days;
    }
    let n = days.len() as i32;
    let mut picked: Vec<i64> = positions.iter().filter_map(|&p| usize::try_from(if p > 0 { p - 1 } else { n + p }).ok().and_then(|i| days.get(i).copied())).collect();
    picked.sort_unstable();
    picked.dedup();
    picked
}

/// The first possible day of a period and the days the rule selects in it. Period `k` is `k * interval` units after DTSTART's.
fn period_days(rule: &Rule, start: Moment, k: i64) -> (i64, Vec<i64>) {
    let step = k * i64::from(rule.interval);
    let (first, days) = match rule.freq {
        Freq::Daily => {
            let day = start.day_number() + step;
            (day, if day_passes(rule, day, true) { vec![day] } else { Vec::new() })
        }
        Freq::Weekly => {
            let first = week_start_day(start.day_number(), rule.week_start) + 7 * step;
            let weekdays = if rule.by_day.is_empty() { vec![weekday(start.day_number())] } else { rule.by_day.iter().map(|&(_, w)| w).collect() };
            let mut days: Vec<i64> = weekdays.into_iter().map(|w| first + i64::from((w + 7 - rule.week_start) % 7)).filter(|&d| day_passes(rule, d, false)).collect();
            days.sort_unstable();
            days.dedup();
            (first, days)
        }
        Freq::Monthly => {
            let (year, month) = add_months(start.year, start.month, step);
            (days_from_civil(year, month, 1), month_days(rule, year, month, start.day, Scope::Month))
        }
        Freq::Yearly => {
            // A huge interval lands far past any day that is looked at, so the walk ends by itself.
            let year = (i64::from(start.year).saturating_add(step)).clamp(1, 9999) as i32;
            let (months, scope): (Vec<u32>, Scope) = if !rule.by_month.is_empty() {
                (rule.by_month.clone(), Scope::Month)
            } else if !rule.by_month_day.is_empty() {
                ((1..=12).collect(), Scope::Month)
            } else if !rule.by_day.is_empty() {
                ((1..=12).collect(), Scope::Year)
            } else {
                (vec![start.month], Scope::Month)
            };
            let mut days: Vec<i64> = months.into_iter().flat_map(|m| month_days(rule, year, m, start.day, scope)).collect();
            days.sort_unstable();
            days.dedup();
            (days_from_civil(year, 1, 1), days)
        }
    };
    (first, pick_set_positions(days, &rule.by_set_pos))
}

/// The period to begin at so that earlier ones, which cannot reach `from`, are not walked.
fn first_period(rule: &Rule, start: Moment, from: Moment) -> i64 {
    let units = match rule.freq {
        Freq::Daily => from.day_number() - start.day_number(),
        Freq::Weekly => (week_start_day(from.day_number(), rule.week_start) - week_start_day(start.day_number(), rule.week_start)) / 7,
        Freq::Monthly => i64::from(from.year - start.year) * 12 + i64::from(from.month) - i64::from(start.month),
        Freq::Yearly => i64::from(from.year - start.year),
    };
    (units.div_euclid(i64::from(rule.interval)) - 1).max(0)
}

/// Start times of the occurrences in `[from, to)`. DTSTART, `until`, `from` and `to` share one wall clock.
fn expand(rule: &Rule, start: Moment, until: Option<Moment>, from: Moment, to: Moment) -> Vec<Moment> {
    let mut out = Vec::new();
    let to_day = to.day_number();
    // COUNT is reckoned from DTSTART, so a counted rule cannot skip ahead.
    let mut period = if rule.count.is_some() { 0 } else { first_period(rule, start, from) };
    let mut produced = 0u32;
    for _ in 0..MAX_PERIODS {
        let (first, days) = period_days(rule, start, period);
        if first > to_day {
            break;
        }
        for day in days {
            let at = Moment::at_day(day, start.hour, start.minute);
            if at < start {
                continue;
            }
            if until.is_some_and(|u| at > u) {
                return out;
            }
            produced += 1;
            if rule.count.is_some_and(|c| produced > c) {
                return out;
            }
            if at >= from && at < to {
                out.push(at);
            }
        }
        period += 1;
    }
    out
}

/// Whether `stamp` (an EXDATE or RECURRENCE-ID) names the occurrence starting at `wall` in `zone`.
fn names_occurrence(stamp: &Stamp, wall: Moment, zone: &str, convert: Converter) -> bool {
    if stamp.date_only {
        return stamp.at.day_number() == wall.day_number();
    }
    let at = if stamp.zone.is_empty() { stamp.at } else { convert(stamp.at, &stamp.zone, zone) };
    at == wall
}

impl Raw {
    fn duration_minutes(&self, convert: Converter) -> i64 {
        let minutes = match (self.duration, &self.end) {
            (Some(d), _) => d,
            (None, Some(end)) => {
                let end_at = if end.date_only == self.start.date_only { convert(end.at, &end.zone, &self.start.zone) } else { end.at };
                end_at.total_minutes() - self.start.at.total_minutes()
            }
            (None, None) => 0,
        };
        if self.start.date_only { minutes.max(1440) } else { minutes.max(0) }
    }

    /// Wall-clock starts (in this event's own zone) that fall in `[from, to)`.
    fn starts(&self, from: Moment, to: Moment, convert: Converter) -> Vec<Moment> {
        let (Some(rule), None) = (&self.rule, &self.recurrence_id) else {
            return vec![self.start.at];
        };
        let zone = self.start.zone.as_str();
        let until = rule.until.as_ref().map(|u| {
            if u.date_only || self.start.date_only {
                Moment::new(u.at.year, u.at.month, u.at.day, 23, 59)
            } else if u.zone.is_empty() {
                u.at
            } else {
                convert(u.at, &u.zone, zone)
            }
        });
        let mut starts = expand(rule, self.start.at, until, from, to);
        starts.retain(|&s| !self.exdates.iter().any(|x| names_occurrence(x, s, zone, convert)));
        starts
    }
}

fn overlaps(event: &Event, from: Moment, to: Moment) -> bool {
    if event.end <= event.start { event.start >= from && event.start < to } else { event.start < to && event.end > from }
}

impl Calendar {
    /// Events, with each occurrence of a recurring one, that overlap `[from, to)`, earliest first.
    pub fn between(&self, from: Moment, to: Moment) -> Vec<Event> {
        let convert = self.convert;
        // Overrides replace one occurrence of their series; a cancelled one only removes it.
        let mut replaced: HashMap<&str, Vec<&Stamp>> = HashMap::new();
        for e in &self.events {
            if let (Some(id), false) = (&e.recurrence_id, e.uid.is_empty()) {
                replaced.entry(e.uid.as_str()).or_default().push(id);
            }
        }

        let mut out = Vec::new();
        for raw in &self.events {
            if raw.cancelled {
                continue;
            }
            let zone = raw.start.zone.as_str();
            let duration = raw.duration_minutes(convert);
            // Wide enough to survive offset and DST differences; the exact test is on local times below.
            let wall_from = convert(from.add_minutes(-duration - 1440), "", zone);
            let wall_to = convert(to.add_minutes(1440), "", zone);
            let own_replacements = replaced.get(raw.uid.as_str()).filter(|_| raw.recurrence_id.is_none());
            for start in raw.starts(wall_from, wall_to, convert) {
                if own_replacements.is_some_and(|ids| ids.iter().any(|id| names_occurrence(id, start, zone, convert))) {
                    continue;
                }
                let end = start.add_minutes(duration);
                let (start, end) = if raw.start.date_only { (start, end) } else { (convert(start, zone, ""), convert(end, zone, "")) };
                let event = Event { start, end, all_day: raw.start.date_only, title: raw.title.clone(), location: raw.location.clone() };
                if overlaps(&event, from, to) {
                    out.push(event);
                }
            }
        }
        out.sort_by(|a, b| (a.start, !a.all_day, a.end, &a.title).cmp(&(b.start, !b.all_day, b.end, &b.title)));
        out
    }
}

/// Time zone conversion through Windows: the local zone via kernel32, named zones via ICU.
mod tz {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::{Mutex, OnceLock};

    use windows::{
        Win32::{Foundation::SYSTEMTIME, Globalization::*},
        core::*,
    };

    use super::Moment;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SystemTimeToTzSpecificLocalTime(zone: *const c_void, utc: *const SYSTEMTIME, local: *mut SYSTEMTIME) -> i32;
        fn TzSpecificLocalTimeToSystemTime(zone: *const c_void, local: *const SYSTEMTIME, utc: *mut SYSTEMTIME) -> i32;
    }

    #[derive(Clone, PartialEq)]
    enum Zone {
        Local,
        Utc,
        Named(Vec<u16>),
    }

    /// An unknown name counts as local, so such events show at their face time.
    fn resolve(name: &str) -> Zone {
        let name = name.trim();
        if name.is_empty() {
            return Zone::Local;
        }
        if ["UTC", "Etc/UTC", "GMT", "Etc/GMT", "UCT", "Etc/UCT", "Zulu"].iter().any(|u| name.eq_ignore_ascii_case(u)) {
            return Zone::Utc;
        }
        static KNOWN: OnceLock<Mutex<HashMap<String, Option<Vec<u16>>>>> = OnceLock::new();
        let Ok(mut known) = KNOWN.get_or_init(Default::default).lock() else {
            return Zone::Local;
        };
        match known.entry(name.to_string()).or_insert_with(|| lookup(name)) {
            Some(id) => Zone::Named(id.clone()),
            None => Zone::Local,
        }
    }

    /// The ICU id for an IANA or Windows zone name, None when ICU has never heard of it.
    /// (`ucal_open` quietly gives GMT for an unknown id, so it has to be checked first.)
    fn lookup(name: &str) -> Option<Vec<u16>> {
        let id: Vec<u16> = name.encode_utf16().collect();
        let mut buf = [0u16; 128];
        unsafe {
            let (mut status, mut system) = (U_ZERO_ERROR, 0i8);
            let n = ucal_getCanonicalTimeZoneID(id.as_ptr(), id.len() as i32, buf.as_mut_ptr(), buf.len() as i32, &mut system, &mut status);
            if status.0 <= 0 && n > 0 {
                return Some(id);
            }
            let mut status = U_ZERO_ERROR;
            let n = ucal_getTimeZoneIDForWindowsID(id.as_ptr(), id.len() as i32, PCSTR::null(), buf.as_mut_ptr(), buf.len() as i32, &mut status);
            (status.0 <= 0 && n > 0 && n as usize <= buf.len()).then(|| buf[..n as usize].to_vec())
        }
    }

    struct Cal(*mut *mut c_void);

    impl Cal {
        fn open(id: &[u16]) -> Option<Cal> {
            let mut status = U_ZERO_ERROR;
            let cal = unsafe { ucal_open(id.as_ptr(), id.len() as i32, s!("en_US"), UCAL_GREGORIAN, &mut status) };
            (status.0 <= 0 && !cal.is_null()).then_some(Cal(cal))
        }
    }

    impl Drop for Cal {
        fn drop(&mut self) {
            unsafe { ucal_close(self.0) }
        }
    }

    fn system_time(m: Moment) -> Option<SYSTEMTIME> {
        let year = u16::try_from(m.year).ok().filter(|&y| y >= 1601)?;
        Some(SYSTEMTIME { wYear: year, wMonth: m.month as u16, wDay: m.day as u16, wHour: m.hour as u16, wMinute: m.minute as u16, ..Default::default() })
    }

    fn moment(st: &SYSTEMTIME) -> Moment {
        Moment::new(i32::from(st.wYear), u32::from(st.wMonth), u32::from(st.wDay), u32::from(st.wHour), u32::from(st.wMinute))
    }

    fn to_utc(m: Moment, zone: &Zone) -> Option<Moment> {
        match zone {
            Zone::Utc => Some(m),
            Zone::Local => {
                let local = system_time(m)?;
                let mut utc = SYSTEMTIME::default();
                (unsafe { TzSpecificLocalTimeToSystemTime(std::ptr::null(), &local, &mut utc) } != 0).then(|| moment(&utc))
            }
            Zone::Named(id) => {
                let cal = Cal::open(id)?;
                let mut status = U_ZERO_ERROR;
                let millis = unsafe {
                    ucal_clear(cal.0);
                    ucal_setDateTime(cal.0, m.year, m.month as i32 - 1, m.day as i32, m.hour as i32, m.minute as i32, 0, &mut status);
                    ucal_getMillis(cal.0 as *const *const c_void, &mut status)
                };
                (status.0 <= 0).then(|| Moment::from_total_minutes((millis / 60_000.0).floor() as i64))
            }
        }
    }

    fn from_utc(utc: Moment, zone: &Zone) -> Option<Moment> {
        match zone {
            Zone::Utc => Some(utc),
            Zone::Local => {
                let utc = system_time(utc)?;
                let mut local = SYSTEMTIME::default();
                (unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) } != 0).then(|| moment(&local))
            }
            Zone::Named(id) => {
                let cal = Cal::open(id)?;
                let mut status = U_ZERO_ERROR;
                let get = |field: UCalendarDateFields, status: &mut UErrorCode| unsafe { ucal_get(cal.0 as *const *const c_void, field, status) };
                unsafe { ucal_setMillis(cal.0, utc.total_minutes() as f64 * 60_000.0, &mut status) };
                let moment = Moment::new(
                    get(UCAL_EXTENDED_YEAR, &mut status),
                    (get(UCAL_MONTH, &mut status) + 1) as u32,
                    get(UCAL_DATE, &mut status) as u32,
                    get(UCAL_HOUR_OF_DAY, &mut status) as u32,
                    get(UCAL_MINUTE, &mut status) as u32,
                );
                (status.0 <= 0).then_some(moment)
            }
        }
    }

    /// The same instant on another zone's clock; unchanged if either side cannot be resolved.
    pub fn convert(m: Moment, from: &str, to: &str) -> Moment {
        if from == to {
            return m;
        }
        let (from, to) = (resolve(from), resolve(to));
        if from == to {
            return m;
        }
        to_utc(m, &from).and_then(|utc| from_utc(utc, &to)).unwrap_or(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> Moment {
        Moment::new(year, month, day, hour, minute)
    }

    /// Fixed offsets, so the tests do not depend on this PC's zone: local is UTC+2.
    fn offset(zone: &str) -> i64 {
        match zone {
            "UTC" => 0,
            "Asia/Karachi" => 300,
            "Europe/Paris" => 60,
            _ => 120,
        }
    }

    fn fake(at: Moment, from: &str, to: &str) -> Moment {
        at.add_minutes(offset(to) - offset(from))
    }

    fn cal(body: &str) -> Calendar {
        let text = format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{}END:VCALENDAR\r\n", body.replace('\n', "\r\n"));
        parse_with(&text, fake)
    }

    fn titles(events: &[Event]) -> Vec<&str> {
        events.iter().map(|e| e.title.as_str()).collect()
    }

    fn starts(events: &[Event]) -> Vec<Moment> {
        events.iter().map(|e| e.start).collect()
    }

    const DEC: (Moment, Moment) = (
        Moment { year: 2026, month: 12, day: 1, hour: 0, minute: 0 },
        Moment { year: 2027, month: 1, day: 1, hour: 0, minute: 0 },
    );

    #[test]
    fn civil_dates_round_trip() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(1969, 12, 31), -1);
        for day in (-800_000..800_000).step_by(37) {
            let (y, mo, d) = civil_from_days(day);
            assert_eq!(days_from_civil(y, mo, d), day);
            assert!(d >= 1 && d <= days_in_month(y, mo));
        }
        assert_eq!(civil_from_days(days_from_civil(2028, 2, 29)), (2028, 2, 29));
    }

    #[test]
    fn weekdays_start_on_monday() {
        assert_eq!(weekday(0), 3); // 1970-01-01 was a Thursday
        assert_eq!(weekday(days_from_civil(2026, 12, 7)), 0);
        assert_eq!(weekday(days_from_civil(2026, 12, 9)), 2);
        assert_eq!(weekday(days_from_civil(2000, 2, 29)), 1);
        assert_eq!(weekday(-1), 2);
    }

    #[test]
    fn moments_carry_over_months_and_years() {
        assert_eq!(m(2026, 12, 31, 23, 30).add_minutes(45), m(2027, 1, 1, 0, 15));
        assert_eq!(m(2027, 3, 1, 0, 10).add_minutes(-20), m(2027, 2, 28, 23, 50));
        assert_eq!(m(2028, 2, 28, 9, 0).add_days(1), m(2028, 2, 29, 9, 0));
        assert_eq!(m(2026, 1, 30, 9, 0).add_days(-30), m(2025, 12, 31, 9, 0));
        assert!(m(2026, 12, 9, 9, 59) < m(2026, 12, 9, 10, 0) && m(2026, 12, 31, 0, 0) < m(2027, 1, 1, 0, 0));
        assert_eq!(add_months(2026, 11, 3), (2027, 2));
        assert_eq!(add_months(2026, 1, -1), (2025, 12));
    }

    #[test]
    fn lines_unfold_and_the_bom_goes() {
        let lines = unfold("\u{feff}BEGIN:VEVENT\r\nSUMMARY:A long\r\n  title\r\n\tcontinued\r\n\r\nEND:VEVENT\n");
        assert_eq!(lines, ["BEGIN:VEVENT", "SUMMARY:A long titlecontinued", "END:VEVENT"]);
    }

    #[test]
    fn text_escapes_are_undone() {
        assert_eq!(unescape(r"a\, b\; c\\d\ne"), "a, b; c\\d\ne");
        assert_eq!(unescape(r"end\"), "end\\");
        assert_eq!(one_line("Room 4\nFloor 2\n"), "Room 4 Floor 2");
    }

    #[test]
    fn properties_split_around_quoted_colons() {
        let (name, params, value) = split_property("DTSTART;TZID=\"(UTC+05:00) Islamabad\";VALUE=DATE-TIME:20261210T100000").unwrap();
        assert_eq!(name, "DTSTART");
        assert_eq!(param(&params, "TZID"), Some("(UTC+05:00) Islamabad"));
        assert_eq!(value, "20261210T100000");
        assert!(split_property("no colon here").is_none());
    }

    #[test]
    fn stamps_read_dates_floating_and_utc_times() {
        let none: [(String, String); 0] = [];
        let date = parse_stamp(&none, "20261215").unwrap();
        assert!(date.date_only && date.zone.is_empty());
        assert_eq!(date.at, m(2026, 12, 15, 0, 0));
        assert_eq!(parse_stamp(&none, "20261215T093000Z").unwrap().zone, "UTC");
        assert_eq!(parse_stamp(&none, "20261215T093000").unwrap().zone, "");
        let tzid = vec![("TZID".to_string(), "Asia/Karachi".to_string())];
        assert_eq!(parse_stamp(&tzid, "20261215T093000").unwrap().zone, "Asia/Karachi");
        assert!(parse_stamp(&none, "20270230T000000").is_none());
        assert!(parse_stamp(&none, "20261215T256000").is_none());
        assert!(parse_stamp(&none, "garbage").is_none());
    }

    #[test]
    fn durations_parse() {
        assert_eq!(parse_duration("PT1H30M"), Some(90));
        assert_eq!(parse_duration("P1D"), Some(1440));
        assert_eq!(parse_duration("P2W"), Some(20_160));
        assert_eq!(parse_duration("P1DT2H"), Some(1560));
        assert_eq!(parse_duration("-PT15M"), Some(-15));
        assert_eq!(parse_duration("PT90S"), Some(1));
        assert_eq!(parse_duration("PT1"), None);
        assert_eq!(parse_duration("1H"), None);
    }

    #[test]
    fn day_specs_with_numbers() {
        assert_eq!(parse_day_spec("MO"), Some((0, 0)));
        assert_eq!(parse_day_spec("1MO"), Some((1, 0)));
        assert_eq!(parse_day_spec("-1FR"), Some((-1, 4)));
        assert_eq!(parse_day_spec("+2su"), Some((2, 6)));
        assert_eq!(parse_day_spec("XX"), None);
        assert_eq!(parse_day_spec("é"), None);
    }

    #[test]
    fn a_utc_event_shows_in_local_time() {
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20261210T090000Z\nDTEND:20261210T100000Z\nSUMMARY:Standup\nLOCATION:Room 4\nEND:VEVENT\n");
        let events = c.between(DEC.0, DEC.1);
        assert_eq!(events.len(), 1);
        let e = &events[0];
        assert_eq!((e.start, e.end), (m(2026, 12, 10, 11, 0), m(2026, 12, 10, 12, 0)));
        assert_eq!((e.title.as_str(), e.location.as_str(), e.all_day), ("Standup", "Room 4", false));
    }

    #[test]
    fn a_floating_time_stays_as_written() {
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20261210T090000\nDTEND:20261210T100000\nSUMMARY:Lunch\nEND:VEVENT\n");
        assert_eq!(c.between(DEC.0, DEC.1)[0].start, m(2026, 12, 10, 9, 0));
    }

    #[test]
    fn an_all_day_event_keeps_its_dates() {
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART;VALUE=DATE:20261215\nDTEND;VALUE=DATE:20261216\nSUMMARY:Holiday\nEND:VEVENT\n");
        let events = c.between(DEC.0, DEC.1);
        assert_eq!(events.len(), 1);
        assert!(events[0].all_day);
        assert_eq!((events[0].start, events[0].end), (m(2026, 12, 15, 0, 0), m(2026, 12, 16, 0, 0)));
        // DTEND is exclusive, so the next day does not see it, and a day without DTEND lasts one day.
        assert!(c.between(m(2026, 12, 16, 0, 0), m(2026, 12, 17, 0, 0)).is_empty());
        let open = cal("BEGIN:VEVENT\nUID:1\nDTSTART;VALUE=DATE:20261215\nSUMMARY:Holiday\nEND:VEVENT\n");
        assert_eq!(open.between(DEC.0, DEC.1)[0].end, m(2026, 12, 16, 0, 0));
    }

    #[test]
    fn a_multi_day_all_day_event_shows_on_each_day() {
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART;VALUE=DATE:20261224\nDTEND;VALUE=DATE:20261228\nSUMMARY:Trip\nEND:VEVENT\n");
        for day in 24..=27 {
            assert_eq!(c.between(m(2026, 12, day, 0, 0), m(2026, 12, day + 1, 0, 0)).len(), 1, "day {day}");
        }
        assert!(c.between(m(2026, 12, 28, 0, 0), m(2026, 12, 29, 0, 0)).is_empty());
        assert!(c.between(m(2026, 12, 23, 0, 0), m(2026, 12, 24, 0, 0)).is_empty());
    }

    const WEEKLY: &str = "BEGIN:VEVENT
UID:weekly@google.com
DTSTART;TZID=Asia/Karachi:20261201T100000
DTEND;TZID=Asia/Karachi:20261201T110000
RRULE:FREQ=WEEKLY;BYDAY=TU,TH;UNTIL=20261222T045959Z
EXDATE;TZID=Asia/Karachi:20261208T100000
SUMMARY:Sync
END:VEVENT
";

    #[test]
    fn a_weekly_event_in_another_zone_with_an_exdate() {
        let events = cal(WEEKLY).between(DEC.0, DEC.1);
        // 10:00 in Karachi is 07:00 here. Tue 8 Dec is excluded; Tue 22 Dec 10:00 is after UNTIL (09:59:59 Karachi).
        let days: Vec<u32> = events.iter().map(|e| e.start.day).collect();
        assert_eq!(days, [1, 3, 10, 15, 17]);
        assert!(events.iter().all(|e| (e.start.hour, e.start.minute) == (7, 0) && e.end.hour == 8));
    }

    #[test]
    fn until_is_inclusive() {
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART;TZID=Asia/Karachi:20261201T100000\nRRULE:FREQ=WEEKLY;UNTIL=20261215T050000Z\nSUMMARY:x\nEND:VEVENT\n");
        let days: Vec<u32> = c.between(DEC.0, DEC.1).iter().map(|e| e.start.day).collect();
        assert_eq!(days, [1, 8, 15]);
    }

    #[test]
    fn a_weekly_interval_counts_from_the_start_week() {
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20261201T090000\nRRULE:FREQ=WEEKLY;INTERVAL=2\nSUMMARY:Biweekly\nEND:VEVENT\n");
        let days: Vec<u32> = c.between(DEC.0, DEC.1).iter().map(|e| e.start.day).collect();
        assert_eq!(days, [1, 15, 29]);
        // Several weekdays in an interval-2 week: only every other week, from the week of DTSTART.
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20261203T090000\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH\nSUMMARY:x\nEND:VEVENT\n");
        let days: Vec<u32> = c.between(DEC.0, DEC.1).iter().map(|e| e.start.day).collect();
        assert_eq!(days, [3, 14, 17, 28, 31]);
    }

    #[test]
    fn the_first_monday_of_each_month() {
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20261102T090000\nRRULE:FREQ=MONTHLY;BYDAY=1MO\nSUMMARY:Planning\nEND:VEVENT\n");
        let events = c.between(m(2026, 11, 1, 0, 0), m(2027, 3, 1, 0, 0));
        let dates: Vec<(u32, u32)> = events.iter().map(|e| (e.start.month, e.start.day)).collect();
        assert_eq!(dates, [(11, 2), (12, 7), (1, 4), (2, 1)]);
    }

    #[test]
    fn the_last_friday_and_the_last_weekday() {
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20261030T090000\nRRULE:FREQ=MONTHLY;BYDAY=-1FR\nSUMMARY:Review\nEND:VEVENT\n");
        let dates: Vec<(u32, u32)> = c.between(m(2026, 10, 1, 0, 0), m(2027, 1, 1, 0, 0)).iter().map(|e| (e.start.month, e.start.day)).collect();
        assert_eq!(dates, [(10, 30), (11, 27), (12, 25)]);
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20261130T090000\nRRULE:FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1\nSUMMARY:Payday\nEND:VEVENT\n");
        let dates: Vec<(u32, u32)> = c.between(m(2026, 11, 1, 0, 0), m(2027, 2, 1, 0, 0)).iter().map(|e| (e.start.month, e.start.day)).collect();
        // 30 Nov is a Monday, 31 Dec a Thursday, 29 Jan a Friday.
        assert_eq!(dates, [(11, 30), (12, 31), (1, 29)]);
    }

    #[test]
    fn monthly_by_day_of_month_skips_short_months() {
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20260131T090000\nRRULE:FREQ=MONTHLY\nSUMMARY:x\nEND:VEVENT\n");
        let dates: Vec<(u32, u32)> = c.between(m(2026, 1, 1, 0, 0), m(2026, 7, 1, 0, 0)).iter().map(|e| (e.start.month, e.start.day)).collect();
        assert_eq!(dates, [(1, 31), (3, 31), (5, 31)]);
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20261101T090000\nRRULE:FREQ=MONTHLY;BYMONTHDAY=-1\nSUMMARY:x\nEND:VEVENT\n");
        let dates: Vec<(u32, u32)> = c.between(m(2026, 11, 1, 0, 0), m(2027, 3, 1, 0, 0)).iter().map(|e| (e.start.month, e.start.day)).collect();
        assert_eq!(dates, [(11, 30), (12, 31), (1, 31), (2, 28)]);
    }

    #[test]
    fn yearly_rules() {
        let leap = cal("BEGIN:VEVENT\nUID:1\nDTSTART;VALUE=DATE:20240229\nRRULE:FREQ=YEARLY\nSUMMARY:Leap\nEND:VEVENT\n");
        let years: Vec<i32> = leap.between(m(2024, 1, 1, 0, 0), m(2033, 1, 1, 0, 0)).iter().map(|e| e.start.year).collect();
        assert_eq!(years, [2024, 2028, 2032]);

        let thanksgiving = cal("BEGIN:VEVENT\nUID:1\nDTSTART;VALUE=DATE:20261126\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=4TH\nSUMMARY:T\nEND:VEVENT\n");
        let days: Vec<u32> = thanksgiving.between(m(2026, 1, 1, 0, 0), m(2029, 1, 1, 0, 0)).iter().map(|e| e.start.day).collect();
        assert_eq!(days, [26, 25, 23]);

        let birthday = cal("BEGIN:VEVENT\nUID:1\nDTSTART;VALUE=DATE:20200314\nRRULE:FREQ=YEARLY;BYMONTH=3;BYMONTHDAY=14\nSUMMARY:Pi\nEND:VEVENT\n");
        assert_eq!(birthday.between(m(2026, 3, 1, 0, 0), m(2026, 4, 1, 0, 0)).len(), 1);
        assert!(birthday.between(m(2026, 4, 1, 0, 0), m(2027, 3, 1, 0, 0)).is_empty());
    }

    #[test]
    fn count_stops_the_series_and_counts_excluded_dates() {
        let body = "BEGIN:VEVENT\nUID:1\nDTSTART:20261201T090000\nRRULE:FREQ=DAILY;COUNT=3\nSUMMARY:x\nEND:VEVENT\n";
        assert_eq!(cal(body).between(DEC.0, DEC.1).len(), 3);
        let with_exdate = body.replace("SUMMARY", "EXDATE:20261202T090000\nSUMMARY");
        let days: Vec<u32> = cal(&with_exdate).between(DEC.0, DEC.1).iter().map(|e| e.start.day).collect();
        assert_eq!(days, [1, 3]);
        // A window after the series sees nothing, even though it started earlier.
        assert!(cal(body).between(m(2026, 12, 10, 0, 0), m(2026, 12, 20, 0, 0)).is_empty());
    }

    #[test]
    fn a_long_running_series_jumps_to_the_window() {
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20150103T090000\nRRULE:FREQ=DAILY;INTERVAL=3\nSUMMARY:Old\nEND:VEVENT\n");
        let events = c.between(m(2026, 12, 1, 0, 0), m(2026, 12, 15, 0, 0));
        assert!(!events.is_empty());
        let origin = days_from_civil(2015, 1, 3);
        for e in &events {
            assert_eq!((e.start.day_number() - origin) % 3, 0, "{:?}", e.start);
        }
        assert_eq!(events.len(), 5);
        let weekly = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20150106T090000\nRRULE:FREQ=WEEKLY\nSUMMARY:Old\nEND:VEVENT\n");
        assert_eq!(weekly.between(m(2026, 12, 7, 0, 0), m(2026, 12, 14, 0, 0))[0].start, m(2026, 12, 8, 9, 0));
    }

    #[test]
    fn an_override_replaces_one_occurrence() {
        let c = cal("BEGIN:VEVENT
UID:series
DTSTART;TZID=Asia/Karachi:20261201T100000
DTEND;TZID=Asia/Karachi:20261201T110000
RRULE:FREQ=WEEKLY
SUMMARY:Sync
END:VEVENT
BEGIN:VEVENT
UID:series
RECURRENCE-ID;TZID=Asia/Karachi:20261208T100000
DTSTART;TZID=Asia/Karachi:20261208T150000
DTEND;TZID=Asia/Karachi:20261208T160000
SUMMARY:Sync (moved)
END:VEVENT
");
        let events = c.between(m(2026, 12, 7, 0, 0), m(2026, 12, 16, 0, 0));
        assert_eq!(titles(&events), ["Sync (moved)", "Sync"]);
        // 15:00 Karachi is 12:00 here; the regular one a week later is 07:00.
        assert_eq!(starts(&events), [m(2026, 12, 8, 12, 0), m(2026, 12, 15, 7, 0)]);
    }

    #[test]
    fn a_cancelled_override_removes_the_occurrence_for_good() {
        let c = cal("BEGIN:VEVENT
UID:series
DTSTART:20261201T090000Z
RRULE:FREQ=DAILY;COUNT=4
SUMMARY:Daily
END:VEVENT
BEGIN:VEVENT
UID:series
RECURRENCE-ID:20261202T090000Z
STATUS:CANCELLED
DTSTART:20261202T090000Z
SUMMARY:Daily
END:VEVENT
");
        let days: Vec<u32> = c.between(DEC.0, DEC.1).iter().map(|e| e.start.day).collect();
        assert_eq!(days, [1, 3, 4]);
    }

    #[test]
    fn cancelled_events_are_skipped() {
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20261210T090000Z\nSTATUS:CANCELLED\nSUMMARY:Gone\nEND:VEVENT\nBEGIN:VEVENT\nUID:2\nDTSTART:20261210T090000Z\nSTATUS:CONFIRMED\nSUMMARY:Here\nEND:VEVENT\n");
        assert_eq!(titles(&c.between(DEC.0, DEC.1)), ["Here"]);
    }

    #[test]
    fn folded_lines_and_escaped_commas_in_google_style_text() {
        let text = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:1\r\nDTSTART:20261210T090000Z\r\nSUMMARY:Dinner at Joe's\\, with the whole te\r\n am\\; bring wine\r\nLOCATION:Rue de Rivoli\\, Paris\\n75001\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let events = parse_with(text, fake).between(DEC.0, DEC.1);
        assert_eq!(events[0].title, "Dinner at Joe's, with the whole team; bring wine");
        assert_eq!(events[0].location, "Rue de Rivoli, Paris 75001");
    }

    #[test]
    fn duration_replaces_dtend() {
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20261210T090000\nDURATION:PT1H30M\nSUMMARY:x\nEND:VEVENT\n");
        assert_eq!(c.between(DEC.0, DEC.1)[0].end, m(2026, 12, 10, 10, 30));
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART;VALUE=DATE:20261210\nDURATION:P3D\nSUMMARY:x\nEND:VEVENT\n");
        assert_eq!(c.between(DEC.0, DEC.1)[0].end, m(2026, 12, 13, 0, 0));
    }

    #[test]
    fn overlap_edges_are_half_open() {
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20261210T090000\nDTEND:20261210T100000\nSUMMARY:x\nEND:VEVENT\nBEGIN:VEVENT\nUID:2\nDTSTART:20261210T100000\nSUMMARY:point\nEND:VEVENT\n");
        let at = |h1, h2| titles(&c.between(m(2026, 12, 10, h1, 0), m(2026, 12, 10, h2, 0))).join(",");
        assert_eq!(at(9, 10), "x");
        assert_eq!(at(10, 11), "point", "ends exactly at the window start, so out; a zero-length event at the start is in");
        assert_eq!(at(8, 9), "");
        assert_eq!(at(9, 11), "x,point");
        // Started before the window, still running.
        assert_eq!(titles(&c.between(m(2026, 12, 10, 9, 30), m(2026, 12, 10, 9, 45))), ["x"]);
    }

    #[test]
    fn an_event_running_past_midnight_belongs_to_both_days() {
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20261201T230000\nDTEND:20261202T020000\nRRULE:FREQ=DAILY;COUNT=2\nSUMMARY:Night\nEND:VEVENT\n");
        assert_eq!(c.between(m(2026, 12, 2, 0, 0), m(2026, 12, 3, 0, 0)).len(), 2);
        assert_eq!(c.between(m(2026, 12, 3, 0, 0), m(2026, 12, 4, 0, 0)).len(), 1);
        assert_eq!(c.between(m(2026, 12, 4, 0, 0), m(2026, 12, 5, 0, 0)).len(), 0);
    }

    #[test]
    fn results_come_sorted_with_all_day_first() {
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20261210T150000\nSUMMARY:Late\nEND:VEVENT\nBEGIN:VEVENT\nUID:2\nDTSTART:20261210T080000\nSUMMARY:Early\nEND:VEVENT\nBEGIN:VEVENT\nUID:3\nDTSTART;VALUE=DATE:20261210\nSUMMARY:Day\nEND:VEVENT\n");
        assert_eq!(titles(&c.between(DEC.0, DEC.1)), ["Day", "Early", "Late"]);
    }

    #[test]
    fn only_vevents_count_and_alarms_are_ignored() {
        let c = cal("BEGIN:VTODO\nUID:t\nDTSTART:20261210T090000Z\nSUMMARY:Todo\nEND:VTODO
BEGIN:VEVENT
UID:1
DTSTART:20261210T090000
SUMMARY:Real
BEGIN:VALARM
ACTION:DISPLAY
SUMMARY:Alarm text
DESCRIPTION:Reminder
END:VALARM
LOCATION:Here
END:VEVENT
");
        let events = c.between(DEC.0, DEC.1);
        assert_eq!(titles(&events), ["Real"]);
        assert_eq!(events[0].location, "Here");
    }

    #[test]
    fn broken_events_and_unsupported_rules_degrade_quietly() {
        // No DTSTART, an impossible date, and an HOURLY rule (shown once).
        let c = cal("BEGIN:VEVENT\nUID:1\nSUMMARY:No start\nEND:VEVENT\nBEGIN:VEVENT\nUID:2\nDTSTART:20261331T000000\nSUMMARY:Bad\nEND:VEVENT\nBEGIN:VEVENT\nUID:3\nDTSTART:20261210T090000\nRRULE:FREQ=HOURLY;COUNT=5\nSUMMARY:Hourly\nEND:VEVENT\n");
        assert_eq!(titles(&c.between(DEC.0, DEC.1)), ["Hourly"]);
        assert!(parse("").between(DEC.0, DEC.1).is_empty());
        assert!(parse("not an ics file at all").between(DEC.0, DEC.1).is_empty());
    }

    #[test]
    fn daily_rules_with_filters() {
        let c = cal("BEGIN:VEVENT\nUID:1\nDTSTART:20261207T090000\nRRULE:FREQ=DAILY;BYDAY=MO,WE,FR\nSUMMARY:x\nEND:VEVENT\n");
        let days: Vec<u32> = c.between(m(2026, 12, 7, 0, 0), m(2026, 12, 14, 0, 0)).iter().map(|e| e.start.day).collect();
        assert_eq!(days, [7, 9, 11]);
    }

    #[test]
    fn windows_zone_conversion_knows_dst() {
        // Paris is UTC+1 in winter and UTC+2 in summer.
        assert_eq!(tz::convert(m(2026, 12, 10, 10, 0), "Europe/Paris", "UTC"), m(2026, 12, 10, 9, 0));
        assert_eq!(tz::convert(m(2026, 7, 10, 10, 0), "Europe/Paris", "UTC"), m(2026, 7, 10, 8, 0));
        assert_eq!(tz::convert(m(2026, 12, 10, 9, 0), "UTC", "Europe/Paris"), m(2026, 12, 10, 10, 0));
        assert_eq!(tz::convert(m(2026, 12, 10, 10, 0), "Asia/Karachi", "Europe/Paris"), m(2026, 12, 10, 6, 0));
        // The day moves with the clock.
        assert_eq!(tz::convert(m(2026, 12, 10, 1, 0), "Asia/Karachi", "UTC"), m(2026, 12, 9, 20, 0));
    }

    #[test]
    fn windows_zone_names_are_understood() {
        assert_eq!(tz::convert(m(2026, 12, 10, 10, 0), "Pakistan Standard Time", "UTC"), m(2026, 12, 10, 5, 0));
    }

    #[test]
    fn a_series_keeps_its_clock_time_across_a_dst_change() {
        // Paris ends summer time on 25 Oct 2026: the series stays at 10:00 there while its UTC hour moves.
        let text = "BEGIN:VCALENDAR
BEGIN:VEVENT
UID:1
DTSTART;TZID=Europe/Paris:20261020T100000
DTEND;TZID=Europe/Paris:20261020T110000
RRULE:FREQ=WEEKLY;COUNT=3
SUMMARY:x
END:VEVENT
END:VCALENDAR
";
        let events = parse(text).between(m(2026, 10, 1, 0, 0), m(2026, 12, 1, 0, 0));
        assert_eq!(events.len(), 3);
        let paris: Vec<u32> = events.iter().map(|e| tz::convert(e.start, "", "Europe/Paris").hour).collect();
        let utc: Vec<u32> = events.iter().map(|e| tz::convert(e.start, "", "UTC").hour).collect();
        assert_eq!(paris, [10, 10, 10]);
        assert_eq!(utc, [8, 9, 9]);
    }

    #[test]
    fn unknown_zones_are_left_as_local_time() {
        assert_eq!(tz::convert(m(2026, 12, 10, 10, 0), "Not/AZone", "Also/Bad"), m(2026, 12, 10, 10, 0));
        assert_eq!(tz::convert(m(2026, 12, 10, 10, 0), "Not/AZone", ""), m(2026, 12, 10, 10, 0));
    }

    #[test]
    fn local_conversion_round_trips() {
        let at = m(2026, 12, 10, 10, 0);
        let utc = tz::convert(at, "", "UTC");
        assert_eq!(tz::convert(utc, "UTC", ""), at);
        let karachi = tz::convert(at, "", "Asia/Karachi");
        assert_eq!(tz::convert(karachi, "Asia/Karachi", ""), at);
    }

    #[test]
    fn the_real_converter_runs_end_to_end() {
        let text = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:1\r\nDTSTART;TZID=Europe/Paris:20261215T100000\r\nDTEND;TZID=Europe/Paris:20261215T110000\r\nSUMMARY:Paris\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let events = parse(text).between(m(2026, 12, 14, 0, 0), m(2026, 12, 17, 0, 0));
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].end.total_minutes() - events[0].start.total_minutes(), 60);
        assert_eq!(tz::convert(events[0].start, "", "Europe/Paris"), m(2026, 12, 15, 10, 0));
    }
}
