/// Transliterates Russian Cyrillic into normalized ASCII Latin for filename matching
/// (e.g. "Знаешь ли ты" <-> "Znaesh li ty").
pub fn transliterate_cyrillic_to_latin(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for ch in input.to_lowercase().chars() {
        match ch {
            'а' => out.push('a'),
            'б' => out.push('b'),
            'в' => out.push('v'),
            'г' => out.push('g'),
            'д' => out.push('d'),
            'е' | 'ё' | 'э' => out.push('e'),
            'ж' => out.push_str("zh"),
            'з' => out.push('z'),
            'и' | 'й' | 'ы' => out.push('i'),
            'к' => out.push('k'),
            'л' => out.push('l'),
            'м' => out.push('m'),
            'н' => out.push('n'),
            'о' => out.push('o'),
            'п' => out.push('p'),
            'р' => out.push('r'),
            'с' => out.push('s'),
            'т' => out.push('t'),
            'у' => out.push('u'),
            'ф' => out.push('f'),
            'х' => out.push_str("kh"),
            'ц' => out.push_str("ts"),
            'ч' => out.push_str("ch"),
            'ш' => out.push_str("sh"),
            'щ' => out.push_str("shch"),
            'ъ' | 'ь' => {}
            'ю' => out.push_str("yu"),
            'я' => out.push_str("ya"),
            other => out.push(other),
        }
    }
    out
}

pub fn normalize_match_tokens(s: &str) -> Vec<String> {
    let mut norm = transliterate_cyrillic_to_latin(s);
    norm = norm
        .replace("shch", "sh")
        .replace("iy", "i")
        .replace("yi", "i")
        .replace("yy", "i")
        .replace("y", "i")
        .replace("j", "i")
        .replace("kh", "h")
        .replace("ks", "x");
    norm.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

/// Strips noisy chart/release metadata such as `(feat. ...)`, `[Explicit]`, `(Official Audio)`,
/// trailing `feat. ...` suffixes, and `- Single` while keeping core song/remix words intact.
pub fn strip_track_noise(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '(' || ch == '[' || ch == '{' {
            let close = match ch {
                '(' => ')',
                '[' => ']',
                _ => '}',
            };
            if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == close) {
                let inner: String = chars[i + 1..i + 1 + rel_end].iter().collect();
                let low = inner.to_ascii_lowercase();
                let is_noise = [
                    "feat", "ft.", "ft ", "with ", "prod", "explicit", "clean", "official",
                    "audio", "video", "lyric", "visualizer", "hd", "hq", "4k", "bonus",
                    "single", "radio", "album", "original", "version", "edit", "remaster",
                    "live", "acoustic", "клип", "аудио", "версия", "текст", "премьера",
                ]
                .iter()
                .any(|kw| low.contains(kw));
                if is_noise {
                    i += rel_end + 2;
                    continue;
                }
            }
        }
        out.push(ch);
        i += 1;
    }

    let trimmed = out.trim();
    let lower = trimmed.to_ascii_lowercase();
    let mut cut_at = trimmed.len();
    for marker in [" feat.", " feat ", " ft.", " ft ", " prod.", " - single"] {
        if let Some(pos) = lower.find(marker) {
            cut_at = cut_at.min(pos);
        }
    }
    while cut_at > 0 && !trimmed.is_char_boundary(cut_at) {
        cut_at -= 1;
    }
    let res = trimmed[..cut_at]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if res.is_empty() {
        raw.trim().to_string()
    } else {
        res
    }
}

