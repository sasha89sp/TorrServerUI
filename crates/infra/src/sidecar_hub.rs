//! Unified Sidecar Hub backend: inspects all external binaries (`TorrServer`, `rqbit`, `Tor`,
//! `AmneziaWG`, `aria2c`, `yt-dlp`, `libmpv`, `ffmpeg`, `asrx-p2p`), reports source (`UserData/` vs bundled vs PATH),
//! version, live status/port, supports SHA-256-verified GitHub updates and safe rollback to bundled.

use std::fs;
use std::path::{Path, PathBuf};
use torrserver_platform::DataPaths;

#[path = "sidecar_hub_extra.rs"]
mod extra;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidecarId {
    Matrix,
    Rqbit,
    Tor,
    AmneziaWg,
    Aria2,
    YtDlp,
    Libmpv,
    Ffmpeg,
    AsrxP2p,
}

impl SidecarId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Matrix => "matrix", Self::Rqbit => "rqbit", Self::Tor => "tor",
            Self::AmneziaWg => "amneziawg", Self::Aria2 => "aria2c",
            Self::YtDlp => "yt-dlp", Self::Libmpv => "libmpv", Self::Ffmpeg => "ffmpeg",
            Self::AsrxP2p => "asrx-p2p",
        }
    }

    pub fn from_id(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "matrix" | "torrserver" => Some(Self::Matrix),
            "rqbit" => Some(Self::Rqbit),
            "tor" => Some(Self::Tor),
            "amneziawg" | "wireproxy" | "awg-proxy" => Some(Self::AmneziaWg),
            "aria2c" | "aria2" => Some(Self::Aria2),
            "yt-dlp" | "ytdlp" => Some(Self::YtDlp),
            "libmpv" | "mpv" => Some(Self::Libmpv),
            "ffmpeg" => Some(Self::Ffmpeg),
            "asrx-p2p" | "asrx_p2p" | "p2p" => Some(Self::AsrxP2p),
            _ => None,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Matrix => "TorrServer MatriX", Self::Rqbit => "rqbit",
            Self::Tor => "Tor (+ lyrebird)", Self::AmneziaWg => "AmneziaWG (wireproxy)",
            Self::Aria2 => "aria2c", Self::YtDlp => "yt-dlp",
            Self::Libmpv => "libmpv", Self::Ffmpeg => "ffmpeg (опционально)",
            Self::AsrxP2p => "asrx-p2p (Сообщество)",
        }
    }

    pub fn role_desc(self) -> &'static str {
        match self {
            Self::Matrix => "Основной движок стриминга (работает со старта)",
            Self::Rqbit => "Торрент-загрузки на диск (автосон 10 мин)",
            Self::Tor => "SOCKS5h .onion / обход блокировок (автосон 15 мин)",
            Self::AmneziaWg => "Внешний туннель AmneziaWG / WireGuard",
            Self::Aria2 => "Резервный загрузчик и DHT/HTTP (автосон 10 мин)",
            Self::YtDlp => "Разовый запуск для онлайн-видео и музыки",
            Self::Libmpv => "Видео и аудиоплеер оболочки (vid=no для музыки)",
            Self::Ffmpeg => "Кадры превью, склейка yt-dlp, транскод звука ТВ",
            Self::AsrxP2p => "Изолированный P2P-чат/каталог (0 ОЗУ в Eco-режиме)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidecarSource { UserData, Bundled, SystemPath, Missing }

impl SidecarSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::UserData => "UserData/", Self::Bundled => "Встроенный",
            Self::SystemPath => "Системный", Self::Missing => "Не найден",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SidecarEntryInfo {
    pub id: SidecarId,
    pub name: String,
    pub role: String,
    /// 0 = sleeping/ready, 1 = active on port, 2 = not found
    pub status_kind: i32,
    pub status_label: String,
    pub source: SidecarSource,
    pub version: String,
    pub binary_path: String,
    pub folder_path: String,
    pub can_update: bool,
    pub can_rollback: bool,
}

/// Live runtime ports/states supplied by `AppController` before probing binaries on disk.
#[derive(Debug, Clone, Default)]
pub struct SidecarLiveSnapshot {
    pub matrix_online: bool, pub matrix_port: u16, pub matrix_version: String,
    pub rqbit_port: Option<u16>, pub rqbit_bin_present: bool,
    pub tor_running: bool, pub tor_port: u16,
    pub awg_running: bool, pub awg_port: u16,
    pub aria2_port: Option<u16>,
    pub libmpv_loaded: bool, pub libmpv_path: String,
    pub p2p_port: Option<u16>, pub p2p_embedded: bool,
}

pub fn user_override_dir(id: SidecarId, paths: &DataPaths) -> PathBuf {
    match id {
        SidecarId::Matrix => paths.torrserver_dir.clone(),
        SidecarId::Rqbit => paths.rqbit_bin_dir(),
        SidecarId::Tor => paths.tor_dir.clone(),
        SidecarId::AmneziaWg => paths.vpn_dir.clone(),
        SidecarId::Aria2 => paths.aria2_dir.clone(),
        SidecarId::YtDlp => paths.ytdlp_dir(),
        SidecarId::Libmpv => paths.modules_dir.clone(),
        SidecarId::Ffmpeg => paths.ffmpeg_dir(),
        SidecarId::AsrxP2p => paths.asrx_p2p_bin_dir(),
    }
}

fn candidate_names(id: SidecarId) -> &'static [&'static str] {
    match id {
        SidecarId::Matrix => {
            #[cfg(target_os = "windows")]
            { &["TorrServer-windows-amd64.exe"] }
            #[cfg(target_os = "android")]
            { &["libtorrserver_matrix.so", "TorrServer-android-arm64"] }
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            { &["TorrServer-darwin-arm64", "TorrServer"] }
            #[cfg(all(not(target_os = "windows"), not(target_os = "android"), not(all(target_os = "macos", target_arch = "aarch64"))))]
            { &["TorrServer-darwin-amd64", "TorrServer-linux-amd64", "TorrServer"] }
        }
        SidecarId::Rqbit => {
            #[cfg(target_os = "windows")]
            { &["rqbit.exe"] }
            #[cfg(target_os = "android")]
            { &["librqbit_bin.so", "rqbit"] }
            #[cfg(all(not(target_os = "windows"), not(target_os = "android")))]
            { &["rqbit"] }
        }
        SidecarId::Tor => {
            #[cfg(target_os = "windows")]
            { &["tor.exe"] }
            #[cfg(target_os = "android")]
            { &["libtor.so", "tor"] }
            #[cfg(all(not(target_os = "windows"), not(target_os = "android")))]
            { &["tor"] }
        }
        SidecarId::AmneziaWg => {
            #[cfg(target_os = "windows")]
            { &["awg-proxy.exe", "wireproxy.exe", "amneziawg-proxy.exe"] }
            #[cfg(target_os = "android")]
            { &["libawgproxy.so", "libwireproxy.so", "awg-proxy", "wireproxy"] }
            #[cfg(all(not(target_os = "windows"), not(target_os = "android")))]
            { &["awg-proxy", "wireproxy", "amneziawg-proxy"] }
        }
        SidecarId::Aria2 => {
            #[cfg(target_os = "windows")]
            { &["aria2c.exe"] }
            #[cfg(target_os = "android")]
            { &["libaria2c.so", "aria2c"] }
            #[cfg(all(not(target_os = "windows"), not(target_os = "android")))]
            { &["aria2c"] }
        }
        SidecarId::YtDlp => {
            if cfg!(target_os = "windows") { &["yt-dlp.exe"] } else { &["yt-dlp"] }
        }
        SidecarId::Libmpv => {
            if cfg!(target_os = "windows") { &["libmpv-2.dll", "mpv-2.dll"] }
            else if cfg!(target_os = "macos") { &["libmpv.2.dylib", "libmpv.dylib"] }
            else { &["libmpv.so", "libmpv.so.2"] }
        }
        SidecarId::Ffmpeg => {
            if cfg!(target_os = "windows") { &["ffmpeg.exe"] }
            else if cfg!(target_os = "android") { &["libffmpeg.so", "ffmpeg"] }
            else { &["ffmpeg"] }
        }
        SidecarId::AsrxP2p => {
            if cfg!(target_os = "windows") { &["asrx-p2p.exe"] }
            else if cfg!(target_os = "android") { &["libasrx_p2p.so", "asrx-p2p"] }
            else { &["asrx-p2p"] }
        }
    }
}

