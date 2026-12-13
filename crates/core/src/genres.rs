use crate::search::SearchResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchGenreFilter {
    #[default]
    All,
    Action,
    Comedy,
    Thriller,
    Drama,
    SciFi,
    Horror,
    Animation,
    Detective,
    Documentary,
}

impl SearchGenreFilter {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Action,
            2 => Self::Comedy,
            3 => Self::Thriller,
            4 => Self::Drama,
            5 => Self::SciFi,
            6 => Self::Horror,
            7 => Self::Animation,
            8 => Self::Detective,
            9 => Self::Documentary,
            _ => Self::All,
        }
    }

    pub fn as_index(self) -> i32 {
        match self {
            Self::All => 0,
            Self::Action => 1,
            Self::Comedy => 2,
            Self::Thriller => 3,
            Self::Drama => 4,
            Self::SciFi => 5,
            Self::Horror => 6,
            Self::Animation => 7,
            Self::Detective => 8,
            Self::Documentary => 9,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Все жанры",
            Self::Action => "Боевик",
            Self::Comedy => "Комедия",
            Self::Thriller => "Триллер",
            Self::Drama => "Драма",
            Self::SciFi => "Фантастика",
            Self::Horror => "Ужасы",
            Self::Animation => "Мультфильм",
            Self::Detective => "Детектив",
            Self::Documentary => "Документальный",
        }
    }

    pub fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::All => &[],
            Self::Action => &["боевик", "action", "экшн", "экшен"],
            Self::Comedy => &["комеди", "comedy", "ситком", "юмор"],
            Self::Thriller => &["триллер", "thriller", "саспенс", "suspense"],
            Self::Drama => &["драма", "drama", "мелодрама"],
            Self::SciFi => &["фантастик", "sci-fi", "science fiction", "фэнтези", "fantasy", "киберпанк"],
            Self::Horror => &["ужас", "horror", "хоррор", "слэшер", "мистик"],
            Self::Animation => &["мульт", "аним", "animation", "anime", "pixar", "disney", "dreamworks"],
            Self::Detective => &["детектив", "detective", "криминал", "crime", "mystery", "нуар"],
            Self::Documentary => &["документ", "documentary", "биография", "научпоп", "bbc", "discovery", "national geographic"],
        }
    }
}

pub fn matches_search_genre(
    item: &SearchResult,
    metadata_genres: &[String],
    filter: SearchGenreFilter,
) -> bool {
    if filter == SearchGenreFilter::All {
        return true;
    }
    let keys = filter.keywords();
    for g in metadata_genres {
        let gl = g.to_lowercase();
        if keys.iter().any(|k| gl.contains(k)) {
            return true;
        }
    }
    let title_lower = item.title.to_lowercase();
    keys.iter().any(|k| title_lower.contains(k))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::SearchProvider;

    fn sample(title: &str) -> SearchResult {
        SearchResult {
            id: "1".into(),
            infohash: String::new(),
            title: title.into(),
            magnet: String::new(),
            topic_url: String::new(),
            provider: SearchProvider::RuTor,
            size_bytes: 1_000_000,
            seeds: 10,
            leeches: 1,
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
    fn matches_metadata_genres_and_title_keywords() {
        let s = sample("Дюна 2 (2024) 4K");
        assert!(matches_search_genre(&s, &["Фантастика".into(), "Драма".into()], SearchGenreFilter::SciFi));
        assert!(!matches_search_genre(&s, &["Комедия".into()], SearchGenreFilter::Horror));

        let doc = sample("BBC Планета Земля [Документальный] 2024");
        assert!(matches_search_genre(&doc, &[], SearchGenreFilter::Documentary));
    }
}
