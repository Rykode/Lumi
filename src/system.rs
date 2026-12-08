use std::time::Instant;

use windows::{
    Win32::{
        Foundation::FILETIME,
        NetworkManagement::{
            IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2},
            Ndis::IfOperStatusUp,
        },
        Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives},
        System::{
            SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::GetSystemTimes,
        },
    },
    core::*,
};

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Stats {
    /// 0.0 to 1.0
    pub cpu: f32,
    /// 0.0 to 1.0
    pub ram: f32,
    pub uptime_secs: u64,
    /// Network throughput over the last second, in bytes per second.
    pub net_down: u64,
    pub net_up: u64,
    /// Speed of the fastest connected adapter, in bits per second.
    pub link_bps: u64,
    pub drives: Vec<Drive>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub letter: char,
    pub total: u64,
    pub free: u64,
}

impl Drive {
    /// 0.0 to 1.0
    pub fn used(&self) -> f32 {
        if self.total == 0 { 0.0 } else { (1.0 - self.free as f32 / self.total as f32).clamp(0.0, 1.0) }
    }
}

/// Idle, kernel and user times, in 100 ns ticks. Kernel time includes idle time.
type Times = (u64, u64, u64);

#[derive(Default)]
pub struct Sampler {
    last: Option<Times>,
    /// Bytes received and sent, and when they were read.
    net: Option<(u64, u64, Instant)>,
    drives: Vec<Drive>,
    samples: u32,
}

/// Bytes per second between two byte counts taken `secs` apart.
fn rate(before: u64, now: u64, secs: f64) -> u64 {
    if secs <= 0.0 { 0 } else { (now.saturating_sub(before) as f64 / secs) as u64 }
}

/// Total bytes in and out and the fastest link, over the real network adapters that are up.
fn network() -> Option<(u64, u64, u64)> {
    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table).0 != 0 || table.is_null() {
            return None;
        }
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        let (mut down, mut up, mut link) = (0u64, 0u64, 0u64);
        for row in rows {
            // Bit 0 of the flags marks a hardware adapter, which skips virtual switches and tunnels
            // that would count the same traffic twice.
            let hardware = row.InterfaceAndOperStatusFlags._bitfield & 1 == 1;
            if hardware && row.OperStatus == IfOperStatusUp {
                down += row.InOctets;
                up += row.OutOctets;
                link = link.max(row.ReceiveLinkSpeed);
            }
        }
        FreeMibTable(table as *const _);
        Some((down, up, link))
    }
}

fn fixed_drives() -> Vec<Drive> {
    const DRIVE_FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    (0..26u32)
        .filter(|bit| mask >> bit & 1 == 1)
        .filter_map(|bit| {
            let letter = (b'A' + bit as u8) as char;
            let root = HSTRING::from(format!("{letter}:\\"));
            if unsafe { GetDriveTypeW(&root) } != DRIVE_FIXED {
                return None;
            }
            let (mut total, mut free) = (0u64, 0u64);
            unsafe { GetDiskFreeSpaceExW(&root, None, Some(&mut total), Some(&mut free)) }.ok()?;
            Some(Drive { letter, total, free })
        })
        .collect()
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

        let (mut net_down, mut net_up, mut link_bps) = (0, 0, 0);
        if let Some((down, up, link)) = network() {
            let now = Instant::now();
            if let Some((d0, u0, at)) = self.net {
                let secs = now.duration_since(at).as_secs_f64();
                (net_down, net_up) = (rate(d0, down, secs), rate(u0, up, secs));
            }
            self.net = Some((down, up, now));
            link_bps = link;
        }

        // Drive sizes change slowly; ask every ten readings.
        if self.samples.is_multiple_of(10) {
            self.drives = fixed_drives();
        }
        self.samples = self.samples.wrapping_add(1);

        Stats {
            cpu,
            ram,
            uptime_secs: unsafe { GetTickCount64() } / 1000,
            net_down,
            net_up,
            link_bps,
            drives: self.drives.clone(),
        }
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
    fn rates_are_bytes_per_second() {
        assert_eq!(rate(1_000, 3_000, 2.0), 1_000);
        assert_eq!(rate(5_000, 1_000, 1.0), 0, "a counter that went backwards is not a negative rate");
        assert_eq!(rate(0, 10, 0.0), 0);
    }

    #[test]
    fn used_space_is_a_fraction() {
        assert_eq!(Drive { letter: 'C', total: 200, free: 50 }.used(), 0.75);
        assert_eq!(Drive { letter: 'D', total: 0, free: 0 }.used(), 0.0);
    }

    #[test]
    fn this_pc_has_a_fixed_drive() {
        let drives = fixed_drives();
        assert!(!drives.is_empty());
        assert!(drives.iter().all(|d| d.total > 0 && d.free <= d.total));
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
