//! Windows WebView2 process-tree discovery and working-set trimming.
//! Locates all `msedgewebview2.exe` processes owned by this AsrX instance
//! (including detached Browser/Manager, GPU, Renderer, Network, Storage, Audio,
//! and Crashpad processes) via both PPID traversal and command-line matching.

#![allow(dead_code)]

use std::path::Path;

#[derive(Debug, Clone, Copy, Default)]
pub struct TrimStats {
    pub procs_trimmed: usize,
    pub webview_procs: usize,
    pub self_before_mb: f64,
    pub self_after_mb: f64,
    pub webview_before_mb: f64,
    pub webview_after_mb: f64,
    pub before_mb: f64,
    pub after_mb: f64,
}

impl TrimStats {
    pub fn freed_mb(&self) -> f64 {
        let delta = self.before_mb - self.after_mb;
        if delta > 0.0 {
            (delta * 10.0).round() / 10.0
        } else {
            0.0
        }
    }
}

#[cfg(target_os = "windows")]
fn bytes_to_mb(bytes: u64) -> f64 {
    ((bytes as f64) / (1024.0 * 1024.0) * 10.0).round() / 10.0
}

#[cfg(target_os = "windows")]
fn build_asrx_webview_markers(userdata_dir: &Path) -> Vec<String> {
    let mut markers = Vec::new();
    let push_norm = |out: &mut Vec<String>, s: String| {
        let norm = s.to_ascii_lowercase().replace('/', "\\");
        let trimmed = norm.trim_end_matches('\\').to_string();
        if !trimmed.is_empty() && !out.contains(&trimmed) {
            out.push(trimmed);
        }
    };

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(fname) = exe_path.file_name().and_then(|s| s.to_str()) {
            let low = fname.to_ascii_lowercase();
            if !low.is_empty() {
                push_norm(&mut markers, format!("--webview-exe-name={low}"));
            }
        }
    }
    if let Some(wv_env) = std::env::var_os("WEBVIEW2_USER_DATA_FOLDER") {
        let s = wv_env.to_string_lossy().to_string();
        push_norm(&mut markers, s);
    }
    let wv_dir = userdata_dir.join("WebView2");
    push_norm(&mut markers, wv_dir.to_string_lossy().to_string());
    push_norm(&mut markers, "io.asrx.app\\ebwebview".to_string());
    push_norm(&mut markers, "io.asrx.app".to_string());
    markers
}

#[cfg(target_os = "windows")]
pub fn collect_asrx_webview2_pids(userdata_dir: &Path) -> Vec<u32> {
    use std::collections::{HashMap, HashSet, VecDeque};
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let my_pid = std::process::id();
    let mut children: HashMap<u32, Vec<(u32, String)>> = HashMap::new();
    let mut all_webview_pids: Vec<u32> = Vec::new();
    let mut exe_names: HashMap<u32, String> = HashMap::new();

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap != INVALID_HANDLE_VALUE {
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    let nul = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let exe_low = String::from_utf16_lossy(&entry.szExeFile[..nul])
                        .to_ascii_lowercase();
                    let pid = entry.th32ProcessID;
                    if exe_low.contains("webview") {
                        all_webview_pids.push(pid);
                    }
                    exe_names.insert(pid, exe_low.clone());
                    children
                        .entry(entry.th32ParentProcessID)
                        .or_default()
                        .push((pid, exe_low));
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
    }

    let mut matched_roots: HashSet<u32> = HashSet::new();
    let mut visited_tree: HashSet<u32> = HashSet::new();
    let mut queue: VecDeque<(u32, usize)> = VecDeque::new();

    // 1. Direct/indirect WebView2 descendants of AsrX.exe (PPID chain).
    visited_tree.insert(my_pid);
    queue.push_back((my_pid, 0));
    while let Some((cur, depth)) = queue.pop_front() {
        if depth >= 6 {
            continue;
        }
        if let Some(kids) = children.get(&cur) {
            for (kid_pid, exe_low) in kids {
                if visited_tree.insert(*kid_pid) {
                    if exe_low.contains("webview") {
                        matched_roots.insert(*kid_pid);
                    }
                    queue.push_back((*kid_pid, depth + 1));
                }
            }
        }
    }

    // 2. Detached WebView2 Browser/Manager/Crashpad processes matched by AsrX cmdline markers.
    let unlinked_candidates: Vec<Pid> = all_webview_pids
        .iter()
        .copied()
        .filter(|pid| !matched_roots.contains(pid))
        .map(Pid::from_u32)
        .collect();
    if !unlinked_candidates.is_empty() {
        let markers = build_asrx_webview_markers(userdata_dir);
        let mut sys = System::new();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&unlinked_candidates),
            false,
            ProcessRefreshKind::nothing().with_cmd(UpdateKind::OnlyIfNotSet),
        );
        for sys_pid in unlinked_candidates {
            let Some(proc_) = sys.process(sys_pid) else {
                continue;
            };
            let cmdline = proc_
                .cmd()
                .iter()
                .map(|s| s.to_string_lossy().to_ascii_lowercase())
                .collect::<Vec<_>>()
                .join(" ")
                .replace('/', "\\");
            if !cmdline.is_empty() && markers.iter().any(|m| cmdline.contains(m.as_str())) {
                matched_roots.insert(sys_pid.as_u32());
            }
        }
    }

    // 3. Expand full child subtrees from every matched AsrX WebView2 root
    // (catches GPU, Renderer, Network, Storage, Audio, Crashpad under Browser/Manager).
    let mut final_webview: HashSet<u32> = HashSet::new();
    let mut expand_q: VecDeque<(u32, usize)> = VecDeque::new();
    for root in matched_roots {
        if final_webview.insert(root) {
            expand_q.push_back((root, 0));
        }
    }
    while let Some((cur, depth)) = expand_q.pop_front() {
        if depth >= 6 {
            continue;
        }
        if let Some(kids) = children.get(&cur) {
            for (kid_pid, exe_low) in kids {
                if exe_low.contains("webview") && final_webview.insert(*kid_pid) {
                    expand_q.push_back((*kid_pid, depth + 1));
                }
            }
        }
    }

    let mut out: Vec<u32> = final_webview
        .into_iter()
        .filter(|pid| exe_names.get(pid).is_some_and(|n| n.contains("webview")))
        .collect();
    out.sort_unstable();
    out
}

