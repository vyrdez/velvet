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
    #[serde(default)]
    pub certification: Option<String>,
    #[serde(default)]
    pub imdb_rating: Option<f64>,
    #[serde(default)]
    pub imdb_votes: Option<u64>,
}

impl MediaItem {
    pub fn is_animation(&self) -> bool {
        self.genre_ids.contains(&16)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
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
    #[serde(default)]
    pub popular_movies: Vec<MediaItem>,
    #[serde(default)]
    pub popular_tv: Vec<MediaItem>,
    #[serde(default)]
    pub action_movies: Vec<MediaItem>,
    #[serde(default)]
    pub scifi_movies: Vec<MediaItem>,
    #[serde(default)]
    pub comedy_movies: Vec<MediaItem>,
    #[serde(default)]
    pub drama_crime_movies: Vec<MediaItem>,
    #[serde(default)]
    pub horror_mystery_movies: Vec<MediaItem>,
    #[serde(default)]
    pub anime_movies: Vec<MediaItem>,
    #[serde(default)]
    pub crime_drama_tv: Vec<MediaItem>,
    #[serde(default)]
    pub scifi_fantasy_tv: Vec<MediaItem>,
    #[serde(default)]
    pub comedy_tv: Vec<MediaItem>,
    #[serde(default)]
    pub action_adventure_tv: Vec<MediaItem>,
    #[serde(default)]
    pub mystery_tv: Vec<MediaItem>,
    #[serde(default)]
    pub anime_tv: Vec<MediaItem>,
    #[serde(default)]
    pub thriller_movies: Vec<MediaItem>,
    #[serde(default)]
    pub fantasy_adventure_movies: Vec<MediaItem>,
    #[serde(default)]
    pub medieval_fantasy_movies: Vec<MediaItem>,
    #[serde(default)]
    pub medieval_fantasy_tv: Vec<MediaItem>,
    #[serde(default)]
    pub romance_movies: Vec<MediaItem>,
    #[serde(default)]
    pub classics_movies: Vec<MediaItem>,
    #[serde(default)]
    pub international_movies: Vec<MediaItem>,
    #[serde(default)]
    pub documentary_movies: Vec<MediaItem>,
    #[serde(default)]
    pub kdrama_intl_tv: Vec<MediaItem>,
    #[serde(default)]
    pub thriller_tv: Vec<MediaItem>,
    #[serde(default)]
    pub docuseries_tv: Vec<MediaItem>,
    #[serde(default)]
    pub miniseries_tv: Vec<MediaItem>,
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
    #[serde(default)]
    pub imdb_rating: Option<f64>,
    #[serde(default)]
    pub imdb_votes: Option<u64>,
    pub vote_count: u64,
    pub genres: Vec<String>,
    pub cast: Vec<CastMember>,
    pub seasons: Vec<SeasonSummary>,
    pub recommendations: Vec<MediaItem>,
    pub trailer_key: Option<String>,
    #[serde(default)]
    pub certification: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DebridProvider {
    RealDebrid,
    TorBox,
    AllDebrid,
}

impl DebridProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RealDebrid => "real_debrid",
            Self::TorBox => "torbox",
            Self::AllDebrid => "alldebrid",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::RealDebrid => "Real-Debrid",
            Self::TorBox => "TorBox",
            Self::AllDebrid => "AllDebrid",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let norm: String = raw
            .trim()
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        match norm.as_str() {
            "realdebrid" | "rd" => Some(Self::RealDebrid),
            "torbox" | "tb" => Some(Self::TorBox),
            "alldebrid" | "ad" => Some(Self::AllDebrid),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkipSegmentKind {
    Intro,
    Recap,
    Credits,
}

impl SkipSegmentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Intro => "intro",
            Self::Recap => "recap",
            Self::Credits => "credits",
        }
    }

