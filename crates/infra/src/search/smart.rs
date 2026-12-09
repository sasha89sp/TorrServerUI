use reqwest::Client;
use serde_json::Value;
use std::time::Duration;
use torrserver_core::{percent_encode_basic, SearchResult};

/// Normalizes punctuation and `ё -> е` for tracker queries that struggle with typographic chars.
pub fn clean_tracker_query(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = true;
    for ch in raw.chars() {
        let mapped = match ch {
            'ё' => 'е',
            'Ё' => 'Е',
            ':' | ';' | ',' | '!' | '?' | '"' | '«' | '»' | '(' | ')' | '[' | ']' | '/' | '\\'
            | '—' | '–' | '·' => ' ',
            other => other,
        };
        if mapped.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(mapped);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

/// Tokenizes a string into lowercased alphanumeric words with `ё -> е`.
pub fn normalize_search_tokens(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    for ch in input.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                cur.push(if lc == 'ё' { 'е' } else { lc });
            }
        } else if !cur.is_empty() {
            tokens.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

pub fn is_search_stop_word(word: &str) -> bool {
    matches!(
        word,
        "и" | "в"
            | "во"
            | "на"
            | "с"
            | "со"
            | "к"
            | "ко"
            | "о"
            | "об"
            | "у"
            | "по"
            | "из"
            | "за"
            | "от"
            | "до"
            | "для"
            | "про"
            | "при"
            | "без"
            | "над"
            | "под"
            | "а"
            | "но"
            | "или"
            | "не"
            | "ни"
            | "the"
            | "and"
            | "of"
            | "in"
            | "a"
            | "an"
            | "to"
            | "for"
            | "on"
            | "at"
            | "by"
            | "with"
            | "from"
            | "or"
    )
}

pub fn significant_tokens(input: &str) -> Vec<String> {
    let all = normalize_search_tokens(input);
    let filtered: Vec<String> = all
        .iter()
        .filter(|w| !is_search_stop_word(w) && w.chars().count() >= 2)
        .cloned()
        .collect();
    if filtered.is_empty() {
        all
    } else {
        filtered
    }
}

/// Builds up to 2 focused sub-queries for Level 2 fallback when exact/phrase search returns
/// too few results (e.g. `"Гарри Поттер Тайная комната"` -> `["гарри поттер", "тайная комната"]`).
pub fn build_smart_subqueries(raw_query: &str) -> Vec<String> {
    let tokens = significant_tokens(raw_query);
    let mut out: Vec<String> = Vec::new();
    let push_unique = |list: &mut Vec<String>, candidate: String| {
        let c = candidate.trim().to_string();
        if c.chars().count() < 3 {
            return;
        }
        if !list.iter().any(|e| e.eq_ignore_ascii_case(&c)) {
            list.push(c);
        }
    };

    if tokens.len() >= 4 {
        push_unique(&mut out, format!("{} {}", tokens[0], tokens[1]));
        push_unique(
            &mut out,
            format!("{} {}", tokens[tokens.len() - 2], tokens[tokens.len() - 1]),
        );
    } else if tokens.len() == 3 {
        push_unique(&mut out, format!("{} {}", tokens[0], tokens[1]));
        push_unique(&mut out, format!("{} {}", tokens[1], tokens[2]));
    } else if tokens.len() == 2 {
        // Pick the longest distinctive word when 2-word query had a missing preposition or typo.
        let mut by_len = tokens.clone();
        by_len.sort_by_key(|t| std::cmp::Reverse(t.chars().count()));
        if by_len[0].chars().count() >= 5 {
            push_unique(&mut out, by_len[0].clone());
        }
    }

    // If raw query had punctuation or `ё`, also try its cleaned full string if different.
    let cleaned = clean_tracker_query(raw_query);
    if !cleaned.eq_ignore_ascii_case(raw_query.trim()) && tokens.len() >= 2 {
        push_unique(&mut out, cleaned);
    }

    out.truncate(2);
    out
}

/// Computes Unicode character-based Levenshtein edit distance between two short tokens.
pub fn levenshtein_chars(a: &str, b: &str) -> usize {
    let av: Vec<char> = a.chars().collect();
    let bv: Vec<char> = b.chars().collect();
    if av.is_empty() {
        return bv.len();
    }
    if bv.is_empty() {
        return av.len();
    }
    let mut prev: Vec<usize> = (0..=bv.len()).collect();
    let mut curr = vec![0usize; bv.len() + 1];
    for (i, &ac) in av.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &bc) in bv.iter().enumerate() {
            let cost = usize::from(ac != bc);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[bv.len()]
}

/// Checks if a single query token matches a candidate token (exact, stem/prefix, or 1–2 typos).
/// Returns `Some(score)` where `3` = exact, `2` = stem/1-edit, `1` = 2-edit fuzzy match.
pub fn token_match_score(query_tok: &str, cand_tok: &str) -> Option<u32> {
    if query_tok == cand_tok {
        return Some(3);
    }
    let ql = query_tok.chars().count();
    let cl = cand_tok.chars().count();
    let min_l = ql.min(cl);
    let max_l = ql.max(cl);

    // Pure numeric tokens (years, episode numbers) must match strictly.
    if query_tok.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }

    // Prefix / Russian inflection stem match (e.g. "комната" vs "комнаты").
    if min_l >= 4 && max_l.saturating_sub(min_l) <= 2 {
        if cand_tok.starts_with(query_tok) || query_tok.starts_with(cand_tok) {
            return Some(2);
        }
    }

    let max_dist = if min_l >= 7 {
        2
    } else if min_l >= 4 {
        1
    } else {
        0
    };
    if max_dist == 0 || max_l.saturating_sub(min_l) > max_dist {
        return None;
    }
    let dist = levenshtein_chars(query_tok, cand_tok);
    if dist <= max_dist {
        Some(if dist <= 1 { 2 } else { 1 })
    } else {
        None
    }
}

/// Filters and ranks candidate torrent results against the user's original query using local
/// fuzzy token matching so broadened sub-queries never leak unrelated titles.
pub fn filter_and_rank_fuzzy(raw_query: &str, candidates: Vec<SearchResult>) -> Vec<SearchResult> {
    let q_tokens = significant_tokens(raw_query);
    if q_tokens.is_empty() {
        return candidates;
    }
    let required_matches = if q_tokens.len() >= 4 {
        q_tokens.len() - 1
    } else {
        q_tokens.len()
    };

    let mut scored: Vec<(u32, u32, SearchResult)> = Vec::new();
    for item in candidates {
        let title_tokens = normalize_search_tokens(&item.title);
        if title_tokens.is_empty() {
            continue;
        }
        let mut matched = 0usize;
        let mut total_score = 0u32;
        for qt in &q_tokens {
            if let Some(best) = title_tokens
                .iter()
                .filter_map(|ct| token_match_score(qt, ct))
                .max()
            {
                matched += 1;
                total_score += best;
            }
        }
        if matched >= required_matches {
            scored.push((matched as u32 * 10 + total_score, item.seeds, item));
        }
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    scored.into_iter().map(|(_, _, item)| item).collect()
}

/// Validates that an external catalog's canonical title genuinely corresponds to the user's query
/// (allowing typos & missing prepositions like `"Гари Потер тайная комнота"` -> `"Гарри Поттер и Тайная комната"`).
pub fn is_valid_canonical_suggestion(raw_query: &str, candidate: &str) -> bool {
    let q_toks = significant_tokens(raw_query);
    let c_toks = significant_tokens(candidate);
    if q_toks.is_empty() || c_toks.is_empty() {
        return false;
    }
    let raw_norm = normalize_search_tokens(raw_query).join(" ");
    let cand_norm = normalize_search_tokens(candidate).join(" ");
    if raw_norm == cand_norm {
        return false;
    }

    let matched = q_toks
        .iter()
        .filter(|qt| c_toks.iter().any(|ct| token_match_score(qt, ct).is_some()))
        .count();
    let ratio = matched as f32 / q_toks.len() as f32;
    if q_toks.len() == 1 {
        matched == 1 && c_toks.len() <= 3
    } else {
        ratio >= 0.75 && c_toks.len() <= q_toks.len() + 3
    }
}

/// Level 3: Resolves a canonical media title (spell-corrected Russian/English title) using fast
/// keyless public endpoints (RuWikipedia CirrusSearch + Apple iTunes RU/US + Wikidata) within 2.8s.
pub async fn resolve_canonical_title(client: &Client, raw_query: &str) -> Option<String> {
    let q = raw_query.trim();
    if q.chars().count() < 3 {
        return None;
    }
    let has_cyr = q.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));

    let wiki_fut = tokio::time::timeout(
        Duration::from_millis(2600),
        lookup_wiki_canonical(client, q, has_cyr),
    );
    let itunes_fut = tokio::time::timeout(
        Duration::from_millis(2600),
        lookup_itunes_canonical(client, q, has_cyr),
    );
    let wd_fut = tokio::time::timeout(
        Duration::from_millis(2600),
        lookup_wikidata_canonical(client, q, has_cyr),
    );

    let (wiki_res, itunes_res, wd_res) = tokio::join!(wiki_fut, itunes_fut, wd_fut);
    let candidates = [
        itunes_res.ok().flatten(),
        wiki_res.ok().flatten(),
        wd_res.ok().flatten(),
    ];

    for cand in candidates.into_iter().flatten() {
        let clean = strip_parens_suffix(&cand);
        if is_valid_canonical_suggestion(q, &clean) {
            return Some(clean);
        }
    }
    None
}

