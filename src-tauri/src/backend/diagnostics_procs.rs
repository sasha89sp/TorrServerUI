//! Real-time process-tree CPU & memory profiler for AsrX Diagnostics.
//! Captures `AsrX.exe`, all WebView2 child processes, and every running sidecar.

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::backend::BackendState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessMetricItem {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
    pub role: String,
    pub cpu_pct: f32,
    pub ram_mb: f64,
    pub private_mb: Option<f64>,
    pub virtual_mb: f64,
    pub status: String,
}

pub struct ProcessTreeSummary {
    pub matrix_ram_mb: u64,
    pub rqbit_ram_mb: u64,
    pub running_sidecars_count: usize,
    pub total_cpu_pct: f32,
    pub total_ram_mb: f64,
    pub total_private_ram_mb: Option<f64>,
    pub system_ram_used_gb: f64,
    pub system_ram_total_gb: f64,
    pub processes: Vec<ProcessMetricItem>,
}

#[cfg(target_os = "windows")]
fn query_private_usage_mb(pid: u32) -> Option<f64> {
    use windows_sys::Win32::Foundation::{CloseHandle, FALSE};
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
        if handle.is_null() {
            return None;
        }
        let mut pmc: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let ok = K32GetProcessMemoryInfo(handle, &mut pmc as *mut _ as *mut _, pmc.cb);
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        Some(((pmc.PrivateUsage as f64) / (1024.0 * 1024.0) * 10.0).round() / 10.0)
    }
}

#[cfg(not(target_os = "windows"))]
fn query_private_usage_mb(_pid: u32) -> Option<f64> {
    None
}

fn classify_process_role(
    name: &str,
    pid: u32,
    my_pid: u32,
    sidecar_map: &HashMap<u32, String>,
) -> String {
    if pid == my_pid {
        return "UI".to_string();
    }
    if let Some(id) = sidecar_map.get(&pid) {
        return id.clone();
    }
    let low = name.to_ascii_lowercase();
    if low.contains("webview") {
        "WebView2".to_string()
    } else if low.contains("torrserver") {
        "MatriX".to_string()
    } else if low.contains("rqbit") {
        "rqbit".to_string()
    } else if low.contains("amnezia") || low.contains("awg") {
        "VPN".to_string()
    } else if low.contains("lyrebird") {
        "lyrebird".to_string()
    } else if low == "tor.exe" || low == "tor" {
        "Tor".to_string()
    } else if low.contains("asrx-p2p") || low.contains("asrx_p2p") {
        "P2P".to_string()
    } else if low.contains("ffmpeg") {
        "ffmpeg".to_string()
    } else if low.contains("mpv") {
        "mpv".to_string()
    } else if low.contains("yt-dlp") {
        "yt-dlp".to_string()
    } else {
        "Child".to_string()
    }
}

