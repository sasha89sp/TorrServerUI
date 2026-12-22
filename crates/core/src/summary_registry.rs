//! Registry for the 26 configurable summary metrics rendered in Zone 4 (`HeaderStatusBar`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummaryMetricId {
    Records,
    Volume,
    MaxSeeds,
    SpeedDlUl,
    Selected,
    TotalDuration,
    TypeBreakdown,
    DownloadedRemaining,
    RemainingVsFreeDisk,
    AvgProgress,
    UploadedTotal,
    TotalRatio,
    TotalLeechers,
    TotalPeers,
    AvgSeeds,
    RamCacheSum,
    ActiveTasks,
    Errors,
    WatchedPlayed,
    InLibrary,
    AvgRatings,
    AvgBitrateCodecs,
    TotalLaunches,
    FreeDisk,
    EcoMode,
    ActiveEngineProxy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SummaryMetricSpec {
    pub index: u8,
    pub id: SummaryMetricId,
    pub key: &'static str,
    pub label: &'static str,
    pub default_enabled: bool,
}

pub const SUMMARY_METRICS: &[SummaryMetricSpec] = &[
    SummaryMetricSpec { index: 1, id: SummaryMetricId::Records, key: "records", label: "Записей", default_enabled: true },
    SummaryMetricSpec { index: 2, id: SummaryMetricId::Volume, key: "volume", label: "Объём", default_enabled: true },
    SummaryMetricSpec { index: 3, id: SummaryMetricId::MaxSeeds, key: "max_seeds", label: "Макс. сидов", default_enabled: true },
    SummaryMetricSpec { index: 4, id: SummaryMetricId::SpeedDlUl, key: "speed_dl_ul", label: "Скорость ↓/↑", default_enabled: true },
    SummaryMetricSpec { index: 5, id: SummaryMetricId::Selected, key: "selected", label: "Выбрано", default_enabled: true },
    SummaryMetricSpec { index: 6, id: SummaryMetricId::TotalDuration, key: "total_duration", label: "Общая длительность", default_enabled: false },
    SummaryMetricSpec { index: 7, id: SummaryMetricId::TypeBreakdown, key: "type_breakdown", label: "Разбивка по типам", default_enabled: false },
    SummaryMetricSpec { index: 8, id: SummaryMetricId::DownloadedRemaining, key: "downloaded_remaining", label: "Скачано / Осталось", default_enabled: false },
    SummaryMetricSpec { index: 9, id: SummaryMetricId::RemainingVsFreeDisk, key: "remaining_vs_disk", label: "Осталось vs свободно", default_enabled: true },
    SummaryMetricSpec { index: 10, id: SummaryMetricId::AvgProgress, key: "avg_progress", label: "Средний прогресс %", default_enabled: false },
    SummaryMetricSpec { index: 11, id: SummaryMetricId::UploadedTotal, key: "uploaded_total", label: "Отдано всего", default_enabled: false },
    SummaryMetricSpec { index: 12, id: SummaryMetricId::TotalRatio, key: "total_ratio", label: "Общее Ratio", default_enabled: false },
    SummaryMetricSpec { index: 13, id: SummaryMetricId::TotalLeechers, key: "total_leechers", label: "Всего личей", default_enabled: false },
    SummaryMetricSpec { index: 14, id: SummaryMetricId::TotalPeers, key: "total_peers", label: "Всего пиров", default_enabled: false },
    SummaryMetricSpec { index: 15, id: SummaryMetricId::AvgSeeds, key: "avg_seeds", label: "Средние сиды", default_enabled: false },
    SummaryMetricSpec { index: 16, id: SummaryMetricId::RamCacheSum, key: "ram_cache_sum", label: "Сумма кэша RAM", default_enabled: true },
    SummaryMetricSpec { index: 17, id: SummaryMetricId::ActiveTasks, key: "active_tasks", label: "Активные задачи", default_enabled: false },
    SummaryMetricSpec { index: 18, id: SummaryMetricId::Errors, key: "errors", label: "Ошибки", default_enabled: true },
    SummaryMetricSpec { index: 19, id: SummaryMetricId::WatchedPlayed, key: "watched_played", label: "Просмотрено / Прослушано", default_enabled: false },
    SummaryMetricSpec { index: 20, id: SummaryMetricId::InLibrary, key: "in_library", label: "В библиотеке", default_enabled: false },
    SummaryMetricSpec { index: 21, id: SummaryMetricId::AvgRatings, key: "avg_ratings", label: "Средний КП / IMDb", default_enabled: false },
    SummaryMetricSpec { index: 22, id: SummaryMetricId::AvgBitrateCodecs, key: "avg_bitrate_codecs", label: "Средний битрейт и FLAC/MP3", default_enabled: false },
    SummaryMetricSpec { index: 23, id: SummaryMetricId::TotalLaunches, key: "total_launches", label: "Всего запусков", default_enabled: false },
    SummaryMetricSpec { index: 24, id: SummaryMetricId::FreeDisk, key: "free_disk", label: "Свободно на диске", default_enabled: true },
    SummaryMetricSpec { index: 25, id: SummaryMetricId::EcoMode, key: "eco_mode", label: "Режим Эко", default_enabled: false },
    SummaryMetricSpec { index: 26, id: SummaryMetricId::ActiveEngineProxy, key: "active_engine_proxy", label: "Активный движок / прокси", default_enabled: false },
];