fn find_override_file(id: SidecarId, paths: &DataPaths) -> Option<PathBuf> {
    let dir = user_override_dir(id, paths);
    candidate_names(id)
        .iter()
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
}

fn find_bundled_file(id: SidecarId) -> Option<PathBuf> {
    let names = candidate_names(id);
    if let Some(native_dir) = torrserver_platform::android_native_library_dir() {
        for n in names {
            let p = native_dir.join(n);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for n in names {
                let p = dir.join(n);
                if p.is_file() {
                    return Some(p);
                }
                let sp = dir.join("sidecars").join(n);
                if sp.is_file() {
                    return Some(sp);
                }
            }
            if let Some(contents) = dir.parent() {
                for sub in ["Resources", "Frameworks", "MacOS"] {
                    for n in names {
                        let p = contents.join(sub).join(n);
                        if p.is_file() {
                            return Some(p);
                        }
                    }
                }
            }
        }
    }
    None
}

fn classify_binary(id: SidecarId, paths: &DataPaths) -> (SidecarSource, Option<PathBuf>, bool) {
    let user_hit = find_override_file(id, paths);
    let bundled_hit = find_bundled_file(id);
    if let Some(u) = user_hit {
        return (SidecarSource::UserData, Some(u), bundled_hit.is_some());
    }
    if let Some(b) = bundled_hit {
        return (SidecarSource::Bundled, Some(b), false);
    }
    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            for n in candidate_names(id) {
                let p = dir.join(n);
                if p.is_file() {
                    return (SidecarSource::SystemPath, Some(p), false);
                }
            }
        }
    }
    (SidecarSource::Missing, None, false)
}

