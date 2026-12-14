use std::fs;
use std::path::{Path, PathBuf};
use torrserver_core::{
    MusicTrack, OfflineDownloadRecord, StorageCategoryStats, StorageStatsProvider,
    StorageStatsRegistry, StorageUsageSummary,
};
use torrserver_platform::{free_disk_space_bytes, DataPaths};

use crate::downloads::directory_size_bytes;

pub struct VideosStorageProvider {
    pub downloads_dir: PathBuf,
    pub records: Vec<OfflineDownloadRecord>,
}

impl StorageStatsProvider for VideosStorageProvider {
    fn id(&self) -> &'static str {
        "videos"
    }

    fn collect(&self) -> StorageCategoryStats {
        let mut items = 0u64;
        let mut bytes = 0u64;
        let mut watched_bytes = 0u64;
        for r in &self.records {
            if !r.is_on_disk() {
                continue;
            }
            let p = Path::new(&r.save_path);
            if p.is_file() {
                let sz = fs::metadata(p).map(|m| m.len()).unwrap_or(r.size_bytes);
                bytes = bytes.saturating_add(sz);
                items += 1;
                if r.watched {
                    watched_bytes = watched_bytes.saturating_add(sz);
                }
            }
        }
        let description = if watched_bytes > 0 {
            format!(
                "Файлов: {items} • просмотрено {}",
                format_bytes_short(watched_bytes)
            )
        } else {
            format!("Файлов на диске: {items}")
        };
        StorageCategoryStats {
            id: self.id().to_string(),
            title: "Скачанные фильмы и сериалы".to_string(),
            description,
            bytes,
            item_count: items,
            can_clear: watched_bytes > 0,
            clear_label: if watched_bytes > 0 {
                "Удалить просмотренные".to_string()
            } else {
                String::new()
            },
            tone: 1,
        }
    }
}

pub struct MusicStorageProvider {
    pub music_dir: PathBuf,
    pub library: Vec<MusicTrack>,
}

impl StorageStatsProvider for MusicStorageProvider {
    fn id(&self) -> &'static str {
        "music"
    }

    fn collect(&self) -> StorageCategoryStats {
        let mut on_disk_count = 0u64;
        let mut tracked_bytes = 0u64;
        for t in &self.library {
            let p = Path::new(&t.saved_path);
            if !t.saved_path.is_empty() && p.is_file() {
                on_disk_count += 1;
                tracked_bytes = tracked_bytes
                    .saturating_add(fs::metadata(p).map(|m| m.len()).unwrap_or(t.file_size));
            }
        }
        let dir_bytes = directory_size_bytes(&self.music_dir);
        let bytes = dir_bytes.max(tracked_bytes);
        StorageCategoryStats {
            id: self.id().to_string(),
            title: "Сохранённая музыка («Мои треки»)".to_string(),
            description: format!("Сохранённых треков: {on_disk_count}"),
            bytes,
            item_count: on_disk_count,
            can_clear: bytes > 0,
            clear_label: if bytes > 0 {
                "Открыть папку".to_string()
            } else {
                String::new()
            },
            tone: 3,
        }
    }
}

pub struct CacheAndBackupsStorageProvider {
    pub paths: DataPaths,
    pub music_cache_dir: PathBuf,
}

impl StorageStatsProvider for CacheAndBackupsStorageProvider {
    fn id(&self) -> &'static str {
        "cache_and_backups"
    }

    fn collect(&self) -> StorageCategoryStats {
        let posters = directory_size_bytes(&self.paths.posters_dir);
        let ts_cache = directory_size_bytes(&self.paths.ts_cache_dir);
        let music_cache = directory_size_bytes(&self.music_cache_dir);
        let backups = directory_size_bytes(&self.paths.backups_dir);
        let total = posters
            .saturating_add(ts_cache)
            .saturating_add(music_cache)
            .saturating_add(backups);
        StorageCategoryStats {
            id: self.id().to_string(),
            title: "Временный кэш и бэкапы".to_string(),
            description: format!(
                "Постеры {} • Кэш аудио {} • MatriX {} • Бэкапы {}",
                format_bytes_short(posters),
                format_bytes_short(music_cache),
                format_bytes_short(ts_cache),
                format_bytes_short(backups),
            ),
            bytes: total,
            item_count: 0,
            can_clear: posters.saturating_add(music_cache) > 0,
            clear_label: "Очистить кэш".to_string(),
            tone: 0,
        }
    }
}

/// Computes the unified Storage & Cleanup summary via extensible `StorageStatsRegistry`.
pub fn compute_unified_storage_usage(
    paths: &DataPaths,
    downloads_dir: &Path,
    music_dir: &Path,
    music_cache_dir: &Path,
    records: &[OfflineDownloadRecord],
    music_library: &[MusicTrack],
) -> StorageUsageSummary {
    let mut registry = StorageStatsRegistry::new();
    registry.register(VideosStorageProvider {
        downloads_dir: downloads_dir.to_path_buf(),
        records: records.to_vec(),
    });
    registry.register(MusicStorageProvider {
        music_dir: music_dir.to_path_buf(),
        library: music_library.to_vec(),
    });
    registry.register(CacheAndBackupsStorageProvider {
        paths: paths.clone(),
        music_cache_dir: music_cache_dir.to_path_buf(),
    });

    let categories = registry.collect_all();
    let videos_bytes = categories
        .iter()
        .find(|c| c.id == "videos")
        .map(|c| c.bytes)
        .unwrap_or(0);
    let music_bytes = categories
        .iter()
        .find(|c| c.id == "music")
        .map(|c| c.bytes)
        .unwrap_or(0);
    let watched_downloads_bytes = records
        .iter()
        .filter(|r| r.is_on_disk() && r.watched)
        .map(|r| {
            fs::metadata(&r.save_path)
                .map(|m| m.len())
                .unwrap_or(r.size_bytes)
        })
        .sum();
    let posters_bytes = directory_size_bytes(&paths.posters_dir);
    let ts_cache_bytes = directory_size_bytes(&paths.ts_cache_dir);
    let music_cache_bytes = directory_size_bytes(music_cache_dir);
    let backups_bytes = directory_size_bytes(&paths.backups_dir);
    let free_disk_bytes = free_disk_space_bytes(downloads_dir);

    StorageUsageSummary {
        downloads_bytes: videos_bytes,
        watched_downloads_bytes,
        music_bytes,
        music_cache_bytes,
        posters_bytes,
        ts_cache_bytes,
        backups_bytes,
        free_disk_bytes,
        categories,
    }
}

/// Clears temporary music wave cache files (all files except currently playing ones if provided).
pub fn clear_music_temp_cache_all(music_cache_dir: &Path) -> u64 {
    let before = directory_size_bytes(music_cache_dir);
    if let Ok(entries) = fs::read_dir(music_cache_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                let _ = fs::remove_file(p);
            }
        }
    }
    let after = directory_size_bytes(music_cache_dir);
    before.saturating_sub(after)
}

fn format_bytes_short(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} ГБ", b / GB)
    } else if b >= MB {
        format!("{:.1} МБ", b / MB)
    } else if b >= KB {
        format!("{:.0} КБ", b / KB)
    } else {
        format!("{bytes} Б")
    }
}
