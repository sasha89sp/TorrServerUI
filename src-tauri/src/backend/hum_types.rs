//! Shared DTO structures for Hum (YouTube Music search, browse, radio, resolved streams).

use serde::{Deserialize, Serialize};

use crate::backend::music_resolve::format_dur_mmss;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumTrack {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub album: String,
    pub album_id: Option<String>,
    pub duration: String,
    pub duration_sec: u64,
    pub cover_url: String,
    pub source: String,
    pub playlist_id: Option<String>,
    pub liked: bool,
}

impl HumTrack {
    #[allow(clippy::too_many_arguments)]
    pub fn minimal(
        video_id: String,
        title: String,
        artist: String,
        album: String,
        duration_sec: u64,
        cover_url: String,
        source: String,
        liked: bool,
    ) -> Self {
        Self {
            video_id,
            title,
            artist,
            artist_id: None,
            album,
            album_id: None,
            duration: if duration_sec > 0 { format_dur_mmss(duration_sec) } else { "—".to_string() },
            duration_sec,
            cover_url,
            source,
            playlist_id: None,
            liked,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumAlbum {
    pub browse_id: String,
    pub title: String,
    pub artist: String,
    pub year: String,
    pub cover_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumArtist {
    pub browse_id: String,
    pub name: String,
    pub subscribers: String,
    pub cover_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumPlaylist {
    pub browse_id: String,
    pub title: String,
    pub author: String,
    pub item_count: String,
    pub cover_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumSearchResult {
    pub query: String,
    pub filter: String,
    pub proxy_used: String,
    pub tracks: Vec<HumTrack>,
    pub albums: Vec<HumAlbum>,
    pub artists: Vec<HumArtist>,
    pub playlists: Vec<HumPlaylist>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumBrowseResult {
    pub browse_id: String,
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub cover_url: String,
    pub tracks: Vec<HumTrack>,
    pub albums: Vec<HumAlbum>,
    pub playlists: Vec<HumPlaylist>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumStreamResult {
    pub video_id: String,
    pub url: String,
    pub mime_type: String,
    pub bitrate: u32,
    pub duration_sec: u64,
    pub client_used: String,
    pub proxy_used: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumProxyInfo {
    pub mode: String,
    pub label: String,
    pub proxy_url: Option<String>,
}
