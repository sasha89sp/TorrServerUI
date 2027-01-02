//! Wi-Fi ADB helper for Android TV / Yandex TV:
//! - Detects `adb` binary (`UserData/Bin`, `PATH`, Android SDK) or downloads official Google `platform-tools`
//! - Probes TCP port `:5555`
//! - Injects short plugin URL into active TV input (`input text`), opens `/go` on TV, or grants BubbleUPnP overlay permission.

#[cfg(not(target_os = "android"))]
use std::fs;
use std::io::Read;
#[cfg(not(target_os = "android"))]
use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct TvAdbStatus {
    pub adb_found: bool,
    pub adb_path: String,
    pub adb_source: String,
    pub tv_ip: String,
    pub port_5555_open: bool,
    pub device_state: String,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TvAdbActionResult {
    pub ok: bool,
    pub message: String,
    pub detail: String,
}

fn adb_bin_names() -> &'static [&'static str] {
    if cfg!(target_os = "windows") {
        &["adb.exe"]
    } else {
        &["adb"]
    }
}

pub fn find_adb_binary(userdata_dir: &Path) -> Option<(PathBuf, String)> {
    let names = adb_bin_names();
    if let Some((p, src)) = crate::backend::sidecars::find_binary_on_disk(userdata_dir, names) {
        return Some((p, src.to_string()));
    }
    #[cfg(target_os = "windows")]
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        let sdk_adb = PathBuf::from(local_app)
            .join("Android")
            .join("Sdk")
            .join("platform-tools")
            .join("adb.exe");
        if sdk_adb.is_file() {
            return Some((sdk_adb, "Android SDK".to_string()));
        }
    }
    #[cfg(not(target_os = "windows"))]
    if let Ok(home) = std::env::var("HOME") {
        for sub in ["Android/Sdk/platform-tools/adb", "Library/Android/sdk/platform-tools/adb"] {
            let p = PathBuf::from(&home).join(sub);
            if p.is_file() {
                return Some((p, "Android SDK".to_string()));
            }
        }
    }
    None
}

pub fn normalize_adb_target(raw_ip: &str) -> Result<(String, String), String> {
    let s = raw_ip
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or("")
        .trim();
    if s.is_empty() {
        return Err("Укажите IP-адрес телевизора (например 192.168.1.51)".to_string());
    }
    let host = if let Some((h, _port)) = s.rsplit_once(':') {
        if s.matches(':').count() == 1 { h } else { s }
    } else {
        s
    };
    let ip: std::net::IpAddr = host
        .parse()
        .map_err(|_| format!("Некорректный IP-адрес ТВ: {host}"))?;
    Ok((ip.to_string(), format!("{ip}:5555")))
}

pub fn probe_tcp_5555(ip: &str) -> bool {
    let Ok(addr) = format!("{ip}:5555").parse::<SocketAddr>() else {
        return false;
    };
    TcpStream::connect_timeout(&addr, Duration::from_millis(900)).is_ok()
}

fn run_adb_cmd_sync(adb_path: &Path, args: &[&str], timeout_secs: u64) -> Result<(bool, String), String> {
    let mut cmd = Command::new(adb_path);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить adb: {e}"))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_t = std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(mut s) = stdout {
            let _ = s.read_to_end(&mut b);
        }
        String::from_utf8_lossy(&b).trim().to_string()
    });
    let err_t = std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(mut s) = stderr {
            let _ = s.read_to_end(&mut b);
        }
        String::from_utf8_lossy(&b).trim().to_string()
    });

    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let mut exit_ok = false;
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                exit_ok = st.success();
                break;
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(40)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Таймаут ADB ({timeout_secs}с)"));
            }
        }
    }
    let out = out_t.join().unwrap_or_default();
    let err = err_t.join().unwrap_or_default();
    let combined = [out, err]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");
    Ok((exit_ok, combined))
}

