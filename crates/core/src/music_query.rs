use crate::music::{
    MusicDiscoveryLevel, MusicGenre, MusicLanguageFilter, MusicSubgenre, MusicTasteEntry,
    MusicVibeFilter, MusicWaveFilter,
};

fn genre_seed_queries(genre: MusicGenre, lang: MusicLanguageFilter) -> &'static [&'static str] {
    match (genre, lang) {
        (MusicGenre::Rock, MusicLanguageFilter::Russian) => &[
            "русский рок альбом",
            "кино ддт би-2 сплин",
            "земфира агата кристи мумий тролль",
            "короли и шут ария наутилус",
        ],
        (MusicGenre::Rock, _) => &[
            "rock album discography",
            "alternative rock album",
            "classic rock greatest hits",
            "hard rock album",
            "linkin park muse queen",
        ],
        (MusicGenre::Pop, MusicLanguageFilter::Russian) => &[
            "русский поп хиты альбом",
            "новинки русской музыки",
            "европа плюс русские хиты",
            "зиверт полина гагарина дима билан",
        ],
        (MusicGenre::Pop, _) => &[
            "pop hits album",
            "dance pop album",
            "dua lipa weeknd billie eilish",
            "top pop chart hits",
        ],
        (MusicGenre::Electronic, _) => &[
            "electronic music album",
            "deep house compilation",
            "synthwave retrowave album",
            "daft punk prodigy moby",
            "drum and bass liquid",
        ],
        (MusicGenre::RapHipHop, MusicLanguageFilter::Russian) => &[
            "русский рэп хип-хоп альбом",
            "баста каста скриптонит",
            "miyagi andy panda альбом",
        ],
        (MusicGenre::RapHipHop, _) => &[
            "hip hop rap album",
            "eminem kendrick lamar dr dre",
            "old school hip hop hits",
        ],
        (MusicGenre::JazzSoul, _) => &[
            "jazz soul album",
            "smooth jazz lounge",
            "frank sinatra ella fitzgerald",
            "blues soul funk album",
        ],
        (MusicGenre::Indie, MusicLanguageFilter::Russian) => &[
            "русский инди рок альбом",
            "молчат дома сирокко дайте танк",
            "indie pop russia album",
        ],
        (MusicGenre::Indie, _) => &[
            "indie rock album",
            "arctic monkeys tame impala radiohead",
            "dream pop indie alternative",
        ],
        (MusicGenre::Soundtracks, _) => &[
            "soundtrack ost album",
            "hans zimmer soundtrack",
            "музыка из фильмов ost",
            "game soundtrack ost",
        ],
        (MusicGenre::All, MusicLanguageFilter::Russian) => &[
            "русский рок хиты альбом",
            "русская музыка новинки",
            "лучшие русские альбомы",
            "русский инди поп альбом",
        ],
        (MusicGenre::All, MusicLanguageFilter::Foreign) => &[
            "rock pop greatest hits album",
            "electronic indie album",
            "billboard top hits album",
            "classic rock album",
        ],
        (MusicGenre::All, MusicLanguageFilter::Any) => &[
            "best hits album",
            "rock hits album",
            "electronic chill album",
            "indie alternative album",
            "soundtrack ost album",
            "русский рок альбом",
        ],
    }
}

fn subgenre_query(sub: MusicSubgenre) -> Option<&'static str> {
    match sub {
        MusicSubgenre::None => None,
        MusicSubgenre::Synthwave => Some("synthwave retrowave album"),
        MusicSubgenre::LoFi => Some("lo-fi chillhop beats album"),
        MusicSubgenre::Alternative => Some("alternative rock indie album"),
        MusicSubgenre::ClassicRock => Some("classic rock 70s 80s album"),
        MusicSubgenre::DeepHouse => Some("deep house chill house"),
        MusicSubgenre::RussianRock => Some("русский рок альбом"),
        MusicSubgenre::Retro8090 => Some("hits 80s 90s eurodance retro"),
        MusicSubgenre::Acoustic => Some("acoustic chill lounge album"),
    }
}

fn vibe_suffix(vibe: MusicVibeFilter) -> &'static str {
    match vibe {
        MusicVibeFilter::Any => "",
        MusicVibeFilter::Energetic => " drive energy",
        MusicVibeFilter::Calm => " chill relax",
        MusicVibeFilter::Road => " road rock hits",
    }
}

/// Smart Wave query planner: blends liked artists, similar artists (Deezer/iTunes/MusicBrainz),
/// separated Genre/Subgenre/Language/Vibe filters, and Familiarity ratio.
pub fn pick_smart_wave_query(
    filter: &MusicWaveFilter,
    tastes: &[MusicTasteEntry],
    similar_artists: &[String],
    seed: u64,
) -> (String, String) {
    let suffix = vibe_suffix(filter.vibe);

    if let Some(sub_q) = subgenre_query(filter.subgenre) {
        return (
            format!("{sub_q}{suffix}").trim().to_string(),
            format!("Поджанр: {}", filter.subgenre.label_ru()),
        );
    }

    let roll = seed.wrapping_mul(6364136223846793005).wrapping_add(1) % 100;
    let familiar_pct = filter.familiarity.familiar_percent();

    // Similar artists from Deezer Related / iTunes / MusicBrainz get top priority for organic discovery!
    if !similar_artists.is_empty() && filter.genre == MusicGenre::All {
        let use_similar = match filter.familiarity {
            MusicDiscoveryLevel::Explore50 => roll < 70,
            MusicDiscoveryLevel::Balanced75 => roll >= 35 && roll < 80,
            MusicDiscoveryLevel::Familiar85 => roll >= 55 && roll < 85,
        };
        if use_similar {
            let picked = &similar_artists[(seed as usize) % similar_artists.len()];
            return (
                format!("{picked} album"),
                format!("Похоже на ваши лайки: {picked}"),
            );
        }
    }

    if filter.genre != MusicGenre::All {
        let queries = genre_seed_queries(filter.genre, filter.language);
        let q = queries[(seed as usize) % queries.len()];
        return (
            format!("{q}{suffix}").trim().to_string(),
            format!("Волна: {}", filter.genre.label_ru()),
        );
    }

    let positive: Vec<&MusicTasteEntry> = tastes.iter().filter(|t| t.weight > 0.4).collect();
    if !positive.is_empty() && roll < familiar_pct {
        let top_n = positive.len().min(8);
        let picked = positive[(seed as usize) % top_n];
        if let Some(artist) = picked.tag.strip_prefix("artist:") {
            return (
                format!("{artist} discography"),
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
                    format!("{other}{suffix}").trim().to_string(),
                    format!("По вашему вкусу: {other}"),
                );
            }
        };
        let queries = genre_seed_queries(genre, filter.language);
        let q = queries[(seed as usize) % queries.len()];
        return (
            format!("{q}{suffix}").trim().to_string(),
            format!("По вашему вкусу: {}", picked.tag),
        );
    }

    let queries = genre_seed_queries(MusicGenre::All, filter.language);
    let q = queries[(seed as usize) % queries.len()];
    let reason = if positive.is_empty() {
        "Случайный микс".to_string()
    } else {
        "Новое открытие волны".to_string()
    };
    (format!("{q}{suffix}").trim().to_string(), reason)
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
