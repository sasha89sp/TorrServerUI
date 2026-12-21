use std::fs;
use std::path::Path;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

/// Streams a remote direct audio URL (e.g. YouTube Music / googlevideo.com) using optional proxy
/// and browser-compatible headers to avoid HTTP 403 denials.
pub async fn download_audio_to_file_proxied(
    url: &str,
    dest: &Path,
    proxy_url: Option<&str>,
) -> Result<u64, String> {
    if let Some(parent) = dest.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = dest.with_extension("part");
    let mut builder = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(60))
        .user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/134.0.0.0 Safari/537.36",
        );
    if let Some(p) = proxy_url.filter(|s| !s.trim().is_empty()) {
        if let Ok(pr) = reqwest::Proxy::all(p) {
            builder = builder.proxy(pr);
        }
    }
    let client = builder
        .build()
        .map_err(|e| format!("Не удалось создать HTTP-клиент для аудио: {e}"))?;
    let mut req = client.get(url);
    if url.contains("googlevideo.com") || url.contains("youtube.com") {
        req = req
            .header("Referer", "https://music.youtube.com/")
            .header("Origin", "https://music.youtube.com");
    }
    let mut resp = req
        .send()
        .await
        .map_err(|e| format!("Ошибка загрузки аудиопотока: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Аудиосервер вернул HTTP {}", resp.status()));
    }
    let mut file = tokio::fs::File::create(&tmp)
        .await
        .map_err(|e| format!("Не удалось создать временный аудиофайл: {e}"))?;
    let mut written = 0u64;
    const MAX_BYTES: u64 = 110 * 1024 * 1024;
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Обрыв аудиопотока: {e}"))?
    {
        written = written.saturating_add(chunk.len() as u64);
        if written > MAX_BYTES {
            drop(file);
            let _ = fs::remove_file(&tmp);
            return Err("Аудиофайл слишком большой".to_string());
        }
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Ошибка записи трека: {e}"))?;
    }
    file.flush()
        .await
        .map_err(|e| format!("Ошибка сброса буфера файла: {e}"))?;
    drop(file);
    if written < 10_000 {
        let _ = fs::remove_file(&tmp);
        return Err("Получен пустой или повреждённый аудиофайл".to_string());
    }
    let _ = fs::remove_file(dest);
    fs::rename(&tmp, dest).map_err(|e| format!("Не удалось сохранить аудиофайл: {e}"))?;
    Ok(written)
}

/// Returns true if a direct audio stream URL belongs to a global CDN that benefits from
/// proxied transport + browser headers (e.g. YouTube `googlevideo.com`, SoundCloud `sndcdn.com`).
pub fn is_proxied_cdn_stream(url: &str) -> bool {
    url.contains("googlevideo.com")
        || url.contains("youtube.com")
        || url.contains("sndcdn.com")
        || url.contains("soundcloud.com")
        || url.contains("audius.co")
        || url.contains("archive.org")
}

/// Downloads a global CDN stream using `proxy_url` first, falling back to direct connection
/// for non-IP-locked hosts if the proxy fails.
pub async fn download_audio_to_file_proxied_fallback(
    url: &str,
    dest: &Path,
    proxy_url: Option<&str>,
) -> Result<u64, String> {
    match download_audio_to_file_proxied(url, dest, proxy_url).await {
        Ok(n) => Ok(n),
        Err(err) => {
            if proxy_url.is_some() && !url.contains("googlevideo.com") {
                if let Ok(n) = download_audio_to_file_proxied(url, dest, None).await {
                    return Ok(n);
                }
            }
            Err(err)
        }
    }
}

