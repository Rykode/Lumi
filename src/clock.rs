use windows::{
    Win32::{
        Foundation::SYSTEMTIME,
        Globalization::*,
        System::SystemInformation::{GetLocalTime, GetSystemTime},
        System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, TzSpecificLocalTimeToSystemTime},
    },
    core::*,
};

/// Local time and date as UTF-16. The time follows the user's regional format; the date is a fixed pattern.
pub struct Clock {
    pub time: Vec<u16>,
    /// The same moment in UTC, in the same format.
    pub utc: Vec<u16>,
    pub date: Vec<u16>,
    /// Short form for the collapsed notch, like "Tue 8".
    pub day: Vec<u16>,
    /// ISO week number.
    pub week: u32,
    /// Monday is 0.
    pub weekday: usize,
    pub year: i32,
    pub month: u32,
    pub day_of_month: u32,
    /// First letter of each weekday name, Monday first.
    pub initials: Vec<String>,
}

fn format_date(pattern: PCWSTR, st: &SYSTEMTIME, capacity: usize) -> Vec<u16> {
    let mut buf = vec![0u16; capacity];
    let n = unsafe { GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), Some(st), pattern, Some(&mut buf), PCWSTR::null()) };
    // The returned count includes the trailing null.
    buf.truncate((n.max(1) - 1) as usize);
    buf
}

impl Clock {
    pub fn now() -> Self {
        unsafe {
            let st = GetLocalTime();
            let utc_now = GetSystemTime();
            // The regional format, unless the setting asks for the other kind of clock.
            let (flags, pattern) = match crate::settings::get().hour24 {
                want if want == crate::settings::system_24h() => (TIME_NOSECONDS, PCWSTR::null()),
                true => (TIME_FORMAT_FLAGS(0), w!("HH:mm")),
                false => (TIME_FORMAT_FLAGS(0), w!("h:mm tt")),
            };
            let mut utc = [0u16; 64];
            let m = GetTimeFormatEx(PCWSTR::null(), flags, Some(&utc_now), pattern, Some(&mut utc));
            let mut time = [0u16; 64];
            let n = GetTimeFormatEx(PCWSTR::null(), flags, Some(&st), pattern, Some(&mut time));

            // The shortest day names are one distinct character in CJK and Arabic, unlike the first letter of "ddd".
            let initials = (0..7)
                .map(|i| {
                    let mut name = [0u16; 16];
                    let n = GetLocaleInfoEx(PCWSTR::null(), LOCALE_SSHORTESTDAYNAME1 + i, Some(&mut name));
                    let name = String::from_utf16_lossy(&name[..(n.max(1) - 1) as usize]);
                    name.chars().next().map(String::from).unwrap_or_default()
                })
                .collect();

            Self {
                time: time[..(n.max(1) - 1) as usize].to_vec(),
                utc: utc[..(m.max(1) - 1) as usize].to_vec(),
                date: format_date(w!("ddd, d MMM"), &st, 64),
                day: format_date(w!("ddd d"), &st, 32),
                week: iso_week(i32::from(st.wYear), u32::from(st.wMonth), u32::from(st.wDay)),
                weekday: (usize::from(st.wDayOfWeek) + 6) % 7,
                year: i32::from(st.wYear),
                month: u32::from(st.wMonth),
                day_of_month: u32::from(st.wDay),
                initials,
            }
        }
    }

    /// Tuesday 8 December 2026, for tests and previews.
    #[cfg(test)]
    pub fn fixed(time: &str) -> Self {
        let utf16 = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        Self {
            time: utf16(time),
            utc: utf16("17:44"),
            date: utf16("Tue, 8 Dec"),
            day: utf16("Tue 8"),
            week: 50,
            weekday: 1,
            year: 2026,
            month: 12,
            day_of_month: 8,
            initials: "MTWTFSS".chars().map(String::from).collect(),
        }
    }
}

/// How many minutes into the local day it is.
pub fn local_minutes() -> u32 {
    let st = unsafe { GetLocalTime() };
    u32::from(st.wHour) * 60 + u32::from(st.wMinute)
}

/// The next time the local clock reads `hour`:00, as a time. Worked out on the calendar, so a day with a
/// clock change is 23 or 25 hours long and the answer is still that hour.
pub fn next_local_hour(hour: u16) -> std::time::SystemTime {
    let mut local = unsafe { GetLocalTime() };
    let was_past = (local.wHour, local.wMinute, local.wSecond) >= (hour, 0, 0);
    (local.wHour, local.wMinute, local.wSecond, local.wMilliseconds) = (hour, 0, 0, 0);
    let mut file = windows::Win32::Foundation::FILETIME::default();
    unsafe {
        let _ = SystemTimeToFileTime(&local, &mut file);
    }
    let mut ticks = (u64::from(file.dwHighDateTime) << 32) | u64::from(file.dwLowDateTime);
    if was_past {
        ticks += 24 * 3600 * 10_000_000;
    }
    file = windows::Win32::Foundation::FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut wall, mut utc) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&file, &mut wall);
        let _ = TzSpecificLocalTimeToSystemTime(None, &wall, &mut utc);
        let _ = SystemTimeToFileTime(&utc, &mut file);
    }
    let ticks = (u64::from(file.dwHighDateTime) << 32) | u64::from(file.dwLowDateTime);
    // FILETIME counts 100 ns from 1601; the Unix epoch is 11644473600 s later.
    std::time::UNIX_EPOCH + std::time::Duration::from_nanos(ticks.saturating_sub(116_444_736_000_000_000) * 100)
}

