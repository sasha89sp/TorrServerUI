//! Master catalog Groups C (Audio & Music: 18) and D (Torrent Trackers, Offline & P2P: 36).

use crate::table_catalog_general_video::col;
use crate::table_catalog_types::{
    ColumnDataType as Dt, ColumnGroup as G, ColumnPin as P, ColumnSpec, HeatmapRule as H,
    SummaryOp as S,
};

/// Group C: Аудио, музыка и «Моя волна» (18 columns: #48..#65)
pub const AUDIO_COLUMNS: &[ColumnSpec] = &[
    col(48, "artist", G::Audio, "Исполнитель", Dt::Text, 148, 96, 2, true, true, true, true, H::None, S::None, P::None, false, false),
    col(49, "album", G::Audio, "Альбом", Dt::Text, 148, 96, 3, true, true, true, true, H::None, S::None, P::None, false, false),
    col(50, "track_no", G::Audio, "№ трека / Диск", Dt::Text, 78, 60, 4, true, false, false, false, H::None, S::None, P::None, true, true),
    col(51, "audio_codec", G::Audio, "Аудиоформат", Dt::Badge, 92, 68, 2, true, true, true, false, H::AudioFlacTeal, S::None, P::None, false, true),
    col(52, "audio_bitrate", G::Audio, "Битрейт аудио", Dt::Integer, 88, 68, 3, true, true, false, false, H::None, S::Avg, P::None, true, true),
    col(53, "sample_rate", G::Audio, "Частота / Бит", Dt::Text, 108, 82, 4, true, true, true, false, H::AudioFlacTeal, S::None, P::None, true, true),
    col(54, "audio_source", G::Audio, "Источник аудио", Dt::Badge, 126, 86, 3, true, true, true, false, H::None, S::None, P::None, false, false),
    col(55, "replay_gain", G::Audio, "ReplayGain", Dt::Float, 82, 64, 4, true, false, false, false, H::None, S::Avg, P::None, true, true),
    col(56, "bpm", G::Audio, "BPM", Dt::Integer, 56, 46, 4, true, true, true, false, H::None, S::Avg, P::None, true, true),
    col(57, "music_key", G::Audio, "Тональность", Dt::Badge, 78, 60, 4, true, true, true, false, H::None, S::None, P::None, false, true),
    col(58, "mood", G::Audio, "Настроение / Волна", Dt::Badge, 120, 84, 4, true, true, true, false, H::None, S::None, P::None, false, false),
    col(59, "reaction", G::Audio, "Реакция", Dt::Badge, 74, 56, 3, true, true, true, true, H::None, S::None, P::None, false, false),
    col(60, "play_count", G::Audio, "Прослушиваний", Dt::Integer, 92, 68, 4, true, false, false, false, H::None, S::Sum, P::None, true, true),
    col(61, "last_played", G::Audio, "Последнее просл.", Dt::Date, 108, 78, 4, true, true, false, false, H::None, S::Max, P::None, true, true),
    col(62, "audio_cache", G::Audio, "Офлайн-кэш", Dt::Status, 126, 88, 3, true, true, true, false, H::None, S::None, P::None, false, false),
    col(63, "has_lyrics", G::Audio, "Текст песни", Dt::BoolIcon, 76, 56, 4, true, true, true, false, H::None, S::CountTrue, P::None, false, false),
    col(64, "queue_pos", G::Audio, "Позиция в очереди", Dt::Integer, 86, 62, 4, true, false, false, true, H::None, S::None, P::None, true, true),
    col(65, "curator", G::Audio, "Автор / Куратор", Dt::Text, 124, 86, 4, true, true, true, false, H::None, S::None, P::None, false, false),
];

