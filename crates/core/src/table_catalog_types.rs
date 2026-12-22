//! Declarative types for the 138-column Argus UnifiedTable v2 master catalog.
//! All field metadata (`data_type`, `default_width`, `min_width`, `priority`, `sortable`,
//! `filterable`, `groupable`, `editable`, `heatmap_rule`, `summary_op`) lives here so
//! any view/modal/sort/filter/export reads from one single source of truth.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColumnGroup {
    General,
    Video,
    Audio,
    TorrentP2p,
    Action,
}

impl ColumnGroup {
    pub const ALL: [Self; 5] = [
        Self::General,
        Self::Video,
        Self::Audio,
        Self::TorrentP2p,
        Self::Action,
    ];

    pub fn as_index(self) -> i32 {
        match self {
            Self::General => 1,
            Self::Video => 2,
            Self::Audio => 3,
            Self::TorrentP2p => 4,
            Self::Action => 5,
        }
    }

    pub fn from_filter_index(idx: i32) -> Option<Self> {
        match idx {
            1 => Some(Self::General),
            2 => Some(Self::Video),
            3 => Some(Self::Audio),
            4 => Some(Self::TorrentP2p),
            5 => Some(Self::Action),
            _ => None,
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::General => "Общие",
            Self::Video => "Видео и кино",
            Self::Audio => "Аудио и музыка",
            Self::TorrentP2p => "Торренты и P2P",
            Self::Action => "Действия",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColumnDataType {
    Checkbox,
    Integer,
    Float,
    Text,
    Title,
    Badge,
    Status,
    Date,
    Duration,
    Bytes,
    Speed,
    Percent,
    Ratio,
    RatingStars,
    BoolIcon,
    ProgressBar,
    SparklineSpeed,
    Hash,
    Path,
    ActionBtn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ColumnPin {
    #[default]
    None,
    Left,
    Right,
}

impl ColumnPin {
    pub fn as_index(self) -> i32 {
        match self {
            Self::None => 0,
            Self::Left => 1,
            Self::Right => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Left,
            2 => Self::Right,
            _ => Self::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HeatmapRule {
    #[default]
    None,
    SeedsAmber,
    SizeViolet8Gb,
    RatingKpAmber,
    RatingImdbCyan,
    AudioFlacTeal,
    ProgressCyan,
    RatioHealth,
    ErrorDanger,
    SpeedGreen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SummaryOp {
    #[default]
    None,
    Count,
    Sum,
    Avg,
    Max,
    Min,
    Ratio,
    CountTrue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DateFormatKind {
    #[default]
    DdMmYy,
    DdMonYy,
    Relative,
}

impl DateFormatKind {
    pub fn as_index(self) -> i32 {
        match self {
            Self::DdMmYy => 0,
            Self::DdMonYy => 1,
            Self::Relative => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::DdMonYy,
            2 => Self::Relative,
            _ => Self::DdMmYy,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::DdMmYy => "dd.mm.yy",
            Self::DdMonYy => "dd_mon_yy",
            Self::Relative => "relative",
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::DdMmYy => "ДД.ММ.ГГ",
            Self::DdMonYy => "ДД мес ГГ",
            Self::Relative => "Относительно",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CheckboxShowMode {
    #[default]
    Hover,
    Selection,
    Always,
}

impl CheckboxShowMode {
    pub fn as_index(self) -> i32 {
        match self {
            Self::Hover => 0,
            Self::Selection => 1,
            Self::Always => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Selection,
            2 => Self::Always,
            _ => Self::Hover,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnSpec {
    pub index: u16,
    pub id: &'static str,
    pub group: ColumnGroup,
    pub label: &'static str,
    pub data_type: ColumnDataType,
    pub default_width: i32,
    pub min_width: i32,
    /// Auto-hide priority in `Auto` width mode: 1 = never hide, 4 = hide first.
    pub priority: u8,
    pub sortable: bool,
    pub filterable: bool,
    pub groupable: bool,
    pub editable: bool,
    pub heatmap_rule: HeatmapRule,
    pub summary_op: SummaryOp,
    pub pin_default: ColumnPin,
    pub right_align: bool,
    pub mono: bool,
    pub action_glyph: &'static str,
}

impl ColumnSpec {
    pub fn is_locked_left(&self) -> bool {
        self.id == "title"
    }

    pub fn is_action(&self) -> bool {
        self.group == ColumnGroup::Action
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortKey {
    pub col_id: String,
    pub desc: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColumnRuntimeState {
    pub id: String,
    pub visible: bool,
    pub width_px: i32,
    pub pin: ColumnPin,
}

impl Default for ColumnRuntimeState {
    fn default() -> Self {
        Self {
            id: "title".to_string(),
            visible: true,
            width_px: 320,
            pin: ColumnPin::Left,
        }
    }
}