pub fn summary_metric_by_key(key: &str) -> Option<&'static SummaryMetricSpec> {
    SUMMARY_METRICS.iter().find(|m| m.key == key)
}

pub fn default_enabled_summary_keys() -> Vec<String> {
    SUMMARY_METRICS
        .iter()
        .filter(|m| m.default_enabled)
        .map(|m| m.key.to_string())
        .collect()
}

#[derive(Debug, Clone, Default)]
pub struct SummaryComputeInput {
    pub record_count: usize,
    pub total_bytes: u64,
    pub max_seeds: u32,
    pub speed_dl_bps: u64,
    pub speed_ul_bps: u64,
    pub selected_count: usize,
    pub selected_bytes: u64,
    pub total_duration_secs: u64,
    pub type_breakdown_text: String,
    pub downloaded_bytes: u64,
    pub remaining_bytes: u64,
    pub free_disk_bytes: u64,
    pub avg_progress_pct: f32,
    pub uploaded_total_bytes: u64,
    pub total_leechers: u64,
    pub total_peers: u64,
    pub avg_seeds: f32,
    pub ram_cache_bytes: u64,
    pub active_tasks: usize,
    pub error_count: usize,
    pub watched_count: usize,
    pub watched_bytes: u64,
    pub in_library_count: usize,
    pub avg_kp: f32,
    pub avg_imdb: f32,
    pub avg_bitrate_kbps: u32,
    pub flac_count: usize,
    pub mp3_count: usize,
    pub total_launches: u64,
    pub eco_mode_active: bool,
    pub engine_proxy_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryDisplayChip {
    pub key: String,
    pub label: String,
    pub value: String,
    /// 0=neutral, 1=ok, 2=running, 3=warn, 4=skip, 5=error
    pub semantic: i32,
}

pub fn compute_summary_chips(
    input: &SummaryComputeInput,
    enabled_keys: &[String],
) -> Vec<SummaryDisplayChip> {
    let mut out = Vec::new();
    for spec in SUMMARY_METRICS {
        if !enabled_keys.iter().any(|k| k == spec.key) {
            continue;
        }
        let (value, semantic) = match spec.id {
            SummaryMetricId::Records => (input.record_count.to_string(), 0),
            SummaryMetricId::Volume => (crate::torrents_logic::format_bytes(input.total_bytes), 0),
            SummaryMetricId::MaxSeeds => (input.max_seeds.to_string(), if input.max_seeds > 0 { 3 } else { 0 }),
            SummaryMetricId::SpeedDlUl => (
                format!(
                    "↓ {} / ↑ {}",
                    crate::torrents_logic::format_speed(input.speed_dl_bps),
                    crate::torrents_logic::format_speed(input.speed_ul_bps)
                ),
                if input.speed_dl_bps > 0 || input.speed_ul_bps > 0 { 1 } else { 0 },
            ),
            SummaryMetricId::Selected => {
                if input.selected_count == 0 {
                    continue;
                }
                (
                    format!("{} · {}", input.selected_count, crate::torrents_logic::format_bytes(input.selected_bytes)),
                    2,
                )
            }
            SummaryMetricId::TotalDuration => (format_hms_short(input.total_duration_secs), 0),
            SummaryMetricId::TypeBreakdown => (
                if input.type_breakdown_text.is_empty() { "—".into() } else { input.type_breakdown_text.clone() },
                0,
            ),
            SummaryMetricId::DownloadedRemaining => (
                format!(
                    "{} / {}",
                    crate::torrents_logic::format_bytes(input.downloaded_bytes),
                    crate::torrents_logic::format_bytes(input.remaining_bytes)
                ),
                0,
            ),
            SummaryMetricId::RemainingVsFreeDisk => {
                if input.remaining_bytes == 0 || input.free_disk_bytes == 0 {
                    continue;
                }
                let warn = input.remaining_bytes > input.free_disk_bytes;
                let text = format!(
                    "{} / {} {}",
                    crate::torrents_logic::format_bytes(input.remaining_bytes),
                    crate::torrents_logic::format_bytes(input.free_disk_bytes),
                    if warn { "⚠ Мало места!" } else { "ок" }
                );
                (text, if warn { 5 } else { 1 })
            }
            SummaryMetricId::AvgProgress => (format!("{:.0}%", input.avg_progress_pct), 2),
            SummaryMetricId::UploadedTotal => (crate::torrents_logic::format_bytes(input.uploaded_total_bytes), 0),
            SummaryMetricId::TotalRatio => {
                let r = if input.downloaded_bytes > 0 {
                    input.uploaded_total_bytes as f32 / input.downloaded_bytes as f32
                } else {
                    0.0
                };
                (format!("R {:.2}", r), if r >= 1.0 { 1 } else { 3 })
            }
            SummaryMetricId::TotalLeechers => (input.total_leechers.to_string(), 0),
            SummaryMetricId::TotalPeers => (input.total_peers.to_string(), 0),
            SummaryMetricId::AvgSeeds => (format!("{:.1}", input.avg_seeds), 0),
            SummaryMetricId::RamCacheSum => (crate::torrents_logic::format_bytes(input.ram_cache_bytes), 0),
            SummaryMetricId::ActiveTasks => (input.active_tasks.to_string(), if input.active_tasks > 0 { 2 } else { 0 }),
            SummaryMetricId::Errors => {
                if input.error_count == 0 {
                    continue;
                }
                (input.error_count.to_string(), 5)
            }
            SummaryMetricId::WatchedPlayed => (
                format!("{} · {}", input.watched_count, crate::torrents_logic::format_bytes(input.watched_bytes)),
                0,
            ),
            SummaryMetricId::InLibrary => (input.in_library_count.to_string(), 1),
            SummaryMetricId::AvgRatings => (format!("{:.1} / {:.1}", input.avg_kp, input.avg_imdb), 3),
            SummaryMetricId::AvgBitrateCodecs => (
                format!("{} kbps · FLAC:{} MP3:{}", input.avg_bitrate_kbps, input.flac_count, input.mp3_count),
                2,
            ),
            SummaryMetricId::TotalLaunches => (input.total_launches.to_string(), 0),
            SummaryMetricId::FreeDisk => (
                if input.free_disk_bytes > 0 {
                    crate::torrents_logic::format_bytes(input.free_disk_bytes)
                } else {
                    "—".into()
                },
                0,
            ),
            SummaryMetricId::EcoMode => (if input.eco_mode_active { "Вкл".into() } else { "Выкл".into() }, if input.eco_mode_active { 1 } else { 0 }),
            SummaryMetricId::ActiveEngineProxy => (
                if input.engine_proxy_label.is_empty() { "—".into() } else { input.engine_proxy_label.clone() },
                0,
            ),
        };
        out.push(SummaryDisplayChip {
            key: spec.key.to_string(),
            label: spec.label.to_string(),
            value,
            semantic,
        });
    }
    out
}

fn format_hms_short(total_secs: u64) -> String {
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    if h > 0 {
        format!("{h}ч {m:02}м")
    } else {
        format!("{m}м {:02}с", total_secs % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_registry_has_26_metrics_and_disk_warning() {
        assert_eq!(SUMMARY_METRICS.len(), 26);
        let inp = SummaryComputeInput {
            record_count: 10,
            remaining_bytes: 20_000_000_000,
            free_disk_bytes: 5_000_000_000,
            ..Default::default()
        };
        let chips = compute_summary_chips(&inp, &default_enabled_summary_keys());
        let warn = chips.iter().find(|c| c.key == "remaining_vs_disk").unwrap();
        assert_eq!(warn.semantic, 5);
        assert!(warn.value.contains("Мало места"));
    }
}
