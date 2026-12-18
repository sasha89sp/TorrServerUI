use serde::{Deserialize, Serialize};

use crate::{classify_downloads_category, parse_quality_tags, DownloadsSearchCategory, QualityTag};

/// Single file entry inside a torrent (`only_files` selection & per-episode watched tracking).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DownloadFileEntry {
    pub index: usize,
    pub path: String,
    pub size_bytes: u64,
    pub selected: bool,
    pub watched: bool,
}

impl Default for DownloadFileEntry {
    fn default() -> Self {
        Self {
            index: 0,
            path: String::new(),
            size_bytes: 0,
            selected: true,
            watched: false,
        }
    }
}

/// Post-completion action configured in Downloads Engine Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DownloadsOnCompleteAction {
    #[default]
    Nothing,
    StopSeeding,
    SleepPc,
}

impl DownloadsOnCompleteAction {
    pub fn as_index(self) -> i32 {
        match self {
            Self::Nothing => 0,
            Self::StopSeeding => 1,
            Self::SleepPc => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::StopSeeding,
            2 => Self::SleepPc,
            _ => Self::Nothing,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Nothing => "Ничего не делать",
            Self::StopSeeding => "Остановить сидирование",
            Self::SleepPc => "Перевести ПК в сон",
        }
    }
}

/// Fixed queue priority rule for active streaming & downloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum QueuePriorityRule {
    #[default]
    PlayerActiveSeed,
}

impl QueuePriorityRule {
    pub fn label(self) -> &'static str {
        match self {
            Self::PlayerActiveSeed => "Плеер > Активные > Сиды",
        }
    }
}

/// Returns `true` for executable or archive files that trigger a Quarantine warning before launch.
pub fn is_quarantine_filename(file_name: &str) -> bool {
    let lower = file_name.trim().to_ascii_lowercase();
    const EXTENSIONS: &[&str] = &[
        ".exe", ".msi", ".bat", ".cmd", ".ps1", ".apk", ".dmg", ".pkg", ".zip", ".rar", ".7z",
        ".tar", ".gz", ".iso", ".appimage", ".deb", ".rpm",
    ];
    EXTENSIONS.iter().any(|ext| lower.ends_with(ext))
}

/// Returns `true` when the download can safely start streaming in a player or over LAN.
pub fn is_ready_to_stream(
    is_on_disk: bool,
    sequential: bool,
    progress_pct: f32,
    downloaded_bytes: u64,
) -> bool {
    if is_on_disk {
        return true;
    }
    sequential && (progress_pct >= 5.0 || downloaded_bytes >= 32 * 1024 * 1024)
}

/// Matches unified search quality chips (`0 = Все`, `1 = 4K`, `2 = 1080p`, `3 = HDR`).
pub fn matches_search_quality_filter(
    tags: &[QualityTag],
    title: &str,
    quality_idx: i32,
) -> bool {
    let effective = if tags.is_empty() {
        parse_quality_tags(title)
    } else {
        tags.to_vec()
    };
    let lower = title.to_ascii_lowercase();
    match quality_idx {
        1 => effective.contains(&QualityTag::Uhd4K) || lower.contains("2160p") || lower.contains("4k"),
        2 => effective.contains(&QualityTag::FullHd1080p) || lower.contains("1080p"),
        3 => {
            effective.contains(&QualityTag::Hdr)
                || effective.contains(&QualityTag::DolbyVision)
                || lower.contains("hdr")
        }
        _ => true,
    }
}

/// Maps download content into readable subfolder names when `category_folders` is enabled.
pub fn infer_download_category_folder(title_or_file: &str) -> &'static str {
    match classify_downloads_category(title_or_file) {
        DownloadsSearchCategory::Software => "Программы",
        DownloadsSearchCategory::Games => "Игры",
        DownloadsSearchCategory::Movies => "Фильмы",
        DownloadsSearchCategory::Series => "Сериалы",
        DownloadsSearchCategory::Music => "Музыка",
        DownloadsSearchCategory::Books => "Книги",
        DownloadsSearchCategory::All => "Разное",
    }
}

pub fn parse_files_json(raw: &str) -> Vec<DownloadFileEntry> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    serde_json::from_str(trimmed).unwrap_or_default()
}

pub fn format_files_json(files: &[DownloadFileEntry]) -> String {
    if files.is_empty() {
        return String::new();
    }
    serde_json::to_string(files).unwrap_or_default()
}

/// Returns comma-separated 1-based indices for `aria2c --select-file`.
pub fn selected_one_based_indices_csv(files: &[DownloadFileEntry]) -> Option<String> {
    let list: Vec<String> = files
        .iter()
        .filter(|f| f.selected)
        .map(|f| (f.index + 1).to_string())
        .collect();
    if list.is_empty() {
        None
    } else {
        Some(list.join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarantine_detects_executables_and_archives() {
        assert!(is_quarantine_filename("Setup_v1.2.exe"));
        assert!(is_quarantine_filename("Build.7z"));
        assert!(is_quarantine_filename("App.apk"));
        assert!(!is_quarantine_filename("Movie.2024.2160p.mkv"));
    }

    #[test]
    fn ready_to_stream_requires_sequential_or_completion() {
        assert!(is_ready_to_stream(true, false, 100.0, 0));
        assert!(!is_ready_to_stream(false, false, 40.0, 512 * 1024 * 1024));
        assert!(!is_ready_to_stream(false, true, 3.0, 10 * 1024 * 1024));
        assert!(is_ready_to_stream(false, true, 5.5, 10 * 1024 * 1024));
        assert!(is_ready_to_stream(false, true, 1.0, 36 * 1024 * 1024));
    }
}
