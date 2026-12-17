use crate::music::{
    MusicDiscoveryLevel, MusicGenre, MusicLanguageFilter, MusicSubgenre, MusicTasteEntry,
    MusicVibeFilter, MusicWaveFilter,
};

fn genre_seed_queries(genre: MusicGenre, lang: MusicLanguageFilter) -> &'static [&'static str] {
    match (genre, lang) {
        (MusicGenre::Rock, MusicLanguageFilter::Russian) => &[
            "русский рок",
            "кино",
            "ддт",
            "би-2",
            "сплин",
            "земфира",
            "король и шут",
            "ария",
        ],
        (MusicGenre::Rock, _) => &[
            "rock",
            "linkin park",
            "queen",
            "muse",
            "metallica",
            "nirvana",
            "pink floyd",
        ],
        (MusicGenre::Pop, MusicLanguageFilter::Russian) => &[
            "русская поп музыка",
            "максим",
            "зиверт",
            "руки вверх",
            "полина гагарина",
            "дима билан",
        ],
        (MusicGenre::Pop, _) => &[
            "pop hits",
            "dua lipa",
            "the weeknd",
            "billie eilish",
            "adele",
            "coldplay",
        ],
        (MusicGenre::Electronic, _) => &[
            "deep house",
            "electronic",
            "synthwave",
            "daft punk",
            "the prodigy",
            "moby",
            "drum and bass",
        ],
        (MusicGenre::RapHipHop, MusicLanguageFilter::Russian) => &[
            "русский рэп",
            "баста",
            "скриптонит",
            "miyagi",
            "каста",
        ],
        (MusicGenre::RapHipHop, _) => &[
            "hip hop",
            "eminem",
            "kendrick lamar",
            "dr dre",
            "50 cent",
        ],
        (MusicGenre::JazzSoul, _) => &[
            "jazz",
            "soul",
            "blues",
            "frank sinatra",
            "ella fitzgerald",
        ],
        (MusicGenre::Indie, MusicLanguageFilter::Russian) => &[
            "молчат дома",
            "дайте танк",
            "инди рок",
            "сироткин",
        ],
        (MusicGenre::Indie, _) => &[
            "indie rock",
            "arctic monkeys",
            "tame impala",
            "radiohead",
            "florence",
        ],
        (MusicGenre::Soundtracks, _) => &[
            "soundtrack",
            "hans zimmer",
            "ost",
            "ludovico einaudi",
            "музыка из фильмов",
        ],
        (MusicGenre::All, MusicLanguageFilter::Russian) => &[
            "русский рок",
            "кино",
            "баста",
            "земфира",
            "русская музыка",
            "максим",
        ],
        (MusicGenre::All, MusicLanguageFilter::Foreign) => &[
            "rock",
            "daft punk",
            "linkin park",
            "the weeknd",
            "deep house",
            "queen",
        ],
        (MusicGenre::All, MusicLanguageFilter::Any) => &[
            "русский рок",
            "rock",
            "deep house",
            "linkin park",
            "кино",
            "the weeknd",
            "daft punk",
            "soundtrack",
        ],
    }
}

fn subgenre_query(sub: MusicSubgenre) -> Option<&'static str> {
    match sub {
        MusicSubgenre::None => None,
        MusicSubgenre::Synthwave => Some("synthwave"),
        MusicSubgenre::LoFi => Some("chillout lounge"),
        MusicSubgenre::Alternative => Some("alternative rock"),
        MusicSubgenre::ClassicRock => Some("classic rock"),
        MusicSubgenre::DeepHouse => Some("deep house"),
        MusicSubgenre::RussianRock => Some("русский рок"),
        MusicSubgenre::Retro8090 => Some("hits 80 90"),
        MusicSubgenre::Acoustic => Some("acoustic"),
    }
}

fn vibe_query(vibe: MusicVibeFilter, lang: MusicLanguageFilter, seed: u64) -> Option<&'static str> {
    let ru = matches!(lang, MusicLanguageFilter::Russian);
    match vibe {
        MusicVibeFilter::Any => None,
        MusicVibeFilter::Energetic => Some(if ru {
            ["король и шут", "ленинград", "баста"][(seed as usize) % 3]
        } else {
            ["the prodigy", "pendulum", "metallica"][(seed as usize) % 3]
        }),
        MusicVibeFilter::Calm => Some(if ru {
            ["кино", "земфира", "сироткин"][(seed as usize) % 3]
        } else {
            ["ludovico einaudi", "moby", "jazz"][(seed as usize) % 3]
        }),
        MusicVibeFilter::Road => Some(if ru {
            ["би-2", "сплин", "ддт"][(seed as usize) % 3]
        } else {
            ["queen", "ac dc", "depeche mode"][(seed as usize) % 3]
        }),
    }
}

