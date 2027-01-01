// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Holds this program to what the user allows it. Roblox and Studio are never touched.
//!
//! Windows may turn down every request in here. Then the limit does less, and nothing else happens.

use std::ptr::null;
use std::sync::{Mutex, OnceLock, PoisonError};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::*;
use windows_sys::Win32::System::Memory::{SetProcessWorkingSetSizeEx, QUOTA_LIMITS_HARDWS_MAX_DISABLE};
use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
};

use super::current_process_ram_mb;

/// Gives back every page Windows will take. What is still needed comes back cheaply, but doing this
/// all the time makes the program stutter.
pub fn trim_process_memory() -> bool {
    unsafe { K32EmptyWorkingSet(GetCurrentProcess()) != 0 }
}

/// Holds the program to these limits from now on. Costs nothing when they already apply.
pub fn apply_resource_limits(ram_limit_mb: Option<u32>, cpu_limit_pct: Option<u8>) {
    static APPLIED: Mutex<(Option<u32>, Option<u32>)> = Mutex::new((None, None));

    let wanted = (ram_limit_mb.map(|mb| mb.clamp(128, 4096)), cpu_rate(cpu_limit_pct));
    let mut applied = APPLIED.lock().unwrap_or_else(PoisonError::into_inner);
    // Without a RAM limit there is nothing to do, not even after one. An old one is only a hint and
    // far above what every program starts with, and putting that back would empty the working set.
    if let Some(mb) = wanted.0.filter(|_| wanted.0 != applied.0) {
        limit_ram(mb);
    }
    if wanted.1 != applied.1 {
        limit_cpu(wanted.1);
    }
    *applied = wanted;
}

fn limit_ram(mb: u32) {
    let (min, max) = working_set(mb);
    unsafe { SetProcessWorkingSetSizeEx(GetCurrentProcess(), min, max, QUOTA_LIMITS_HARDWS_MAX_DISABLE) };
    if current_process_ram_mb().is_some_and(|now| now > mb as f32) {
        trim_process_memory();
    }
}

/// The least and the most in bytes. The most is a soft limit: a hard one would leave the program
/// busy with nothing but paging.
fn working_set(mb: u32) -> (usize, usize) {
    let max = mb as usize * 1024 * 1024;
    (max.min(64 * 1024 * 1024) / 4, max)
}

/// A limit as Windows wants it, in hundredths of a percent of all cores together.
fn cpu_rate(limit_pct: Option<u8>) -> Option<u32> {
    limit_pct.filter(|pct| *pct < 100).map(|pct| u32::from(pct.max(10)) * 100)
}

fn limit_cpu(rate: Option<u32>) {
    // Made when a limit is first wanted. A process cannot leave a job again, so there is only ever
    // this one, and a failed try stays one.
    static JOB: OnceLock<Option<usize>> = OnceLock::new();

    if let Some(job) = *JOB.get_or_init(join_job) {
        let mut control = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION::default();
        if let Some(rate) = rate {
            control.ControlFlags = JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP;
            control.Anonymous.CpuRate = rate;
        }
        set_job(job as HANDLE, JobObjectCpuRateControlInformation, &control);
    }
    let low = rate.is_some_and(|r| r <= 5000);
    unsafe { SetPriorityClass(GetCurrentProcess(), if low { BELOW_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS }) };
}

/// Puts this program into a job of its own. The handle stays open until the program ends.
fn join_job() -> Option<usize> {
    let job = unsafe { CreateJobObjectW(null(), null()) };
    if job.is_null() {
        return None;
    }
    // Lets go of everything started from here. Without it Roblox and Studio would be capped too, so
    // without it there is no limit.
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
    let joined = set_job(job, JobObjectExtendedLimitInformation, &limits)
        && unsafe { AssignProcessToJobObject(job, GetCurrentProcess()) } != 0;
    if !joined {
        unsafe { CloseHandle(job) };
    }
    joined.then_some(job as usize)
}

fn set_job<T>(job: HANDLE, what: JOBOBJECTINFOCLASS, to: &T) -> bool {
    unsafe { SetInformationJobObject(job, what, std::ptr::from_ref(to).cast(), size_of::<T>() as u32) != 0 }
}

// Nothing here may apply a limit: the test program would keep it.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_rates_are_hundredths_and_never_below_ten_percent() {
        for (pct, rate) in [(50, 5000), (25, 2500), (5, 1000), (99, 9900)] {
            assert_eq!(cpu_rate(Some(pct)), Some(rate));
        }
        for none in [None, Some(100), Some(200)] {
            assert_eq!(cpu_rate(none), None);
        }
    }

    #[test]
    fn the_working_set_starts_at_a_quarter_but_at_most_16_mb() {
        assert_eq!(working_set(256), (16_777_216, 268_435_456));
        assert_eq!(working_set(128).0, 16_777_216);
        assert_eq!(working_set(32).0, 8 << 20);
    }
}
