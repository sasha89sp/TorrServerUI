//! Smart keyless «Моя волна» recommendation engine (Yandex Wave / Alice style):
//! - Multi-seed rotation from filters + user's local SQLite taste (`top_artists`)
//! - Free keyless Deezer related-artists discovery
//! - Familiarity weighting (`Моё любимое` / `Баланс` / `Новые открытия`)
//! - Dislike ban, 18h recent-play cooldown, and strict per-provider diversity cap.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::Client;
use serde_json::Value;
use tokio::task::JoinSet;
use torrserver_core::music::MusicSettings;
use torrserver_core::{percent_encode_basic, track_dedup_key};

use crate::backend::db_music_taste::MusicTasteSnapshot;
use crate::backend::music::fetch_music_charts;
use crate::backend::music_providers::{search_configured_providers_with_diag, ProviderDiag};
use crate::backend::settings_modules::load_section;

const RU_WAVE_SEEDS: &[&str] = &[
    "инди поп русское",
    "русский рок",
    "поп хиты 2025",
    "альтернатива русская",
    "электроника chill",
    "лирика хиты",
];
const EN_WAVE_SEEDS: &[&str] = &[
    "indie pop",
    "synthwave chill",
    "alternative rock hits",
    "deep house",
    "soul jazz lounge",
    "electronic hits",
];

fn norm_simple(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn rotate_idx(len: usize, offset: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let sec = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as usize)
        .unwrap_or(0);
    (sec / 23 + offset) % len
}

async fn fetch_deezer_related_artists(http: &Client, artist_name: &str) -> Vec<String> {
    let q = percent_encode_basic(artist_name);
    let url = format!("https://api.deezer.com/search/artist?q={q}&limit=1");
    let Ok(resp) = http.get(&url).timeout(Duration::from_secs(5)).send().await else {
        return Vec::new();
    };
    let Ok(val) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let Some(aid) = val
        .pointer("/data/0/id")
        .and_then(Value::as_u64)
    else {
        return Vec::new();
    };
    let rel_url = format!("https://api.deezer.com/artist/{aid}/related?limit=4");
    let Ok(r2) = http.get(&rel_url).timeout(Duration::from_secs(5)).send().await else {
        return Vec::new();
    };
    let Ok(v2) = r2.json::<Value>().await else {
        return Vec::new();
    };
    v2.get("data")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.get("name").and_then(Value::as_str).map(ToOwned::to_owned))
                .filter(|s| !s.trim().is_empty())
                .collect()
        })
        .unwrap_or_default()
}

