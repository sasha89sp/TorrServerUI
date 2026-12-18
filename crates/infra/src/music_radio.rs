use image::imageops::FilterType;
use reqwest::Client;
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use torrserver_core::{
    audio_extension, estimate_duration_ms, is_acceptable_wave_audio_file,
    is_lossless_audio_filename, parse_track_metadata, percent_encode_basic,
    sanitize_windows_filename, torrent_has_cue_album_image, MusicQualityPref, MusicTrack,
    TorrentFile,
};

fn music_local_http() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(5))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

fn music_public_http() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(5))
            .user_agent("AsrX/1.5")
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

fn music_stream_http() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

#[derive(Deserialize)]
struct ItunesResponse {
    #[serde(default)]
    results: Vec<ItunesSong>,
}

#[derive(Deserialize)]
struct ItunesSong {
    #[serde(rename = "artworkUrl100", default)]
    artwork_url_100: String,
}

/// Strips release tags (`(Remastered)`, `[1979]`, `320kbps`, `feat.`) so iTunes finds artwork reliably.
fn clean_itunes_query_fragment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut paren_depth = 0u32;
    let mut bracket_depth = 0u32;
    for ch in raw.chars() {
        match ch {
            '(' => paren_depth = paren_depth.saturating_add(1),
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '[' | '{' => bracket_depth = bracket_depth.saturating_add(1),
            ']' | '}' => bracket_depth = bracket_depth.saturating_sub(1),
            _ if paren_depth == 0 && bracket_depth == 0 => out.push(ch),
            _ => {}
        }
    }
    let cleaned_words: Vec<&str> = out
        .split(|c: char| c.is_whitespace() || c == '_')
        .filter(|w| {
            let low = w.to_ascii_lowercase();
            !low.is_empty()
                && !matches!(
                    low.as_str(),
                    "320kbps" | "256kbps" | "192kbps" | "128kbps" | "mp3" | "flac"
                        | "remastered" | "remaster" | "official" | "audio" | "feat."
                        | "feat" | "ft." | "ft" | "original" | "mix" | "version"
                )
        })
        .collect();
    cleaned_words.join(" ").trim().to_string()
}

/// Keyless Apple iTunes artwork lookup for a track (returns 400x400 artwork URL if found).
pub async fn fetch_itunes_track_cover(artist: &str, title: &str) -> Option<String> {
    let a = clean_itunes_query_fragment(artist);
    let t = clean_itunes_query_fragment(title);
    if t.is_empty() {
        return None;
    }
    let term = if a.is_empty() || a == "Неизвестный исполнитель" {
        t
    } else {
        format!("{a} {t}")
    };
    let url = format!(
        "https://itunes.apple.com/search?media=music&entity=song&limit=1&term={}",
        percent_encode_basic(&term)
    );
    let resp = music_public_http().get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let parsed: ItunesResponse = resp.json().await.ok()?;
    let raw = parsed.results.first()?.artwork_url_100.trim();
    if raw.starts_with("http://") || raw.starts_with("https://") {
        Some(raw.replace("100x100bb", "400x400bb"))
    } else {
        None
    }
}

/// Downloads a cover image URL (local MatriX or HTTPS iTunes) and decodes it to downscaled RGBA bytes.
pub async fn fetch_track_cover_rgba(url: &str, max_dim: u32) -> Option<(u32, u32, Vec<u8>)> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return None;
    }
    let is_local = trimmed.contains("127.0.0.1") || trimmed.contains("localhost");
    let client = if is_local {
        music_local_http()
    } else {
        music_public_http()
    };
    let resp = client
        .get(trimmed)
        .timeout(Duration::from_secs(4))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > 5 * 1024 * 1024 {
        return None;
    }
    let raw = bytes.to_vec();
    tokio::task::spawn_blocking(move || {
        let img = image::load_from_memory(&raw).ok()?;
        let resized = if img.width() > max_dim || img.height() > max_dim {
            img.resize(max_dim, max_dim, FilterType::Triangle)
        } else {
            img
        };
        let rgba = resized.to_rgba8();
        Some((rgba.width(), rgba.height(), rgba.into_raw()))
    })
    .await
    .ok()
    .flatten()
}

/// Finds a bundled cover image (`cover.jpg`, `folder.jpg`, `front.jpg`) inside a music torrent's file list.
pub fn find_cover_file_in_torrent(files: &[TorrentFile]) -> Option<&TorrentFile> {
    let mut fallback: Option<&TorrentFile> = None;
    for f in files {
        let low = f.path.to_lowercase();
        let is_img = low.ends_with(".jpg") || low.ends_with(".jpeg") || low.ends_with(".png");
        if !is_img || f.size_bytes > 5 * 1024 * 1024 {
            continue;
        }
        let base = low.rsplit(['/', '\\']).next().unwrap_or(&low);
        if base.contains("cover") || base.contains("folder") || base.contains("front") {
            return Some(f);
        }
        if fallback.is_none() {
            fallback = Some(f);
        }
    }
    fallback
}

