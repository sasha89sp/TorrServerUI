//! Cross-platform sidecar zombie-process protection:
//! - Windows: assigns spawned sidecar processes to a single Job Object with
//!   `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, guaranteeing kernel-level cleanup on crash/kill.
//! - Unix (macOS, Android, Linux): persists `UserData/pids/<name>.pid` files and cleans up
//!   stale orphaned sidecar processes on startup after verifying their command-line marker.

use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Mutex, OnceLock};

#[cfg(unix)]
use std::fs;
#[cfg(unix)]
use std::time::{Duration, Instant};

static PIDS_DIR: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn pids_dir_cell() -> &'static Mutex<Option<PathBuf>> {
    PIDS_DIR.get_or_init(|| Mutex::new(None))
}

#[cfg(target_os = "windows")]
mod win_job {
    use std::process::Child;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    struct JobHandle(isize);
    unsafe impl Send for JobHandle {}
    unsafe impl Sync for JobHandle {}

    impl Drop for JobHandle {
        fn drop(&mut self) {
            if self.0 != 0 {
                unsafe {
                    CloseHandle(self.0 as HANDLE);
                }
            }
        }
    }

    static JOB: OnceLock<Option<JobHandle>> = OnceLock::new();

    fn get_or_init_job() -> Option<HANDLE> {
        JOB.get_or_init(|| unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                CloseHandle(job);
                return None;
            }
            Some(JobHandle(job as isize))
        })
        .as_ref()
        .map(|h| h.0 as HANDLE)
    }

    pub fn ensure_initialized() -> bool {
        get_or_init_job().is_some()
    }

    pub fn assign_child(child: &Child) -> bool {
        use std::os::windows::io::AsRawHandle;
        let Some(job) = get_or_init_job() else {
            return false;
        };
        let proc_handle = child.as_raw_handle() as HANDLE;
        unsafe { AssignProcessToJobObject(job, proc_handle) != 0 }
    }
}

/// Initializes sidecar process guard (`Job Object` on Windows, stale PID cleanup on Unix).
/// Returns human-readable log messages describing cleaned stale processes or status.
pub fn init_process_guard(pids_dir: &Path) -> Vec<String> {
    let mut notes = Vec::new();
    if let Ok(mut g) = pids_dir_cell().lock() {
        *g = Some(pids_dir.to_path_buf());
    }

    #[cfg(target_os = "windows")]
    {
        if win_job::ensure_initialized() {
            notes.push("Windows Job Object (KILL_ON_JOB_CLOSE) initialized for sidecars".to_string());
        } else {
            notes.push("Warning: failed to initialize Windows Job Object for sidecars".to_string());
        }
    }

    #[cfg(unix)]
    {
        let _ = fs::create_dir_all(pids_dir);
        let cleaned = cleanup_stale_pids_in_dir(pids_dir);
        notes.extend(cleaned);
    }

    notes
}

/// Registers a spawned sidecar process:
/// - On Windows (when `attach_job` is true), binds it to the global Job Object.
/// - On Unix, writes `UserData/pids/<name>.pid` for stale-process recovery on next launch.
pub fn register_sidecar_child(name: &str, child: &Child, attach_job: bool) {
    let _ = (name, child, attach_job);
    #[cfg(target_os = "windows")]
    {
        if attach_job {
            let _ = win_job::assign_child(child);
        }
    }
    #[cfg(unix)]
    {
        if attach_job {
            write_pid_file(name, child.id());
        }
    }
}

/// Removes the recorded PID file when a managed sidecar stops cleanly.
pub fn unregister_sidecar_pid(name: &str) {
    let _ = name;
    #[cfg(unix)]
    {
        if let Some(dir) = pids_dir_cell().lock().ok().and_then(|g| g.clone()) {
            let safe = sanitize_pid_name(name);
            let _ = fs::remove_file(dir.join(format!("{safe}.pid")));
        }
    }
}

#[cfg(unix)]
fn sanitize_pid_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(unix)]
fn write_pid_file(name: &str, pid: u32) {
    let Some(dir) = pids_dir_cell().lock().ok().and_then(|g| g.clone()) else {
        return;
    };
    let _ = fs::create_dir_all(&dir);
    let safe = sanitize_pid_name(name);
    let marker = marker_for_sidecar(name);
    let path = dir.join(format!("{safe}.pid"));
    let _ = fs::write(path, format!("{pid}\n{marker}\n"));
}

#[cfg(unix)]
fn marker_for_sidecar(name: &str) -> &'static str {
    match name {
        "matrix" | "torrserver" => "torrserver",
        "rqbit" => "rqbit",
        "tor" => "tor",
        "lyrebird" => "lyrebird",
        "wireproxy" | "awg-proxy" => "proxy",
        "aria2c" => "aria2c",
        "yt-dlp" => "yt-dlp",
        "ffmpeg" => "ffmpeg",
        _ => "asrx",
    }
}

#[cfg(unix)]
fn cleanup_stale_pids_in_dir(pids_dir: &Path) -> Vec<String> {
    let mut notes = Vec::new();
    let Ok(entries) = fs::read_dir(pids_dir) else {
        return notes;
    };
    let my_pid = std::process::id();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("pid") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("sidecar")
            .to_string();
        let Ok(raw) = fs::read_to_string(&path) else {
            let _ = fs::remove_file(&path);
            continue;
        };
        let mut lines = raw.lines();
        let Some(pid) = lines.next().and_then(|l| l.trim().parse::<u32>().ok()) else {
            let _ = fs::remove_file(&path);
            continue;
        };
        let marker = lines.next().unwrap_or(marker_for_sidecar(&stem)).trim();
        if pid == 0 || pid == my_pid {
            let _ = fs::remove_file(&path);
            continue;
        }
        if is_pid_alive_unix(pid) && process_matches_marker(pid, marker) {
            send_signal_unix(pid, "-TERM");
            let deadline = Instant::now() + Duration::from_millis(300);
            while Instant::now() < deadline && is_pid_alive_unix(pid) {
                std::thread::sleep(Duration::from_millis(30));
            }
            if is_pid_alive_unix(pid) {
                send_signal_unix(pid, "-KILL");
            }
            notes.push(format!(
                "Cleaned stale sidecar process {stem} (PID {pid})"
            ));
        }
        let _ = fs::remove_file(&path);
    }
    notes
}

#[cfg(unix)]
fn is_pid_alive_unix(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(unix)]
fn send_signal_unix(pid: u32, sig: &str) {
    let _ = std::process::Command::new("kill")
        .args([sig, &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(unix)]
fn process_matches_marker(pid: u32, marker: &str) -> bool {
    let needle = marker.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return false;
    }
    // Linux / Android procfs check
    let proc_cmdline = PathBuf::from(format!("/proc/{pid}/cmdline"));
    if let Ok(bytes) = fs::read(&proc_cmdline) {
        let text = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
        return text.contains(&needle);
    }
    // macOS fallback via `ps`
    if let Ok(out) = std::process::Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "command="])
        .output()
    {
        let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
        return text.contains(&needle);
    }
    false
}
