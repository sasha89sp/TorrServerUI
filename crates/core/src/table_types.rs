use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TableColumnId {
    Title,
    Release,
    Tracker,
    Playlist,
    Library,
    Watched,
    Rec,
    Kp,
    Imdb,
    Quality,
    Speed,
    Size,
    Ram,
    Seeds,
    Peers,
    Progress,
    Date,
    Infohash,
    Note,
    Actions,
}

impl TableColumnId {
    pub const ALL: [TableColumnId; 20] = [
        Self::Title,
        Self::Release,
        Self::Tracker,
        Self::Playlist,
        Self::Library,
        Self::Watched,
        Self::Rec,
        Self::Kp,
        Self::Imdb,
        Self::Quality,
        Self::Speed,
        Self::Size,
        Self::Ram,
        Self::Seeds,
        Self::Peers,
        Self::Progress,
        Self::Date,
        Self::Infohash,
        Self::Note,
        Self::Actions,
    ];

    pub fn id_str(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Release => "release",
            Self::Tracker => "tracker",
            Self::Playlist => "playlist",
            Self::Library => "library",
            Self::Watched => "watched",
            Self::Rec => "rec",
            Self::Kp => "kp",
            Self::Imdb => "imdb",
            Self::Quality => "quality",
            Self::Speed => "speed",
            Self::Size => "size",
            Self::Ram => "ram",
            Self::Seeds => "seeds",
            Self::Peers => "peers",
            Self::Progress => "progress",
            Self::Date => "date",
            Self::Infohash => "infohash",
            Self::Note => "note",
            Self::Actions => "actions",
        }
    }

    pub fn from_id_str(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.id_str() == s)
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Title => "Название",
            Self::Release => "Релиз / Студия",
            Self::Tracker => "Трекер",
            Self::Playlist => "Плейлист",
            Self::Library => "Библ.",
            Self::Watched => "Просмотр",
            Self::Rec => "Реком.",
            Self::Kp => "КП",
            Self::Imdb => "IMDb",
            Self::Quality => "Качество",
            Self::Speed => "↓ / ↑",
            Self::Size => "Размер",
            Self::Ram => "RAM",
            Self::Seeds => "Сиды",
            Self::Peers => "Личи / Пиры",
            Self::Progress => "%",
            Self::Date => "Дата",
            Self::Infohash => "Infohash",
            Self::Note => "Заметка",
            Self::Actions => "Действия",
        }
    }

    pub fn min_width(self) -> i32 {
        match self {
            Self::Title => 220,
            Self::Release => 110,
            Self::Tracker => 72,
            Self::Playlist => 78,
            Self::Library => 52,
            Self::Watched => 64,
            Self::Rec => 76,
            Self::Kp | Self::Imdb => 48,
            Self::Quality => 84,
            Self::Speed => 86,
            Self::Size => 72,
            Self::Ram => 60,
            Self::Seeds => 56,
            Self::Peers => 74,
            Self::Progress => 46,
            Self::Date => 76,
            Self::Infohash => 74,
            Self::Note => 96,
            Self::Actions => 140,
        }
    }

    pub fn default_width(self) -> i32 {
        match self {
            Self::Title => 340,
            Self::Release => 165,
            Self::Tracker => 88,
            Self::Playlist => 104,
            Self::Library => 58,
            Self::Watched => 72,
            Self::Rec => 96,
            Self::Kp | Self::Imdb => 54,
            Self::Quality => 112,
            Self::Speed => 108,
            Self::Size => 86,
            Self::Ram => 72,
            Self::Seeds => 64,
            Self::Peers => 86,
            Self::Progress => 54,
            Self::Date => 90,
            Self::Infohash => 88,
            Self::Note => 145,
            Self::Actions => 204,
        }
    }

    pub fn is_pinned(self) -> bool {
        matches!(self, Self::Title)
    }

    pub fn right_align(self) -> bool {
        matches!(
            self,
            Self::Kp
                | Self::Imdb
                | Self::Speed
                | Self::Size
                | Self::Ram
                | Self::Seeds
                | Self::Peers
                | Self::Progress
                | Self::Date
        )
    }

    pub fn default_visible_basic(self) -> bool {
        matches!(
            self,
            Self::Title
                | Self::Release
                | Self::Tracker
                | Self::Library
                | Self::Watched
                | Self::Kp
                | Self::Imdb
                | Self::Quality
                | Self::Size
                | Self::Seeds
                | Self::Peers
                | Self::Date
                | Self::Actions
        )
    }

    pub fn default_visible_minimal(self) -> bool {
        matches!(
            self,
            Self::Title | Self::Quality | Self::Size | Self::Seeds | Self::Kp | Self::Actions
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TableActionId {
    Play,
    Tv,
    Download,
    Favorite,
    More,
    Versions,
    Share,
    Watched,
    M3u,
    Delete,
}

impl TableActionId {
    pub const ALL: [TableActionId; 10] = [
        Self::Play,
        Self::Tv,
        Self::Download,
        Self::Favorite,
        Self::More,
        Self::Versions,
        Self::Share,
        Self::Watched,
        Self::M3u,
        Self::Delete,
    ];

    pub fn id_str(self) -> &'static str {
        match self {
            Self::Play => "play",
            Self::Tv => "tv",
            Self::Download => "download",
            Self::Favorite => "favorite",
            Self::More => "more",
            Self::Versions => "versions",
            Self::Share => "share",
            Self::Watched => "watched",
            Self::M3u => "m3u",
            Self::Delete => "delete",
        }
    }

    pub fn from_id_str(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.id_str() == s)
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Play => "▶ Смотреть",
            Self::Tv => "ТВ",
            Self::Download => "↓ Скачать",
            Self::Favorite => "☆ Избранное",
            Self::More => "⋮ Меню действий",
            Self::Versions => "Все ▾",
            Self::Share => "↗ Поделиться",
            Self::Watched => "Отметка «Просмотрено»",
            Self::M3u => "m3u",
            Self::Delete => "Удалить",
        }
    }

    pub fn default_visible(self) -> bool {
        matches!(
            self,
            Self::Play | Self::Tv | Self::Download | Self::Favorite | Self::More
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TableWidthMode {
    #[default]
    Auto,
    Full,
}

impl TableWidthMode {
    pub fn as_i32(self) -> i32 {
        match self {
            Self::Auto => 0,
            Self::Full => 1,
        }
    }

    pub fn from_i32(v: i32) -> Self {
        if v == 1 {
            Self::Full
        } else {
            Self::Auto
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TableDensity {
    Compact,
    #[default]
    Normal,
    Spacious,
}

impl TableDensity {
    pub fn as_i32(self) -> i32 {
        match self {
            Self::Compact => 0,
            Self::Normal => 1,
            Self::Spacious => 2,
        }
    }

    pub fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::Compact,
            2 => Self::Spacious,
            _ => Self::Normal,
        }
    }

    pub fn row_height(self) -> i32 {
        match self {
            Self::Compact => 30,
            Self::Normal => 38,
            Self::Spacious => 46,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TablePreset {
    Minimal,
    #[default]
    Basic,
    Extended,
}

impl TablePreset {
    pub fn as_i32(self) -> i32 {
        match self {
            Self::Minimal => 0,
            Self::Basic => 1,
            Self::Extended => 2,
        }
    }

    pub fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::Minimal,
            2 => Self::Extended,
            _ => Self::Basic,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TableColumnState {
    pub id: TableColumnId,
    pub visible: bool,
    pub width_px: i32,
}

impl Default for TableColumnState {
    fn default() -> Self {
        Self {
            id: TableColumnId::Title,
            visible: true,
            width_px: TableColumnId::Title.default_width(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TableActionState {
    pub id: TableActionId,
    pub visible: bool,
}

impl Default for TableActionState {
    fn default() -> Self {
        Self {
            id: TableActionId::Play,
            visible: true,
        }
    }
}