pub async fn build_smart_wave(
    http: &Client,
    userdata_dir: &Path,
    genre: &str,
    language: &str,
    vibe: &str,
    subgenre: &str,
    familiarity: &str,
    taste: &MusicTasteSnapshot,
    exclude_keys: &[String],
    limit: usize,
) -> (Vec<Value>, String) {
    let cfg: MusicSettings = load_section(userdata_dir, "music_settings.json", "music");
    let mut filter_parts: Vec<&str> = Vec::new();
    let g = genre.trim();
    if !g.is_empty() && g != "Все" { filter_parts.push(g); }
    let sg = subgenre.trim();
    if !sg.is_empty() && sg != "Любой" { filter_parts.push(sg); }
    let v = vibe.trim();
    if !v.is_empty() && v != "Любое" { filter_parts.push(v); }
    let lang = language.trim();
    let is_ru = lang.eq_ignore_ascii_case("Русский");
    let is_en = lang.eq_ignore_ascii_case("Иностранный");

    // 1. Build 2-3 diverse seed queries (filters + user's favorite / related artists + rotating moods).
    let mut seeds: Vec<String> = Vec::new();
    if !filter_parts.is_empty() {
        let mut q = filter_parts.join(" ");
        if is_ru { q.push_str(" русское"); }
        else if is_en { q.push_str(" hits"); }
        seeds.push(q);
    }

    let mut related_picked: Vec<String> = Vec::new();
    if !taste.top_artists.is_empty() {
        let seed_artist = &taste.top_artists[rotate_idx(taste.top_artists.len(), 0)];
        if familiarity.contains("любимое") {
            seeds.push(seed_artist.clone());
        } else {
            related_picked = fetch_deezer_related_artists(http, seed_artist).await;
            if let Some(rel) = related_picked.first() {
                seeds.push(rel.clone());
            } else if familiarity.contains("Баланс") {
                seeds.push(seed_artist.clone());
            }
        }
    }

    if seeds.len() < 3 {
        if !is_en {
            seeds.push(RU_WAVE_SEEDS[rotate_idx(RU_WAVE_SEEDS.len(), seeds.len())].to_string());
        }
        if !is_ru && seeds.len() < 3 {
            seeds.push(EN_WAVE_SEEDS[rotate_idx(EN_WAVE_SEEDS.len(), seeds.len() + 1)].to_string());
        }
    }
    seeds.truncate(3);

    // 2. Run seeds + global charts in parallel via tokio JoinSet and collect per-provider diagnostics.
    let mut pool: Vec<Value> = Vec::new();
    let mut diag_map: HashMap<String, ProviderDiag> = HashMap::new();
    let mut set: JoinSet<(Vec<Value>, Vec<ProviderDiag>)> = JoinSet::new();
    for s in &seeds {
        let cl = http.clone();
        let udir = userdata_dir.to_path_buf();
        let q = s.clone();
        let ytdlp = cfg.ytdlp_enabled;
        let provs = cfg.providers.clone();
        set.spawn(async move {
            search_configured_providers_with_diag(&cl, &udir, &q, 24, ytdlp, &provs).await
        });
    }
    let chart_fut = fetch_music_charts(http, 16);
    let seed_fut = async move {
        let mut all = Vec::new();
        while let Some(res) = set.join_next().await {
            if let Ok(pair) = res {
                all.push(pair);
            }
        }
        all
    };
    let (seed_results, chart_res) = tokio::join!(seed_fut, chart_fut);
    for (rows, diags) in seed_results {
        pool.extend(rows);
        for d in diags {
            let entry = diag_map.entry(d.provider.clone()).or_insert_with(|| ProviderDiag {
                provider: d.provider.clone(),
                count: 0,
                error: d.error.clone(),
                ms: d.ms,
            });
            entry.count += d.count;
            entry.ms = entry.ms.max(d.ms);
            if entry.count > 0 { entry.error = None; }
            else if entry.error.is_none() { entry.error = d.error; }
        }
    }
    if let Ok(charts) = chart_res {
        let valid_charts: Vec<Value> = charts
            .into_iter()
            .filter(|r| r.get("stream_url").and_then(Value::as_str).map(|u| !u.trim().is_empty()).unwrap_or(false))
            .collect();
        diag_map.insert("Charts".to_string(), ProviderDiag {
            provider: "Charts".to_string(),
            count: valid_charts.len(),
            error: None,
            ms: 0,
        });
        pool.extend(valid_charts);
    }

    // 3. Deduplicate, ban disliked tracks, filter excluded queue keys, and score by local taste profile.
    let excluded: HashSet<String> = exclude_keys.iter().map(|k| k.trim().to_lowercase()).collect();
    let mut seen_dedup = HashSet::new();
    let mut scored: Vec<(i32, Value)> = Vec::new();
    let mut rng_seed = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(42);
    for row in pool {
        let id_low = row.get("id").and_then(Value::as_str).unwrap_or("").to_lowercase();
        let artist = row.get("artist").and_then(Value::as_str).unwrap_or("");
        let title = row.get("title").and_then(Value::as_str).unwrap_or("");
        let dk = track_dedup_key(artist, title);
        let tk_pair = format!("{}|{}", norm_simple(artist), norm_simple(title));
        if excluded.contains(&id_low) || excluded.contains(&dk) { continue; }
        if taste.disliked_keys.contains(&id_low) || taste.disliked_keys.contains(&tk_pair) { continue; }
        if !dk.is_empty() && !seen_dedup.insert(dk) { continue; }

        rng_seed = rng_seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let jitter = (rng_seed % 9) as i32;
        let is_liked = taste.liked_keys.contains(&id_low) || taste.liked_keys.contains(&tk_pair);
        let is_recent = taste.recent_keys.contains(&id_low) || taste.recent_keys.contains(&tk_pair);
        let ak = norm_simple(artist);
        let a_score = *taste.artist_scores.get(&ak).unwrap_or(&0);
        let bitrate = row.get("bitrate").and_then(Value::as_u64).unwrap_or(128);
        let src = row.get("source").and_then(Value::as_str).unwrap_or("");
        let full_bonus = if src.contains("Deezer Charts") || src.contains("Apple") { -6 } else { 6 };
        let quality_bonus = if bitrate >= 256 { 4 } else { 0 };

        let fam_score = if familiarity.contains("любимое") {
            (if is_liked { 45 } else { 0 }) + a_score * 4 - if is_recent { 10 } else { 0 }
        } else if familiarity.contains("Новые") {
            (if is_recent { -30 } else { 8 }) + (if a_score > 0 { -a_score * 2 } else { 6 })
        } else {
            // Баланс: boost moderately familiar artists & fresh tracks, avoid repeats played today.
            (if is_liked { 14 } else { 4 }) + a_score.clamp(-10, 12) * 2 - if is_recent { 24 } else { 0 }
        };

        scored.push((fam_score + full_bonus + quality_bonus + jitter, row));
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0));

    // 4. Enforce diversity cap per provider (no single source dominates the wave).
    let mut distinct_src = HashSet::new();
    for (_, r) in &scored {
        distinct_src.insert(r.get("source").and_then(Value::as_str).unwrap_or("").to_string());
    }
    let cap = if distinct_src.len() >= 3 {
        ((limit * 35) / 100).max(5)
    } else if distinct_src.len() == 2 {
        ((limit * 60) / 100).max(8)
    } else {
        limit
    };
    let mut src_used: HashMap<String, usize> = HashMap::new();
    let mut out = Vec::new();
    let mut deferred = Vec::new();
    for (_, row) in scored {
        let src = row.get("source").and_then(Value::as_str).unwrap_or("").to_string();
        let used = *src_used.get(&src).unwrap_or(&0);
        if used < cap {
            src_used.insert(src, used + 1);
            out.push(row);
            if out.len() >= limit { break; }
        } else {
            deferred.push(row);
        }
    }
    for row in deferred {
        if out.len() >= limit { break; }
        out.push(row);
    }

    let mut diag_vec: Vec<ProviderDiag> = diag_map.into_values().collect();
    diag_vec.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.provider.cmp(&b.provider)));
    let diag_str = format!(
        "seeds=[{}] related=[{}] | {}",
        seeds.join(", "),
        related_picked.join(", "),
        diag_vec.iter().map(ProviderDiag::format_short).collect::<Vec<_>>().join(" · ")
    );
    (out, diag_str)
}
