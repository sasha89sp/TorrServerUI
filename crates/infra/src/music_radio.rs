use image::imageops::FilterType;
use reqwest::Client;
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use torrserver_core::{
    audio_extension, is_acceptable_audio_file, is_lossless_audio_filename, parse_track_metadata,
    percent_encode_basic, MusicQualityPref, MusicTrack, TorrentFile,
};

use crate::downloads::sanitize_fs_segment;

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
            .user_agent("AsrX/1.4")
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

/// Keyless Apple iTunes artwork lookup for a track (returns 600x600 artwork URL if found).
pub async fn fetch_itunes_track_cover(artist: &str, title: &str) -> Option<String> {
    let a = artist.trim();
    let t = title.trim();
    if t.is_empty() {
        return None;
    }
    let term = if a.is_empty() || a == "Неизвестный исполнитель" {
        t.to_string()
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
    let hash_low = torrent_hash.trim().to_ascii_lowercase();
    let mut tracks: Vec<MusicTrack> = files
        .iter()
        .filter(|f| is_acceptable_audio_file(&f.path, f.size_bytes, pref, tv_mode))
        .map(|f| {
            let (artist, title, tags) = parse_track_metadata(&f.path, torrent_title);
            let genre = tags
                .iter()
                .find(|t| !t.starts_with("artist:"))
                .cloned()
                .unwrap_or_else(|| "Микс".to_string());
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
            }
        })
        .collect();

    tracks.sort_by(|a, b| {
        let a_lossless = is_lossless_audio_filename(&a.file_name);
        let b_lossless = is_lossless_audio_filename(&b.file_name);
        match pref {
            MusicQualityPref::FlacPreferred if !tv_mode => b_lossless.cmp(&a_lossless),
            _ => a_lossless.cmp(&b_lossless),
        }
    });
    tracks
}

/// Streams a single audio file from local MatriX HTTP to disk with instant cancellation support.
pub async fn download_audio_to_file<F>(
    url: &str,
    dest: &Path,
    is_cancelled: F,
) -> Result<u64, String>
where
    F: Fn() -> bool,
{
    if let Some(parent) = dest.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = dest.with_extension("part");
    let mut resp = music_local_http()
        .get(url)
        .timeout(Duration::from_secs(75))
        .send()
        .await
        .map_err(|e| format!("Ошибка загрузки трека из MatriX: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("MatriX вернул HTTP {}", resp.status()));
    }

    let mut file = tokio::fs::File::create(&tmp)
        .await
        .map_err(|e| format!("Не удалось создать временный аудиофайл: {e}"))?;
    let mut written = 0u64;
    const MAX_TRACK_BYTES: u64 = 110 * 1024 * 1024;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Обрыв потока трека: {e}"))?
    {
        if is_cancelled() {
            drop(file);
            let _ = fs::remove_file(&tmp);
            return Err("cancelled".to_string());
        }
        written = written.saturating_add(chunk.len() as u64);
        if written > MAX_TRACK_BYTES {
            drop(file);
            let _ = fs::remove_file(&tmp);
            return Err("Аудиофайл слишком большой".to_string());
        }
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Ошибка записи трека на диск: {e}"))?;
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

/// Builds a clean, portable filename (`Artist - Title.ext`) for permanently saving a track.
pub fn resolve_music_save_path(music_dir: &Path, track: &MusicTrack) -> PathBuf {
    let ext = audio_extension(&track.file_name);
    let safe_ext = if ext.is_empty() { "mp3" } else { ext.as_str() };
    let raw_name = if track.artist.trim().is_empty()
        || track.artist == "Неизвестный исполнитель"
    {
        track.title.clone()
    } else {
        format!("{} - {}", track.artist.trim(), track.title.trim())
    };
    let safe_stem = sanitize_fs_segment(&raw_name);
    music_dir.join(format!("{safe_stem}.{safe_ext}"))
}