fn compact_version_hint(id: SidecarId, bin_path: Option<&Path>, snap: &SidecarLiveSnapshot) -> String {
    if id == SidecarId::Matrix && !snap.matrix_version.trim().is_empty() {
        return snap.matrix_version.clone();
    }
    let Some(p) = bin_path else {
        return "—".to_string();
    };
    if id == SidecarId::Ffmpeg {
        return crate::ffmpeg_tool::probe_ffmpeg_version(p).unwrap_or_else(|| "установлен".to_string());
    }
    if id == SidecarId::AsrxP2p {
        if let Some(ver) = probe_asrx_p2p_version(p) {
            return ver;
        }
    }
    let size_mb = fs::metadata(p)
        .map(|m| (m.len() as f64) / (1024.0 * 1024.0))
        .unwrap_or(0.0);
    if size_mb > 0.1 {
        format!("{size_mb:.1} МБ")
    } else {
        "готов".to_string()
    }
}

fn probe_asrx_p2p_version(bin: &Path) -> Option<String> {
    #[cfg(target_os = "android")]
    {
        let _ = bin;
        None
    }
    #[cfg(not(target_os = "android"))]
    {
        let mut cmd = std::process::Command::new(bin);
        cmd.arg("--version")
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let out = cmd.output().ok()?;
        if !out.status.success() {
            return None;
        }
        let txt = String::from_utf8_lossy(&out.stdout);
        let ver = txt.split_whitespace().nth(1).unwrap_or(txt.trim()).trim();
        (!ver.is_empty()).then(|| format!("v{ver}"))
    }
}