/// Filters and parses playable audio tracks from a torrent's `file_stats`.
pub fn extract_playable_tracks_from_torrent(
    torrent_hash: &str,
    torrent_title: &str,
    magnet: &str,
    files: &[TorrentFile],
    cover_url: &str,
    pref: MusicQualityPref,
    tv_mode: bool,
    reason_label: &str,
) -> Vec<MusicTrack> {
    extract_playable_tracks_with_options(
        torrent_hash,
        torrent_title,
        magnet,
        files,
        cover_url,
        pref,
        tv_mode,
        reason_label,
        false,
    )
}

/// Extracts playable audio tracks with optional `allow_long` (true in Search/Release view, false in Wave).
#[allow(clippy::too_many_arguments)]
pub fn extract_playable_tracks_with_options(
    torrent_hash: &str,
    torrent_title: &str,
    magnet: &str,
    files: &[TorrentFile],
    cover_url: &str,
    pref: MusicQualityPref,
    tv_mode: bool,
    reason_label: &str,
    allow_long: bool,
) -> Vec<MusicTrack> {
    if !allow_long && torrent_has_cue_album_image(files) {
        return Vec::new();
    }
    let hash_low = torrent_hash.trim().to_ascii_lowercase();
    let mut tracks: Vec<MusicTrack> = files
        .iter()
        .filter(|f| is_acceptable_wave_audio_file(&f.path, f.size_bytes, pref, tv_mode, allow_long))
        .map(|f| {
            let (artist, title, tags) = parse_track_metadata(&f.path, torrent_title);
            let genre = tags
                .iter()
                .find(|t| !t.starts_with("artist:"))
                .cloned()
                .unwrap_or_else(|| "Микс".to_string());
            let ext = audio_extension(&f.path).to_ascii_uppercase();
            let est_ms = estimate_duration_ms(&f.path, f.size_bytes);
            MusicTrack {
                id: format!("{hash_low}:{}", f.id),
                title,
                artist,
                genre,
                torrent_hash: hash_low.clone(),
                torrent_title: torrent_title.to_string(),
                file_id: f.id,
                file_name: f.path.clone(),
                file_size: f.size_bytes,
                magnet: magnet.to_string(),
                cover_url: cover_url.to_string(),
                liked: false,
                disliked: false,
                saved_path: String::new(),
                played_at: 0,
                reason_label: reason_label.to_string(),
                duration_ms: est_ms,
                audio_format: if ext.is_empty() { "MP3".to_string() } else { ext },
                bitrate_kbps: 0,
                sample_rate_hz: 0,
                bit_depth: 0,
                replay_gain_db: None,
                album: String::new(),
                stream_url: String::new(),
                source_provider: String::new(),
            }
        })
        .collect();

    tracks.sort_by(|a, b| {
        let a_lossless = is_lossless_audio_filename(&a.file_name);
        let b_lossless = is_lossless_audio_filename(&b.file_name);
        match pref {
            MusicQualityPref::PreferFlac if !tv_mode => b_lossless.cmp(&a_lossless),
            MusicQualityPref::PreferMp3 => a_lossless.cmp(&b_lossless),
            _ => std::cmp::Ordering::Equal,
        }
    });
    tracks
}