    pub fn from_db_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "intro" | "op" | "opening" => Some(Self::Intro),
            "recap" | "previously" => Some(Self::Recap),
            "credits" | "ed" | "ending" | "outro" => Some(Self::Credits),
            _ => None,
        }
    }

    pub fn button_label(self) -> &'static str {
        match self {
            Self::Intro => "Skip Intro",
            Self::Recap => "Skip Recap",
            Self::Credits => "Skip Credits",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntroSegment {
    pub kind: SkipSegmentKind,
    pub start_ms: u64,
    pub end_ms: u64,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterMarker {
    pub title: String,
    pub time_secs: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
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
    #[serde(default)]
    pub direct_url: Option<String>,
    #[serde(default)]
    pub is_debrid_cached: bool,
    #[serde(default)]
    pub debrid_provider: Option<DebridProvider>,
    #[serde(default)]
    pub dub_langs: Vec<String>,
    #[serde(default)]
    pub is_multi_audio: bool,
    #[serde(default)]
    pub release_group: Option<String>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserRating {
    NotForMe,
    Like,
    Love,
}

impl UserRating {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotForMe => "not_for_me",
            Self::Like => "like",
            Self::Love => "love",
        }
    }

    pub fn from_db_str(s: &str) -> Option<Self> {
        match s.trim() {
            "not_for_me" => Some(Self::NotForMe),
            "like" => Some(Self::Like),
            "love" => Some(Self::Love),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::NotForMe => "Not for me",
            Self::Like => "I like this",
            Self::Love => "Love this!",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignalKind {
    Completed,
    Partial,
    Abandoned,
    Love,
    Like,
    NotForMe,
    MyList,
    Rewatch,
    DetailDwell,
    TrailerWatch,
    NotInterested,
}

impl SignalKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Partial => "partial",
            Self::Abandoned => "abandoned",
            Self::Love => "love",
            Self::Like => "like",
            Self::NotForMe => "not_for_me",
            Self::MyList => "my_list",
            Self::Rewatch => "rewatch",
            Self::DetailDwell => "detail_dwell",
            Self::TrailerWatch => "trailer_watch",
            Self::NotInterested => "not_interested",
        }
    }

    pub fn from_db_str(s: &str) -> Option<Self> {
        match s.trim() {
            "completed" => Some(Self::Completed),
            "partial" => Some(Self::Partial),
            "abandoned" => Some(Self::Abandoned),
            "love" => Some(Self::Love),
            "like" => Some(Self::Like),
            "not_for_me" => Some(Self::NotForMe),
            "my_list" => Some(Self::MyList),
            "rewatch" => Some(Self::Rewatch),
            "detail_dwell" => Some(Self::DetailDwell),
            "trailer_watch" => Some(Self::TrailerWatch),
            "not_interested" => Some(Self::NotInterested),
            _ => None,
        }
    }

    /// Canonical signal weight per docs/plan/milestones/M3-personalization-engine.md
    pub fn default_weight(self) -> f64 {
        match self {
            Self::Completed => 1.0,
            Self::Partial => 0.5,
            Self::Abandoned => -0.6,
            Self::Love => 1.5,
            Self::Like => 0.8,
            Self::NotForMe => -1.2,
            Self::MyList => 0.6,
            Self::Rewatch => 0.5,
            Self::DetailDwell => 0.15,
            Self::TrailerWatch => 0.25,
            Self::NotInterested => -0.8,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignalEvent {
    pub id: i64,
    pub profile_id: i64,
    pub media_type: String,
    pub media_id: u64,
    pub kind: SignalKind,
    pub weight: f64,
    pub item: Option<MediaItem>,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ItemFeatures {
    pub media_type: String,
    pub media_id: u64,
    #[serde(default)]
    pub genre_ids: Vec<u64>,
    #[serde(default)]
    pub keyword_ids: Vec<u64>,
    #[serde(default)]
    pub top_cast_ids: Vec<u64>,
    #[serde(default)]
    pub director_ids: Vec<u64>,
    #[serde(default)]
    pub original_language: Option<String>,
    #[serde(default)]
    pub decade: Option<u16>,
    #[serde(default)]
    pub runtime_bucket: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HomeRowKind {
    TopPicks,
    BecauseYouWatched,
    Top10Today,
    GenreAffinity,
    NewForYou,
    HiddenGems,
    Anime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeRow {
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub kind: HomeRowKind,
    pub items: Vec<MediaItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PersonalizedHomeFeed {
    pub hero: Option<MediaItem>,
    pub featured: Vec<MediaItem>,
    pub rows: Vec<HomeRow>,
    pub recompute_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_source_deserializes_legacy_json_with_m5_defaults() {
        let legacy = r#"{
            "id":"abc:0",
            "infoHash":"dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c",
            "fileIdx":0,
            "title":"Movie.2024.1080p.mkv",
            "provider":"Torrentio",
            "quality":"1080p",
            "hdr":null,
            "codec":"HEVC",
            "audio":"DDP 5.1",
            "sizeLabel":"4.2 GB",
            "sizeBytes":4509715660,
            "seeders":120,
            "filename":"Movie.2024.1080p.mkv",
            "score":350,
            "isBrowserFriendly":false,
            "trackers":[]
        }"#;
        let src: StreamSource = serde_json::from_str(legacy).unwrap();
        assert_eq!(src.direct_url, None);
        assert!(!src.is_debrid_cached);
        assert_eq!(src.debrid_provider, None);
        assert!(src.dub_langs.is_empty());
        assert!(!src.is_multi_audio);
        assert_eq!(src.release_group, None);
    }

    #[test]
    fn debrid_provider_and_skip_kind_parse_aliases() {
        assert_eq!(DebridProvider::parse("real-debrid"), Some(DebridProvider::RealDebrid));
        assert_eq!(DebridProvider::parse("torbox"), Some(DebridProvider::TorBox));
        assert_eq!(DebridProvider::parse("AllDebrid"), Some(DebridProvider::AllDebrid));
        assert_eq!(SkipSegmentKind::from_db_str("Opening"), Some(SkipSegmentKind::Intro));
        assert_eq!(SkipSegmentKind::from_db_str("recap"), Some(SkipSegmentKind::Recap));
        assert_eq!(SkipSegmentKind::from_db_str("ED"), Some(SkipSegmentKind::Credits));
    }
}