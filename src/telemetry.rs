use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText};

use crate::theme::{accent_color, bold, pal};
use crate::types::Settings;
use crate::ui::icons::Icon;
use crate::ui::widgets::{icon_button, pill, segmented, Fill};

/// How often the numbers move while the panel is open. Nothing is sampled while it is closed.
const SAMPLE_INTERVAL: Duration = Duration::from_millis(1000);

#[derive(Clone, Copy)]
pub struct CpuRawTimes {
    idle: u64,
    kernel: u64,
    user: u64,
    proc_kernel: u64,
    proc_user: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TelemetrySnapshot {
    pub ram_pct: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub proc_ram_mb: f32,
    pub cpu_pct: f32,
    pub proc_cpu_pct: f32,
}

#[derive(Default)]
struct TelemetryState {
    last_sample: Option<Instant>,
    prev_cpu: Option<CpuRawTimes>,
    snapshot: TelemetrySnapshot,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TelemetryActions {
    pub settings_changed: bool,
    pub trim_ram_requested: bool,
}

impl TelemetryState {
    fn sample(&mut self, now: Instant) -> TelemetrySnapshot {
        let since = self.last_sample.map(|t| now.saturating_duration_since(t));
        if since.is_none_or(|d| d >= SAMPLE_INTERVAL) {
            // Left over from the last time the panel was open; an average that old says nothing.
            if since.is_some_and(|d| d > SAMPLE_INTERVAL * 5) {
                self.prev_cpu = None;
            }
            self.last_sample = Some(now);
            self.refresh_os_metrics();
        }
        self.snapshot
    }

    fn refresh_os_metrics(&mut self) {
        if let Some((pct, used_gb, total_gb)) = read_system_memory() {
            self.snapshot.ram_pct = pct;
            self.snapshot.ram_used_gb = used_gb;
            self.snapshot.ram_total_gb = total_gb;
        }
        if let Some(mb) = read_process_memory_mb() {
            self.snapshot.proc_ram_mb = mb;
        }
        if let Some(cur) = read_raw_cpu_times() {
            if let Some(prev) = self.prev_cpu {
                let (sys_pct, proc_pct) = compute_cpu_percentages(prev, cur);
                self.snapshot.cpu_pct = sys_pct;
                self.snapshot.proc_cpu_pct = proc_pct;
            }
            self.prev_cpu = Some(cur);
        }
    }
}

pub fn compute_cpu_percentages(prev: CpuRawTimes, cur: CpuRawTimes) -> (f32, f32) {
    let d_idle = cur.idle.saturating_sub(prev.idle);
    let d_kernel = cur.kernel.saturating_sub(prev.kernel);
    let d_user = cur.user.saturating_sub(prev.user);
    let d_total = d_kernel.saturating_add(d_user);
    if d_total == 0 {
        return (0.0, 0.0);
    }
    // On Windows GetSystemTimes, kernel time includes idle time.
    let busy = d_total.saturating_sub(d_idle);
    let sys_pct = ((busy as f64 / d_total as f64) * 100.0).clamp(0.0, 100.0) as f32;

    let d_proc = cur
        .proc_kernel
        .saturating_sub(prev.proc_kernel)
        .saturating_add(cur.proc_user.saturating_sub(prev.proc_user));
    let proc_pct = ((d_proc as f64 / d_total as f64) * 100.0).clamp(0.0, 100.0) as f32;
    (sys_pct, proc_pct)
}

#[cfg(windows)]
#[inline]
fn filetime_to_u64(ft: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

#[cfg(windows)]
pub fn read_raw_cpu_times() -> Option<CpuRawTimes> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, GetSystemTimes};

