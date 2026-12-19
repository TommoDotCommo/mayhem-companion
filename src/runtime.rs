//! Event-driven controls for the Windows tray and scanner.
use crate::{engine::Msg, state::UiCmd};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
    OnceLock,
};
use windows::Win32::{
    Foundation::FILETIME,
    System::{Power::*, ProcessStatus::*, Threading::*},
};

pub static COMMANDS: OnceLock<Sender<Msg>> = OnceLock::new();
pub static ACTIVE: AtomicBool = AtomicBool::new(false);
pub static PAUSED: AtomicBool = AtomicBool::new(false);
pub fn send(cmd: UiCmd) {
    if let Some(tx) = COMMANDS.get() {
        let _ = tx.send(Msg::Ui(cmd));
    }
}

pub fn battery() -> bool {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status).is_ok() && status.ACLineStatus == 0 }
}
pub fn trim() {
    unsafe {
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
}
fn cpu_time() -> Option<u64> {
    let mut times = [FILETIME::default(); 4];
    unsafe {
        GetProcessTimes(GetCurrentProcess(), &mut times[0], &mut times[1], &mut times[2], &mut times[3]).ok()?;
    }
    Some(times[2..].iter().map(|t| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64).sum())
}
pub fn usage() -> String {
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of_val(&counters) as u32;
    let ram = if unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) }.is_ok() {
        format!("{:.1} MB", counters.WorkingSetSize as f64 / 1048576.)
    } else {
        "RAM unavailable".into()
    };
    let cpu = unsafe {
        let mut times = [FILETIME::default(); 4];
        if GetProcessTimes(GetCurrentProcess(), &mut times[0], &mut times[1], &mut times[2], &mut times[3]).is_ok() {
            let born = ((times[0].dwHighDateTime as u64) << 32) | times[0].dwLowDateTime as u64;
            let now = crate::collection::now_ms() * 10000 + 116444736000000000;
            let cores = std::thread::available_parallelism().map(|v| v.get()).unwrap_or(1);
            cpu_time().map(|ticks| format!("{:.2}% CPU avg", 100. * ticks as f64 / now.saturating_sub(born).max(1) as f64 / cores as f64))
        } else {
            None
        }
    };
    format!("Service · {ram} · {}", cpu.unwrap_or("CPU unavailable".into()))
}
pub fn automatic_updates(cfg: &crate::config::Config) -> bool {
    cfg.auto_update_app && !PAUSED.load(Ordering::Relaxed) && (cfg.idle_updates || ACTIVE.load(Ordering::Relaxed))
}
