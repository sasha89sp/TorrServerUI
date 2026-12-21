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
    use std::path::Path;
    use std::process::Child;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{CloseHandle, FALSE, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::ProcessStatus::K32EnumProcesses;
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, QueryFullProcessImageNameW, TerminateProcess,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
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

    static GROUP_JOB: OnceLock<Option<JobHandle>> = OnceLock::new();
    static KILL_JOB: OnceLock<Option<JobHandle>> = OnceLock::new();

    unsafe fn create_job(limit_flags: u32) -> Option<JobHandle> {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return None;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = limit_flags;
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
    }

    fn get_or_init_group_job() -> Option<HANDLE> {
        GROUP_JOB
            .get_or_init(|| unsafe {
                let handle = create_job(0)?;
                let _ = AssignProcessToJobObject(handle.0 as HANDLE, GetCurrentProcess());
                Some(handle)
            })
            .as_ref()
            .map(|h| h.0 as HANDLE)
    }

    fn get_or_init_kill_job() -> Option<HANDLE> {
        KILL_JOB
            .get_or_init(|| unsafe { create_job(JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE) })
            .as_ref()
            .map(|h| h.0 as HANDLE)
    }

    pub fn ensure_initialized() -> (bool, bool) {
        let group_ok = get_or_init_group_job().is_some();
        let kill_ok = get_or_init_kill_job().is_some();
        (group_ok, kill_ok)
    }

    pub fn assign_handle(proc_handle: HANDLE, kill_on_close: bool) {
        if let Some(group_job) = get_or_init_group_job() {
            unsafe {
                let _ = AssignProcessToJobObject(group_job, proc_handle);
            }
        }
        if kill_on_close {
            if let Some(kill_job) = get_or_init_kill_job() {
                unsafe {
                    let _ = AssignProcessToJobObject(kill_job, proc_handle);
                }
            }
        }
    }

    pub fn assign_child(child: &Child, kill_on_close: bool) {
        use std::os::windows::io::AsRawHandle;
        assign_handle(child.as_raw_handle() as HANDLE, kill_on_close);
    }

    pub fn assign_pid(pid: u32, kill_on_close: bool) {
        if pid == 0 {
            return;
        }
        unsafe {
            let proc_handle = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, FALSE, pid);
            if !proc_handle.is_null() {
                assign_handle(proc_handle, kill_on_close);
                CloseHandle(proc_handle);
            }
        }
    }

    fn normalize_win_path(raw: &str) -> String {
        raw.trim()
            .trim_start_matches(r"\\?\")
            .replace('/', "\\")
            .to_lowercase()
    }

    pub fn terminate_orphaned_by_exe(exe_path: &Path) -> bool {
        let canonical = std::fs::canonicalize(exe_path).unwrap_or_else(|_| exe_path.to_path_buf());
        let target_norm = normalize_win_path(&canonical.to_string_lossy());
        if target_norm.is_empty() {
            return false;
        }

        let mut pids = vec![0u32; 2048];
        let mut bytes_needed = 0u32;
        let ok = unsafe {
            K32EnumProcesses(
                pids.as_mut_ptr(),
                (pids.len() * std::mem::size_of::<u32>()) as u32,
                &mut bytes_needed,
            )
        };
        if ok == 0 {
            return false;
        }

        let count = (bytes_needed as usize / std::mem::size_of::<u32>()).min(pids.len());
        let my_pid = std::process::id();
        let mut terminated_any = false;
        let mut path_buf = vec![0u16; 1024];

        for &pid in &pids[..count] {
            if pid == 0 || pid == my_pid {
                continue;
            }
            unsafe {
                let proc_handle = OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
                    FALSE,
                    pid,
                );
                if proc_handle.is_null() {
                    continue;
                }
                let mut len = path_buf.len() as u32;
                let has_name =
                    QueryFullProcessImageNameW(proc_handle, 0, path_buf.as_mut_ptr(), &mut len)
                        != 0;
                if has_name && len > 0 {
                    let proc_path = String::from_utf16_lossy(&path_buf[..len as usize]);
                    if normalize_win_path(&proc_path) == target_norm
                        && TerminateProcess(proc_handle, 1) != 0
                    {
                        terminated_any = true;
                    }
                }
                CloseHandle(proc_handle);
            }
        }

        if terminated_any {
            std::thread::sleep(std::time::Duration::from_millis(220));
        }
        terminated_any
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
        let (group_ok, kill_ok) = win_job::ensure_initialized();
        if group_ok && kill_ok {
            notes.push(
                "Windows Job Objects (GROUP_JOB + KILL_ON_JOB_CLOSE) initialized for sidecars"
                    .to_string(),
            );
        } else {
            notes.push(format!(
                "Warning: Windows Job Objects partial init (group_job={group_ok}, kill_job={kill_ok})"
            ));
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
/// - On Windows, joins `GROUP_JOB` for unified Task Manager grouping and optionally `KILL_JOB` when `attach_job` is true.
/// - On Unix, writes `UserData/pids/<name>.pid` for stale-process recovery on next launch.
pub fn register_sidecar_child(name: &str, child: &Child, attach_job: bool) {
    let _ = (name, child, attach_job);
    #[cfg(target_os = "windows")]
    {
        win_job::assign_child(child, attach_job);
    }
    #[cfg(unix)]
    {
        if attach_job {
            write_pid_file(name, child.id());
        }
    }
}

/// Registers a sidecar process by numeric PID (useful for `tokio::process::Child`).
pub fn register_sidecar_pid(name: &str, pid: u32, attach_job: bool) {
    let _ = (name, pid, attach_job);
    #[cfg(target_os = "windows")]
    {
        win_job::assign_pid(pid, attach_job);
    }
    #[cfg(unix)]
    {
        if attach_job && pid > 0 {
            write_pid_file(name, pid);
        }
    }
}

/// Terminates any orphaned Windows process whose executable matches `exe_path` (excluding self).
pub fn terminate_orphaned_process_by_exe(exe_path: &Path) -> bool {
    let _ = exe_path;
    #[cfg(target_os = "windows")]
    {
        win_job::terminate_orphaned_by_exe(exe_path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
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
