#[cfg(not(target_os = "android"))]
use interprocess::local_socket::{prelude::*, GenericNamespaced, ListenerOptions, Stream};
use sha2::{Digest, Sha256};
#[cfg(not(target_os = "android"))]
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
#[cfg(not(target_os = "android"))]
use std::thread;

pub enum SingleInstanceOutcome {
    Primary(SingleInstanceGuard),
    SecondaryNotified,
}

pub struct SingleInstanceGuard {
    ipc_name: String,
    shutdown: Arc<AtomicBool>,
    #[cfg(target_os = "windows")]
    mutex_handle: isize,
}

impl SingleInstanceGuard {
    /// Starts a background IPC listener thread that invokes `on_show` when another instance sends `SHOW`.
    pub fn start_ipc_listener<F>(&self, on_show: F) -> std::io::Result<()>
    where
        F: Fn() + Send + Sync + 'static,
    {
        #[cfg(target_os = "android")]
        {
            let _ = (&self.ipc_name, on_show);
            Ok(())
        }
        #[cfg(not(target_os = "android"))]
        {
            let name = self
                .ipc_name
                .clone()
                .to_ns_name::<GenericNamespaced>()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
            let listener = ListenerOptions::new().name(name).create_sync()?;
            let shutdown = Arc::clone(&self.shutdown);

            thread::Builder::new()
                .name("tsui-ipc".to_string())
                .spawn(move || {
                    for conn in listener.incoming().flatten() {
                        if shutdown.load(Ordering::Relaxed) {
                            break;
                        }
                        let mut reader = BufReader::new(conn);
                        let mut line = String::new();
                        if reader.read_line(&mut line).is_ok() {
                            let cmd = line.trim();
                            if cmd == "SHOW" {
                                on_show();
                            } else if cmd == "QUIT" {
                                break;
                            }
                        }
                    }
                })?;

            Ok(())
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        #[cfg(not(target_os = "android"))]
        let _ = send_ipc_command(&self.ipc_name, "QUIT");
        #[cfg(target_os = "windows")]
        unsafe {
            use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
            if self.mutex_handle != 0 {
                CloseHandle(self.mutex_handle as HANDLE);
            }
        }
    }
}

pub fn data_dir_fingerprint(data_dir: &Path) -> String {
    let canonical = data_dir
        .canonicalize()
        .unwrap_or_else(|_| data_dir.to_path_buf());
    let normalized = canonical.to_string_lossy().to_lowercase();
    let digest = Sha256::digest(normalized.as_bytes());
    let mut hex = String::with_capacity(24);
    for byte in digest.iter().take(12) {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

pub fn wait_for_parent_exit(pid: Option<u32>, max_wait_ms: u64) {
    let Some(old_pid) = pid.filter(|&p| p > 0 && p != std::process::id()) else {
        return;
    };
    #[cfg(unix)]
    {
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(max_wait_ms);
        while std::time::Instant::now() < deadline {
            let alive = std::process::Command::new("kill")
                .args(["-0", &old_pid.to_string()])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !alive {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (old_pid, max_wait_ms);
    }
}

pub fn acquire_single_instance(data_dir: &Path) -> SingleInstanceOutcome {
    acquire_single_instance_with_wait(data_dir, false)
}

pub fn acquire_single_instance_with_wait(data_dir: &Path, after_update: bool) -> SingleInstanceOutcome {
    let fp = data_dir_fingerprint(data_dir);
    let ipc_name = format!("torrserver-ui-{fp}");

    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::{
            CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, FALSE,
        };
        use windows_sys::Win32::System::Threading::CreateMutexW;

        let mutex_name = format!("Local\\TorrServerUI_{fp}");
        let mut wide: Vec<u16> = mutex_name.encode_utf16().collect();
        wide.push(0);

        let attempts = if after_update { 45 } else { 1 };
        for attempt in 0..attempts {
            let handle = unsafe { CreateMutexW(std::ptr::null(), FALSE, wide.as_ptr()) };
            if !handle.is_null() {
                let last_err = unsafe { GetLastError() };
                if last_err == ERROR_ALREADY_EXISTS {
                    unsafe {
                        CloseHandle(handle);
                    }
                    if attempt + 1 < attempts {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        continue;
                    }
                    let _ = send_ipc_command(&ipc_name, "SHOW");
                    return SingleInstanceOutcome::SecondaryNotified;
                }
                return SingleInstanceOutcome::Primary(SingleInstanceGuard {
                    ipc_name,
                    shutdown: Arc::new(AtomicBool::new(false)),
                    mutex_handle: handle as isize,
                });
            }
            break;
        }
    }

    #[cfg(not(target_os = "windows"))]
    let _ = after_update;

    SingleInstanceOutcome::Primary(SingleInstanceGuard {
        ipc_name,
        shutdown: Arc::new(AtomicBool::new(false)),
        #[cfg(target_os = "windows")]
        mutex_handle: 0,
    })
}

#[cfg(not(target_os = "android"))]
fn send_ipc_command(ipc_name: &str, command: &str) -> std::io::Result<()> {
    let name = ipc_name
        .to_ns_name::<GenericNamespaced>()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    let mut stream = Stream::connect(name)?;
    stream.write_all(command.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_is_deterministic_24_hex_chars() {
        let a = data_dir_fingerprint(Path::new("UserData"));
        let b = data_dir_fingerprint(Path::new("UserData"));
        assert_eq!(a, b);
        assert_eq!(a.len(), 24);
    }
}
