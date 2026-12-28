//! CPU, memory, disk and battery readings.

use crate::{CleanError, Result};
use serde::Serialize;
use sysinfo::{
    CpuRefreshKind, Disks, MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, RefreshKind,
    System,
};
use ts_rs::TS;

/// One reading.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Reading {
    /// Total CPU use, 0–100.
    pub cpu: f32,
    /// Use per core.
    pub cores: Vec<f32>,
    /// Memory in use, bytes.
    pub memory_used: u64,
    /// Installed memory, bytes.
    pub memory_total: u64,
    /// Swap in use, bytes.
    pub swap_used: u64,
    /// Start disk size, bytes.
    pub disk_total: u64,
    /// Start disk free space, bytes.
    pub disk_free: u64,
    /// Battery, if there is one.
    pub battery: Option<Battery>,
    /// Busiest processes.
    pub processes: Vec<Process>,
    /// Seconds since the Mac started.
    pub uptime: u64,
}

/// Battery state.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Battery {
    /// Charge, 0–100.
    pub percent: f32,
    /// Charging or full on power.
    pub charging: bool,
    /// Capacity compared with new, 0–100.
    pub health: f32,
    /// Charge cycles.
    pub cycles: Option<u32>,
    /// Minutes until empty or full.
    pub minutes_left: Option<u32>,
}

/// A process.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Process {
    /// Identifier.
    pub pid: u32,
    /// Name.
    pub name: String,
    /// CPU use; 100 is one full core.
    pub cpu: f32,
    /// Memory, bytes.
    pub memory: u64,
}

/// Takes readings. CPU use is measured between two calls.
pub struct Monitor {
    system: System,
    batteries: Option<starship_battery::Manager>,
}

impl Monitor {
    /// Starts measuring.
    pub fn new() -> Result<Self> {
        let mut monitor = Self {
            system: System::new_with_specifics(
                RefreshKind::nothing()
                    .with_cpu(CpuRefreshKind::everything())
                    .with_memory(MemoryRefreshKind::everything()),
            )
            .map_err(|e| CleanError::Refused(format!("System readings are not available: {e}")))?,
            batteries: starship_battery::Manager::new().ok(),
        };
        // CPU use is the change between two samples, so the first one is taken here.
        monitor.read();
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        Ok(monitor)
    }

    /// Current values.
    pub fn read(&mut self) -> Reading {
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        let mut processes: Vec<Process> = self
            .system
            .processes()
            .iter()
            .map(|(pid, p)| Process {
                pid: pid.as_u32(),
                name: p.name().to_string_lossy().into_owned(),
                cpu: p.cpu_usage(),
                memory: p.memory(),
            })
            .collect();
        processes.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)));
        processes.truncate(12);
        let disks = Disks::new_with_refreshed_list().ok();
        let root = disks
            .iter()
            .flatten()
            .find(|d| d.mount_point() == std::path::Path::new("/"));
        Reading {
            cpu: self.system.global_cpu_usage(),
            cores: self.system.cpus().iter().map(|c| c.usage()).collect(),
            memory_used: self.system.used_memory(),
            memory_total: self.system.total_memory(),
            swap_used: self.system.used_swap(),
            disk_total: root.map_or(0, |d| d.total_space()),
            disk_free: root.map_or(0, |d| d.available_space()),
            battery: self.battery(),
            processes,
            uptime: System::uptime().unwrap_or(0),
        }
    }

    fn battery(&self) -> Option<Battery> {
        use starship_battery::State;
        use starship_battery::units::{ratio::percent, time::minute};
        let b = self
            .batteries
            .as_ref()?
            .batteries()
            .ok()?
            .flatten()
            .next()?;
        Some(Battery {
            percent: b.state_of_charge().get::<percent>(),
            charging: matches!(b.state(), State::Charging | State::Full),
            health: b.state_of_health().get::<percent>().min(100.0),
            cycles: b.cycle_count(),
            minutes_left: b
                .time_to_empty()
                .or(b.time_to_full())
                .map(|t| t.get::<minute>() as u32),
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn readings_are_plausible() {
        let mut m = super::Monitor::new().unwrap_or_else(|e| panic!("{e}"));
        let r = m.read();
        assert!(r.memory_total > 1 << 30 && r.memory_used <= r.memory_total);
        assert!(r.disk_total > r.disk_free && !r.cores.is_empty() && !r.processes.is_empty());
    }
}