fn strip_parens_suffix(title: &str) -> String {
    let trimmed = title.trim();
    if let Some(pos) = trimmed.rfind('(') {
        let head = trimmed[..pos].trim();
        if head.chars().count() >= 3 {
            return head.to_string();
        }
    }
    trimmed.to_string()
}

async fn lookup_wiki_canonical(client: &Client, query: &str, has_cyr: bool) -> Option<String> {
    let host = if has_cyr {
        "ru.wikipedia.org"
    } else {
        "en.wikipedia.org"
    };
    let url = format!(
        "https://{host}/w/api.php?action=query&list=search&srsearch={}&srlimit=5&srinfo=suggestion&format=json",
        percent_encode_basic(query)
    );
    let resp = client.get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let qobj = val.get("query")?;

    // Check top article titles first (often already canonical, e.g. "Гарри Поттер и Тайная комната (фильм)").
    if let Some(arr) = qobj.get("search").and_then(Value::as_array) {
        for item in arr {
            let title = item.get("title").and_then(Value::as_str).unwrap_or("");
            let cleaned = strip_parens_suffix(title);
            if is_valid_canonical_suggestion(query, &cleaned) {
                return Some(cleaned);
            }
        }
    }
    // Fall back to MediaWiki CirrusSearch spell suggestion ("did you mean...").
    qobj.get("searchinfo")
        .and_then(|s| s.get("suggestion"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

async fn lookup_itunes_canonical(client: &Client, query: &str, has_cyr: bool) -> Option<String> {
    let country = if has_cyr { "ru" } else { "us" };
    let url = format!(
        "https://itunes.apple.com/search?term={}&limit=6&country={country}&entity=movie,tvSeason",
        percent_encode_basic(query)
    );
    let resp = client.get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let arr = val.get("results")?.as_array()?;
    for item in arr {
        for key in ["trackName", "collectionName"] {
            if let Some(name) = item.get(key).and_then(Value::as_str) {
                let cleaned = strip_parens_suffix(name);
                if is_valid_canonical_suggestion(query, &cleaned) {
                    return Some(cleaned);
                }
            }
        }
    }
    None
}

async fn lookup_wikidata_canonical(client: &Client, query: &str, has_cyr: bool) -> Option<String> {
    let lang = if has_cyr { "ru" } else { "en" };
    let url = format!(
        "https://www.wikidata.org/w/api.php?action=wbsearchentities&search={}&language={lang}&uselang={lang}&limit=5&format=json",
        percent_encode_basic(query)
    );
    let resp = client.get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let arr = val.get("search")?.as_array()?;
    for item in arr {
        let label = item.get("label").and_then(Value::as_str).unwrap_or("");
        let cleaned = strip_parens_suffix(label);
        if is_valid_canonical_suggestion(query, &cleaned) {
            return Some(cleaned);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use torrserver_core::SearchProvider;

    fn mock_res(title: &str, seeds: u32) -> SearchResult {
        SearchResult {
            id: title.to_string(),
            infohash: String::new(),
            title: title.to_string(),
            magnet: String::new(),
            topic_url: String::new(),
            provider: SearchProvider::JacRed,
            size_bytes: 0,
            seeds,
            leeches: 0,
            published_at: 0,
            published_label: String::new(),
            quality_tags: Vec::new(),
            poster_url: String::new(),
            kp_id: None,
            imdb_id: String::new(),
            rating_kp: None,
            rating_imdb: None,
        }
    }

    #[test]
    fn builds_subqueries_for_missing_preposition_query() {
        let subs = build_smart_subqueries("Гарри Поттер Тайная комната");
        assert_eq!(subs, vec!["гарри поттер", "тайная комната"]);
    }

    #[test]
    fn fuzzy_filter_keeps_chamber_of_secrets_and_rejects_other_parts() {
        let candidates = vec![
            mock_res("Гарри Поттер и Философский камень (2001) BDRip 1080p", 500),
            mock_res("Гарри Поттер и Тайная комната (2002) BDRip 1080p", 320),
            mock_res("Гарри Поттер и Узник Азкабана (2004) 2160p", 400),
        ];
        let kept = filter_and_rank_fuzzy("Гарри Поттер Тайная комната", candidates);
        assert_eq!(kept.len(), 1);
        assert!(kept[0].title.contains("Тайная комната"));
    }

    #[test]
    fn validates_typo_canonical_suggestion() {
        assert!(is_valid_canonical_suggestion(
            "Гари Потер тайная комнота",
            "Гарри Поттер и Тайная комната"
        ));
        assert!(is_valid_canonical_suggestion(
            "Интерстелар",
            "Интерстеллар"
        ));
        assert!(!is_valid_canonical_suggestion(
            "Гарри Поттер Тайная комната",
            "Матрица"
        ));
    }
}