#[cfg(not(target_os = "windows"))]
pub fn collect_asrx_webview2_pids(_userdata_dir: &Path) -> Vec<u32> {
    Vec::new()
}

#[cfg(target_os = "windows")]
unsafe fn query_ws_bytes(handle: windows_sys::Win32::Foundation::HANDLE) -> u64 {
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
    };
    let mut pmc: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
    pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    if K32GetProcessMemoryInfo(handle, &mut pmc as *mut _ as *mut _, pmc.cb) != 0 {
        pmc.WorkingSetSize as u64
    } else {
        0
    }
}

#[cfg(target_os = "windows")]
pub fn measure_asrx_working_set_mb(userdata_dir: &Path) -> f64 {
    use windows_sys::Win32::Foundation::{CloseHandle, FALSE};
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let webview_pids = collect_asrx_webview2_pids(userdata_dir);
    let mut total_bytes: u64 = 0;
    unsafe {
        total_bytes = total_bytes.saturating_add(query_ws_bytes(GetCurrentProcess()));
        for pid in webview_pids {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
            if !h.is_null() {
                total_bytes = total_bytes.saturating_add(query_ws_bytes(h));
                CloseHandle(h);
            }
        }
    }
    bytes_to_mb(total_bytes)
}

#[cfg(not(target_os = "windows"))]
pub fn measure_asrx_working_set_mb(_userdata_dir: &Path) -> f64 {
    0.0
}

#[cfg(target_os = "windows")]
pub fn trim_asrx_working_set(userdata_dir: &Path) -> TrimStats {
    use windows_sys::Win32::Foundation::{CloseHandle, FALSE};
    use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
    };

    let webview_pids = collect_asrx_webview2_pids(userdata_dir);
    let mut wv_before_bytes: u64 = 0;
    let mut wv_after_bytes: u64 = 0;
    let mut procs_trimmed: usize = 0;
    let mut webview_trimmed: usize = 0;

    let (self_before_bytes, self_after_bytes) = unsafe {
        let self_handle = GetCurrentProcess();
        let before = query_ws_bytes(self_handle);
        if K32EmptyWorkingSet(self_handle) != 0 {
            procs_trimmed += 1;
        }
        let after = query_ws_bytes(self_handle);

        for pid in &webview_pids {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, FALSE, *pid);
            if h.is_null() {
                continue;
            }
            wv_before_bytes = wv_before_bytes.saturating_add(query_ws_bytes(h));
            if K32EmptyWorkingSet(h) != 0 {
                procs_trimmed += 1;
                webview_trimmed += 1;
            }
            wv_after_bytes = wv_after_bytes.saturating_add(query_ws_bytes(h));
            CloseHandle(h);
        }
        (before, after)
    };

    let before_bytes = self_before_bytes.saturating_add(wv_before_bytes);
    let after_bytes = self_after_bytes.saturating_add(wv_after_bytes);

    TrimStats {
        procs_trimmed,
        webview_procs: webview_trimmed.max(webview_pids.len()),
        self_before_mb: bytes_to_mb(self_before_bytes),
        self_after_mb: bytes_to_mb(self_after_bytes),
        webview_before_mb: bytes_to_mb(wv_before_bytes),
        webview_after_mb: bytes_to_mb(wv_after_bytes),
        before_mb: bytes_to_mb(before_bytes),
        after_mb: bytes_to_mb(after_bytes),
    }
}

#[cfg(not(target_os = "windows"))]
pub fn trim_asrx_working_set(_userdata_dir: &Path) -> TrimStats {
    TrimStats::default()
}

#[cfg(target_os = "windows")]
pub fn measure_pid_working_set_mb(pid: u32) -> f64 {
    use windows_sys::Win32::Foundation::{CloseHandle, FALSE};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    if pid == 0 {
        return 0.0;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
        if h.is_null() {
            return 0.0;
        }
        let mb = bytes_to_mb(query_ws_bytes(h));
        CloseHandle(h);
        mb
    }
}

#[cfg(not(target_os = "windows"))]
pub fn measure_pid_working_set_mb(_pid: u32) -> f64 {
    0.0
}

#[cfg(target_os = "windows")]
pub fn trim_pid_working_set(pid: u32) -> Option<(f64, f64)> {
    use windows_sys::Win32::Foundation::{CloseHandle, FALSE};
    use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
    };
    if pid == 0 {
        return None;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, FALSE, pid);
        if h.is_null() {
            return None;
        }
        let before = query_ws_bytes(h);
        let ok = K32EmptyWorkingSet(h) != 0;
        let after = query_ws_bytes(h);
        CloseHandle(h);
        if ok {
            Some((bytes_to_mb(before), bytes_to_mb(after)))
        } else {
            None
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn trim_pid_working_set(_pid: u32) -> Option<(f64, f64)> {
    None
}