/// A time of day as the user's regional settings show it, like "7:44 AM" or "07:44".
pub fn minutes_label(minutes: u32) -> String {
    let st = SYSTEMTIME { wYear: 2024, wMonth: 1, wDay: 1, wHour: (minutes / 60 % 24) as u16, wMinute: (minutes % 60) as u16, ..Default::default() };
    let mut buf = [0u16; 32];
    let n = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&st), PCWSTR::null(), Some(&mut buf)) };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
}

/// "3 PM" or "15", as the user's regional settings show an hour on its own.
pub fn hour_label(hour: u16) -> String {
    let st = SYSTEMTIME { wYear: 2024, wMonth: 1, wDay: 1, wHour: hour % 24, ..Default::default() };
    let mut buf = [0u16; 32];
    let n = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOMINUTESORSECONDS, Some(&st), PCWSTR::null(), Some(&mut buf)) };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
}

pub fn ms_until_next_minute(second: u16, millis: u16) -> u32 {
    60_000 - (second as u32 * 1000 + millis as u32)
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// 0 is Sunday.
fn weekday_sunday0(year: i32, month: u32, day: u32) -> i32 {
    const OFFSET: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = year - i32::from(month < 3);
    (y + y / 4 - y / 100 + y / 400 + OFFSET[month as usize - 1] + day as i32) % 7
}

fn weeks_in_year(year: i32) -> i32 {
    let p = |y: i32| (y + y / 4 - y / 100 + y / 400) % 7;
    if p(year) == 4 || p(year - 1) == 3 { 53 } else { 52 }
}

pub fn iso_week(year: i32, month: u32, day: u32) -> u32 {
    const BEFORE_MONTH: [i32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let leap = i32::from(is_leap(year) && month > 2);
    let ordinal = BEFORE_MONTH[month as usize - 1] + day as i32 + leap;
    let weekday = (weekday_sunday0(year, month, day) + 6) % 7 + 1;
    let week = (ordinal - weekday + 10) / 7;
    if week < 1 {
        weeks_in_year(year - 1) as u32
    } else if week > weeks_in_year(year) {
        1
    } else {
        week as u32
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_local_time_of_day_is_a_minute_of_the_day() {
        assert!(local_minutes() < 24 * 60);
    }

    use super::*;

    #[test]
    fn the_next_morning_is_within_a_day_and_a_bit_ahead() {
        let now = std::time::SystemTime::now();
        let wait = next_local_hour(8).duration_since(now).expect("in the future");
        assert!(wait <= std::time::Duration::from_secs(25 * 3600), "{wait:?}");
    }

    #[test]
    fn wait_until_the_minute_rolls_over() {
        assert_eq!(ms_until_next_minute(0, 0), 60_000);
        assert_eq!(ms_until_next_minute(30, 250), 29_750);
        assert_eq!(ms_until_next_minute(59, 999), 1);
    }

    #[test]
    fn formats_something() {
        let c = Clock::now();
        assert!(!c.time.is_empty());
        assert!(!c.date.is_empty());
        assert!(!c.day.is_empty());
        assert_eq!(c.initials.len(), 7);
        assert!(c.initials.iter().all(|i| !i.is_empty()));
        assert!(c.weekday < 7 && (1..=53).contains(&c.week));
    }

    #[test]
    fn iso_weeks_match_known_dates() {
        assert_eq!(iso_week(2026, 12, 8), 50);
        assert_eq!(iso_week(2026, 1, 1), 1);
        assert_eq!(iso_week(2021, 1, 1), 53);
        assert_eq!(iso_week(2024, 12, 30), 1);
        assert_eq!(iso_week(2020, 12, 31), 53);
        assert_eq!(iso_week(2024, 3, 1), 9);
    }

    #[test]
    fn an_hour_has_a_label() {
        assert!(!hour_label(15).is_empty());
        assert!(!hour_label(0).is_empty());
    }

    #[test]
    fn weekdays_match_known_dates() {
        assert_eq!(weekday_sunday0(2026, 12, 8), 2);
        assert_eq!(weekday_sunday0(2024, 1, 1), 1);
        assert_eq!(weekday_sunday0(2000, 2, 29), 2);
    }
}
