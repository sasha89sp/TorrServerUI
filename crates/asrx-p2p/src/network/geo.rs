//! Deterministic Geo-Room addressing, two-tier Country/City hierarchy, low-peer hints,
//! privacy notices, and automatic sharding (`#Москва-1`, `#Москва-2`, ...).

use iroh_gossip::TopicId;
use serde::{Deserialize, Serialize};

use crate::error::{P2pError, P2pResult};
use crate::network::geo_data::{CityEntry, CountryEntry, GEO_COUNTRIES};

/// Minimum active peers in a Tier 2 city room before suggesting fallback to Tier 1 country general chat.
pub const MIN_CITY_PEERS_BEFORE_COUNTRY_HINT: usize = 5;

/// Default maximum peers per normal group shard (spec range: 500..=1000).
pub const DEFAULT_NORMAL_SHARD_MAX_PEERS: usize = 800;

/// Default maximum peers per slow-mode group shard (spec range: 2000..=3000).
pub const DEFAULT_SLOW_MODE_SHARD_MAX_PEERS: usize = 2500;

/// Two-tier geographic chat hierarchy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GeoTier {
    /// Tier 1: Country general chat (`geo:<cc>:general`) — default for newcomers.
    CountryGeneral,
    /// Tier 2: Specific city chat (`geo:<cc>:<city_slug>`).
    City,
}

/// Configurable peer thresholds governing automatic room sharding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShardPolicy {
    /// Normal group threshold (clamped to `500..=1000`).
    pub normal_max_peers: usize,
    /// Slow-mode large group threshold (clamped to `2000..=3000`).
    pub slow_mode_max_peers: usize,
}

impl Default for ShardPolicy {
    fn default() -> Self {
        Self {
            normal_max_peers: DEFAULT_NORMAL_SHARD_MAX_PEERS,
            slow_mode_max_peers: DEFAULT_SLOW_MODE_SHARD_MAX_PEERS,
        }
    }
}

impl ShardPolicy {
    pub fn effective_capacity(&self, slow_mode_enabled: bool) -> usize {
        if slow_mode_enabled {
            self.slow_mode_max_peers.clamp(2000, 3000)
        } else {
            self.normal_max_peers.clamp(500, 1000)
        }
    }