pub fn pick_smart_wave_query(
    filter: &MusicWaveFilter,
    tastes: &[MusicTasteEntry],
    similar_artists: &[String],
    seed: u64,
) -> (String, String) {
    pick_smart_wave_query_with_chart(filter, tastes, similar_artists, &[], seed)
}

/// Enhanced Wave query planner: blends liked artists, similar artists, fresh Yandex Music
/// chart hits, separated Genre/Subgenre/Language/Vibe filters, and Familiarity ratio.
pub fn pick_smart_wave_query_with_chart(
    filter: &MusicWaveFilter,
    tastes: &[MusicTasteEntry],
    similar_artists: &[String],
    chart_artists: &[String],
    seed: u64,
) -> (String, String) {
    if let Some(sub_q) = subgenre_query(filter.subgenre) {
        return (
            sub_q.to_string(),
            format!("Поджанр: {}", filter.subgenre.label_ru()),
        );
    }

    let roll = seed.wrapping_mul(6364136223846793005).wrapping_add(1) % 100;
    let familiar_pct = filter.familiarity.familiar_percent();

    // Similar artists from Deezer Related / iTunes / MusicBrainz get top priority for organic discovery!
    if !similar_artists.is_empty() && filter.genre == MusicGenre::All {
        let use_similar = match filter.familiarity {
            MusicDiscoveryLevel::Explore50 => roll < 58,
            MusicDiscoveryLevel::Balanced75 => roll >= 32 && roll < 74,
            MusicDiscoveryLevel::Familiar85 => roll >= 52 && roll < 80,
        };
        if use_similar {
            let picked = &similar_artists[(seed as usize) % similar_artists.len()];
            return (
                picked.trim().to_string(),
                format!("Похоже на ваши лайки: {picked}"),
            );
        }
    }

    // Mix fresh hits from Yandex Music chart when exploring broadly or balancing discovery.
    if !chart_artists.is_empty()
        && matches!(filter.genre, MusicGenre::All | MusicGenre::Pop | MusicGenre::RapHipHop)
        && !matches!(filter.language, MusicLanguageFilter::Foreign)
        && roll >= 78
        && roll < 94
    {
        let idx = ((seed / 3) as usize) % chart_artists.len();
        let picked = chart_artists[idx].trim();
        if !picked.is_empty() {
            return (picked.to_string(), format!("Из Топа Яндекс Музыки: {picked}"));
        }
    }

    if filter.genre != MusicGenre::All {
        let queries = genre_seed_queries(filter.genre, filter.language);
        let q = queries[(seed as usize) % queries.len()];
        return (q.to_string(), format!("Волна: {}", filter.genre.label_ru()));
    }

    let positive: Vec<&MusicTasteEntry> = tastes.iter().filter(|t| t.weight > 0.4).collect();
    if !positive.is_empty() && roll < familiar_pct {
        let top_n = positive.len().min(12);
        let picked = positive[((seed.wrapping_mul(7)) as usize) % top_n];
        if let Some(artist) = picked.tag.strip_prefix("artist:") {
            return (
                artist.trim().to_string(),
                format!("По вашему вкусу: {artist}"),
            );
        }
        let genre = match picked.tag.as_str() {
            "Рок" => MusicGenre::Rock,
            "Поп" => MusicGenre::Pop,
            "Электроника" => MusicGenre::Electronic,
            "Рэп/Хип-хоп" => MusicGenre::RapHipHop,
            "Джаз/Соул" => MusicGenre::JazzSoul,
            "Инди" => MusicGenre::Indie,
            "Саундтреки" => MusicGenre::Soundtracks,
            other => {
                return (
                    other.trim().to_string(),
                    format!("По вашему вкусу: {other}"),
                );
            }
        };
        let queries = genre_seed_queries(genre, filter.language);
        let q = queries[(seed as usize) % queries.len()];
        return (q.to_string(), format!("По вашему вкусу: {}", picked.tag));
    }

    if let Some(vq) = vibe_query(filter.vibe, filter.language, seed) {
        return (
            vq.to_string(),
            format!("Настроение: {}", filter.vibe.label_ru()),
        );
    }

    let queries = genre_seed_queries(MusicGenre::All, filter.language);
    let q = queries[(seed as usize) % queries.len()];
    let reason = if positive.is_empty() {
        "Случайный микс".to_string()
    } else {
        "Новое открытие волны".to_string()
    };
    (q.to_string(), reason)
}

/// Legacy signature preserved for compatibility.
pub fn pick_next_wave_query(
    mood: MusicGenre,
    tastes: &[MusicTasteEntry],
    discovery: MusicDiscoveryLevel,
    seed: u64,
) -> (String, String) {
    let filter = MusicWaveFilter {
        genre: mood,
        familiarity: discovery,
        ..Default::default()
    };
    pick_smart_wave_query(&filter, tastes, &[], seed)
}
