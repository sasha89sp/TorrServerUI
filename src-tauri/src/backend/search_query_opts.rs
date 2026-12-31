//! Unified local filtering & sorting for search query options (`match_mode`, `scope`,
//! `category`, `sort_by`, `sort_dir`) so RuTor, JacRed, RuTracker, and MatriX return
//! consistent results matching the RuTor-style search popover.

use serde_json::Value;

use crate::backend::search_rutor::SearchQueryOptions;

const CYRILLIC_HINTS: &[char] = &[
    'а', 'б', 'в', 'г', 'д', 'е', 'ё', 'ж', 'з', 'и', 'й', 'к', 'л', 'м', 'н', 'о', 'п', 'р',
    'с', 'т', 'у', 'ф', 'х', 'ц', 'ч', 'ш', 'щ', 'ъ', 'ы', 'ь', 'э', 'ю', 'я',
];

pub fn strip_query_quotes(raw: &str) -> String {
    raw.trim()
        .trim_matches('"')
        .trim_matches('«')
        .trim_matches('»')
        .trim()
        .to_string()
}

pub fn has_quoted_phrase(raw: &str) -> bool {
    let t = raw.trim();
    (t.starts_with('"') && t.ends_with('"') && t.len() >= 3)
        || (t.starts_with('«') && t.ends_with('»') && t.chars().count() >= 3)
}

/// Resolves effective options (auto-enables `exact` when query is wrapped in quotes and user left `default`).
pub fn resolve_effective_search_opts(query: &str, opts: &SearchQueryOptions) -> SearchQueryOptions {
    let mut eff = opts.clone();
    if eff.match_mode == "default" && has_quoted_phrase(query) {
        eff.match_mode = "exact".to_string();
    }
    eff
}

fn row_searchable_text(row: &Value, include_desc: bool) -> String {
    let title = row.get("title").and_then(Value::as_str).unwrap_or("");
    let raw_name = row.get("raw_name").and_then(Value::as_str).unwrap_or("");
    if include_desc {
        let desc = row.get("description").and_then(Value::as_str).unwrap_or("");
        format!("{title} {raw_name} {desc}").to_lowercase()
    } else {
        format!("{title} {raw_name}").to_lowercase()
    }
}

fn matches_category(row: &Value, cat: &str) -> bool {
    if cat.is_empty() || cat == "0" {
        return true;
    }
    let mtype = row.get("type").and_then(Value::as_str).unwrap_or("").to_lowercase();
    let raw_low = row
        .get("raw_name")
        .or_else(|| row.get("title"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase();
    let has_rus_audio = raw_low.contains("рус")
        || raw_low.contains("rus")
        || raw_low.contains("россия")
        || raw_low.contains("ссср")
        || raw_low.contains("наш");
    let is_anime = mtype.contains("аниме") || raw_low.contains("аниме") || raw_low.contains("anime");
    let is_cartoon = raw_low.contains("мульт")
        || raw_low.contains("анимац")
        || raw_low.contains("cartoon")
        || raw_low.contains("animated");
    let is_series = mtype.contains("сериал")
        || raw_low.contains("s0")
        || raw_low.contains("сезон")
        || raw_low.contains("серии")
        || raw_low.contains("серий");
    let looks_russian_origin = raw_low.contains("россия")
        || raw_low.contains("ссср")
        || (raw_low.chars().any(|c| CYRILLIC_HINTS.contains(&c))
            && !raw_low.contains(" / ")
            && !raw_low.contains("dub")
            && !raw_low.contains("mvo")
            && !raw_low.contains("dvo"));

    match cat {
        "1" => !is_series && !is_anime && !is_cartoon,
        "5" => !is_series && !is_anime && (looks_russian_origin || has_rus_audio),
        "4" => is_series && !is_anime,
        "16" => is_series && (looks_russian_origin || has_rus_audio),
        "7" => is_cartoon && !is_anime,
        "10" => is_anime,
        _ => true,
    }
}

fn tokenize_query(q_low: &str) -> Vec<&str> {
    q_low
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.chars().count() >= 2)
        .collect()
}

/// Applies local match-mode, scope, category filtering, and sorting across all providers.
pub fn apply_search_query_options(
    rows: Vec<Value>,
    query: &str,
    opts: &SearchQueryOptions,
) -> Vec<Value> {
    let q_clean = strip_query_quotes(query).to_lowercase();
    let include_desc = opts.scope == "all";
    let cat = opts.rutor_category_code();
    let tokens = tokenize_query(&q_clean);

    let mut out: Vec<Value> = rows
        .into_iter()
        .filter(|row| {
            if !matches_category(row, cat) {
                return false;
            }
            if q_clean.is_empty() || opts.match_mode == "default" {
                return true;
            }
            let hay = row_searchable_text(row, include_desc);
            match opts.match_mode.as_str() {
                "exact" => hay.contains(&q_clean),
                "all" => tokens.is_empty() || tokens.iter().all(|t| hay.contains(t)),
                "any" => tokens.is_empty() || tokens.iter().any(|t| hay.contains(t)),
                _ => true,
            }
        })
        .collect();

    let asc = opts.sort_dir == "asc";
    out.sort_by(|a, b| {
        let ord = match opts.sort_by.as_str() {
            "date" => {
                let da = a.get("date_ts").and_then(Value::as_i64).unwrap_or(0);
                let db = b.get("date_ts").and_then(Value::as_i64).unwrap_or(0);
                db.cmp(&da)
            }
            "size" => {
                let sa = a.get("size_gb").and_then(Value::as_f64).unwrap_or(0.0);
                let sb = b.get("size_gb").and_then(Value::as_f64).unwrap_or(0.0);
                sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
            }
            "name" => {
                let na = a.get("title").and_then(Value::as_str).unwrap_or("").to_lowercase();
                let nb = b.get("title").and_then(Value::as_str).unwrap_or("").to_lowercase();
                na.cmp(&nb)
            }
            _ => {
                let sa = a.get("seeds").and_then(Value::as_u64).unwrap_or(0);
                let sb = b.get("seeds").and_then(Value::as_u64).unwrap_or(0);
                sb.cmp(&sa)
            }
        };
        if asc {
            // For "name", natural ascending is A->Z (ord), while desc is Z->A (reverse).
            // For numeric fields, default ord is desc, so flip for asc.
            if opts.sort_by == "name" { ord } else { ord.reverse() }
        } else if opts.sort_by == "name" {
            ord.reverse()
        } else {
            ord
        }
    });

    out
}
