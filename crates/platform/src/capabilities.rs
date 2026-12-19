use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Compile-time and runtime OS capabilities passed to Slint UI so unsupported controls are hidden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformCapabilities {
    pub os_id: &'static str,
    pub os_label: &'static str,
    pub short_label: &'static str,
    pub is_windows: bool,
    pub is_macos: bool,
    pub is_android: bool,
    pub supports_tray: bool,
    pub supports_win_autostart: bool,
    pub supports_simple_autostart: bool,
    pub supports_high_priority: bool,
    pub supports_workspace: bool,
    pub supports_win_metrics: bool,
    pub supports_custom_player_exe: bool,
    pub supports_aria2: bool,
    pub supports_finder_reveal: bool,
    pub supports_builtin_browser: bool,
    pub native_secret_label: &'static str,
    pub shortcut_modifier: &'static str,
}

impl PlatformCapabilities {
    pub fn current() -> Self {
        #[cfg(target_os = "windows")]
        {
            Self {
                os_id: "windows",
                os_label: "Windows 11 x64",
                short_label: "Win x64 • DPAPI • aria2c • Tray",
                is_windows: true,
                is_macos: false,
                is_android: false,
                supports_tray: true,
                supports_win_autostart: true,
                supports_simple_autostart: false,
                supports_high_priority: true,
                supports_workspace: true,
                supports_win_metrics: true,
                supports_custom_player_exe: true,
                supports_aria2: true,
                supports_finder_reveal: true,
                supports_builtin_browser: true,
                native_secret_label: "Windows DPAPI",
                shortcut_modifier: "Ctrl",
            }
        }
        #[cfg(target_os = "macos")]
        {
            Self {
                os_id: "macos",
                os_label: "macOS",
                short_label: "macOS • Keychain • aria2c • LaunchAgent",
                is_windows: false,
                is_macos: true,
                is_android: false,
                supports_tray: false,
                supports_win_autostart: false,
                supports_simple_autostart: true,
                supports_high_priority: false,
                supports_workspace: true,
                supports_win_metrics: false,
                supports_custom_player_exe: true,
                supports_aria2: true,
                supports_finder_reveal: true,
                supports_builtin_browser: true,
                native_secret_label: "macOS Keychain",
                shortcut_modifier: "Cmd",
            }
        }
        #[cfg(target_os = "android")]
        {
            Self {
                os_id: "android",
                os_label: "Android",
                short_label: "Android • librqbit • Foreground Service",
                is_windows: false,
                is_macos: false,
                is_android: true,
                supports_tray: false,
                supports_win_autostart: false,
                supports_simple_autostart: false,
                supports_high_priority: false,
                supports_workspace: false,
                supports_win_metrics: false,
                supports_custom_player_exe: false,
                supports_aria2: false,
                supports_finder_reveal: false,
                supports_builtin_browser: false,
                native_secret_label: "Android Keystore",
                shortcut_modifier: "Ctrl",
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
        {
            Self {
                os_id: "linux",
                os_label: "Linux",
                short_label: "Linux • librqbit • aria2c",
                is_windows: false,
                is_macos: false,
                is_android: false,
                supports_tray: false,
                supports_win_autostart: false,
                supports_simple_autostart: false,
                supports_high_priority: false,
                supports_workspace: true,
                supports_win_metrics: false,
                supports_custom_player_exe: true,
                supports_aria2: true,
                supports_finder_reveal: true,
                supports_builtin_browser: false,
                native_secret_label: "Secret Service",
                shortcut_modifier: "Ctrl",
            }
        }
    }

    /// Simulated Android capability profile used by desktop Tablet/Phone preview mode.
    pub fn android_preview() -> Self {
        Self {
            os_id: "android",
            os_label: "Android (Превью)",
            short_label: "Android Preview • librqbit",
            is_windows: false,
            is_macos: false,
            is_android: true,
            supports_tray: false,
            supports_win_autostart: false,
            supports_simple_autostart: false,
            supports_high_priority: false,
            supports_workspace: false,
            supports_win_metrics: false,
            supports_custom_player_exe: false,
            supports_aria2: false,
            supports_finder_reveal: false,
            supports_builtin_browser: false,
            native_secret_label: "Android Keystore",
            shortcut_modifier: "Ctrl",
        }
    }
}

static ANDROID_FG_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Controls the Android Foreground Service state while TorrServer or offline downloads are active.
/// On non-Android builds, records the desired state cleanly without failing.
pub fn set_android_foreground_service(active: bool, reason: &str) -> bool {
    #[cfg(target_os = "android")]
    {
        let ok = crate::android_bridge::set_foreground_service_jni(active, reason);
        let eff = active && ok;
        ANDROID_FG_ACTIVE.store(eff, Ordering::SeqCst);
        eff
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = reason;
        ANDROID_FG_ACTIVE.store(active, Ordering::SeqCst);
        active
    }
}

pub fn is_android_foreground_service_active() -> bool {
    ANDROID_FG_ACTIVE.load(Ordering::SeqCst)
}

/// Returns true on Desktop or on Android when connected to an unmetered Wi-Fi / Ethernet network.
pub fn is_unmetered_wifi_network() -> bool {
    #[cfg(target_os = "android")]
    {
        crate::android_bridge::with_android_activity(|env, activity| {
            env.call_method(activity, "isOnUnmeteredWifi", "()Z", &[])
                .and_then(|v| v.z())
                .ok()
        })
        .unwrap_or(false)
    }
    #[cfg(not(target_os = "android"))]
    {
        true
    }
}

/// Temporary OS Wake Lock active only while offline downloads are running.
pub struct WakeLockGuard {
    #[cfg(target_os = "macos")]
    caffeinate_child: Option<std::process::Child>,
    active: bool,
}

impl WakeLockGuard {
    pub fn acquire() -> Self {
        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::System::Power::{
                SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
            };
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
            }
            Self { active: true }
        }
        #[cfg(target_os = "macos")]
        {
            let pid = std::process::id().to_string();
            let child = std::process::Command::new("/usr/bin/caffeinate")
                .args(["-i", "-w", &pid])
                .spawn()
                .ok();
            Self {
                active: child.is_some(),
                caffeinate_child: child,
            }
        }
        #[cfg(target_os = "android")]
        {
            set_android_foreground_service(true, "Offline download active");
            Self { active: true }
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
        {
            Self { active: true }
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }
}

impl Drop for WakeLockGuard {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS};
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS);
            }
        }
        #[cfg(target_os = "macos")]
        {
            if let Some(mut child) = self.caffeinate_child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        #[cfg(target_os = "android")]
        {
            set_android_foreground_service(false, "Downloads idle");
        }
        self.active = false;
    }
}

