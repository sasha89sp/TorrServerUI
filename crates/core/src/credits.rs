/// Open-source project acknowledgement entry displayed in the About view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenSourceCredit {
    pub name: &'static str,
    pub author: &'static str,
    pub role_ru: &'static str,
    pub role_en: &'static str,
    pub license: &'static str,
    pub url: &'static str,
}

/// Curated list of foundational projects and Rust crates powering AsrX.
pub const OPEN_SOURCE_CREDITS: &[OpenSourceCredit] = &[
    OpenSourceCredit {
        name: "TorrServer MatriX",
        author: "YouROK",
        role_ru: "Локальный стриминг торрентов в реальном времени и DLNA-сервер",
        role_en: "Local real-time torrent streaming engine & DLNA server",
        license: "GPL-3.0",
        url: "https://github.com/YouROK/TorrServer",
    },
    OpenSourceCredit {
        name: "librqbit",
        author: "ikatson",
        role_ru: "Встроенный BitTorrent-движок на Rust для офлайн-загрузок, музыки и сидирования",
        role_en: "Embedded Rust BitTorrent engine for offline downloads, music, and seeding",
        license: "Apache-2.0",
        url: "https://github.com/ikatson/rqbit",
    },
    OpenSourceCredit {
        name: "AmneziaWG / AmneziaVPN",
        author: "AmneziaVPN Team",
        role_ru: "Протокол обфускации WireGuard и локальный прокси для обхода блокировок",
        role_en: "Obfuscated WireGuard protocol & local censorship-bypass proxy",
        license: "MIT / GPL-2.0",
        url: "https://github.com/amnezia-vpn/amneziawg-go",
    },
    OpenSourceCredit {
        name: "Arti / The Tor Project",
        author: "The Tor Project",
        role_ru: "Встроенный On-Demand клиент сети Tor на Rust и доступ к .onion-зеркалам",
        role_en: "Embedded On-Demand Rust Tor client and .onion mirror access",
        license: "MIT / Apache-2.0",
        url: "https://gitlab.torproject.org/tpo/core/arti",
    },
    OpenSourceCredit {
        name: "aria2",
        author: "Tatsuhiro Tsujikawa",
        role_ru: "Опциональный внешний загрузчик HTTP/BitTorrent через JSON-RPC",
        role_en: "Optional external HTTP/BitTorrent download manager via JSON-RPC",
        license: "GPL-2.0",
        url: "https://github.com/aria2/aria2",
    },
    OpenSourceCredit {
        name: "Slint UI & Rust",
        author: "SixtyFPS GmbH & Rust Foundation",
        role_ru: "Нативный кроссплатформенный UI-фреймворк и системный язык программирования",
        role_en: "Native cross-platform UI toolkit and systems programming language",
        license: "MIT / Apache-2.0 / GPL-3.0",
        url: "https://slint.dev",
    },
    OpenSourceCredit {
        name: "JacRed / Lampa",
        author: "Lampa & JacRed Community",
        role_ru: "Агрегация торрент-индексаторов и совместимость локального моста с ТВ",
        role_en: "Torrent indexer aggregation and LAN bridge compatibility for smart TVs",
        license: "MIT / Open Source",
        url: "https://github.com/tsynik/JacRed",
    },
    OpenSourceCredit {
        name: "boringtun & smoltcp",
        author: "Cloudflare & smoltcp Contributors",
        role_ru: "Userspace WireGuard и встроенный TCP/IP-стек для бестуннельного SOCKS5h",
        role_en: "Userspace WireGuard crypto & embedded TCP/IP stack for TUN-free SOCKS5h",
        license: "BSD-3-Clause / 0BSD",
        url: "https://github.com/cloudflare/boringtun",
    },
    OpenSourceCredit {
        name: "symphonia, rodio & lofty",
        author: "RustAudio & Serial-ATA",
        role_ru: "Декодирование FLAC/MP3/AAC/Opus, вывод звука и чтение ID3/FLAC-тегов и обложек",
        role_en: "FLAC/MP3/AAC/Opus decoding, audio output, and audio tag/cover parsing",
        license: "MIT / Apache-2.0 / MPL-2.0",
        url: "https://github.com/RustAudio/rodio",
    },
];
