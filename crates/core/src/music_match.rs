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
                || cand_file_tokens.iter().any(|c| c == at)
        });
        if artist_hit {
            score += 60;
        }
    }
    score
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
}