/// Builds a normalized search query from chart `artist` and `title` without noisy tags/punctuation.
pub fn clean_music_search_query(artist: &str, title: &str) -> String {
    let clean_artist = strip_track_noise(artist)
        .replace([',', '&', '/', ';'], " ");
    let clean_title = strip_track_noise(title);
    let a_words: Vec<&str> = clean_artist
        .split_whitespace()
        .filter(|w| !matches!(w.to_ascii_lowercase().as_str(), "x" | "vs" | "и"))
        .take(3)
        .collect();
    let combined = if a_words.is_empty() {
        clean_title
    } else if clean_title.is_empty() {
        a_words.join(" ")
    } else {
        format!("{} {}", a_words.join(" "), clean_title)
    };
    combined.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn score_track_pair(
    track_title: &str,
    track_artist: &str,
    file_name: &str,
    target_title: &str,
    target_artist: &str,
) -> i32 {
    let target_title_tokens = normalize_match_tokens(target_title);
    if target_title_tokens.is_empty() {
        return 0;
    }
    let cand_title_joined = normalize_match_tokens(track_title).join(" ");
    let cand_file_joined = normalize_match_tokens(file_name).join(" ");
    let target_title_joined = target_title_tokens.join(" ");

    let cand_title_tokens = normalize_match_tokens(track_title);
    let cand_file_tokens = normalize_match_tokens(file_name);

    let title_exact = !target_title_joined.is_empty() && cand_title_joined == target_title_joined;
    let title_phrase = !target_title_joined.is_empty()
        && (cand_title_joined.contains(&target_title_joined)
            || cand_file_joined.contains(&target_title_joined));

    let matched_tokens = target_title_tokens
        .iter()
        .filter(|tok| {
            cand_title_tokens
                .iter()
                .any(|c| c == *tok || c.starts_with(tok.as_str()))
                || cand_file_tokens
                    .iter()
                    .any(|c| c == *tok || c.starts_with(tok.as_str()))
        })
        .count();

    let all_tokens_match = matched_tokens == target_title_tokens.len();
    let needed = if target_title_tokens.len() <= 2 {
        target_title_tokens.len()
    } else {
        target_title_tokens.len().saturating_sub(1)
    };
    if !title_exact && !title_phrase && !all_tokens_match && matched_tokens < needed {
        return 0;
    }

    let mut score: i32 = 100;
    if title_exact {
        score += 120;
    } else if title_phrase {
        score += 70;
    } else if all_tokens_match {
        score += 45;
    }

    let artist_tokens = normalize_match_tokens(target_artist);
    if !artist_tokens.is_empty() {
        let cand_artist_tokens = normalize_match_tokens(track_artist);
        let artist_hit = artist_tokens.iter().any(|at| {
            cand_artist_tokens
                .iter()
                .any(|c| c == at || c.contains(at.as_str()))
                || cand_title_tokens.iter().any(|c| c == at)
                || cand_file_tokens.iter().any(|c| c == at)
        });
        if artist_hit {
            score += 60;
        }
    }
    score
}

/// Scores how well a candidate track `(track_title, track_artist, file_name)` matches
/// an explicit target song `(target_title, target_artist)`.
/// Returns `0` if the track title does not actually match the requested song.
pub fn music_track_match_score(
    track_title: &str,
    track_artist: &str,
    file_name: &str,
    target_title: &str,
    target_artist: &str,
) -> i32 {
    let exact = score_track_pair(track_title, track_artist, file_name, target_title, target_artist);
    if exact > 0 {
        return exact;
    }
    let stripped_target = strip_track_noise(target_title);
    let stripped_cand = strip_track_noise(track_title);
    let stripped_artist = strip_track_noise(target_artist);
    if stripped_target != target_title.trim() || stripped_cand != track_title.trim() {
        let fallback = score_track_pair(
            &stripped_cand,
            track_artist,
            file_name,
            &stripped_target,
            &stripped_artist,
        );
        if fallback > 0 {
            return (fallback - 10).max(1);
        }
    }
    0
}

/// Scores how well a track matches a free-text user search query (such as "максим знаешь ли ты")
/// so relevant tracks float to the top when expanding a compilation or discography.
pub fn music_query_track_relevance(
    track_title: &str,
    track_artist: &str,
    file_name: &str,
    query: &str,
) -> i32 {
    let q_tokens = normalize_match_tokens(query);
    if q_tokens.is_empty() {
        return 0;
    }
    let hay: Vec<String> = normalize_match_tokens(&format!("{track_artist} {track_title} {file_name}"));
    let hits = q_tokens
        .iter()
        .filter(|qt| hay.iter().any(|h| h == *qt || h.starts_with(qt.as_str())))
        .count();
    hits as i32 * 50 + if hits == q_tokens.len() { 100 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_translit_and_rejects_unrelated_album_track() {
        assert!(
            music_track_match_score(
                "Znaesh li ty",
                "MakSim",
                "03_MakSim_-_Znaesh_li_ty.mp3",
                "Знаешь ли ты",
                "Максим"
            ) > 0
        );
        assert_eq!(
            music_track_match_score(
                "Я иду по улице",
                "Максим",
                "01_Я_иду_по_улице.mp3",
                "Знаешь ли ты",
                "Максим"
            ),
            0
        );
    }

    #[test]
    fn matches_chart_noise_feat_and_explicit_tags() {
        assert!(
            music_track_match_score(
                "VILLIAN - ДИНАСТИЯ (Official Audio)",
                "VILLIAN - Topic",
                "dinastiya.m4a",
                "ДИНАСТИЯ [Explicit]",
                "VILLIAN"
            ) > 0
        );
        assert!(
            music_track_match_score(
                "Ночной город",
                "Артист",
                "night_city.mp3",
                "Ночной город (feat. Гость)",
                "Артист, Гость"
            ) > 0
        );
        assert_eq!(
            clean_music_search_query("Артист, Гость", "Ночной город (feat. Друг) [Explicit]"),
            "Артист Гость Ночной город"
        );
    }
}
