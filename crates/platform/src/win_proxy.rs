//! Admin-free Windows system proxy switching via HKCU WinINET registry + `InternetSetOptionW`.
//! Safely snapshots prior user settings and auto-cleans stale loopback entries left after a crash.

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WinProxySnapshot {
    pub proxy_enable: u32,
    pub proxy_server: String,
    pub proxy_override: String,
    pub had_proxy_server: bool,
    pub had_proxy_override: bool,
}

pub fn supports_windows_system_proxy() -> bool {
    cfg!(target_os = "windows")
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::WinProxySnapshot;
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    use winreg::RegKey;

    const INTERNET_SETTINGS_PATH: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";
    const BYPASS_LIST: &str = "localhost;127.*;10.*;172.16.*;192.168.*;<local>";
    const INTERNET_OPTION_REFRESH: u32 = 37;
    const INTERNET_OPTION_SETTINGS_CHANGED: u32 = 39;

    fn notify_wininet_changed() {
        type InternetSetOptionWFn =
            unsafe extern "system" fn(*mut core::ffi::c_void, u32, *mut core::ffi::c_void, u32) -> i32;
        unsafe {
            let mut dll: Vec<u16> = "wininet.dll".encode_utf16().collect();
            dll.push(0);
            let hmod = LoadLibraryW(dll.as_ptr());
            if hmod.is_null() {
                return;
            }
            if let Some(proc_ptr) = GetProcAddress(hmod, b"InternetSetOptionW\0".as_ptr()) {
                let func: InternetSetOptionWFn = core::mem::transmute(proc_ptr);
                let _ = func(core::ptr::null_mut(), INTERNET_OPTION_SETTINGS_CHANGED, core::ptr::null_mut(), 0);
                let _ = func(core::ptr::null_mut(), INTERNET_OPTION_REFRESH, core::ptr::null_mut(), 0);
            }
            let _ = FreeLibrary(hmod);
        }
    }

    fn read_snapshot(key: &RegKey) -> WinProxySnapshot {
        let proxy_enable: u32 = key.get_value("ProxyEnable").unwrap_or(0);
        let server_res: Result<String, _> = key.get_value("ProxyServer");
        let override_res: Result<String, _> = key.get_value("ProxyOverride");
        WinProxySnapshot {
            proxy_enable,
            had_proxy_server: server_res.is_ok(),
            proxy_server: server_res.unwrap_or_default(),
            had_proxy_override: override_res.is_ok(),
            proxy_override: override_res.unwrap_or_default(),
        }
    }

    pub fn enable(port: u16) -> Result<WinProxySnapshot, String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(INTERNET_SETTINGS_PATH, KEY_READ | KEY_WRITE)
            .map_err(|e| format!("Не удалось открыть настройки прокси Windows: {e}"))?;

        let prev = read_snapshot(&key);
        let server_val = format!("127.0.0.1:{port}");
        key.set_value("ProxyEnable", &1u32)
            .map_err(|e| format!("Не удалось включить ProxyEnable: {e}"))?;
        key.set_value("ProxyServer", &server_val)
            .map_err(|e| format!("Не удалось записать ProxyServer: {e}"))?;
        key.set_value("ProxyOverride", &BYPASS_LIST)
            .map_err(|e| format!("Не удалось записать ProxyOverride: {e}"))?;
        notify_wininet_changed();
        Ok(prev)
    }

    pub fn restore(prev: Option<&WinProxySnapshot>) -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(INTERNET_SETTINGS_PATH, KEY_READ | KEY_WRITE)
            .map_err(|e| format!("Не удалось открыть настройки прокси Windows: {e}"))?;

        match prev {
            Some(snap) if !snap.proxy_server.starts_with("127.0.0.1:1081") => {
                key.set_value("ProxyEnable", &snap.proxy_enable)
                    .map_err(|e| format!("Ошибка восстановления ProxyEnable: {e}"))?;
                if snap.had_proxy_server {
                    let _ = key.set_value("ProxyServer", &snap.proxy_server);
                } else {
                    let _ = key.delete_value("ProxyServer");
                }
                if snap.had_proxy_override {
                    let _ = key.set_value("ProxyOverride", &snap.proxy_override);
                } else {
                    let _ = key.delete_value("ProxyOverride");
                }
            }
            _ => {
                key.set_value("ProxyEnable", &0u32)
                    .map_err(|e| format!("Ошибка выключения ProxyEnable: {e}"))?;
                let cur: String = key.get_value("ProxyServer").unwrap_or_default();
                if cur.starts_with("127.0.0.1:1081") {
                    let _ = key.delete_value("ProxyServer");
                }
            }
        }
        notify_wininet_changed();
        Ok(())
    }

    pub fn cleanup_stale(expected_port: u16) -> bool {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let Ok(key) = hkcu.open_subkey_with_flags(INTERNET_SETTINGS_PATH, KEY_READ | KEY_WRITE) else {
            return false;
        };
        let enabled: u32 = key.get_value("ProxyEnable").unwrap_or(0);
        let server: String = key.get_value("ProxyServer").unwrap_or_default();
        let target_exact = format!("127.0.0.1:{expected_port}");
        if enabled == 1 && (server == target_exact || server.starts_with("127.0.0.1:1081")) {
            let _ = key.set_value("ProxyEnable", &0u32);
            let _ = key.delete_value("ProxyServer");
            notify_wininet_changed();
            return true;
        }
        false
    }
}

pub fn enable_windows_system_proxy(port: u16) -> Result<WinProxySnapshot, String> {
    #[cfg(target_os = "windows")]
    {
        win_impl::enable(port)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = port;
        Err("Системный прокси поддерживается только на Windows".to_string())
    }
}

pub fn restore_windows_system_proxy(prev: Option<&WinProxySnapshot>) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win_impl::restore(prev)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = prev;
        Ok(())
    }
}

pub fn cleanup_stale_asrx_win_proxy(expected_port: u16) -> bool {
    #[cfg(target_os = "windows")]
    {
        win_impl::cleanup_stale(expected_port)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = expected_port;
        false
    }
}