    /// Computes 0-based shard index and 1-based display label (`#Москва-1`, `#Москва-2`, ...).
    pub fn compute_shard(
        &self,
        base_display_name: &str,
        estimated_peer_count: usize,
        slow_mode_enabled: bool,
    ) -> ShardDescriptor {
        let cap = self.effective_capacity(slow_mode_enabled);
        let shard_index = if estimated_peer_count == 0 {
            0
        } else {
            (estimated_peer_count.saturating_sub(1)) / cap
        };
        let display_tag = format!("#{}-{}", base_display_name.trim(), shard_index + 1);
        ShardDescriptor {
            shard_index: shard_index as u32,
            capacity: cap,
            display_tag,
            is_sharded: shard_index > 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShardDescriptor {
    /// 0-based shard index (`0` = primary shard).
    pub shard_index: u32,
    pub capacity: usize,
    /// Human-readable sharded room tag (e.g. `#Москва-1`, `#Москва-2`).
    pub display_tag: String,
    pub is_sharded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeoRoomDescriptor {
    pub country_code: String,
    pub city_slug: Option<String>,
    pub tier: GeoTier,
    pub shard_index: u32,
    pub canonical_key: String,
    pub display_name: String,
    pub topic_bytes: [u8; 32],
}

impl GeoRoomDescriptor {
    pub fn topic_id(&self) -> TopicId {
        TopicId::from_bytes(self.topic_bytes)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeoRoomGuidance {
    pub low_peer_country_hint: Option<String>,
    pub recommended_country_room: Option<GeoRoomDescriptor>,
    pub location_privacy_warning: Option<String>,
}

/// Normalizes an ISO-2 country code to lowercase ASCII (`"RU"` -> `"ru"`).
pub fn normalize_country_code(raw: &str) -> P2pResult<String> {
    let code = raw.trim().to_ascii_lowercase();
    if code.len() != 2 || !code.bytes().all(|b| b.is_ascii_lowercase()) {
        return Err(P2pError::InvalidInput(format!(
            "invalid ISO-2 country code: '{raw}'"
        )));
    }
    Ok(code)
}

/// Normalizes a city slug into deterministic ASCII lowercase snake_case.
pub fn normalize_city_slug(raw: &str) -> P2pResult<String> {
    let slug: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = slug.trim_matches('_').to_string();
    if trimmed.is_empty() || trimmed == "general" {
        return Err(P2pError::InvalidInput(format!(
            "invalid city slug: '{raw}'"
        )));
    }
    Ok(trimmed)
}

/// Computes deterministic BLAKE3 topic bytes for Tier 1 country general chat:
/// `BLAKE3("geo:<country_code>:general")` (or with `#<shard_index>` when `shard_index > 0`).
pub fn country_general_topic(country_code: &str, shard_index: u32) -> P2pResult<GeoRoomDescriptor> {
    let cc = normalize_country_code(country_code)?;
    let base_key = format!("geo:{cc}:general");
    let canonical_key = append_shard_suffix(&base_key, shard_index);
    let topic_bytes = *blake3::hash(canonical_key.as_bytes()).as_bytes();
    let country_label = find_country(&cc)
        .map(|(_, ru, _, _)| *ru)
        .unwrap_or(cc.as_str());
    let display_name = if shard_index == 0 {
        format!("#{country_label} (общий)")
    } else {
        format!("#{country_label}-{}", shard_index + 1)
    };
    Ok(GeoRoomDescriptor {
        country_code: cc,
        city_slug: None,
        tier: GeoTier::CountryGeneral,
        shard_index,
        canonical_key,
        display_name,
        topic_bytes,
    })
}

/// Computes deterministic BLAKE3 topic bytes for Tier 2 city chat:
/// `BLAKE3("geo:<country_code>:<city_slug>")` (or with `#<shard_index>` when `shard_index > 0`).
pub fn city_topic(
    country_code: &str,
    city_slug: &str,
    shard_index: u32,
) -> P2pResult<GeoRoomDescriptor> {
    let cc = normalize_country_code(country_code)?;
    let slug = normalize_city_slug(city_slug)?;
    let base_key = format!("geo:{cc}:{slug}");
    let canonical_key = append_shard_suffix(&base_key, shard_index);
    let topic_bytes = *blake3::hash(canonical_key.as_bytes()).as_bytes();
    let city_label = find_city(&cc, &slug)
        .map(|(_, ru, _)| *ru)
        .unwrap_or(slug.as_str());
    let display_name = format!("#{city_label}-{}", shard_index + 1);
    Ok(GeoRoomDescriptor {
        country_code: cc,
        city_slug: Some(slug),
        tier: GeoTier::City,
        shard_index,
        canonical_key,
        display_name,
        topic_bytes,
    })
}

/// Resolves the appropriate shard for a city or country chat given active peer count and `slow_mode`.
pub fn resolve_sharded_geo_room(
    country_code: &str,
    city_slug: Option<&str>,
    estimated_peer_count: usize,
    slow_mode_enabled: bool,
    policy: ShardPolicy,
) -> P2pResult<(GeoRoomDescriptor, ShardDescriptor)> {
    let cc = normalize_country_code(country_code)?;
    let (label, shard) = match city_slug {
        Some(raw_city) => {
            let slug = normalize_city_slug(raw_city)?;
            let name = find_city(&cc, &slug)
                .map(|(_, ru, _)| ru.to_string())
                .unwrap_or(slug.clone());
            let desc = policy.compute_shard(&name, estimated_peer_count, slow_mode_enabled);
            let room = city_topic(&cc, &slug, desc.shard_index)?;
            (room, desc)
        }
        None => {
            let name = find_country(&cc)
                .map(|(_, ru, _, _)| ru.to_string())
                .unwrap_or_else(|| cc.to_uppercase());
            let desc = policy.compute_shard(&name, estimated_peer_count, slow_mode_enabled);
            let room = country_general_topic(&cc, desc.shard_index)?;
            (room, desc)
        }
    };
    Ok((label, shard))
}

/// Evaluates newcomer UX guidance for a selected geo-room:
/// - For Tier 2 city rooms with `< 5` online peers, recommends switching to Tier 1 country general chat.
/// - For Tier 2 city rooms, always emits a location-privacy reminder.
pub fn evaluate_geo_guidance(
    room: &GeoRoomDescriptor,
    online_peers: usize,
) -> P2pResult<GeoRoomGuidance> {
    if room.tier == GeoTier::CountryGeneral {
        return Ok(GeoRoomGuidance {
            low_peer_country_hint: None,
            recommended_country_room: None,
            location_privacy_warning: None,
        });
    }
    let country_room = country_general_topic(&room.country_code, 0)?;
    let low_peer_country_hint = if online_peers < MIN_CITY_PEERS_BEFORE_COUNTRY_HINT {
        Some(format!(
            "В чате города сейчас мало участников ({online_peers} < {MIN_CITY_PEERS_BEFORE_COUNTRY_HINT}). \
             Рекомендуем перейти в общий чат страны: {}.",
            country_room.display_name
        ))
    } else {
        None
    };
    let recommended_country_room = if low_peer_country_hint.is_some() {
        Some(country_room)
    } else {
        None
    };
    let location_privacy_warning = Some(
        "Приватность геолокации: вход в городской чат показывает участникам комнаты ваш \
         примерный город. Используйте режим Relay-Only или общий чат страны для большей приватности."
            .to_string(),
    );
    Ok(GeoRoomGuidance {
        low_peer_country_hint,
        recommended_country_room,
        location_privacy_warning,
    })
}

/// Looks up a country in the built-in directory by ISO-2 code.
pub fn find_country(country_code: &str) -> Option<&'static CountryEntry> {
    let cc = country_code.trim().to_ascii_lowercase();
    GEO_COUNTRIES.iter().find(|(code, _, _, _)| *code == cc)
}

/// Looks up a city inside a country by slug.
pub fn find_city(country_code: &str, city_slug: &str) -> Option<&'static CityEntry> {
    let (_, _, _, cities) = find_country(country_code)?;
    let slug = city_slug.trim().to_ascii_lowercase();
    cities.iter().find(|(s, _, _)| *s == slug)
}

/// Searches built-in countries and cities by Russian or English substring (case-insensitive).
pub fn search_geo_directory(query: &str, limit: usize) -> Vec<(&'static str, Option<&'static str>, String)> {
    let needle = query.trim().to_lowercase();
    let mut results = Vec::new();
    for (cc, c_ru, c_en, cities) in GEO_COUNTRIES {
        if needle.is_empty()
            || cc.contains(&needle)
            || c_ru.to_lowercase().contains(&needle)
            || c_en.to_lowercase().contains(&needle)
        {
            results.push((*cc, None, format!("{c_ru} ({c_en})")));
            if results.len() >= limit {
                return results;
            }
        }
        for (slug, city_ru, city_en) in *cities {
            if !needle.is_empty()
                && (slug.contains(&needle)
                    || city_ru.to_lowercase().contains(&needle)
                    || city_en.to_lowercase().contains(&needle))
            {
                results.push((*cc, Some(*slug), format!("{city_ru}, {c_ru} ({city_en})")));
                if results.len() >= limit {
                    return results;
                }
            }
        }
    }
    results
}

/// Returns total number of built-in countries and cities.
pub fn directory_stats() -> (usize, usize) {
    let countries = GEO_COUNTRIES.len();
    let cities = GEO_COUNTRIES.iter().map(|(_, _, _, c)| c.len()).sum();
    (countries, cities)
}

fn append_shard_suffix(base_key: &str, shard_index: u32) -> String {
    if shard_index == 0 {
        base_key.to_string()
    } else {
        format!("{base_key}#{shard_index}")
    }
}