    unsafe {
        let mut idle = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut kernel = idle;
        let mut user = idle;
        if GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0 {
            return None;
        }

        let mut p_create = idle;
        let mut p_exit = idle;
        let mut p_kernel = idle;
        let mut p_user = idle;
        let got_proc = GetProcessTimes(
            GetCurrentProcess(),
            &mut p_create,
            &mut p_exit,
            &mut p_kernel,
            &mut p_user,
        ) != 0;

        Some(CpuRawTimes {
            idle: filetime_to_u64(idle),
            kernel: filetime_to_u64(kernel),
            user: filetime_to_u64(user),
            proc_kernel: if got_proc { filetime_to_u64(p_kernel) } else { 0 },
            proc_user: if got_proc { filetime_to_u64(p_user) } else { 0 },
        })
    }
}

#[cfg(not(windows))]
pub fn read_raw_cpu_times() -> Option<CpuRawTimes> {
    None
}

#[cfg(windows)]
pub fn read_system_memory() -> Option<(f32, f32, f32)> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    unsafe {
        let mut mem: MEMORYSTATUSEX = std::mem::zeroed();
        mem.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut mem) == 0 || mem.ullTotalPhys == 0 {
            return None;
        }
        let total = mem.ullTotalPhys as f64;
        let avail = mem.ullAvailPhys as f64;
        let used = (total - avail).max(0.0);
        let gb = 1024.0 * 1024.0 * 1024.0;
        let pct = ((used / total) * 100.0).clamp(0.0, 100.0) as f32;
        Some((pct, (used / gb) as f32, (total / gb) as f32))
    }
}

#[cfg(not(windows))]
pub fn read_system_memory() -> Option<(f32, f32, f32)> {
    None
}

#[cfg(windows)]
fn read_process_memory_mb() -> Option<f32> {
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    unsafe {
        let mut pmc: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) == 0 {
            return None;
        }
        Some((pmc.WorkingSetSize as f64 / (1024.0 * 1024.0)) as f32)
    }
}

#[cfg(not(windows))]
fn read_process_memory_mb() -> Option<f32> {
    None
}

pub fn current_process_ram_mb() -> Option<f32> {
    read_process_memory_mb()
}

pub fn max_video_cache_for_ram_limit(ram_limit_mb: Option<u32>) -> usize {
    match ram_limit_mb {
        None => 3,
        Some(mb) if mb <= 192 => 1,
        Some(mb) if mb <= 320 => 2,
        Some(mb) if mb <= 640 => 4,
        Some(_) => 6,
    }
}

pub fn compute_cpu_rate_param(cpu_limit_pct: Option<u8>) -> Option<u32> {
    cpu_limit_pct
        .map(|pct| pct.clamp(10, 100))
        .filter(|&pct| pct < 100)
        .map(|pct| (pct as u32) * 100)
}

#[cfg(windows)]
pub fn trim_process_memory() -> bool {
    use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    unsafe { K32EmptyWorkingSet(GetCurrentProcess()) != 0 }
}

#[cfg(not(windows))]
pub fn trim_process_memory() -> bool {
    false
}

#[cfg(windows)]
fn ensure_cpu_limit_job() -> Option<windows_sys::Win32::Foundation::HANDLE> {
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    static JOB_HANDLE: OnceLock<Option<isize>> = OnceLock::new();
    let stored = *JOB_HANDLE.get_or_init(|| unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return None;
        }
        // Allow spawned RobloxPlayerBeta.exe processes to break away uncapped.
        let mut ext: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        ext.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
        let _ = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const ext).cast(),
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if AssignProcessToJobObject(job, GetCurrentProcess()) == 0 {
            windows_sys::Win32::Foundation::CloseHandle(job);
            return None;
        }
        Some(job as isize)
    });
    stored.map(|v| v as windows_sys::Win32::Foundation::HANDLE)
}

