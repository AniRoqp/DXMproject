// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! The numbers themselves, all from counters Windows already keeps.
//!
//! Frames come from the graphics kernel's per-process statistics, the same source Task Manager
//! uses for GPU time. Every counter only ever goes up, so one look a second gives exact averages.

use std::mem::zeroed;
use std::ptr::null_mut;
use std::time::Instant;

use windows_sys::Wdk::Graphics::Direct3D::*;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LUID};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION};

use crate::telemetry::{compute_cpu_percentages, read_raw_cpu_times, read_system_memory, CpuRawTimes};

/// Queue packets of this kind are sent once per presented frame.
const PRESENT_PACKET: usize = 7;
/// Readings between checks for newly used engines.
const ENGINE_REFRESH: u32 = 120;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Reading {
    pub fps: Option<f32>,
    pub cpu: Option<f32>,
    pub gpu: Option<f32>,
    pub ram_gb: f32,
    pub ram_pct: Option<f32>,
    pub ping: Option<f32>,
}

struct Adapter {
    id: LUID,
    /// Only the engines that have done any work. A card lists many more, and each look costs time.
    engines: Vec<u32>,
    screens: u32,
}

struct Counters {
    at: Instant,
    cpu: Option<CpuRawTimes>,
    /// Frames that went to a screen, and frames handed over by the game. Windows fills in one or
    /// both depending on how the game draws. `None` when the game can't be looked up.
    frames: Option<(u32, u32)>,
    /// Running time of each GPU engine in 100 ns, and whether the game uses that graphics card.
    engines: Vec<(i64, bool)>,
}

#[derive(Default)]
pub struct Meter {
    pid: Option<u32>,
    adapters: Vec<Adapter>,
    last: Option<Counters>,
    looks: u32,
}

impl Meter {
    /// Starts measuring; without a game there is no FPS.
    pub fn start(&mut self, pid: Option<u32>) {
        self.pid = pid;
        self.looks = 0;
        self.adapters = adapters();
        self.last = Some(self.count());
    }

    /// Averages since the previous call.
    pub fn read(&mut self) -> Option<Reading> {
        self.looks += 1;
        if self.looks % ENGINE_REFRESH == 0 {
            // Another engine may have woken up, say for a video. Skips one reading.
            self.start(self.pid);
            return None;
        }
        let now = self.count();
        let before = self.last.replace(now)?;
        let now = self.last.as_ref()?;
        let secs = now.at.duration_since(before.at).as_secs_f64().max(0.001);
        let memory = read_system_memory();
        Some(Reading {
            fps: before.frames.zip(now.frames).map(|(a, b)| fps(a, b, secs)),
            cpu: before.cpu.zip(now.cpu).map(|(a, b)| compute_cpu_percentages(a, b).0),
            gpu: gpu_pct(&before.engines, &now.engines, secs),
            ram_gb: memory.map_or(0.0, |m| m.1),
            ram_pct: memory.map(|m| m.0),
            ping: None,
        })
    }

    fn count(&self) -> Counters {
        // Opened for each look, so no handle to the game stays open.
        let game = self.pid.map_or(null_mut(), |pid| unsafe { OpenProcess(PROCESS_QUERY_INFORMATION, 0, pid) });
        let (mut shown, mut handed_over, mut answered) = (0u32, 0u32, false);
        let mut engines = Vec::new();
        for a in &self.adapters {
            let (first, mut used) = (engines.len(), false);
            for &i in &a.engines {
                if !game.is_null() {
                    if let Some(s) = ask(D3DKMT_QUERYSTATISTICS_PROCESS_NODE, a.id, game, i) {
                        let node = unsafe { s.QueryResult.ProcessNodeInformation };
                        let sent = node.PacketStatistics.QueuePacket[PRESENT_PACKET].PacketSubmited;
                        handed_over = handed_over.wrapping_add(sent);
                        used |= node.RunningTime > 0;
                        answered = true;
                    }
                }
                let all = ask(D3DKMT_QUERYSTATISTICS_NODE, a.id, null_mut(), i);
                engines.push((all.map_or(0, |s| unsafe { s.QueryResult.NodeInformation.GlobalInformation.RunningTime }), false));
            }
            engines[first..].iter_mut().for_each(|e| e.1 = used);
            for i in 0..if game.is_null() { 0 } else { a.screens } {
                if let Some(s) = ask(D3DKMT_QUERYSTATISTICS_PROCESS_VIDPNSOURCE, a.id, game, i) {
                    shown = shown.wrapping_add(unsafe { s.QueryResult.ProcessVidPnSourceInformation.Frame });
                }
            }
        }
        if !game.is_null() {
            unsafe { CloseHandle(game) };
        }
        Counters {
            at: Instant::now(),
            cpu: read_raw_cpu_times(),
            frames: answered.then_some((shown, handed_over)),
            engines,
        }
    }
}

