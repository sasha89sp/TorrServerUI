//! Managed child process orchestrator for external AsrX sidecars (Stage 4).
//! Writes PID markers into `UserData/pids/` and terminates all managed children cleanly on exit.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::backend::sidecars::{find_binary_on_disk, sidecar_specs};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunningSidecarInfo {
    pub id: String,
    pub pid: u32,
    pub path: String,
}

struct ManagedChild {
    child: Child,
    path: PathBuf,
}

pub struct ProcessManager {
    children: Mutex<HashMap<String, ManagedChild>>,
}

impl Default for ProcessManager {
    fn default() -> Self {
        Self {
            children: Mutex::new(HashMap::new()),
        }
    }
}

impl ProcessManager {
    fn pid_dir(userdata_dir: &Path) -> PathBuf {
        userdata_dir.join("pids")
    }

    fn write_pid_marker(userdata_dir: &Path, id: &str, pid: u32) {
        let dir = Self::pid_dir(userdata_dir);
        if fs::create_dir_all(&dir).is_ok() {
            let _ = fs::write(dir.join(format!("{id}.pid")), pid.to_string());
        }
    }

    fn remove_pid_marker(userdata_dir: &Path, id: &str) {
        let _ = fs::remove_file(Self::pid_dir(userdata_dir).join(format!("{id}.pid")));
    }

    fn build_default_args(id: &str, userdata_dir: &Path) -> Vec<String> {
        match id {
            "matrix" => {
                let db_dir = userdata_dir.join("torrserver");
                let _ = fs::create_dir_all(&db_dir);
                vec![
                    "--path".to_string(),
                    db_dir.to_string_lossy().to_string(),
                    "--port".to_string(),
                    "8090".to_string(),
                ]
            }
            "aria2c" => vec![
                "--enable-rpc=true".to_string(),
                "--rpc-listen-port=16800".to_string(),
                "--rpc-listen-all=false".to_string(),
                "--quiet=true".to_string(),
            ],
            "rqbit" => {
                let dl_dir = userdata_dir.join("Downloads");
                let _ = fs::create_dir_all(&dl_dir);
                vec![
                    "--http-api-listen-addr".to_string(),
                    "127.0.0.1:3030".to_string(),
                    "server".to_string(),
                    "start".to_string(),
                    dl_dir.to_string_lossy().to_string(),
                ]
            }
            "asrx_p2p" => vec!["--daemon".to_string()],
            _ => Vec::new(),
        }
    }

    pub fn list_running(&self, userdata_dir: &Path) -> Vec<RunningSidecarInfo> {
        let Ok(mut map) = self.children.lock() else {
            return Vec::new();
        };
        let mut dead = Vec::new();
        let mut active = Vec::new();
        for (id, entry) in map.iter_mut() {
            match entry.child.try_wait() {
                Ok(None) => active.push(RunningSidecarInfo {
                    id: id.clone(),
                    pid: entry.child.id(),
                    path: entry.path.to_string_lossy().to_string(),
                }),
                _ => dead.push(id.clone()),
            }
        }
        for id in dead {
            map.remove(&id);
            Self::remove_pid_marker(userdata_dir, &id);
        }
        active
    }

    pub fn start(&self, userdata_dir: &Path, id: &str) -> Result<RunningSidecarInfo, String> {
        let existing = self.list_running(userdata_dir);
        if let Some(found) = existing.into_iter().find(|r| r.id == id) {
            return Ok(found);
        }

        let Some((_, label, names)) = sidecar_specs().into_iter().find(|(sid, _, _)| *sid == id) else {
            return Err(format!("Неизвестный сайдкар: {id}"));
        };
        let Some((bin_path, _)) = find_binary_on_disk(userdata_dir, names) else {
            return Err(format!("Бинарник {label} не найден рядом с AsrX.exe или в UserData/Bin/"));
        };

        let mut cmd = Command::new(&bin_path);
        cmd.args(Self::build_default_args(id, userdata_dir))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if id == "rqbit" {
            cmd.env("RQBIT_LISTEN_PORT", "51513")
                .env("RQBIT_UPNP", "1");
        }

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let child = cmd
            .spawn()
            .map_err(|e| format!("Не удалось запустить {label}: {e}"))?;
        let pid = child.id();
        Self::write_pid_marker(userdata_dir, id, pid);

        let info = RunningSidecarInfo {
            id: id.to_string(),
            pid,
            path: bin_path.to_string_lossy().to_string(),
        };
        if let Ok(mut map) = self.children.lock() {
            map.insert(id.to_string(), ManagedChild { child, path: bin_path });
        }
        Ok(info)
    }

    pub fn stop(&self, userdata_dir: &Path, id: &str) -> Result<bool, String> {
        let entry = self
            .children
            .lock()
            .map_err(|_| "ProcessManager mutex poisoned".to_string())?
            .remove(id);
        Self::remove_pid_marker(userdata_dir, id);
        if let Some(mut managed) = entry {
            let _ = managed.child.kill();
            let _ = managed.child.wait();
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn stop_all(&self, userdata_dir: &Path) {
        let drained: Vec<(String, ManagedChild)> = match self.children.lock() {
            Ok(mut map) => map.drain().collect(),
            Err(_) => return,
        };
        for (id, mut managed) in drained {
            let _ = managed.child.kill();
            let _ = managed.child.wait();
            Self::remove_pid_marker(userdata_dir, &id);
        }
    }
}
