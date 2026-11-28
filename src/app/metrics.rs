use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use sysinfo::{CpuRefreshKind, Disks, MemoryRefreshKind, RefreshKind, System};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HostResourceMetrics {
    pub cpu_percent: f32,
    pub memory_used_bytes: u64,
    pub memory_total_bytes: u64,
    pub disk_free_bytes: u64,
    pub disk_total_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressure_warning: Option<String>,
}

impl HostResourceMetrics {
    pub fn memory_used_gb(&self) -> f32 {
        self.memory_used_bytes as f32 / (1024.0 * 1024.0 * 1024.0)
    }

    pub fn memory_total_gb(&self) -> f32 {
        self.memory_total_bytes as f32 / (1024.0 * 1024.0 * 1024.0)
    }

    pub fn disk_free_gb(&self) -> f32 {
        self.disk_free_bytes as f32 / (1024.0 * 1024.0 * 1024.0)
    }
}

pub struct HostResourceSampler {
    system: Mutex<System>,
    disks: Mutex<Disks>,
}

impl Default for HostResourceSampler {
    fn default() -> Self {
        Self::new()
    }
}

impl HostResourceSampler {
    pub fn new() -> Self {
        let refresh = RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing().with_cpu_usage())
            .with_memory(MemoryRefreshKind::everything());
        let system = System::new_with_specifics(refresh);
        let disks = Disks::new_with_refreshed_list();
        Self {
            system: Mutex::new(system),
            disks: Mutex::new(disks),
        }
    }

    pub fn sample(&self, target_path: Option<&Path>) -> HostResourceMetrics {
        let (cpu_percent, memory_used_bytes, memory_total_bytes) = {
            let mut sys = self.system.lock().unwrap_or_else(|e| e.into_inner());
            sys.refresh_cpu_usage();
            sys.refresh_memory();
            (
                sys.global_cpu_usage().clamp(0.0, 100.0),
                sys.used_memory(),
                sys.total_memory(),
            )
        };

        let (disk_free_bytes, disk_total_bytes) = {
            let mut disks = self.disks.lock().unwrap_or_else(|e| e.into_inner());
            disks.refresh(true);
            let best = target_path
                .and_then(|target| {
                    disks
                        .list()
                        .iter()
                        .filter(|d| target.starts_with(d.mount_point()))
                        .max_by_key(|d| d.mount_point().as_os_str().len())
                })
                .or_else(|| disks.list().first());
            best.map(|d| (d.available_space(), d.total_space()))
                .unwrap_or((0, 0))
        };

        let pressure_warning = compute_pressure_warning(
            cpu_percent,
            memory_used_bytes,
            memory_total_bytes,
            disk_free_bytes,
        );

        HostResourceMetrics {
            cpu_percent,
            memory_used_bytes,
            memory_total_bytes,
            disk_free_bytes,
            disk_total_bytes,
            pressure_warning,
        }
    }
}

fn compute_pressure_warning(
    cpu_pct: f32,
    mem_used: u64,
    mem_total: u64,
    disk_free: u64,
) -> Option<String> {
    const FIVE_GIB: u64 = 5 * 1024 * 1024 * 1024;
    if disk_free > 0 && disk_free < FIVE_GIB {
        let gb = disk_free as f32 / (1024.0 * 1024.0 * 1024.0);
        return Some(format!("Low disk space ({gb:.1} GB free)"));
    }
    if mem_total > 0 {
        let ratio = mem_used as f64 / mem_total as f64;
        if ratio >= 0.92 {
            return Some(format!("High memory usage ({:.0}%)", ratio * 100.0));
        }
    }
    if cpu_pct >= 95.0 {
        return Some(format!("High CPU load ({cpu_pct:.0}%)"));
    }
    None
}
