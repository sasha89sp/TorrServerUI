//! Windows Job Object process guard for AsrX Tauri v2 (ADR-109):
//! - `GROUP_JOB` (`LimitFlags = 0`) groups `AsrX.exe` and all child binaries (`TorrServer`,
//!   `rqbit`, `aria2c`, `tor`+`lyrebird`, `wireproxy`, `asrx-p2p`, `mpv`, `ffmpeg`, `yt-dlp`)
//!   under one collapsible `> AsrX (N)` entry in Windows Task Manager so combined RAM is visible.
//! - `KILL_JOB` (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) guarantees kernel-level cleanup of every
//!   spawned binary on normal tray exit, forced termination, or crash.
//! On non-Windows platforms all functions are safe zero-cost no-ops.

use std::path::Path;
use std::process::Child;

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

    pub fn adopt_existing_by_exe(exe_path: &Path, kill_on_close: bool) -> Vec<u32> {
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
        let mut adopted = Vec::new();
        let mut path_buf = vec![0u16; 1024];

        for &pid in &pids[..count] {
            if pid == 0 || pid == my_pid {
                continue;
            }
            unsafe {
                let proc_handle = OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA | PROCESS_TERMINATE,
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
                    if normalize_win_path(&proc_path) == target_norm {
                        assign_handle(proc_handle, kill_on_close);
                        adopted.push(pid);
                    }
                }
                CloseHandle(proc_handle);
            }
        }
        adopted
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
