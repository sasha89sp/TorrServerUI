use std::path::Path;
use std::process::Command;
use std::time::Instant;
use torrserver_core::ProfilerSample;

/// Stateful Windows process telemetry sampler for the 2-second Live Profiler.
pub struct ProcessProfiler {
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    last_instant: Option<Instant>,
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    last_cpu_100ns: u64,
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    cpu_cores: f64,
}

impl Default for ProcessProfiler {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessProfiler {
    pub fn new() -> Self {
        let cores = std::thread::available_parallelism()
            .map(|n| n.get() as f64)
            .unwrap_or(1.0)
            .max(1.0);
        Self {
            last_instant: None,
            last_cpu_100ns: 0,
            cpu_cores: cores,
        }
    }

    pub fn sample(&mut self, timestamp: String) -> ProfilerSample {
        #[cfg(target_os = "windows")]
        {
            self.sample_windows(timestamp)
        }

        #[cfg(not(target_os = "windows"))]
        {
            let rss = sample_pid_memory_bytes(std::process::id());
            ProfilerSample {
                timestamp,
                working_set_bytes: rss,
                private_bytes: rss,
                ..ProfilerSample::default()
            }
        }
    }

    #[cfg(target_os = "windows")]
    fn sample_windows(&mut self, timestamp: String) -> ProfilerSample {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
        };
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, GetGuiResources, GetProcessHandleCount, GetProcessTimes,
            GR_GDIOBJECTS, GR_USEROBJECTS,
        };

        let proc_handle = unsafe { GetCurrentProcess() };
        let now = Instant::now();

        let mut creation = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut exit = creation;
        let mut kernel = creation;
        let mut user = creation;
        let mut cpu_percent = 0.0f32;

        if unsafe { GetProcessTimes(proc_handle, &mut creation, &mut exit, &mut kernel, &mut user) }
            != 0
        {
            let total_100ns = filetime_to_u64(kernel).saturating_add(filetime_to_u64(user));
            if let Some(prev_inst) = self.last_instant {
                let wall_100ns = now.duration_since(prev_inst).as_nanos() as f64 / 100.0;
                if wall_100ns > 0.0 {
                    let delta_cpu = total_100ns.saturating_sub(self.last_cpu_100ns) as f64;
                    let pct = (delta_cpu / (wall_100ns * self.cpu_cores)) * 100.0;
                    cpu_percent = pct.clamp(0.0, 100.0) as f32;
                }
            }
            self.last_instant = Some(now);
            self.last_cpu_100ns = total_100ns;
        }

        let mut mem: PROCESS_MEMORY_COUNTERS_EX = unsafe { std::mem::zeroed() };
        mem.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let (working_set_bytes, private_bytes) = unsafe {
            if K32GetProcessMemoryInfo(
                proc_handle,
                &mut mem as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS,
                mem.cb,
            ) != 0
            {
                (mem.WorkingSetSize as u64, mem.PrivateUsage as u64)
            } else {
                (0, 0)
            }
        };

        let mut handle_count: u32 = 0;
        unsafe {
            let _ = GetProcessHandleCount(proc_handle, &mut handle_count);
        }

        let gdi_objects = unsafe { GetGuiResources(proc_handle, GR_GDIOBJECTS) };
        let user_objects = unsafe { GetGuiResources(proc_handle, GR_USEROBJECTS) };

        ProfilerSample {
            timestamp,
            cpu_percent,
            working_set_bytes,
            private_bytes,
            matrix_rss_bytes: 0,
            handle_count,
            gdi_objects,
            user_objects,
        }
    }
}

#[cfg(target_os = "windows")]
fn filetime_to_u64(ft: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

/// Samples resident memory (Working Set / RSS) in bytes for an external process PID (e.g. local MatriX).
pub fn sample_pid_memory_bytes(pid: u32) -> u64 {
    if pid == 0 {
        return 0;
    }

    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, FALSE};
        use windows_sys::Win32::System::ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
        };
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
        };

        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, FALSE, pid);
        if handle.is_null() {
            return 0;
        }
        let mut mem: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        mem.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let bytes = if K32GetProcessMemoryInfo(
            handle,
            &mut mem as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS,
            mem.cb,
        ) != 0
        {
            mem.WorkingSetSize as u64
        } else {
            0
        };
        CloseHandle(handle);
        bytes
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        if let Ok(statm) = std::fs::read_to_string(format!("/proc/{pid}/statm")) {
            if let Some(res_pages) = statm.split_whitespace().nth(1).and_then(|v| v.parse::<u64>().ok()) {
                return res_pages.saturating_mul(4096);
            }
        }
        0
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = Command::new("ps")
            .args(["-o", "rss=", "-p", &pid.to_string()])
            .output()
        {
            if out.status.success() {
                if let Ok(kb) = String::from_utf8_lossy(&out.stdout).trim().parse::<u64>() {
                    return kb.saturating_mul(1024);
                }
            }
        }
        0
    }

    #[cfg(not(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "android",
        target_os = "macos"
    )))]
    {
        0
    }
}

/// Launches an external module binary strictly verified to reside inside `modules_dir`.
pub fn launch_external_module(
    exe_path: &Path,
    modules_dir: &Path,
    data_dir: &Path,
) -> Result<(), String> {
    let canonical_dir = modules_dir
        .canonicalize()
        .map_err(|e| format!("Modules directory unavailable: {e}"))?;
    let canonical_exe = exe_path
        .canonicalize()
        .map_err(|e| format!("Module executable not found: {e}"))?;

    if !canonical_exe.starts_with(&canonical_dir) || !canonical_exe.is_file() {
        return Err("Refused to execute module outside UserData/modules/".to_string());
    }

    let mut cmd = Command::new(&canonical_exe);
    cmd.arg("--data-dir").arg(data_dir);
    if let Some(parent) = canonical_exe.parent() {
        cmd.current_dir(parent);
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to launch module {}: {e}", canonical_exe.display()))?;
    Ok(())
}
