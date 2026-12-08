use windows::{
    Win32::{Globalization::*, System::SystemInformation::GetLocalTime},
    core::*,
};

/// Local time and date as UTF-16. The time follows the user's regional format; the date is a fixed pattern.
pub struct Clock {
    pub time: Vec<u16>,
    pub date: Vec<u16>,
    /// Short form for the collapsed notch, like "Tue 8".
    pub day: Vec<u16>,
}

impl Clock {
    pub fn now() -> Self {
        unsafe {
            let st = GetLocalTime();
            let mut time = [0u16; 64];
            let n = GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&st), PCWSTR::null(), Some(&mut time));
            let mut date = [0u16; 64];
            let m = GetDateFormatEx(
                PCWSTR::null(),
                ENUM_DATE_FORMATS_FLAGS(0),
                Some(&st),
                w!("ddd, d MMM"),
                Some(&mut date),
                PCWSTR::null(),
            );
            let mut day = [0u16; 32];
            let d = GetDateFormatEx(
                PCWSTR::null(),
                ENUM_DATE_FORMATS_FLAGS(0),
                Some(&st),
                w!("ddd d"),
                Some(&mut day),
                PCWSTR::null(),
            );
            // The returned counts include the trailing null.
            let cut = |buf: &[u16], n: i32| buf[..(n.max(1) - 1) as usize].to_vec();
            Self { time: cut(&time, n), date: cut(&date, m), day: cut(&day, d) }
        }
    }
}

pub fn ms_until_next_minute(second: u16, millis: u16) -> u32 {
    60_000 - (second as u32 * 1000 + millis as u32)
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
    }
}
