/// Extracts numeric Kinopoisk ID from tracker HTML links or rating badges
/// (`kinopoisk.ru/film|series|level/1/film/<id>`, `rating.kinopoisk.ru/<id>.gif`, KP CDN posters).
pub fn extract_kp_id_from_html(html: &str) -> Option<u64> {
    let low = html.to_ascii_lowercase();
    let markers = [
        "kinopoisk.ru/film/",
        "kinopoisk.ru/series/",
        "kinopoisk.ru/level/1/film/",
        "rating.kinopoisk.ru/",
        "kp.yandex.net/images/film_big/",
        "kp.yandex.net/images/film/",
        "kinopoiskapiunofficial.tech/images/posters/kp/",
    ];
    for marker in markers {
        let mut search_from = 0usize;
        while let Some(rel) = low[search_from..].find(marker) {
            let start = search_from + rel + marker.len();
            let digits: String = low[start..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.len() >= 3 {
                if let Ok(id) = digits.parse::<u64>() {
                    if id >= 100 {
                        return Some(id);
                    }
                }
            }
            search_from = start;
        }
    }
    None
}

/// Extracts IMDb ID (`tt1234567`) from tracker HTML links (`imdb.com/title/tt...`).
pub fn extract_imdb_id_from_html(html: &str) -> Option<String> {
    let low = html.to_ascii_lowercase();
    for marker in ["imdb.com/title/tt", "imdb.com/ru/title/tt"] {
        let mut search_from = 0usize;
        while let Some(rel) = low[search_from..].find(marker) {
            let start = search_from + rel + marker.len();
            let digits: String = low[start..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if (6..=10).contains(&digits.len()) {
                return Some(format!("tt{digits}"));
            }
            search_from = start;
        }
    }
    None
}

/// Fallback plain-text extractor for tracker descriptions containing `Кинопоиск: 7.4` / `IMDb: 6.8`.
pub fn extract_text_ratings_from_html(html: &str) -> (Option<f32>, Option<f32>) {
    let plain = strip_html_to_lower_text(html);
    let kp = find_rating_after_labels(&plain, &["кинопоиск", "kinopoisk", "кп:", "кп "]);
    let imdb = find_rating_after_labels(&plain, &["imdb"]);
    (kp, imdb)
}

fn strip_html_to_lower_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len().min(65536));
    let mut in_tag = false;
    let mut prev_space = true;
    for ch in html.chars() {
        match ch {
            '<' => {
                in_tag = true;
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
            }
            '>' => in_tag = false,
            _ if in_tag => {}
            c if c.is_whitespace() => {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
            }
            c => {
                for lc in c.to_lowercase() {
                    out.push(lc);
                }
                prev_space = false;
            }
        }
    }
    out
}

fn find_rating_after_labels(text: &str, labels: &[&str]) -> Option<f32> {
    for label in labels {
        for (idx, _) in text.match_indices(label) {
            let window: String = text[idx + label.len()..].chars().take(28).collect();
            if let Some(val) = parse_first_decimal_rating(&window) {
                return Some(val);
            }
        }
    }
    None
}

fn parse_first_decimal_rating(window: &str) -> Option<f32> {
    let chars: Vec<char> = window.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            let int_len = i - start;
            if (int_len == 1 || int_len == 2)
                && i + 1 < chars.len()
                && (chars[i] == '.' || chars[i] == ',')
                && chars[i + 1].is_ascii_digit()
            {
                let frac_start = i + 1;
                let mut frac_end = frac_start;
                while frac_end < chars.len() && chars[frac_end].is_ascii_digit() {
                    frac_end += 1;
                }
                let next_is_dot = frac_end < chars.len() && chars[frac_end] == '.';
                if (1..=3).contains(&(frac_end - frac_start)) && !next_is_dot {
                    let int_s: String = chars[start..i].iter().collect();
                    let frac_s: String = chars[frac_start..frac_end].iter().collect();
                    if let Ok(v) = format!("{int_s}.{frac_s}").parse::<f32>() {
                        if (1.0..=10.0).contains(&v) {
                            return Some(v);
                        }
                    }
                }
                i = frac_end;
                continue;
            }
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tracker_html_ids_and_ratings() {
        assert_eq!(
            extract_kp_id_from_html(r#"<a href="https://www.kinopoisk.ru/series/505898/">KP</a>"#),
            Some(505898)
        );
        assert_eq!(
            extract_kp_id_from_html(r#"<img src="https://rating.kinopoisk.ru/5384123.gif" />"#),
            Some(5384123)
        );
        assert_eq!(
            extract_kp_id_from_html(
                r#"<a href="https://www.kinopoisk.ru/level/1/film/1234567/">Old</a>"#
            ),
            Some(1234567)
        );
        assert_eq!(
            extract_imdb_id_from_html(r#"<a href="https://www.imdb.com/title/tt31015344/">IMDb</a>"#),
            Some("tt31015344".to_string())
        );
        let (kp, imdb) = extract_text_ratings_from_html(
            "<b>Рейтинг:</b> Кинопоиск: 7.4 (5 120) / IMDb: 6,8 • Дата: 05.12.2026",
        );
        assert!((kp.unwrap() - 7.4).abs() < 0.01);
        assert!((imdb.unwrap() - 6.8).abs() < 0.01);
    }
}