fn ensure_adb_connected(adb_path: &Path, target: &str) -> Result<String, String> {
    let (ok, msg) = run_adb_cmd_sync(adb_path, &["connect", target], 6)?;
    let low = msg.to_ascii_lowercase();
    if !ok && (low.contains("cannot connect") || low.contains("unable to connect") || low.contains("refused")) {
        return Err(format!(
            "Не удалось подключиться к {target} ({msg}). Проверьте, что на ТВ включена «Отладка по сети (ADB)» в меню разработчика."
        ));
    }
    let (_d_ok, devices_out) = run_adb_cmd_sync(adb_path, &["devices"], 4).unwrap_or((true, String::new()));
    for line in devices_out.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with(target) {
            if trimmed.contains("unauthorized") {
                return Err("ТВ ждёт подтверждения на экране: нажмите «Разрешить отладку с этого компьютера» пультом и повторите.".to_string());
            }
            if trimmed.contains("offline") {
                let _ = run_adb_cmd_sync(adb_path, &["disconnect", target], 3);
                let _ = run_adb_cmd_sync(adb_path, &["connect", target], 5);
            }
        }
    }
    Ok(msg)
}

pub fn inspect_adb_status(userdata_dir: &Path, raw_ip: &str) -> TvAdbStatus {
    let found = find_adb_binary(userdata_dir);
    let (tv_ip, target) = normalize_adb_target(raw_ip).unwrap_or_else(|_| (String::new(), String::new()));
    let port_open = if tv_ip.is_empty() { false } else { probe_tcp_5555(&tv_ip) };
    let mut device_state = String::new();
    let mut hint = String::new();

    if let Some((ref adb_path, _)) = found {
        if port_open && !target.is_empty() {
            match run_adb_cmd_sync(adb_path, &["devices"], 3) {
                Ok((_, out)) => {
                    for line in out.lines() {
                        if line.trim_start().starts_with(&target) {
                            device_state = line.split_whitespace().nth(1).unwrap_or("connected").to_string();
                        }
                    }
                }
                Err(_) => {}
            }
            if device_state.is_empty() {
                hint = "Порт ADB :5555 открыт — можно подключаться и отправлять команды.".to_string();
            } else if device_state == "unauthorized" {
                hint = "Подтвердите запрос «Разрешить отладку» на экране телевизора.".to_string();
            }
        } else if !tv_ip.is_empty() {
            hint = "Порт :5555 закрыт — на Яндекс ТВ включите «Настройки → Система → Об устройстве → 7 раз по Сборке → Для разработчиков → Отладка по сети».".to_string();
        }
    } else {
        hint = "ADB не найден — нажмите «Скачать ADB», программа сама установит официальный platform-tools (~6 МБ) в UserData/Bin.".to_string();
    }

    TvAdbStatus {
        adb_found: found.is_some(),
        adb_path: found.as_ref().map(|x| x.0.to_string_lossy().to_string()).unwrap_or_default(),
        adb_source: found.map(|x| x.1).unwrap_or_else(|| "Не найден".to_string()),
        tv_ip,
        port_5555_open: port_open,
        device_state,
        hint,
    }
}

pub async fn install_adb_platform_tools(
    http: &reqwest::Client,
    userdata_dir: &Path,
) -> Result<TvAdbActionResult, String> {
    #[cfg(target_os = "android")]
    {
        let _ = (http, userdata_dir);
        return Err("Установка desktop ADB недоступна в Android-сборке".to_string());
    }
    #[cfg(not(target_os = "android"))]
    {
        let url = if cfg!(target_os = "windows") {
            "https://dl.google.com/android/repository/platform-tools-latest-windows.zip"
        } else if cfg!(target_os = "macos") {
            "https://dl.google.com/android/repository/platform-tools-latest-darwin.zip"
        } else {
            "https://dl.google.com/android/repository/platform-tools-latest-linux.zip"
        };
        let resp = http
            .get(url)
            .timeout(Duration::from_secs(60))
            .send()
            .await
            .map_err(|e| format!("Ошибка загрузки platform-tools: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Google platform-tools HTTP {}", resp.status()));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Ошибка чтения архива ADB: {e}"))?;

        let bin_dir = userdata_dir.join("Bin");
        fs::create_dir_all(&bin_dir).map_err(|e| format!("mkdir UserData/Bin: {e}"))?;

        let wanted: &[&str] = if cfg!(target_os = "windows") {
            &["adb.exe", "AdbWinApi.dll", "AdbWinUsbApi.dll"]
        } else {
            &["adb"]
        };

        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..]))
            .map_err(|e| format!("Повреждён zip platform-tools: {e}"))?;
        let mut extracted: Vec<String> = Vec::new();
        for i in 0..archive.len() {
            let mut file = archive.by_index(i).map_err(|e| format!("zip entry: {e}"))?;
            let fname = Path::new(file.name())
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            if !wanted.iter().any(|w| w.eq_ignore_ascii_case(&fname)) {
                continue;
            }
            let out_path = bin_dir.join(&fname);
            let mut buf = Vec::new();
            file.read_to_end(&mut buf).map_err(|e| format!("read {fname}: {e}"))?;
            let mut out = fs::File::create(&out_path).map_err(|e| format!("create {fname}: {e}"))?;
            out.write_all(&buf).map_err(|e| format!("write {fname}: {e}"))?;
            #[cfg(unix)]
            if fname == "adb" {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&out_path, fs::Permissions::from_mode(0o755));
            }
            extracted.push(fname);
        }
        if extracted.is_empty() {
            return Err("В архиве platform-tools не найден бинарник adb".to_string());
        }
        Ok(TvAdbActionResult {
            ok: true,
            message: format!("ADB установлен в UserData/Bin ({})", extracted.join(", ")),
            detail: bin_dir.to_string_lossy().to_string(),
        })
    }
}