/// Returns available free disk space in bytes for the volume containing `path`.
pub fn free_disk_space_bytes(path: &Path) -> u64 {
    let target = if path.exists() {
        path
    } else {
        path.parent().unwrap_or(Path::new("."))
    };

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

        let wide: Vec<u16> = target
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut free_avail: u64 = 0;
        let mut total_bytes: u64 = 0;
        let mut total_free: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free_avail,
                &mut total_bytes,
                &mut total_free,
            )
        };
        if ok != 0 {
            return free_avail;
        }
        0
    }

    #[cfg(not(target_os = "windows"))]
    {
        let output = std::process::Command::new("df")
            .args(["-k", &target.to_string_lossy()])
            .output();
        if let Ok(out) = output {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                if let Some(line) = text.lines().nth(1) {
                    let cols: Vec<&str> = line.split_whitespace().collect();
                    if cols.len() >= 4 {
                        if let Ok(kb) = cols[3].parse::<u64>() {
                            return kb.saturating_mul(1024);
                        }
                    }
                }
            }
        }
        0
    }
}

/// Reveals a downloaded file or directory in the native OS file manager (`open -R` on macOS, `SHOpenFolderAndSelectItems` on Windows).
pub fn reveal_in_file_manager(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Не удалось открыть Finder: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::System::Com::{
            CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
        };

        #[link(name = "shell32")]
        extern "system" {
            fn ILCreateFromPathW(psz_path: *const u16) -> *mut c_void;
            fn ILFree(pidl: *mut c_void);
            fn SHOpenFolderAndSelectItems(
                pidl_folder: *const c_void,
                cidl: u32,
                apidl: *const *const c_void,
                dw_flags: u32,
            ) -> i32;
        }

        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let hr = unsafe {
            let co_hr = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let pidl = ILCreateFromPathW(wide.as_ptr());
            let res = if !pidl.is_null() {
                let r = SHOpenFolderAndSelectItems(pidl, 0, std::ptr::null(), 0);
                ILFree(pidl);
                r
            } else {
                -1
            };
            if co_hr >= 0 {
                CoUninitialize();
            }
            res
        };
        if hr >= 0 {
            return Ok(());
        }
        let fallback_dir = path.parent().unwrap_or(path);
        open_directory_in_file_manager(fallback_dir)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let dir = path.parent().unwrap_or(path);
        std::process::Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("Не удалось открыть файловый менеджер: {e}"))?;
        Ok(())
    }
}

/// Opens a directory directly in the native OS file manager, creating it first if needed.
pub fn open_directory_in_file_manager(dir: &Path) -> Result<(), String> {
    if !dir.exists() {
        let _ = std::fs::create_dir_all(dir);
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("Не удалось открыть Finder: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let verb: Vec<u16> = "open\0".encode_utf16().collect();
        let target: Vec<u16> = dir
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let res = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if (res as isize) > 32 {
            Ok(())
        } else {
            Err(format!(
                "Не удалось открыть Проводник (код {})",
                res as isize
            ))
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("Не удалось открыть файловый менеджер: {e}"))?;
        Ok(())
    }
}

/// Grants executable bit (`chmod +x`) to downloaded binaries on macOS/Linux and clears macOS quarantine.
pub fn set_executable_permission(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(path)
            .map_err(|e| format!("Cannot read metadata for {}: {e}", path.display()))?
            .permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(path, perms)
            .map_err(|e| format!("Cannot chmod +x {}: {e}", path.display()))?;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("/usr/bin/xattr")
            .args(["-d", "com.apple.quarantine"])
            .arg(path)
            .output();
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}