/// Streams a single audio file from local MatriX HTTP to disk with fail-fast timeouts and live progress.
pub async fn download_audio_to_file_with_progress<F, P>(
    url: &str,
    dest: &Path,
    expected_size: u64,
    total_timeout_secs: u64,
    is_cancelled: F,
    mut on_progress: P,
) -> Result<u64, String>
where
    F: Fn() -> bool,
    P: FnMut(u64, u64, u64),
{
    if let Some(parent) = dest.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = dest.with_extension("part");
    let started = Instant::now();
    let deadline = started + Duration::from_secs(total_timeout_secs.max(15));

    let is_local = url.contains("127.0.0.1") || url.contains("localhost");
    let client = if is_local {
        music_local_http()
    } else {
        music_stream_http()
    };
    let resp_res = tokio::time::timeout(
        Duration::from_secs(if is_local { 9 } else { 14 }),
        client.get(url).send(),
    )
    .await
    .map_err(|_| {
        if is_local {
            "Таймаут ответа MatriX (раздача не отвечает)".to_string()
        } else {
            "Таймаут ответа аудиосервера".to_string()
        }
    })?;

    let mut resp = resp_res.map_err(|e| format!("Ошибка загрузки трека: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Сервер вернул HTTP {}", resp.status()));
    }
    if is_cancelled() {
        return Err("cancelled".to_string());
    }

    let total_bytes = resp
        .content_length()
        .filter(|&n| n > 0)
        .unwrap_or(expected_size);
    on_progress(0, total_bytes, 0);

    let mut file = tokio::fs::File::create(&tmp)
        .await
        .map_err(|e| format!("Не удалось создать временный аудиофайл: {e}"))?;
    let mut written = 0u64;
    let mut last_report = Instant::now();
    const MAX_TRACK_BYTES: u64 = 110 * 1024 * 1024;

    loop {
        if is_cancelled() {
            drop(file);
            let _ = fs::remove_file(&tmp);
            return Err("cancelled".to_string());
        }
        let now = Instant::now();
        if now >= deadline {
            drop(file);
            let _ = fs::remove_file(&tmp);
            return Err("Превышено время буферизации трека".to_string());
        }
        let remaining = deadline.saturating_duration_since(now);
        let chunk_wait = Duration::from_secs(8).min(remaining);
        let chunk_opt = match tokio::time::timeout(chunk_wait, resp.chunk()).await {
            Ok(Ok(c)) => c,
            Ok(Err(e)) => {
                drop(file);
                let _ = fs::remove_file(&tmp);
                return Err(format!("Обрыв потока трека: {e}"));
            }
            Err(_) => {
                drop(file);
                let _ = fs::remove_file(&tmp);
                return Err("Поток завис (нет данных от пиров)".to_string());
            }
        };
        let Some(chunk) = chunk_opt else {
            break;
        };
        written = written.saturating_add(chunk.len() as u64);
        if written > MAX_TRACK_BYTES {
            drop(file);
            let _ = fs::remove_file(&tmp);
            return Err("Аудиофайл слишком большой".to_string());
        }
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Ошибка записи трека на диск: {e}"))?;

        if last_report.elapsed() >= Duration::from_millis(350) {
            let elapsed_ms = started.elapsed().as_millis().max(1) as u64;
            let speed_bps = written.saturating_mul(1000) / elapsed_ms;
            on_progress(written, total_bytes, speed_bps);
            last_report = Instant::now();
        }
    }

    file.flush()
        .await
        .map_err(|e| format!("Ошибка сброса буфера файла: {e}"))?;
    drop(file);

    if written < 100_000 {
        let _ = fs::remove_file(&tmp);
        return Err("Получен пустой или повреждённый аудиофайл".to_string());
    }
    let _ = fs::remove_file(dest);
    fs::rename(&tmp, dest).map_err(|e| format!("Не удалось сохранить аудиофайл: {e}"))?;
    Ok(written)
}

/// Streams a single audio file from local MatriX HTTP to disk with default timeouts.
pub async fn download_audio_to_file<F>(
    url: &str,
    dest: &Path,
    is_cancelled: F,
) -> Result<u64, String>
where
    F: Fn() -> bool,
{
    download_audio_to_file_with_progress(url, dest, 0, 55, is_cancelled, |_, _, _| {}).await
}

/// Removes stale temp audio files from `music_cache_dir`, keeping currently active/prefetched files.
pub fn cleanup_music_temp_cache(cache_dir: &Path, keep_files: &[&Path]) {
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return;
    };
    let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if keep_files.iter().any(|k| *k == path.as_path()) {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        candidates.push((modified, path));
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, stale) in candidates.into_iter().skip(2) {
        let _ = fs::remove_file(stale);
    }
}

/// Builds a hash-safe save path under `music_dir/<torrent_subdir>/<original_torrent_file_name>`
/// so saved tracks can participate in unified BitTorrent seeding while UI displays clean `Artist — Title`.
pub fn resolve_music_save_path(music_dir: &Path, track: &MusicTrack) -> PathBuf {
    let clean_rel = track.file_name.trim().replace('\\', "/");
    let segments: Vec<String> = clean_rel
        .split('/')
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .map(sanitize_windows_filename)
        .filter(|s| !s.is_empty())
        .collect();

    if !segments.is_empty() && !track.torrent_hash.trim().is_empty() {
        let hash_prefix: String = track
            .torrent_hash
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(10)
            .collect::<String>()
            .to_ascii_lowercase();
        let torrent_dir = if !track.torrent_title.trim().is_empty() {
            let safe_title = sanitize_windows_filename(track.torrent_title.trim());
            if hash_prefix.is_empty() {
                safe_title
            } else {
                format!("{safe_title}_{hash_prefix}")
            }
        } else if !hash_prefix.is_empty() {
            format!("torrent_{hash_prefix}")
        } else {
            "library".to_string()
        };
        let mut path = music_dir.join(torrent_dir);
        for seg in segments {
            path.push(seg);
        }
        return path;
    }

    let ext = audio_extension(&track.file_name);
    let fmt_ext = track.audio_format.trim().to_ascii_lowercase();
    let safe_ext = if !ext.is_empty() {
        ext.as_str()
    } else if matches!(fmt_ext.as_str(), "mp3" | "flac" | "m4a" | "ogg" | "opus" | "wav" | "aac") {
        fmt_ext.as_str()
    } else {
        "mp3"
    };
    let raw_name = if track.artist.trim().is_empty()
        || track.artist == "Неизвестный исполнитель"
    {
        track.title.clone()
    } else {
        format!("{} - {}", track.artist.trim(), track.title.trim())
    };
    let safe_stem = sanitize_windows_filename(&raw_name);
    let clean_stem = if safe_stem.is_empty() {
        "track".to_string()
    } else {
        safe_stem
    };
    music_dir.join(format!("{clean_stem}.{safe_ext}"))
}
