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
            ProfilerSample {
                timestamp,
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