/// Group D: Торрент-трекеры, офлайн и P2P (36 columns: #66..#101)
pub const TORRENT_P2P_COLUMNS: &[ColumnSpec] = &[
    col(66, "tracker", G::TorrentP2p, "Трекер", Dt::Badge, 92, 70, 2, true, true, true, false, H::None, S::None, P::None, false, false),
    col(67, "tracker_cat", G::TorrentP2p, "Раздел трекера", Dt::Text, 128, 86, 4, true, true, true, false, H::None, S::None, P::None, false, false),
    col(68, "uploader", G::TorrentP2p, "Автор / Релизёр", Dt::Text, 124, 86, 4, true, true, true, false, H::None, S::None, P::None, false, false),
    col(69, "seeds", G::TorrentP2p, "Сиды", Dt::Integer, 64, 52, 1, true, true, false, false, H::SeedsAmber, S::Max, P::None, true, true),
    col(70, "leechers", G::TorrentP2p, "Личи", Dt::Integer, 58, 48, 3, true, true, false, false, H::None, S::Sum, P::None, true, true),
    col(71, "peers", G::TorrentP2p, "Пиры", Dt::Text, 82, 62, 2, true, false, false, false, H::None, S::Sum, P::None, true, true),
    col(72, "p2p_active_peers", G::TorrentP2p, "Активные пиры P2P", Dt::Integer, 98, 72, 4, true, false, false, false, H::None, S::Sum, P::None, true, true),
    col(73, "completed_count", G::TorrentP2p, "Скачали", Dt::Integer, 72, 56, 4, true, false, false, false, H::None, S::Sum, P::None, true, true),
    col(74, "availability", G::TorrentP2p, "Доступность", Dt::Percent, 88, 66, 4, true, false, false, false, H::ProgressCyan, S::Avg, P::None, true, true),
    col(75, "speed_dl", G::TorrentP2p, "Скорость ↓", Dt::SparklineSpeed, 108, 78, 2, true, false, false, false, H::SpeedGreen, S::Sum, P::None, true, true),
    col(76, "speed_ul", G::TorrentP2p, "Скорость ↑", Dt::SparklineSpeed, 108, 78, 3, true, false, false, false, H::SpeedGreen, S::Sum, P::None, true, true),
    col(77, "size", G::TorrentP2p, "Размер", Dt::Bytes, 88, 70, 1, true, true, false, false, H::SizeViolet8Gb, S::Sum, P::None, true, true),
    col(78, "downloaded_bytes", G::TorrentP2p, "Скачано", Dt::Bytes, 88, 70, 3, true, false, false, false, H::None, S::Sum, P::None, true, true),
    col(79, "dl_of_size", G::TorrentP2p, "Скачано / Размер", Dt::Text, 134, 104, 3, true, false, false, false, H::None, S::None, P::None, true, true),
    col(80, "uploaded_total", G::TorrentP2p, "Отдано всего", Dt::Bytes, 94, 72, 4, true, false, false, false, H::None, S::Sum, P::None, true, true),
    col(81, "uploaded_session", G::TorrentP2p, "Отдано за сессию", Dt::Bytes, 104, 76, 4, true, false, false, false, H::None, S::Sum, P::None, true, true),
    col(82, "remaining_bytes", G::TorrentP2p, "Осталось", Dt::Bytes, 86, 68, 3, true, false, false, false, H::None, S::Sum, P::None, true, true),
    col(83, "progress", G::TorrentP2p, "Прогресс %", Dt::ProgressBar, 92, 66, 2, true, false, false, false, H::ProgressCyan, S::Avg, P::None, true, true),
    col(84, "eta", G::TorrentP2p, "ETA", Dt::Duration, 72, 56, 3, true, false, false, false, H::None, S::Max, P::None, true, true),
    col(85, "ratio", G::TorrentP2p, "Ratio", Dt::Ratio, 72, 56, 3, true, false, false, false, H::RatioHealth, S::Ratio, P::None, true, true),
    col(86, "engine", G::TorrentP2p, "Движок", Dt::Badge, 96, 72, 3, true, true, true, false, H::None, S::None, P::None, false, false),
    col(87, "ram", G::TorrentP2p, "RAM", Dt::Bytes, 74, 58, 3, true, false, false, false, H::None, S::Sum, P::None, true, true),
    col(88, "priority", G::TorrentP2p, "Приоритет", Dt::Badge, 92, 70, 3, true, true, true, true, H::None, S::None, P::None, false, false),
    col(89, "hash_status", G::TorrentP2p, "Статус хэша", Dt::Status, 102, 76, 4, true, true, true, false, H::ErrorDanger, S::None, P::None, false, false),
    col(90, "seed_limit", G::TorrentP2p, "Лимит сидирования", Dt::Text, 114, 82, 4, true, false, false, true, H::None, S::None, P::None, true, true),
    col(91, "activity_time", G::TorrentP2p, "Активность", Dt::Duration, 88, 66, 4, true, false, false, false, H::None, S::Sum, P::None, true, true),
    col(92, "published_at", G::TorrentP2p, "Дата публикации", Dt::Date, 106, 78, 4, true, true, false, false, H::None, S::Max, P::None, true, true),
    col(93, "added_at", G::TorrentP2p, "Дата добавления", Dt::Date, 106, 78, 4, true, true, false, false, H::None, S::Max, P::None, true, true),
    col(94, "updated_at", G::TorrentP2p, "Дата обновления", Dt::Date, 106, 78, 4, true, true, false, false, H::None, S::Max, P::None, true, true),
    col(95, "finished_at", G::TorrentP2p, "Дата завершения", Dt::Date, 106, 78, 4, true, true, false, false, H::None, S::Max, P::None, true, true),
    col(96, "announce_status", G::TorrentP2p, "Announce / Трекеры", Dt::Text, 126, 86, 4, true, true, false, false, H::None, S::None, P::None, false, true),
    col(97, "privacy_mode", G::TorrentP2p, "Private / DHT / PEX", Dt::Badge, 112, 82, 4, true, true, true, false, H::None, S::None, P::None, false, true),
    col(98, "lan_url", G::TorrentP2p, "LAN-ссылка", Dt::Path, 150, 96, 4, false, false, false, false, H::None, S::None, P::None, false, true),
    col(99, "infohash", G::TorrentP2p, "Infohash", Dt::Hash, 96, 72, 4, true, true, false, false, H::None, S::None, P::None, false, true),
    col(100, "magnet_url", G::TorrentP2p, "Magnet / Тема", Dt::Path, 160, 96, 4, false, true, false, false, H::None, S::None, P::None, false, true),
    col(101, "disk_path", G::TorrentP2p, "Путь на диске", Dt::Path, 185, 110, 4, true, true, false, false, H::None, S::None, P::None, false, true),
];
