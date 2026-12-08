use windows::Win32::{
    Foundation::FILETIME,
    System::{
        SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::GetSystemTimes,
    },
};

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Stats {
    /// 0.0 to 1.0
    pub cpu: f32,
    /// 0.0 to 1.0
    pub ram: f32,
    pub uptime_secs: u64,
}

/// Idle, kernel and user times, in 100 ns ticks. Kernel time includes idle time.
type Times = (u64, u64, u64);

#[derive(Default)]
pub struct Sampler {
    last: Option<Times>,
}

fn ticks(f: FILETIME) -> u64 {
    (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)
}

fn cpu_load(before: Times, now: Times) -> f32 {
    let total = now.1.saturating_sub(before.1) + now.2.saturating_sub(before.2);
    let idle = now.0.saturating_sub(before.0);
    if total == 0 { 0.0 } else { (total.saturating_sub(idle) as f32 / total as f32).clamp(0.0, 1.0) }
}

impl Sampler {
    /// Forgets the last reading, so the next CPU figure covers only the time after it.
    pub fn reset(&mut self) {
        self.last = None;
    }

    pub fn sample(&mut self) -> Stats {
        let mut times = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        let read = unsafe { GetSystemTimes(Some(&mut times.0), Some(&mut times.1), Some(&mut times.2)) };
        let now = (ticks(times.0), ticks(times.1), ticks(times.2));
        let cpu = match (read.is_ok(), self.last) {
            (true, Some(before)) => cpu_load(before, now),
            _ => 0.0,
        };
        if read.is_ok() {
            self.last = Some(now);
        }

        let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        let ram = match unsafe { GlobalMemoryStatusEx(&mut memory) } {
            Ok(()) => memory.dwMemoryLoad as f32 / 100.0,
            Err(_) => 0.0,
        };
        Stats { cpu, ram, uptime_secs: unsafe { GetTickCount64() } / 1000 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_is_busy_time_over_total_time() {
        // 1000 ticks passed, 250 of them idle.
        assert_eq!(cpu_load((0, 0, 0), (250, 600, 400)), 0.75);
        assert_eq!(cpu_load((0, 0, 0), (1000, 1000, 0)), 0.0);
        assert_eq!(cpu_load((5, 5, 5), (5, 5, 5)), 0.0);
    }

    #[test]
    fn a_real_sample_is_sane() {
        let mut sampler = Sampler::default();
        let first = sampler.sample();
        assert_eq!(first.cpu, 0.0);
        assert!((0.0..=1.0).contains(&first.ram) && first.ram > 0.0);
        assert!(first.uptime_secs > 0);
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!((0.0..=1.0).contains(&sampler.sample().cpu));
    }
}