pub fn measure_process_tree(backend: &BackendState) -> ProcessTreeSummary {
    let running = backend.process_mgr.list_running(&backend.userdata_dir);
    let running_sidecars_count = running.len();
    let mtx_pid = running.iter().find(|s| s.id == "matrix").map(|s| s.pid);
    let rq_pid = running.iter().find(|s| s.id == "rqbit").map(|s| s.pid);
    let sidecar_map: HashMap<u32, String> = running
        .iter()
        .map(|s| (s.pid, s.id.clone()))
        .collect();
    let my_pid = std::process::id();
    let cores = std::thread::available_parallelism()
        .map(|n| n.get() as f32)
        .unwrap_or(1.0);

    let Ok(mut sys) = backend.sys.lock() else {
        return ProcessTreeSummary {
            matrix_ram_mb: 0,
            rqbit_ram_mb: 0,
            running_sidecars_count,
            total_cpu_pct: 0.0,
            total_ram_mb: 0.0,
            total_private_ram_mb: None,
            system_ram_used_gb: 0.0,
            system_ram_total_gb: 0.0,
            processes: Vec::new(),
        };
    };
    sys.refresh_memory();
    // Cheap pass: update only PID/PPID graph to locate our own subtree without querying CPU/RAM for all OS apps.
    sys.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        sysinfo::ProcessRefreshKind::nothing(),
    );

    let system_ram_used_gb = ((sys.used_memory() as f64) / 1_073_741_824.0 * 10.0).round() / 10.0;
    let system_ram_total_gb = ((sys.total_memory() as f64) / 1_073_741_824.0 * 10.0).round() / 10.0;

    let mut children_map: HashMap<u32, Vec<u32>> = HashMap::new();
    for (pid, proc_) in sys.processes() {
        if let Some(ppid) = proc_.parent() {
            children_map.entry(ppid.as_u32()).or_default().push(pid.as_u32());
        }
    }

    let wv_pids = crate::platform::webview_trim::collect_asrx_webview2_pids(&backend.userdata_dir);
    let mut included = HashSet::new();
    let mut queue = VecDeque::new();
    for root in std::iter::once(my_pid)
        .chain(wv_pids.into_iter())
        .chain(sidecar_map.keys().copied())
    {
        if included.insert(root) {
            queue.push_back((root, 0usize));
        }
    }
    while let Some((cur, depth)) = queue.pop_front() {
        if depth >= 6 {
            continue;
        }
        if let Some(kids) = children_map.get(&cur) {
            for &kid in kids {
                if included.insert(kid) {
                    queue.push_back((kid, depth + 1));
                }
            }
        }
    }

    // Targeted pass: read CPU and memory ONLY for AsrX, its WebView2 children, and managed sidecars.
    let target_pids: Vec<sysinfo::Pid> = included.iter().map(|&p| sysinfo::Pid::from_u32(p)).collect();
    if !target_pids.is_empty() {
        sys.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::Some(&target_pids),
            false,
            sysinfo::ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
    }

    let mut processes = Vec::with_capacity(included.len());
    let mut total_cpu: f32 = 0.0;
    let mut total_ram: f64 = 0.0;
    let mut total_priv: f64 = 0.0;
    let mut priv_count: usize = 0;
    let mut matrix_ram_mb: u64 = 0;
    let mut rqbit_ram_mb: u64 = 0;

    for pid_u32 in included {
        let Some(p) = sys.process(sysinfo::Pid::from_u32(pid_u32)) else {
            continue;
        };
        let name = p.name().to_string_lossy().to_string();
        let parent_pid = p.parent().map(|pp| pp.as_u32()).unwrap_or(0);
        let cpu = (p.cpu_usage() / cores).clamp(0.0, 100.0);
        let cpu_pct = (cpu * 10.0).round() / 10.0;
        let ram_mb = ((p.memory() as f64) / (1024.0 * 1024.0) * 10.0).round() / 10.0;
        let private_mb = query_private_usage_mb(pid_u32);
        let virtual_mb = ((p.virtual_memory() as f64) / (1024.0 * 1024.0) * 10.0).round() / 10.0;
        let role = classify_process_role(&name, pid_u32, my_pid, &sidecar_map);
        total_cpu += cpu_pct;
        total_ram += ram_mb;
        if let Some(pm) = private_mb {
            total_priv += pm;
            priv_count += 1;
        }
        if mtx_pid == Some(pid_u32) {
            matrix_ram_mb = private_mb.unwrap_or(ram_mb).round() as u64;
        }
        if rq_pid == Some(pid_u32) {
            rqbit_ram_mb = private_mb.unwrap_or(ram_mb).round() as u64;
        }
        processes.push(ProcessMetricItem {
            pid: pid_u32,
            parent_pid,
            name,
            role,
            cpu_pct,
            ram_mb,
            private_mb,
            virtual_mb,
            status: format!("{:?}", p.status()),
        });
    }
    processes.sort_by(|a, b| {
        b.private_mb
            .unwrap_or(b.ram_mb)
            .partial_cmp(&a.private_mb.unwrap_or(a.ram_mb))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    ProcessTreeSummary {
        matrix_ram_mb,
        rqbit_ram_mb,
        running_sidecars_count,
        total_cpu_pct: (total_cpu.clamp(0.0, 100.0) * 10.0).round() / 10.0,
        total_ram_mb: (total_ram * 10.0).round() / 10.0,
        total_private_ram_mb: if priv_count > 0 {
            Some((total_priv * 10.0).round() / 10.0)
        } else {
            None
        },
        system_ram_used_gb,
        system_ram_total_gb,
        processes,
    }
}
