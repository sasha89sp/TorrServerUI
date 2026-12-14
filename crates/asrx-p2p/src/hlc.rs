use std::fmt;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{P2pError, P2pResult};

/// Lexicographically sortable Hybrid Logical Clock timestamp.
/// Canonical string form: `"{wall_ms:016x}-{logical:04x}-{node_tag}"`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct HlcTimestamp {
    pub wall_ms: u64,
    pub logical: u16,
    pub node_tag: String,
}

impl HlcTimestamp {
    pub fn new(wall_ms: u64, logical: u16, node_tag: impl Into<String>) -> Self {
        Self {
            wall_ms,
            logical,
            node_tag: sanitize_node_tag(&node_tag.into()),
        }
    }

    pub fn to_canonical(&self) -> String {
        format!("{:016x}-{:04x}-{}", self.wall_ms, self.logical, self.node_tag)
    }

    pub fn parse(raw: &str) -> P2pResult<Self> {
        let mut parts = raw.trim().splitn(3, '-');
        let wall_hex = parts
            .next()
            .ok_or_else(|| P2pError::InvalidInput("missing HLC wall clock".into()))?;
        let log_hex = parts
            .next()
            .ok_or_else(|| P2pError::InvalidInput("missing HLC logical counter".into()))?;
        let node = parts
            .next()
            .ok_or_else(|| P2pError::InvalidInput("missing HLC node tag".into()))?;
        let wall_ms = u64::from_str_radix(wall_hex, 16)
            .map_err(|e| P2pError::InvalidInput(format!("invalid HLC wall_ms: {e}")))?;
        let logical = u16::from_str_radix(log_hex, 16)
            .map_err(|e| P2pError::InvalidInput(format!("invalid HLC logical: {e}")))?;
        Ok(Self {
            wall_ms,
            logical,
            node_tag: sanitize_node_tag(node),
        })
    }
}

impl fmt::Display for HlcTimestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_canonical())
    }
}

/// Thread-safe Hybrid Logical Clock generator guaranteeing monotonic deterministic ordering.
pub struct HlcClock {
    state: Mutex<(u64, u16)>,
    node_tag: String,
}

impl HlcClock {
    pub fn new(node_tag: impl Into<String>) -> Self {
        Self {
            state: Mutex::new((0, 0)),
            node_tag: sanitize_node_tag(&node_tag.into()),
        }
    }

    pub fn node_tag(&self) -> &str {
        &self.node_tag
    }

    pub fn now(&self) -> HlcTimestamp {
        self.now_with_wall(current_wall_ms())
    }

    pub fn now_with_wall(&self, physical_ms: u64) -> HlcTimestamp {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let (last_wall, last_log) = *guard;
        let (wall_ms, logical) = if physical_ms > last_wall {
            (physical_ms, 0)
        } else if last_log == u16::MAX {
            (last_wall.saturating_add(1), 0)
        } else {
            (last_wall, last_log + 1)
        };
        *guard = (wall_ms, logical);
        HlcTimestamp {
            wall_ms,
            logical,
            node_tag: self.node_tag.clone(),
        }
    }

    pub fn receive(&self, remote: &HlcTimestamp) -> HlcTimestamp {
        self.receive_with_wall(remote, current_wall_ms())
    }

    pub fn receive_with_wall(&self, remote: &HlcTimestamp, physical_ms: u64) -> HlcTimestamp {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let (last_wall, last_log) = *guard;
        let max_wall = physical_ms.max(last_wall).max(remote.wall_ms);
        let (wall_ms, logical) = if max_wall == last_wall && max_wall == remote.wall_ms {
            let next = last_log.max(remote.logical);
            if next == u16::MAX {
                (max_wall.saturating_add(1), 0)
            } else {
                (max_wall, next + 1)
            }
        } else if max_wall == last_wall {
            if last_log == u16::MAX {
                (max_wall.saturating_add(1), 0)
            } else {
                (max_wall, last_log + 1)
            }
        } else if max_wall == remote.wall_ms {
            if remote.logical == u16::MAX {
                (max_wall.saturating_add(1), 0)
            } else {
                (max_wall, remote.logical + 1)
            }
        } else {
            (max_wall, 0)
        };
        *guard = (wall_ms, logical);
        HlcTimestamp {
            wall_ms,
            logical,
            node_tag: self.node_tag.clone(),
        }
    }
}

pub fn current_wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn sanitize_node_tag(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(12)
        .collect::<String>()
        .to_ascii_lowercase();
    if cleaned.is_empty() {
        "node0000".to_string()
    } else {
        cleaned
    }
}
