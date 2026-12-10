use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    pub id: u64,
    pub media_type: String, // "movie" | "tv"
    pub title: String,
    pub overview: String,
    pub poster_url: Option<String>,
    pub backdrop_url: Option<String>,
    pub release_date: Option<String>,
    pub year: Option<String>,
    pub rating: f64,
    pub vote_count: u64,
    pub genre_ids: Vec<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeFeed {
    pub hero: Option<MediaItem>,
    pub featured: Vec<MediaItem>,
    pub trending_all: Vec<MediaItem>,
    pub trending_movies: Vec<MediaItem>,
    pub trending_tv: Vec<MediaItem>,
    pub top_rated_movies: Vec<MediaItem>,
    pub top_rated_tv: Vec<MediaItem>,
    pub now_playing: Vec<MediaItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CastMember {
    pub id: u64,
    pub name: String,
    pub character: String,
    pub profile_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonSummary {
    pub season_number: u32,
    pub name: String,
    pub episode_count: u32,
    pub air_date: Option<String>,
    pub poster_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeItem {
    pub episode_number: u32,
    pub season_number: u32,
    pub name: String,
    pub overview: String,
    pub still_url: Option<String>,
    pub air_date: Option<String>,
    pub runtime: Option<u32>,
    pub rating: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaDetail {
    pub id: u64,
    pub media_type: String,
    pub imdb_id: Option<String>,
    pub title: String,
    pub tagline: Option<String>,
    pub overview: String,
    pub poster_url: Option<String>,
    pub backdrop_url: Option<String>,
    pub logo_url: Option<String>,
    pub release_date: Option<String>,
    pub year: Option<String>,
    pub runtime: Option<u32>,
    pub rating: f64,
    pub vote_count: u64,
    pub genres: Vec<String>,
    pub cast: Vec<CastMember>,
    pub seasons: Vec<SeasonSummary>,
    pub recommendations: Vec<MediaItem>,
    pub trailer_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamSource {
    pub id: String,
    pub info_hash: String,
    pub file_idx: Option<usize>,
    pub title: String,
    pub provider: String,
    pub quality: String,      // "4K", "1080p", "720p", "SD"
    pub hdr: Option<String>,  // "DV + HDR", "DV", "HDR10+", "HDR"
    pub codec: Option<String>,// "HEVC", "AV1", "H.264"
    pub audio: Option<String>,// "Atmos", "DDP5.1", "DTS", "AAC"
    pub size_label: Option<String>,
    pub size_bytes: Option<u64>,
    pub seeders: u32,
    pub filename: Option<String>,
    pub score: i64,
    pub is_browser_friendly: bool,
    pub trackers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveStreamInfo {
    pub info_hash: String,
    pub file_idx: usize,
    pub file_name: String,
    pub file_size: u64,
    pub stream_url: String,
    pub downloaded_bytes: u64,
    pub download_speed_mbps: f64,
    pub peers_live: usize,
    pub progress_pct: f64,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalSubtitle {
    pub id: String,
    pub provider: String,
    pub lang_code: String,
    pub display_name: String,
    pub url: String,
    pub score: i32,
}