/// Inspects all 9 sidecar modules synchronously (run on `spawn_blocking`).
pub fn inspect_all_sidecars(paths: &DataPaths, snap: &SidecarLiveSnapshot) -> Vec<SidecarEntryInfo> {
    let all = [
        SidecarId::Matrix,
        SidecarId::Rqbit,
        SidecarId::Tor,
        SidecarId::AmneziaWg,
        SidecarId::Aria2,
        SidecarId::YtDlp,
        SidecarId::Libmpv,
        SidecarId::Ffmpeg,
        SidecarId::AsrxP2p,
    ];
    let is_android = cfg!(target_os = "android");
    all.into_iter()
        .map(|id| {
            let (mut source, mut bin, can_rollback) = classify_binary(id, paths);
            if id == SidecarId::Libmpv && source == SidecarSource::Missing && snap.libmpv_loaded {
                source = SidecarSource::Bundled;
                if !snap.libmpv_path.is_empty() {
                    bin = Some(PathBuf::from(&snap.libmpv_path));
                }
            }
            if id == SidecarId::AsrxP2p && source == SidecarSource::Missing && snap.p2p_embedded {
                source = SidecarSource::Bundled;
            }
            let present = source != SidecarSource::Missing
                || (id == SidecarId::Rqbit && snap.rqbit_bin_present)
                || (id == SidecarId::Matrix && snap.matrix_online)
                || (id == SidecarId::AsrxP2p && snap.p2p_embedded);
            let (status_kind, status_label) = match id {
                SidecarId::Matrix if snap.matrix_online => (1, format!("Активен :{}", snap.matrix_port)),
                SidecarId::Rqbit if snap.rqbit_port.is_some() => (1, format!("Активен :{}", snap.rqbit_port.unwrap())),
                SidecarId::Tor if snap.tor_running => (1, format!("Активен :{}", snap.tor_port)),
                SidecarId::AmneziaWg if snap.awg_running => (1, format!("Активен :{}", snap.awg_port)),
                SidecarId::Aria2 if snap.aria2_port.is_some() => (1, format!("Активен :{}", snap.aria2_port.unwrap())),
                SidecarId::Libmpv if snap.libmpv_loaded => (1, "Готов (в памяти)".to_string()),
                SidecarId::AsrxP2p if snap.p2p_port.is_some() => (1, format!("Активен :{}", snap.p2p_port.unwrap())),
                SidecarId::AsrxP2p if snap.p2p_embedded => (1, "Встроен в сборку".to_string()),
                SidecarId::AsrxP2p if present => (0, "Спит (Eco)".to_string()),
                SidecarId::YtDlp if present => (0, "По запросу".to_string()),
                SidecarId::Ffmpeg if present => (0, "По запросу".to_string()),
                _ if present => (0, "Спит".to_string()),
                _ => (2, "Не найден".to_string()),
            };
            let version = compact_version_hint(id, bin.as_deref(), snap);
            let can_update = !is_android
                && id != SidecarId::Libmpv
                && !(id == SidecarId::AsrxP2p && (cfg!(target_os = "linux") || snap.p2p_embedded));
            let rollback_ok = can_rollback || (source == SidecarSource::UserData && id != SidecarId::Matrix);
            SidecarEntryInfo {
                id,
                name: id.display_name().to_string(),
                role: id.role_desc().to_string(),
                status_kind,
                status_label,
                source,
                version,
                binary_path: bin.map(|p| p.display().to_string()).unwrap_or_default(),
                folder_path: user_override_dir(id, paths).display().to_string(),
                can_update,
                can_rollback: rollback_ok,
            }
        })
        .collect()
}

