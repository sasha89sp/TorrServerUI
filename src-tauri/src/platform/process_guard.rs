//! Windows Job Object & process-tree guard for AsrX Tauri v2 (ADR-109, ADR-113):
//! - Windows Task Manager groups child processes under one collapsible `> AsrX` entry primarily
//!   by an unbroken `ParentProcessId` tree, NOT by Job Objects alone. `find_existing_by_exe` reports
//!   whether each running sidecar binary is a descendant of the current `AsrX.exe` PID so orphans
//!   left by an earlier session can be reparented (stopped and respawned as direct children).
//! - `GROUP_JOB` (`LimitFlags = 0`) and `KILL_JOB` (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) guarantee
//!   kernel-level cleanup of every spawned child/grandchild binary on tray exit, force-kill, or crash.
//! On non-Windows platforms all functions are safe zero-cost no-ops.

use std::path::Path;
use std::process::Child;

#[cfg(target_os = "windows")]
mod win_job {
    use std::collections::HashMap;
    use std::path::Path;
    use std::process::Child;
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::{CloseHandle, FALSE, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::ProcessStatus::K32EnumProcesses;
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, QueryFullProcessImageNameW,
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
        (get_or_init_group_job().is_some(), get_or_init_kill_job().is_some())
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

    fn build_parent_map() -> HashMap<u32, u32> {
        let mut parents = HashMap::new();
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return parents;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
        parents
    }

    fn is_descendant_of(pid: u32, root_pid: u32, parents: &HashMap<u32, u32>) -> bool {
        let mut cur = pid;
        for _ in 0..16 {
            let Some(&ppid) = parents.get(&cur) else {
                return false;
            };
            if ppid == root_pid {
                return true;
            }
            if ppid == 0 || ppid == cur {
                return false;
            }
            cur = ppid;
        }
        false
    }

    fn find_matching_pids(exe_path: &Path, adopt_kill_on_close: Option<bool>) -> Vec<(u32, bool)> {
        let canonical = std::fs::canonicalize(exe_path).unwrap_or_else(|_| exe_path.to_path_buf());
        let target_norm = normalize_win_path(&canonical.to_string_lossy());
        if target_norm.is_empty() {
            return Vec::new();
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
            return Vec::new();
        }

        let count = (bytes_needed as usize / std::mem::size_of::<u32>()).min(pids.len());
        let my_pid = std::process::id();
        let parents = build_parent_map();
        let desired_access = if adopt_kill_on_close.is_some() {
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA | PROCESS_TERMINATE
        } else {
            PROCESS_QUERY_LIMITED_INFORMATION
        };
        let mut matches = Vec::new();
        let mut path_buf = vec![0u16; 1024];

        for &pid in &pids[..count] {
            if pid == 0 || pid == my_pid {
                continue;
            }
            unsafe {
                let proc_handle = OpenProcess(desired_access, FALSE, pid);
                if proc_handle.is_null() {
                    continue;
                }
                let mut len = path_buf.len() as u32;
                let has_name =
                    QueryFullProcessImageNameW(proc_handle, 0, path_buf.as_mut_ptr(), &mut len)
                        != 0;
                if has_name && len > 0 {
                    let proc_path = String::from_utf16_lossy(&path_buf[..len as usize]);
                    if normalize_win_path(&proc_path) == target_norm {
                        if let Some(kill_on_close) = adopt_kill_on_close {
                            assign_handle(proc_handle, kill_on_close);
                        }
                        let is_child = is_descendant_of(pid, my_pid, &parents);
                        matches.push((pid, is_child));
                    }
                }
                CloseHandle(proc_handle);
            }
        }
        matches
    }

    pub fn find_existing_by_exe(exe_path: &Path) -> Vec<(u32, bool)> {
        find_matching_pids(exe_path, None)
    }

    pub fn adopt_existing_by_exe(exe_path: &Path, kill_on_close: bool) -> Vec<u32> {
        find_matching_pids(exe_path, Some(kill_on_close))
            .into_iter()
            .map(|(pid, _)| pid)
            .collect()
    }
}

pub fn ensure_initialized() -> (bool, bool) {
    #[cfg(target_os = "windows")]
    {
        return win_job::ensure_initialized();
    }
    #[cfg(not(target_os = "windows"))]
    {
        (false, false)
    }
}

pub fn assign_child(child: &Child, kill_on_close: bool) {
    #[cfg(target_os = "windows")]
    win_job::assign_child(child, kill_on_close);
    #[cfg(not(target_os = "windows"))]
    let _ = (child, kill_on_close);
}

pub fn assign_pid(pid: u32, kill_on_close: bool) {
    #[cfg(target_os = "windows")]
    win_job::assign_pid(pid, kill_on_close);
    #[cfg(not(target_os = "windows"))]
    let _ = (pid, kill_on_close);
}

#[cfg(all(unix, not(target_os = "android")))]
mod unix_guard {
    use std::collections::HashMap;
    use std::path::Path;
    use std::process::Command;