fn fps(before: (u32, u32), now: (u32, u32), secs: f64) -> f32 {
    let frames = now.0.wrapping_sub(before.0).max(now.1.wrapping_sub(before.1));
    (f64::from(frames) / secs) as f32
}

/// The busiest engine, as in Task Manager. Counts the card the game runs on when that is known.
fn gpu_pct(before: &[(i64, bool)], now: &[(i64, bool)], secs: f64) -> Option<f32> {
    let known = now.iter().any(|e| e.1);
    before
        .iter()
        .zip(now)
        .filter(|(_, n)| n.1 || !known)
        .map(|(b, n)| ((n.0 - b.0) as f64 / (secs * 1e7) * 100.0).clamp(0.0, 100.0) as f32)
        .reduce(f32::max)
}

fn ask(kind: D3DKMT_QUERYSTATISTICS_TYPE, id: LUID, process: HANDLE, index: u32) -> Option<D3DKMT_QUERYSTATISTICS> {
    unsafe {
        let mut q: D3DKMT_QUERYSTATISTICS = zeroed();
        q.Type = kind;
        q.AdapterLuid = id;
        q.hProcess = process;
        // Engines and screens are both picked by a single index in the same place.
        q.Anonymous.QueryNode.NodeId = index;
        (D3DKMTQueryStatistics(&q) >= 0).then_some(q)
    }
}

fn adapters() -> Vec<Adapter> {
    unsafe {
        let mut list: [D3DKMT_ADAPTERINFO; 16] = zeroed();
        let mut all: D3DKMT_ENUMADAPTERS2 = zeroed();
        all.NumAdapters = list.len() as u32;
        all.pAdapters = list.as_mut_ptr();
        if D3DKMTEnumAdapters2(&mut all) < 0 {
            return Vec::new();
        }
        let found = &list[..(all.NumAdapters as usize).min(list.len())];
        found
            .iter()
            .filter_map(|a| {
                D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: a.hAdapter });
                let info = ask(D3DKMT_QUERYSTATISTICS_ADAPTER, a.AdapterLuid, null_mut(), 0)?;
                let info = info.QueryResult.AdapterInformation;
                let used = |i: &u32| {
                    ask(D3DKMT_QUERYSTATISTICS_NODE, a.AdapterLuid, null_mut(), *i)
                        .is_some_and(|s| s.QueryResult.NodeInformation.GlobalInformation.RunningTime > 0)
                };
                let engines = (0..info.NodeCount).filter(used).collect();
                Some(Adapter { id: a.AdapterLuid, engines, screens: info.VidPnSourceCount })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_counters_may_wrap_and_either_may_be_missing() {
        assert_eq!(fps((u32::MAX - 9, 0), (50, 0), 1.0), 60.0);
        assert_eq!(fps((0, 100), (0, 340), 2.0), 120.0);
        assert_eq!(fps((7, 7), (7, 7), 1.0), 0.0);
    }

    #[test]
    fn gpu_use_is_the_busiest_engine_of_the_games_card() {
        let second = 10_000_000;
        let other_card_busy = [(second, false), (second / 4, true), (second / 2, true)];
        assert_eq!(gpu_pct(&[(0, false), (0, false), (0, false)], &other_card_busy, 1.0), Some(50.0));
        assert_eq!(gpu_pct(&[(0, false)], &[(second * 3, false)], 1.0), Some(100.0));
        assert_eq!(gpu_pct(&[], &[], 1.0), None);
    }
}