fn escape_adb_shell_input_text(raw: &str) -> String {
    // Escapes ASCII URL/text for `adb shell input text <arg>`.
    let mut out = String::with_capacity(raw.len() + 16);
    for ch in raw.chars() {
        match ch {
            ' ' => out.push_str("%s"),
            '&' | ';' | '(' | ')' | '<' | '>' | '|' | '?' | '*' | '~' | '"' | '\'' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

pub fn execute_adb_action(
    userdata_dir: &Path,
    raw_ip: &str,
    action: &str,
    payload: &str,
) -> Result<TvAdbActionResult, String> {
    let (adb_path, _src) = find_adb_binary(userdata_dir).ok_or_else(|| {
        "ADB не найден. Нажмите «Скачать ADB» рядом в панели.".to_string()
    })?;
    let (_ip, target) = normalize_adb_target(raw_ip)?;
    let conn_msg = ensure_adb_connected(&adb_path, &target)?;

    match action {
        "connect" => Ok(TvAdbActionResult {
            ok: true,
            message: format!("Подключено по ADB к {target}"),
            detail: conn_msg,
        }),
        "send_text" => {
            let txt = payload.trim();
            if txt.is_empty() {
                return Err("Пустой текст для отправки на ТВ".to_string());
            }
            let escaped = escape_adb_shell_input_text(txt);
            let (ok, out) = run_adb_cmd_sync(
                &adb_path,
                &["-s", &target, "shell", "input", "text", &escaped],
                8,
            )?;
            if !ok {
                return Err(format!("Ошибка ввода текста по ADB: {out}"));
            }
            Ok(TvAdbActionResult {
                ok: true,
                message: format!("Ссылка отправлена в поле ввода ТВ ({target})"),
                detail: out,
            })
        }
        "open_url" => {
            let u = payload.trim();
            if !u.starts_with("http://") && !u.starts_with("https://") {
                return Err("Некорректный URL для открытия на ТВ".to_string());
            }
            let (ok, out) = run_adb_cmd_sync(
                &adb_path,
                &[
                    "-s",
                    &target,
                    "shell",
                    "am",
                    "start",
                    "-a",
                    "android.intent.action.VIEW",
                    "-d",
                    u,
                ],
                8,
            )?;
            if !ok {
                return Err(format!("Не удалось открыть страницу на ТВ: {out}"));
            }
            Ok(TvAdbActionResult {
                ok: true,
                message: format!("Страница настройки открыта на экране ТВ ({target})"),
                detail: out,
            })
        }
        "grant_bubbleupnp" => {
            let (ok, out) = run_adb_cmd_sync(
                &adb_path,
                &[
                    "-s",
                    &target,
                    "shell",
                    "appops",
                    "set",
                    "com.bubblesoft.android.bubbleupnp",
                    "SYSTEM_ALERT_WINDOW",
                    "allow",
                ],
                8,
            )?;
            if !ok {
                return Err(format!(
                    "ADB не смог выдать разрешение BubbleUPnP ({out}). Откройте на ТВ вручную: Настройки > Приложения > Доступ приложений > Показывать поверх других приложений."
                ));
            }
            Ok(TvAdbActionResult {
                ok: true,
                message: "Разрешение «Поверх других приложений» для BubbleUPnP выдано по ADB!".to_string(),
                detail: out,
            })
        }
        other => Err(format!("Неизвестное ADB-действие: {other}")),
    }
}
