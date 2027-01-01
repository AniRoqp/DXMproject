// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! How busy the PC and this program are, and what this program may use. Nothing of it is sent
//! anywhere.
//!
//! The readings come from counters Windows keeps anyway. `limits` holds the program to a share of
//! RAM and CPU, `panel` shows and sets all of it, in the menu under the user's picture.

mod limits;
mod panel;

use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, GetSystemTimes};

pub use limits::{apply_resource_limits, trim_process_memory};
pub use panel::panel;

const MB: f32 = 1024.0 * 1024.0;

/// Time spent since the start, over all cores, in units of 100 ns.
#[derive(Clone, Copy)]
pub struct CpuRawTimes {
    idle: u64,
    /// Windows counts idle time in here as well.
    kernel: u64,
    user: u64,
    own_kernel: u64,
    own_user: u64,
}

pub fn read_raw_cpu_times() -> Option<CpuRawTimes> {
    let [mut idle, mut kernel, mut user, mut own_kernel, mut own_user, mut unused] = [FILETIME::default(); 6];
    let (all, own) = unsafe {
        let exited: *mut FILETIME = &mut unused;
        (
            GetSystemTimes(&mut idle, &mut kernel, &mut user),
            GetProcessTimes(GetCurrentProcess(), exited, exited, &mut own_kernel, &mut own_user),
        )
    };
    let time = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    let own_time = |t| if own == 0 { 0 } else { time(t) };
    (all != 0).then(|| CpuRawTimes {
        idle: time(idle),
        kernel: time(kernel),
        user: time(user),
        own_kernel: own_time(own_kernel),
        own_user: own_time(own_user),
    })
}

/// Averages between two looks in percent: the whole PC, then this program. 100 means every core.
pub fn compute_cpu_percentages(earlier: CpuRawTimes, later: CpuRawTimes) -> (f32, f32) {
    let grown = |of: fn(&CpuRawTimes) -> u64| of(&later).saturating_sub(of(&earlier));
    let all = grown(|t| t.kernel).saturating_add(grown(|t| t.user));
    if all == 0 {
        return (0.0, 0.0);
    }
    let pct = |part: u64| (part as f64 / all as f64 * 100.0).min(100.0) as f32;
    let own = grown(|t| t.own_kernel).saturating_add(grown(|t| t.own_user));
    (pct(all.saturating_sub(grown(|t| t.idle))), pct(own))
}

/// Physical memory: percent in use, GB in use, GB there is.
pub fn read_system_memory() -> Option<(f32, f32, f32)> {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let answered = unsafe { GlobalMemoryStatusEx(&mut m) } != 0;
    memory_use(m.ullTotalPhys, m.ullAvailPhys).filter(|_| answered)
}

fn memory_use(total: u64, free: u64) -> Option<(f32, f32, f32)> {
    let gb = |bytes: u64| bytes as f32 / (1024.0 * MB);
    let used = total.saturating_sub(free);
    (total > 0).then(|| ((used as f64 / total as f64 * 100.0) as f32, gb(used), gb(total)))
}

/// The working set of this program, which is what the RAM limit is about.
pub fn current_process_ram_mb() -> Option<f32> {
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let mut m = PROCESS_MEMORY_COUNTERS { cb: size, ..Default::default() };
    let answered = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m, size) } != 0;
    answered.then(|| m.WorkingSetSize as f32 / MB)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times([idle, kernel, user, own_kernel, own_user]: [u64; 5]) -> CpuRawTimes {
        CpuRawTimes { idle, kernel, user, own_kernel, own_user }
    }

    #[test]
    fn cpu_use_leaves_idle_time_out_and_stays_in_range() {
        for (earlier, later, expected) in [
            ([800, 900, 100, 20, 10], [1500, 1700, 300, 45, 35], (30.0, 5.0)),
            ([800, 900, 100, 20, 10], [800, 900, 100, 20, 10], (0.0, 0.0)),
            ([0; 5], [1000, 1000, 0, 0, 0], (0.0, 0.0)),
            ([0; 5], [0, 400, 600, 100, 400], (100.0, 50.0)),
            ([500, 500, 0, 0, 0], [400, 400, 0, 0, 0], (0.0, 0.0)),
            ([0; 5], [2000, 1000, 0, 0, 0], (0.0, 0.0)),
            ([0; 5], [0, u64::MAX, u64::MAX, 0, 0], (100.0, 0.0)),
        ] {
            assert_eq!(compute_cpu_percentages(times(earlier), times(later)), expected, "{earlier:?} {later:?}");
        }
    }

    #[test]
    fn memory_in_use_is_what_is_not_free() {
        assert_eq!(memory_use(16 << 30, 4 << 30), Some((75.0, 12.0, 16.0)));
        assert_eq!(memory_use(0, 0), None);
    }

    #[test]
    fn windows_answers_with_sensible_numbers() {
        let (earlier, later) = (read_raw_cpu_times().unwrap(), read_raw_cpu_times().unwrap());
        let (pc, own) = compute_cpu_percentages(earlier, later);
        assert!((0.0..=100.0).contains(&pc) && (0.0..=100.0).contains(&own));
        let (pct, used, total) = read_system_memory().unwrap();
        assert!((0.0..=100.0).contains(&pct) && used <= total);
        assert!(current_process_ram_mb().unwrap() > 1.0);
    }
}