    fn is_descendant_of(pid: u32, root_pid: u32, parents: &HashMap<u32, u32>) -> bool {
        let mut cur = pid;
        for _ in 0..16 {
            let Some(&ppid) = parents.get(&cur) else {
                return false;
            };
            if ppid == root_pid {
                return true;
            }
            if ppid <= 1 || ppid == cur {
                return false;
            }
            cur = ppid;
        }
        false
    }

    pub fn find_existing_by_exe(exe_path: &Path) -> Vec<(u32, bool)> {
        let canonical = std::fs::canonicalize(exe_path).unwrap_or_else(|_| exe_path.to_path_buf());
        let canon_str = canonical.to_string_lossy().to_string();
        let raw_str = exe_path.to_string_lossy().to_string();
        let Some(fname) = exe_path.file_name().and_then(|s| s.to_str()).filter(|s| !s.is_empty()) else {
            return Vec::new();
        };
        let Ok(out) = Command::new("ps")
            .args(["-axo", "pid=,ppid=,command="])
            .output()
        else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        let my_pid = std::process::id();
        let text = String::from_utf8_lossy(&out.stdout);
        let mut parents = HashMap::new();
        let mut candidates = Vec::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let mut parts = trimmed.split_whitespace();
            let Some(pid_s) = parts.next() else { continue; };
            let Some(ppid_s) = parts.next() else { continue; };
            let Ok(pid) = pid_s.parse::<u32>() else { continue; };
            let Ok(ppid) = ppid_s.parse::<u32>() else { continue; };
            parents.insert(pid, ppid);
            if pid == 0 || pid == my_pid {
                continue;
            }
            let cmd = trimmed
                .strip_prefix(pid_s)
                .map(str::trim_start)
                .and_then(|r| r.strip_prefix(ppid_s))
                .map(str::trim_start)
                .unwrap_or("");
            let first_arg = cmd.split_whitespace().next().unwrap_or("");
            let matched = (!canon_str.is_empty() && cmd.starts_with(&canon_str))
                || (!raw_str.is_empty() && cmd.starts_with(&raw_str))
                || first_arg.ends_with(&format!("/{fname}"))
                || first_arg == fname;
            if matched {
                candidates.push(pid);
            }
        }
        candidates
            .into_iter()
            .map(|pid| (pid, is_descendant_of(pid, my_pid, &parents)))
            .collect()
    }
}

/// Returns `(pid, is_descendant_of_current)` for running processes matching `exe_path`.
pub fn find_existing_by_exe(exe_path: &Path) -> Vec<(u32, bool)> {
    #[cfg(target_os = "windows")]
    {
        return win_job::find_existing_by_exe(exe_path);
    }
    #[cfg(all(unix, not(target_os = "android")))]
    {
        return unix_guard::find_existing_by_exe(exe_path);
    }
    #[cfg(target_os = "android")]
    {
        let _ = exe_path;
        Vec::new()
    }
}

pub fn adopt_existing_by_exe(exe_path: &Path, kill_on_close: bool) -> Vec<u32> {
    #[cfg(target_os = "windows")]
    {
        return win_job::adopt_existing_by_exe(exe_path, kill_on_close);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (exe_path, kill_on_close);
        Vec::new()
    }
}

/// Returns true when the given HTTP URL points to localhost / loopback.
pub fn is_local_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return true;
    }
    let Ok(parsed) = url::Url::parse(trimmed) else {
        return true;
    };
    matches!(
        parsed.host_str(),
        Some("127.0.0.1") | Some("localhost") | Some("::1") | Some("[::1]")
    )
}