#[cfg(windows)]
pub fn apply_resource_limits(ram_limit_mb: Option<u32>, cpu_limit_pct: Option<u8>) {
    use windows_sys::Win32::System::JobObjects::{
        JobObjectCpuRateControlInformation, SetInformationJobObject,
        JOBOBJECT_CPU_RATE_CONTROL_INFORMATION, JOB_OBJECT_CPU_RATE_CONTROL_ENABLE,
        JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
    };
    use windows_sys::Win32::System::Memory::{
        SetProcessWorkingSetSizeEx, QUOTA_LIMITS_HARDWS_MAX_DISABLE,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
    };

    static LAST_APPLIED: OnceLock<Mutex<Option<(Option<u32>, Option<u8>)>>> = OnceLock::new();
    let norm_ram = ram_limit_mb.map(|mb| mb.clamp(128, 4096));
    let norm_cpu = cpu_limit_pct.map(|p| p.clamp(10, 100)).filter(|&p| p < 100);
    let next = (norm_ram, norm_cpu);

    let cache = LAST_APPLIED.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = cache.lock() {
        if *guard == Some(next) {
            return;
        }
        *guard = Some(next);
    }

    unsafe {
        let proc_h = GetCurrentProcess();
        if let Some(mb) = norm_ram {
            let max_ws = (mb as usize).saturating_mul(1024 * 1024);
            let min_ws = (16 * 1024 * 1024usize).min(max_ws / 4);
            let _ = SetProcessWorkingSetSizeEx(
                proc_h,
                min_ws,
                max_ws,
                QUOTA_LIMITS_HARDWS_MAX_DISABLE,
            );
            if read_process_memory_mb().is_some_and(|cur| cur > mb as f32) {
                let _ = trim_process_memory();
            }
        } else {
            let _ = SetProcessWorkingSetSizeEx(
                proc_h,
                usize::MAX,
                usize::MAX,
                QUOTA_LIMITS_HARDWS_MAX_DISABLE,
            );
        }

        if let Some(job) = ensure_cpu_limit_job() {
            let mut info: JOBOBJECT_CPU_RATE_CONTROL_INFORMATION = std::mem::zeroed();
            if let Some(rate) = compute_cpu_rate_param(norm_cpu) {
                info.ControlFlags =
                    JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP;
                info.Anonymous.CpuRate = rate;
            }
            let _ = SetInformationJobObject(
                job,
                JobObjectCpuRateControlInformation,
                (&raw const info).cast(),
                std::mem::size_of::<JOBOBJECT_CPU_RATE_CONTROL_INFORMATION>() as u32,
            );
        }

        let prio = if norm_cpu.is_some_and(|p| p <= 50) {
            BELOW_NORMAL_PRIORITY_CLASS
        } else {
            NORMAL_PRIORITY_CLASS
        };
        let _ = SetPriorityClass(proc_h, prio);
    }
}

#[cfg(not(windows))]
pub fn apply_resource_limits(_ram_limit_mb: Option<u32>, _cpu_limit_pct: Option<u8>) {}

/// Round button in the top bar; opens live usage and the RAM and CPU limits.
pub fn perf_button(ui: &mut egui::Ui, settings: &mut Settings) -> TelemetryActions {
    let resp = icon_button(ui, Icon::Cpu, 38.0, "Performance and limits");
    let mut actions = TelemetryActions::default();
    egui::Popup::from_toggle_button_response(&resp)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .gap(8.0)
        .show(|ui| perf_panel(ui, settings, &mut actions));
    actions
}

fn meter(ui: &mut egui::Ui, label: &str, value: String, part: f32, color: Color32) {
    let p = pal(ui);
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.0).color(p.muted));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value).font(bold(13.0)).color(p.text));
        });
    });
    let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 5.0), egui::Sense::hover());
    ui.painter().rect_filled(bar, 3, p.widget_inactive);
    let mut fill = bar;
    fill.set_width((bar.width() * part.clamp(0.0, 1.0)).max(5.0));
    ui.painter().rect_filled(fill, 3, color);
    ui.add_space(4.0);
}

