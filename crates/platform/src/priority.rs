/// Switches current process priority between NORMAL and ABOVE_NORMAL ("Удержание в памяти").
pub fn set_current_process_high_priority(high_priority: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS,
            NORMAL_PRIORITY_CLASS,
        };

        let class = if high_priority {
            ABOVE_NORMAL_PRIORITY_CLASS
        } else {
            NORMAL_PRIORITY_CLASS
        };
        let ok = SetPriorityClass(GetCurrentProcess(), class);
        if ok == 0 {
            return Err("SetPriorityClass failed for current process".to_string());
        }
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = high_priority;
        Ok(())
    }
}

/// Switches priority class for an external child process (e.g. local TorrServer.exe PID).
pub fn set_process_priority_by_pid(pid: u32, high_priority: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, FALSE};
        use windows_sys::Win32::System::Threading::{
            OpenProcess, SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
            PROCESS_SET_INFORMATION,
        };

        let handle = OpenProcess(PROCESS_SET_INFORMATION, FALSE, pid);
        if handle.is_null() {
            return Err(format!("OpenProcess failed for PID {pid}"));
        }
        let class = if high_priority {
            ABOVE_NORMAL_PRIORITY_CLASS
        } else {
            NORMAL_PRIORITY_CLASS
        };
        let ok = SetPriorityClass(handle, class);
        CloseHandle(handle);
        if ok == 0 {
            return Err(format!("SetPriorityClass failed for PID {pid}"));
        }
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (pid, high_priority);
        Ok(())
    }
}
