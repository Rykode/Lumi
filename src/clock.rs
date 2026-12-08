use windows::{
    Win32::{
        Foundation::SYSTEMTIME,
        Globalization::*,
        System::SystemInformation::GetLocalTime,
    },
    core::*,
};

/// Local time and date as UTF-16. The time follows the user's regional format; the date is a fixed pattern.
pub struct Clock {
    pub time: Vec<u16>,
    pub date: Vec<u16>,
    /// Short form for the collapsed notch, like "Tue 8".
    pub day: Vec<u16>,
    pub hour: u16,
    /// ISO week number.
    pub week: u32,
    /// Monday is 0.
    pub weekday: usize,
    pub year: i32,
    pub month: u32,
    pub day_of_month: u32,
    /// "December" in the user's language.
    pub month_name: Vec<u16>,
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
            let mut time = [0u16; 64];
            let n = GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&st), PCWSTR::null(), Some(&mut time));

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
                date: format_date(w!("ddd, d MMM"), &st, 64),
                day: format_date(w!("ddd d"), &st, 32),
                hour: st.wHour,
                week: iso_week(i32::from(st.wYear), u32::from(st.wMonth), u32::from(st.wDay)),
                weekday: (usize::from(st.wDayOfWeek) + 6) % 7,
                year: i32::from(st.wYear),
                month: u32::from(st.wMonth),
                day_of_month: u32::from(st.wDay),
                month_name: format_date(w!("MMMM"), &st, 64),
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
            date: utf16("Tue, 8 Dec"),
            day: utf16("Tue 8"),
            hour: 19,
            week: 50,
            weekday: 1,
            year: 2026,
            month: 12,
            day_of_month: 8,
            month_name: utf16("December"),
            initials: "MTWTFSS".chars().map(String::from).collect(),
        }
    }
}

pub fn current_hour() -> u16 {
    unsafe { GetLocalTime() }.wHour
}

/// "3 PM" or "15", as the user's regional settings show an hour on its own.
pub fn hour_label(hour: u16) -> String {
    let st = SYSTEMTIME { wYear: 2024, wMonth: 1, wDay: 1, wHour: hour % 24, ..Default::default() };
    let mut buf = [0u16; 32];
    let n = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOMINUTESORSECONDS, Some(&st), PCWSTR::null(), Some(&mut buf)) };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// One square of the month grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalendarCell {
    pub day: u32,
    /// False for the tail of the previous month and the start of the next.
    pub in_month: bool,
    pub weekend: bool,
}

/// Six weeks starting on a Monday: the month, padded with days of its neighbours.
pub fn month_grid(year: i32, month: u32) -> Vec<CalendarCell> {
    let offset = weekday_monday0(year, month, 1) as i32;
    let (this, before) = (days_in_month(year, month) as i32, days_in_month(if month == 1 { year - 1 } else { year }, if month == 1 { 12 } else { month - 1 }) as i32);
    (0..42)
        .map(|i| {
            let n = i - offset + 1;
            let (day, in_month) = if n < 1 {
                ((before + n) as u32, false)
            } else if n > this {
                ((n - this) as u32, false)
            } else {
                (n as u32, true)
            };
            CalendarCell { day, in_month, weekend: i % 7 >= 5 }
        })
        .collect()
}

/// The ISO week number of grid row `row`, from the row's Thursday.
pub fn week_of_row(year: i32, month: u32, row: usize) -> u32 {
    let n = row as i32 * 7 + 3 - weekday_monday0(year, month, 1) as i32 + 1;
    let (mut y, mut m, mut d) = (year, month, n);
    if d < 1 {
        (y, m) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
        d += days_in_month(y, m) as i32;
    } else if d > days_in_month(y, m) as i32 {
        d -= days_in_month(y, m) as i32;
        (y, m) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    }
    iso_week(y, m, d as u32)
}

/// Monday is 0.
pub fn weekday_monday0(year: i32, month: u32, day: u32) -> usize {
    ((weekday_sunday0(year, month, day) + 6) % 7) as usize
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
    use super::*;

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
    fn month_lengths_and_weekdays() {
        assert_eq!(days_in_month(2026, 12), 31);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(1900, 2), 28);
        assert_eq!(days_in_month(2026, 11), 30);
        assert_eq!(weekday_monday0(2026, 12, 8), 1); // Tuesday
        assert_eq!(weekday_monday0(2026, 12, 6), 6); // Sunday
    }

    #[test]
    fn the_month_grid_pads_with_neighbouring_days() {
        // December 2026 starts on a Tuesday.
        let grid = month_grid(2026, 12);
        assert_eq!(grid.len(), 42);
        assert_eq!((grid[0].day, grid[0].in_month), (30, false));
        assert_eq!((grid[1].day, grid[1].in_month), (1, true));
        assert_eq!((grid[31].day, grid[31].in_month), (31, true));
        assert_eq!((grid[32].day, grid[32].in_month), (1, false));
        assert!(grid[5].weekend && grid[6].weekend && !grid[4].weekend);
        // January steps back into December of the year before.
        assert_eq!(month_grid(2026, 1)[0].day, 29);
        assert_eq!(grid.iter().filter(|c| c.in_month).count(), 31);
    }

    #[test]
    fn rows_carry_their_iso_week() {
        assert_eq!(week_of_row(2026, 12, 0), 49);
        assert_eq!(week_of_row(2026, 12, 1), 50);
        assert_eq!(week_of_row(2026, 12, 4), 53);
        // The first row of January 2027 still belongs to week 53 of 2026.
        assert_eq!(week_of_row(2027, 1, 0), 53);
        assert_eq!(week_of_row(2024, 3, 0), 9);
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