/// Safely removes the user override binary strictly inside `UserData/` so AsrX reverts to the bundled copy.
pub fn rollback_sidecar_override(id: SidecarId, paths: &DataPaths) -> Result<String, String> {
    let user_root = paths
        .root
        .canonicalize()
        .unwrap_or_else(|_| paths.root.clone());
    let dir = user_override_dir(id, paths);
    let mut removed = 0usize;
    for name in candidate_names(id) {
        let p = dir.join(name);
        if !p.is_file() {
            continue;
        }
        let canon = p.canonicalize().unwrap_or_else(|_| p.clone());
        if !canon.starts_with(&user_root) {
            return Err("Отказ безопасности: путь вне каталога UserData/".to_string());
        }
        fs::remove_file(&p)
            .map_err(|e| format!("Не удалось удалить {} (возможно, процесс занят): {e}", p.display()))?;
        removed += 1;
    }
    if removed == 0 {
        return Err("Пользовательской копии в UserData/ не найдено.".to_string());
    }
    let has_bundled = find_bundled_file(id).is_some();
    if has_bundled {
        Ok(format!("{}: возвращена встроенная версия из дистрибутива.", id.display_name()))
    } else {
        Ok(format!("{}: пользовательский файл из UserData/ удалён.", id.display_name()))
    }
}

/// Downloads and SHA-256-verifies an updated binary for `id` into `UserData/`.
pub async fn update_sidecar_with_sha256<F>(
    id: SidecarId,
    paths: &DataPaths,
    proxy_url: Option<&str>,
    mut on_progress: F,
) -> Result<String, String>
where
    F: FnMut(u64, Option<u64>, u64),
{
    match id {
        SidecarId::Matrix => {
            let rel = crate::torrserver::latest_direct_release();
            let dest = paths.torrserver_dir.join(&rel.asset_name);
            let sz = crate::torrserver::download_matrix_binary_with_proxy(
                &rel,
                &dest,
                proxy_url,
                |d, t, s| on_progress(d, t, s),
            )
            .await?;
            Ok(format!("TorrServer MatriX обновлён ({:.1} МБ, SHA-256 проверен)", sz as f64 / 1_048_576.0))
        }
        SidecarId::Aria2 => {
            let p = crate::downloads::download_aria2_binary_with_proxy(&paths.aria2_dir, proxy_url).await?;
            Ok(format!("aria2c обновлён: {}", p.display()))
        }
        SidecarId::AmneziaWg => {
            let (p, lbl) = crate::vpn_installer::download_vpn_proxy_binary(&paths.vpn_dir, proxy_url).await?;
            Ok(format!("AmneziaWG прокси ({lbl}) обновлён: {}", p.display()))
        }
        SidecarId::Tor => {
            let (_p, lbl) = crate::vpn::tor_pt_installer::download_tor_bundle_binaries(&paths.tor_dir, proxy_url).await?;
            Ok(format!("Модуль Tor ({lbl}) установлен в UserData/tor/"))
        }
        SidecarId::YtDlp => {
            let p = crate::music_ytdlp::download_ytdlp_binary(&paths.ytdlp_dir(), proxy_url).await?;
            Ok(format!("yt-dlp обновлён (SHA-256 проверен): {}", p.display()))
        }
        SidecarId::Ffmpeg => {
            let (_p, ver) = crate::ffmpeg_tool::download_ffmpeg_binary(&paths.ffmpeg_dir(), proxy_url, on_progress).await?;
            Ok(format!("ffmpeg ({ver}) установлен в UserData/modules/ffmpeg/"))
        }
        SidecarId::Rqbit => extra::update_rqbit_sidecar(&paths.rqbit_bin_dir(), proxy_url, on_progress).await,
        SidecarId::AsrxP2p => extra::update_asrx_p2p_sidecar(&paths.asrx_p2p_bin_dir(), proxy_url, on_progress).await,
        SidecarId::Libmpv => Err("libmpv обновляется вместе с релизом AsrX.".to_string()),
    }
}