fn perf_panel(ui: &mut egui::Ui, settings: &mut Settings, actions: &mut TelemetryActions) {
    let state = ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_default::<Arc<Mutex<TelemetryState>>>(egui::Id::NULL.with("telemetry")).clone()
    });
    let snap = state.lock().unwrap_or_else(|e| e.into_inner()).sample(Instant::now());
    ui.ctx().request_repaint_after(SAMPLE_INTERVAL);

    let p = pal(ui);
    let accent = accent_color(ui);
    ui.set_width(330.0);
    ui.spacing_mut().item_spacing.y = 8.0;
    ui.label(RichText::new("Performance").font(bold(16.0)));
    let ram_cap = settings.ram_limit_mb.map_or(1024.0, |mb| mb as f32);
    meter(ui, "DXMproject CPU", format!("{:.1}%", snap.proc_cpu_pct), snap.proc_cpu_pct / 25.0, accent);
    meter(ui, "DXMproject RAM", format!("{:.0} MB", snap.proc_ram_mb), snap.proc_ram_mb / ram_cap, accent);
    ui.label(
        RichText::new(format!(
            "Whole PC: {:.0}% CPU, {:.1} of {:.1} GB RAM ({:.0}%)",
            snap.cpu_pct, snap.ram_used_gb, snap.ram_total_gb, snap.ram_pct
        ))
        .size(12.0)
        .color(p.muted),
    );
    ui.separator();

    let heading = |ui: &mut egui::Ui, title: &str, now: String| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).font(bold(13.5)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(now).size(13.0).color(p.muted));
            });
        });
    };
    heading(ui, "RAM limit", settings.ram_limit_mb.map_or("Automatic".into(), |mb| format!("{mb} MB")));
    const RAM: [Option<u32>; 5] = [None, Some(192), Some(256), Some(512), Some(1024)];
    let at = RAM.iter().position(|o| *o == settings.ram_limit_mb).unwrap_or(usize::MAX);
    if let Some(i) = segmented(ui, &["Auto", "192M", "256M", "512M", "1G"], at) {
        settings.ram_limit_mb = RAM[i];
        actions.settings_changed = true;
    }
    ui.horizontal(|ui| {
        let mut mb = settings.ram_limit_mb.unwrap_or(512) as f32;
        let slider = egui::Slider::new(&mut mb, 128.0..=2048.0).step_by(32.0).suffix(" MB").fixed_decimals(0);
        if ui.add(slider).changed() {
            settings.ram_limit_mb = Some((mb.round() as u32).clamp(128, 2048));
            actions.settings_changed = true;
        }
        if pill(ui, None, "Trim now", Fill::Glass, 30.0)
            .on_hover_text("Drop cached pictures and previews and give unused RAM back")
            .clicked()
        {
            actions.trim_ram_requested = true;
        }
    });
    ui.add_space(4.0);

    heading(ui, "CPU limit", settings.cpu_limit_pct.map_or("Unlimited".into(), |pct| format!("{pct}%")));
    const CPU: [Option<u8>; 4] = [None, Some(25), Some(50), Some(75)];
    let at = CPU.iter().position(|o| *o == settings.cpu_limit_pct).unwrap_or(usize::MAX);
    if let Some(i) = segmented(ui, &["Unlimited", "25%", "50%", "75%"], at) {
        settings.cpu_limit_pct = CPU[i];
        actions.settings_changed = true;
    }
    let mut pct = settings.cpu_limit_pct.unwrap_or(100) as f32;
    if ui.add(egui::Slider::new(&mut pct, 15.0..=100.0).step_by(5.0).suffix("%").fixed_decimals(0)).changed() {
        let v = pct.round() as u8;
        settings.cpu_limit_pct = if v >= 100 { None } else { Some(v.clamp(10, 95)) };
        actions.settings_changed = true;
    }
    ui.label(RichText::new("Limits apply to DXMproject only, never to Roblox.").size(12.0).color(p.muted));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_limit_helpers_compute_valid_budgets_and_cpu_rates() {
        assert_eq!(compute_cpu_rate_param(None), None);
        assert_eq!(compute_cpu_rate_param(Some(100)), None);
        assert_eq!(compute_cpu_rate_param(Some(50)), Some(5000));
        assert_eq!(compute_cpu_rate_param(Some(5)), Some(1000));

        assert_eq!(max_video_cache_for_ram_limit(None), 3);
        assert_eq!(max_video_cache_for_ram_limit(Some(160)), 1);
        assert_eq!(max_video_cache_for_ram_limit(Some(256)), 2);
        assert_eq!(max_video_cache_for_ram_limit(Some(512)), 4);
        assert_eq!(max_video_cache_for_ram_limit(Some(1024)), 6);
    }

    #[test]
    fn cpu_percentage_accounts_for_idle_inside_kernel_time() {
        let t0 = CpuRawTimes {
            idle: 800,
            kernel: 900,
            user: 100,
            proc_kernel: 20,
            proc_user: 10,
        };
        let t1 = CpuRawTimes {
            idle: 1500,
            kernel: 1700,
            user: 300,
            proc_kernel: 45,
            proc_user: 35,
        };
        // d_kernel = 800, d_user = 200 -> total = 1000; d_idle = 700 -> busy = 300 -> 30%
        // d_proc = 25 + 25 = 50 -> 5%
        let (sys_pct, proc_pct) = compute_cpu_percentages(t0, t1);
        assert!((sys_pct - 30.0).abs() < 0.01);
        assert!((proc_pct - 5.0).abs() < 0.01);
    }

    #[test]
    fn telemetry_state_initializes_valid_ranges() {
        let mut s = TelemetryState::default();
        let t0 = Instant::now();
        let first = s.sample(t0);
        assert!((0.0..=100.0).contains(&first.ram_pct) && (0.0..=100.0).contains(&first.cpu_pct));
        let sampled = s.last_sample;
        s.sample(t0 + SAMPLE_INTERVAL / 2);
        assert_eq!(s.last_sample, sampled, "sampled again too early");
        s.sample(t0 + SAMPLE_INTERVAL);
        assert_ne!(s.last_sample, sampled);
    }
}
