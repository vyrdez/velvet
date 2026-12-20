use std::collections::BTreeMap;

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
    pub latest_releases: Vec<MediaItem>,
    #[serde(default)]
    pub popular_movies: Vec<MediaItem>,
    #[serde(default)]
    pub popular_tv: Vec<MediaItem>,
    #[serde(default)]
    pub action_movies: Vec<MediaItem>,
    #[serde(default)]
    pub adventure_movies: Vec<MediaItem>,
    #[serde(default)]
    pub scifi_movies: Vec<MediaItem>,
    #[serde(default)]
    pub fantasy_movies: Vec<MediaItem>,
    #[serde(default)]
    pub comedy_movies: Vec<MediaItem>,
    #[serde(default)]
    pub drama_movies: Vec<MediaItem>,
    #[serde(default)]
    pub crime_movies: Vec<MediaItem>,
    #[serde(default)]
    pub horror_movies: Vec<MediaItem>,
    #[serde(default)]
    pub mystery_movies: Vec<MediaItem>,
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
    pub action_tv: Vec<MediaItem>,
    #[serde(default)]
    pub adventure_tv: Vec<MediaItem>,
    #[serde(default)]
    pub scifi_tv: Vec<MediaItem>,
    #[serde(default)]
    pub fantasy_tv: Vec<MediaItem>,
    #[serde(default)]
    pub drama_tv: Vec<MediaItem>,
    #[serde(default)]
    pub crime_tv: Vec<MediaItem>,
    #[serde(default)]
    pub horror_tv: Vec<MediaItem>,
    #[serde(default)]
    pub mystery_tv: Vec<MediaItem>,
    #[serde(default)]
    pub anime_tv: Vec<MediaItem>,
    #[serde(default)]
    pub airing_now_anime: Vec<MediaItem>,
    #[serde(default)]
    pub anime_studio_ghibli: Vec<MediaItem>,
    #[serde(default)]
    pub anime_studio_kyoto_animation: Vec<MediaItem>,
    #[serde(default)]
    pub anime_studio_mappa: Vec<MediaItem>,
    #[serde(default)]
    pub anime_studio_ufotable: Vec<MediaItem>,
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
    pub korean_series: Vec<MediaItem>,
    #[serde(default)]
    pub japanese_series: Vec<MediaItem>,
    #[serde(default)]
    pub asian_series: Vec<MediaItem>,
    #[serde(default)]
    pub local_country_series: Vec<MediaItem>,
    #[serde(default)]
    pub korean_movies: Vec<MediaItem>,
    #[serde(default)]
    pub japanese_movies: Vec<MediaItem>,
    #[serde(default)]
    pub asian_movies: Vec<MediaItem>,
    #[serde(default)]
    pub local_country_movies: Vec<MediaItem>,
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
    #[serde(default)]
    pub original_language: Option<String>,
    pub title: String,
    #[serde(default)]
    pub english_title: Option<String>,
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
    #[serde(default)]
    pub franchise_items: Vec<MediaItem>,
    #[serde(default)]
    pub collection_id: Option<u64>,
    #[serde(default)]
    pub collection_name: Option<String>,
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
    #[serde(default)]
    pub http_headers: Vec<(String, String)>,
    #[serde(default)]
    pub is_http_cdn: bool,
    #[serde(default)]
    pub http_backend_name: Option<String>,
    #[serde(default)]
    pub http_backend_priority: Option<usize>,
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalSubtitle {
    pub id: String,
    pub provider: String,
    pub lang_code: String,
    pub display_name: String,
    pub url: String,
    pub score: i32,
    #[serde(default)]
    pub release_name: Option<String>,
    #[serde(default)]
    pub fps_milli: Option<u32>,
    #[serde(default)]
    pub is_synced: bool,
    #[serde(default)]
    pub hearing_impaired: bool,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnimeKind {
    #[default]
    Seasons,
    Movies,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnimeSeason {
    #[default]
    All,
    Winter,
    Spring,
    Summer,
    Fall,
}

impl AnimeSeason {
    pub fn label(&self) -> &'static str {
        match self {
            Self::All => "All Seasons",
            Self::Winter => "Winter",
            Self::Spring => "Spring",
            Self::Summer => "Summer",
            Self::Fall => "Fall",
        }
    }

    pub fn date_bounds(self, year: u16) -> (String, String) {
        match self {
            Self::Winter => (format!("{year}-01-01"), format!("{year}-03-31")),
            Self::Spring => (format!("{year}-04-01"), format!("{year}-06-30")),
            Self::Summer => (format!("{year}-07-01"), format!("{year}-09-30")),
            Self::Fall => (format!("{year}-10-01"), format!("{year}-12-31")),
            Self::All => (format!("{year}-01-01"), format!("{year}-12-31")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RowSource {
    TrendingAll,
    TrendingMovies,
    TrendingTv,
    NowPlayingMovies,
    OnTheAirTv,
    PopularMovies,
    PopularTv,
    TopRatedMovies,
    TopRatedTv,
    UpcomingMovies,
    AiringTodayTv,
    DiscoverMovie {
        genre_id: u32,
    },
    DiscoverTv {
        genre_id: u32,
    },
    MedievalFantasyMovies,
    MedievalFantasyTv,
    ClassicsMovies,
    InternationalMovies,
    KdramaIntlTv,
    MiniseriesTv,
    LatestReleases,
    ActionTv,
    AdventureTv,
    SciFiTv,
    FantasyTv,
    HorrorTv,
    KoreanSeries,
    JapaneseSeries,
    AsianSeries,
    LocalCountrySeries {
        country_code: String,
    },
    KoreanMovies,
    JapaneseMovies,
    AsianMovies,
    LocalCountryMovies {
        country_code: String,
    },
    AiringNowAnime,
    AnimeStudio {
        studio_id: u32,
    },
    AnimePopular {
        kind: AnimeKind,
        year: Option<u16>,
        season: AnimeSeason,
    },
    AnimeTopRated {
        kind: AnimeKind,
        year: Option<u16>,
        season: AnimeSeason,
    },
    AnimeLatest {
        kind: AnimeKind,
        year: Option<u16>,
        season: AnimeSeason,
    },
    AnimeGenre {
        kind: AnimeKind,
        genre_id: u32,
        year: Option<u16>,
        season: AnimeSeason,
    },
    DetailRecommendations {
        media_type: String,
        id: u64,
    },
    DetailSimilar {
        media_type: String,
        id: u64,
    },
    DetailFranchise {
        media_type: String,
        id: u64,
        collection_id: Option<u64>,
    },
    #[default]
    Static,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogRow {
    pub id: String,
    pub title: String,
    pub items: Vec<MediaItem>,
    #[serde(default)]
    pub source: RowSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogScope {
    Home,
    TvShows,
    Movies,
    Anime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpBackendConfig {
    pub id: String,
    pub name: String,
    pub url: String,
    pub kind: String,
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

pub fn normalize_surface_theme(raw: &str) -> String {
    match raw.trim() {
        "oled_black" | "pure_black" => "pure_black".to_string(),
        "harbor_charcoal" | "cinema_obsidian" => "cinema_obsidian".to_string(),
        "graphite_slate" => "graphite_slate".to_string(),
        other if !other.is_empty() => other.to_string(),
        _ => "pure_black".to_string(),
    }
}

fn deserialize_surface_theme<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = String::deserialize(deserializer)?;
    Ok(normalize_surface_theme(&raw))
}

fn default_sub_font_style() -> String {
    "sans".to_string()
}

fn default_sub_alignment() -> String {
    "center".to_string()
}

fn default_sub_edge_style() -> String {
    "outline".to_string()
}

fn default_download_concurrent() -> u32 {
    2
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HarborSettings {
    // Playback & Quality
    pub play_behavior: String,
    #[serde(default = "default_true")]
    pub auto_cap_quality_to_screen: bool,
    pub show_skip_button: bool,
    pub auto_skip_intros: bool,
    pub auto_skip_recaps: bool,
    pub auto_skip_credits: bool,
    pub auto_hide_skip_secs: u32,
    pub theintrodb_api_key: String,
    pub next_ep_countdown_secs: u32,
    pub detail_trailer_autoplay: bool,
    pub hover_preview_dwell_ms: u32,
    /// Active GLSL shader preset: `"auto"` (smart resolution/anime selection),
    /// `"off"`, `"anime4k_fast"`, `"anime4k_high"`, `"cinema_upscale"`, or `"custom"`.
    pub shader_preset: String,
    pub custom_shader_path: String,
    pub custom_mpv_flags: String,
    pub pic_brightness: i32,
    pub pic_contrast: i32,
    pub pic_saturation: i32,
    pub pic_gamma: i32,
    pub default_volume: u32,
    pub audio_passthrough: bool,
    pub audio_night_mode: bool,
    pub osd_hide_delay_ms: u32,

    // Languages & Subtitles
    pub app_language: String,
    pub subtitle_source_priority: String,
    pub default_sub_offset_ms: i32,
    pub sub_font_size: u32,
    pub sub_color: String,
    pub sub_bg_opacity: u8,
    pub sub_outline_size: u8,
    pub sub_vertical_margin: u32,
    #[serde(default = "default_sub_font_style")]
    pub sub_font_style: String,
    #[serde(default = "default_sub_alignment")]
    pub sub_alignment: String,
    #[serde(default = "default_sub_edge_style")]
    pub sub_edge_style: String,
    /// Optional explicit allow-list of ISO 639-1 subtitle language codes shown in the
    /// player's Audio & Subtitles menu. `None` uses the smart 5-language default
    /// (`en`, `ja`, `ko`, `zh`, plus the user's detected country language).
    #[serde(default)]
    pub subtitle_list_languages: Option<Vec<String>>,

    // Sources & Library
    pub exclude_cam_ts: bool,
    pub max_stream_gb: f32,
    pub prefer_codec: String,
    pub prefer_hdr: bool,
    pub p2p_port: u16,
    pub p2p_max_concurrent: u32,
    pub p2p_peer_limit: u32,
    pub show_imdb_badge: bool,
    pub show_tmdb_badge: bool,
    pub show_top10_row: bool,
    #[serde(default)]
    pub show_anime_tab: bool,
    #[serde(default)]
    pub tmdb_api_key: String,
    #[serde(default)]
    pub http_streams_enabled: bool,
    pub use_cdn_first: bool,
    #[serde(default)]
    pub prefer_4k_debrid_over_http: bool,
    #[serde(default = "default_true")]
    pub http_auto_sort_by_latency: bool,
    #[serde(default)]
    pub http_backends: Vec<HttpBackendConfig>,

    // Appearance & Controls
    #[serde(deserialize_with = "deserialize_surface_theme")]
    pub surface_theme: String,
    pub accent_color_hex: String,
    pub ui_scale_pct: u32,
    pub shortcut_overrides: BTreeMap<String, String>,

    // Regional & Country Discovery
    #[serde(default = "default_true")]
    pub country_auto_detect: bool,
    #[serde(default)]
    pub country_override: Option<String>,

    // System, Storage & Backup
    pub cache_ttl_hours: u32,
    pub delete_after_watch: bool,
    pub check_updates_opt_in: bool,

    // Offline Downloads
    #[serde(default)]
    pub download_dir: Option<String>,
    #[serde(default = "default_download_concurrent")]
    pub download_max_concurrent: u32,
    #[serde(default)]
    pub download_delete_after_watch: bool,
    #[serde(default = "default_true")]
    pub download_auto_subtitles: bool,
}

impl Default for HarborSettings {
    fn default() -> Self {
        Self {
            play_behavior: "auto_best".to_string(),
            auto_cap_quality_to_screen: true,
            show_skip_button: true,
            auto_skip_intros: false,
            auto_skip_recaps: false,
            auto_skip_credits: false,
            auto_hide_skip_secs: 10,
            theintrodb_api_key: String::new(),
            next_ep_countdown_secs: 10,
            detail_trailer_autoplay: true,
            hover_preview_dwell_ms: 600,
            shader_preset: "auto".to_string(),
            custom_shader_path: String::new(),
            custom_mpv_flags: String::new(),
            pic_brightness: 0,
            pic_contrast: 0,
            pic_saturation: 0,
            pic_gamma: 0,
            default_volume: 100,
            audio_passthrough: false,
            audio_night_mode: false,
            osd_hide_delay_ms: 3000,

            app_language: "en".to_string(),
            subtitle_source_priority: "opensubtitles_first".to_string(),
            default_sub_offset_ms: 0,
            sub_font_size: 42,
            sub_color: "#FFFFFF".to_string(),
            sub_bg_opacity: 55,
            sub_outline_size: 2,
            sub_vertical_margin: 36,
            sub_font_style: "sans".to_string(),
            sub_alignment: "center".to_string(),
            sub_edge_style: "outline".to_string(),
            subtitle_list_languages: None,

            exclude_cam_ts: true,
            max_stream_gb: 0.0,
            prefer_codec: "auto".to_string(),
            prefer_hdr: true,
            p2p_port: 0,
            p2p_max_concurrent: 2,
            p2p_peer_limit: 64,
            show_imdb_badge: true,
            show_tmdb_badge: true,
            show_top10_row: true,
            show_anime_tab: false,
            tmdb_api_key: String::new(),
            http_streams_enabled: false,
            use_cdn_first: true,
            prefer_4k_debrid_over_http: false,
            http_auto_sort_by_latency: true,
            http_backends: Vec::new(),

            surface_theme: "pure_black".to_string(),
            accent_color_hex: "#E50914".to_string(),
            ui_scale_pct: 100,
            shortcut_overrides: BTreeMap::new(),

            country_auto_detect: true,
            country_override: None,

            cache_ttl_hours: 168,
            delete_after_watch: false,
            check_updates_opt_in: true,

            download_dir: None,
            download_max_concurrent: 2,
            download_delete_after_watch: false,
            download_auto_subtitles: true,
        }
    }
}

impl HarborSettings {
    pub fn sanitized(&self) -> Self {
        let mut s = self.clone();
        s.pic_brightness = s.pic_brightness.clamp(-50, 50);
        s.pic_contrast = s.pic_contrast.clamp(-50, 50);
        s.pic_saturation = s.pic_saturation.clamp(-50, 50);
        s.pic_gamma = s.pic_gamma.clamp(-50, 50);
        s.default_volume = s.default_volume.clamp(0, 200);
        s.sub_bg_opacity = s.sub_bg_opacity.min(100);
        if let Some(langs) = s.subtitle_list_languages.take() {
            let mut cleaned = Vec::new();
            for raw in langs {
                let code = raw.trim().to_ascii_lowercase();
                if !code.is_empty() && !cleaned.contains(&code) {
                    cleaned.push(code);
                }
            }
            s.subtitle_list_languages = Some(cleaned);
        }
        s.sub_outline_size = s.sub_outline_size.min(5);
        s.sub_font_style = match s.sub_font_style.as_str() {
            "sans" | "serif" | "mono" | "rounded" | "bold_sans" => s.sub_font_style,
            _ => "sans".to_string(),
        };
        s.sub_alignment = match s.sub_alignment.as_str() {
            "left" | "center" | "right" => s.sub_alignment,
            _ => "center".to_string(),
        };
        s.sub_edge_style = match s.sub_edge_style.as_str() {
            "none" | "outline" | "drop_shadow" | "raised" | "depressed" => s.sub_edge_style,
            _ => "outline".to_string(),
        };
        if !s.max_stream_gb.is_finite() || s.max_stream_gb < 0.0 {
            s.max_stream_gb = 0.0;
        }
        s.surface_theme = normalize_surface_theme(&s.surface_theme);
        s.country_override = s
            .country_override
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(|c| c.to_ascii_uppercase());
        s.download_dir = s
            .download_dir
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(ToOwned::to_owned);
        s.download_max_concurrent = s.download_max_concurrent.clamp(1, 4);
        s
    }
}

/// Resolves the `"auto"` smart shader preset based on content type and video height.
///
/// - Anime (`is_anime == true`): `"anime4k_fast"` when `height_px >= 1440` (keeps 1440p/4K GPU
///   load light), otherwise `"anime4k_high"`.
/// - Live-action (`is_anime == false`): `"off"` when `height_px >= 2160` (never over-sharpen
///   native 4K), otherwise `"cinema_upscale"`.
pub fn resolve_auto_shader_preset(is_anime: bool, height_px: u32) -> &'static str {
    if is_anime {
        if height_px >= 1440 {
            "anime4k_fast"
        } else {
            "anime4k_high"
        }
    } else if height_px >= 2160 {
        "off"
    } else {
        "cinema_upscale"
    }
}

/// Curated catalog of subtitle languages `(iso_639_1_code, display_name)` exposed in Settings.
pub const SUBTITLE_LANGUAGE_CATALOG: &[(&str, &str)] = &[
    ("en", "English"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("zh", "Chinese"),
    ("id", "Indonesian"),
    ("ms", "Malay"),
    ("th", "Thai"),
    ("vi", "Vietnamese"),
    ("tl", "Filipino / Tagalog"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("it", "Italian"),
    ("pt", "Portuguese"),
    ("ru", "Russian"),
    ("ar", "Arabic"),
    ("hi", "Hindi"),
    ("tr", "Turkish"),
    ("nl", "Dutch"),
    ("pl", "Polish"),
    ("sv", "Swedish"),
    ("da", "Danish"),
    ("no", "Norwegian"),
    ("fi", "Finnish"),
    ("cs", "Czech"),
    ("el", "Greek"),
    ("he", "Hebrew"),
    ("hu", "Hungarian"),
    ("ro", "Romanian"),
    ("uk", "Ukrainian"),
    ("bg", "Bulgarian"),
    ("hr", "Croatian"),
    ("sk", "Slovak"),
    ("sl", "Slovenian"),
    ("sr", "Serbian"),
    ("fa", "Persian"),
    ("bn", "Bengali"),
    ("ta", "Tamil"),
    ("te", "Telugu"),
    ("ur", "Urdu"),
];

/// Maps an ISO-3166-1 alpha-2 country code (e.g. `"ID"`, `"FR"`, `"BR"`) to its primary
/// ISO 639-1 subtitle language code.
pub fn country_code_to_subtitle_lang(country_code: Option<&str>) -> Option<&'static str> {
    let cc = country_code?.trim().to_ascii_uppercase();
    match cc.as_str() {
        "ID" => Some("id"),
        "MY" | "BN" => Some("ms"),
        "TH" => Some("th"),
        "VN" => Some("vi"),
        "PH" => Some("tl"),
        "JP" => Some("ja"),
        "KR" => Some("ko"),
        "CN" | "TW" | "HK" | "MO" => Some("zh"),
        "US" | "GB" | "AU" | "CA" | "NZ" | "IE" | "SG" => Some("en"),
        "ES" | "MX" | "AR" | "CO" | "CL" | "PE" | "VE" | "EC" | "UY" | "PY" | "BO" | "CR"
        | "PA" | "DO" | "GT" | "HN" | "SV" | "NI" | "CU" | "PR" => Some("es"),
        "FR" | "BE" | "MC" | "LU" => Some("fr"),
        "DE" | "AT" | "CH" => Some("de"),
        "IT" => Some("it"),
        "BR" | "PT" | "AO" | "MZ" => Some("pt"),
        "RU" | "BY" | "KZ" => Some("ru"),
        "SA" | "AE" | "EG" | "QA" | "KW" | "BH" | "OM" | "JO" | "LB" | "MA" | "DZ" | "TN"
        | "IQ" => Some("ar"),
        "IN" => Some("hi"),
        "TR" => Some("tr"),
        "NL" => Some("nl"),
        "PL" => Some("pl"),
        "SE" => Some("sv"),
        "DK" => Some("da"),
        "NO" => Some("no"),
        "FI" => Some("fi"),
        "CZ" => Some("cs"),
        "GR" | "CY" => Some("el"),
        "IL" => Some("he"),
        "HU" => Some("hu"),
        "RO" | "MD" => Some("ro"),
        "UA" => Some("uk"),
        "BG" => Some("bg"),
        "HR" => Some("hr"),
        "SK" => Some("sk"),
        "SI" => Some("sl"),
        "RS" => Some("sr"),
        "IR" => Some("fa"),
        "BD" => Some("bn"),
        "PK" => Some("ur"),
        _ => None,
    }
}

/// Returns the default enabled subtitle list languages: English, Japanese, Korean, Chinese,
/// plus the user's detected country language when distinct.
pub fn default_subtitle_list_languages(country_code: Option<&str>) -> Vec<String> {
    let mut langs = vec![
        "en".to_string(),
        "ja".to_string(),
        "ko".to_string(),
        "zh".to_string(),
    ];
    if let Some(local) = country_code_to_subtitle_lang(country_code)
        && !langs.iter().any(|c| c == local)
    {
        langs.push(local.to_string());
    }
    langs
}

/// Resolves the effective allow-list of subtitle languages shown in the player's subtitle menu.
pub fn effective_subtitle_list_languages(
    configured: Option<&[String]>,
    country_code: Option<&str>,
) -> Vec<String> {
    match configured {
        Some(list) => {
            let mut out = Vec::with_capacity(list.len());
            for item in list {
                let code = item.trim().to_ascii_lowercase();
                if !code.is_empty() && !out.contains(&code) {
                    out.push(code);
                }
            }
            out
        }
        None => default_subtitle_list_languages(country_code),
    }
}

/// Display name for a subtitle ISO 639-1 language code.
pub fn subtitle_language_display_name(code: &str) -> &'static str {
    let lower = code.trim().to_ascii_lowercase();
    SUBTITLE_LANGUAGE_CATALOG
        .iter()
        .find(|(c, _)| *c == lower)
        .map(|(_, name)| *name)
        .unwrap_or("Unknown")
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

    #[test]
    fn harbor_settings_defaults_to_auto_shader_and_resolves_smart_presets() {
        assert_eq!(HarborSettings::default().shader_preset, "auto");
        assert_eq!(resolve_auto_shader_preset(true, 1080), "anime4k_high");
        assert_eq!(resolve_auto_shader_preset(true, 1440), "anime4k_fast");
        assert_eq!(resolve_auto_shader_preset(true, 2160), "anime4k_fast");
        assert_eq!(resolve_auto_shader_preset(false, 1080), "cinema_upscale");
        assert_eq!(resolve_auto_shader_preset(false, 1440), "cinema_upscale");
        assert_eq!(resolve_auto_shader_preset(false, 2160), "off");
    }

    #[test]
    fn harbor_settings_hides_anime_tab_by_default() {
        assert!(!HarborSettings::default().show_anime_tab);
        let parsed: HarborSettings = serde_json::from_str("{}").unwrap();
        assert!(!parsed.show_anime_tab);
    }

    #[test]
    fn anime_season_labels_and_date_bounds_are_exact() {
        assert_eq!(AnimeKind::default(), AnimeKind::Seasons);
        assert_eq!(AnimeSeason::default(), AnimeSeason::All);

        assert_eq!(AnimeSeason::All.label(), "All Seasons");
        assert_eq!(AnimeSeason::Winter.label(), "Winter");
        assert_eq!(AnimeSeason::Spring.label(), "Spring");
        assert_eq!(AnimeSeason::Summer.label(), "Summer");
        assert_eq!(AnimeSeason::Fall.label(), "Fall");

        assert_eq!(
            AnimeSeason::Winter.date_bounds(2025),
            ("2025-01-01".to_string(), "2025-03-31".to_string())
        );
        assert_eq!(
            AnimeSeason::Spring.date_bounds(2025),
            ("2025-04-01".to_string(), "2025-06-30".to_string())
        );
        assert_eq!(
            AnimeSeason::Summer.date_bounds(2025),
            ("2025-07-01".to_string(), "2025-09-30".to_string())
        );
        assert_eq!(
            AnimeSeason::Fall.date_bounds(2025),
            ("2025-10-01".to_string(), "2025-12-31".to_string())
        );
        assert_eq!(
            AnimeSeason::All.date_bounds(2025),
            ("2025-01-01".to_string(), "2025-12-31".to_string())
        );
    }

    #[test]
    fn catalog_row_and_scope_construct_and_hash_cleanly() {
        let row = CatalogRow::default();
        assert!(row.id.is_empty());
        assert!(row.title.is_empty());
        assert!(row.items.is_empty());
        assert_eq!(row.source, RowSource::Static);

        let mut scopes = std::collections::HashSet::new();
        scopes.insert(CatalogScope::Home);
        scopes.insert(CatalogScope::TvShows);
        scopes.insert(CatalogScope::Movies);
        scopes.insert(CatalogScope::Anime);
        assert_eq!(scopes.len(), 4);
    }

    #[test]
    fn row_source_default_equality_hash_and_legacy_catalog_row_serde() {
        assert_eq!(RowSource::default(), RowSource::Static);

        let a = RowSource::AnimeGenre {
            kind: AnimeKind::Seasons,
            genre_id: 10759,
            year: Some(2025),
            season: AnimeSeason::Winter,
        };
        let b = RowSource::AnimeGenre {
            kind: AnimeKind::Seasons,
            genre_id: 10759,
            year: Some(2025),
            season: AnimeSeason::Winter,
        };
        let c = RowSource::AnimeGenre {
            kind: AnimeKind::Movies,
            genre_id: 28,
            year: None,
            season: AnimeSeason::All,
        };
        assert_eq!(a, b);
        assert_ne!(a, c);

        let mut set = std::collections::HashSet::new();
        set.insert(RowSource::Static);
        set.insert(RowSource::TrendingAll);
        set.insert(RowSource::DiscoverMovie { genre_id: 28 });
        set.insert(a.clone());
        set.insert(b);
        set.insert(c);
        assert_eq!(set.len(), 5);

        let json = serde_json::to_string(&a).unwrap();
        let roundtrip: RowSource = serde_json::from_str(&json).unwrap();
        assert_eq!(roundtrip, a);

        // Legacy CatalogRow JSON without `source` defaults cleanly to RowSource::Static.
        let legacy: CatalogRow =
            serde_json::from_str(r#"{"id":"r1","title":"Row 1","items":[]}"#).unwrap();
        assert_eq!(legacy.source, RowSource::Static);
    }

    #[test]
    fn harbor_settings_aliases_surface_themes_and_country_defaults() {
        let def = HarborSettings::default();
        assert_eq!(def.surface_theme, "pure_black");
        assert_eq!(def.default_volume, 100);
        assert!(def.country_auto_detect);
        assert_eq!(def.country_override, None);

        let boosted = HarborSettings {
            default_volume: 150,
            ..Default::default()
        }
        .sanitized();
        assert_eq!(boosted.default_volume, 150);

        let over_max = HarborSettings {
            default_volume: 250,
            ..Default::default()
        }
        .sanitized();
        assert_eq!(over_max.default_volume, 200);

        let aliased_oled: HarborSettings =
            serde_json::from_str(r#"{"surface_theme":"oled_black"}"#).unwrap();
        assert_eq!(aliased_oled.surface_theme, "pure_black");

        let aliased_charcoal: HarborSettings =
            serde_json::from_str(r#"{"surface_theme":"harbor_charcoal"}"#).unwrap();
        assert_eq!(aliased_charcoal.surface_theme, "cinema_obsidian");

        let custom = HarborSettings {
            surface_theme: "harbor_charcoal".to_string(),
            country_override: Some(" id ".to_string()),
            ..Default::default()
        }
        .sanitized();
        assert_eq!(custom.surface_theme, "cinema_obsidian");
        assert_eq!(custom.country_override.as_deref(), Some("ID"));
    }

    #[test]
    fn harbor_settings_legacy_json_defaults_m10_2_subtitle_fields() {
        let legacy_json = r##"{
            "app_language": "en",
            "sub_font_size": 44,
            "sub_color": "#FFE066",
            "sub_bg_opacity": 60,
            "sub_outline_size": 3,
            "sub_vertical_margin": 40
        }"##;
        let parsed: HarborSettings = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(parsed.sub_font_style, "sans");
        assert_eq!(parsed.sub_alignment, "center");
        assert_eq!(parsed.sub_edge_style, "outline");

        let invalid = HarborSettings {
            sub_font_style: "comic_sans".to_string(),
            sub_alignment: "justify".to_string(),
            sub_edge_style: "neon_glow".to_string(),
            ..Default::default()
        }
        .sanitized();
        assert_eq!(invalid.sub_font_style, "sans");
        assert_eq!(invalid.sub_alignment, "center");
        assert_eq!(invalid.sub_edge_style, "outline");
    }

    #[test]
    fn subtitle_list_defaults_include_four_core_plus_country() {
        let id_defaults = default_subtitle_list_languages(Some("ID"));
        assert_eq!(id_defaults, vec!["en", "ja", "ko", "zh", "id"]);

        // Country whose language is already in the core 4 should not duplicate.
        let jp_defaults = default_subtitle_list_languages(Some("JP"));
        assert_eq!(jp_defaults, vec!["en", "ja", "ko", "zh"]);

        let us_defaults = default_subtitle_list_languages(Some("US"));
        assert_eq!(us_defaults, vec!["en", "ja", "ko", "zh"]);

        let custom = vec!["en".to_string(), "fr".to_string()];
        let effective = effective_subtitle_list_languages(Some(&custom), Some("ID"));
        assert_eq!(effective, vec!["en", "fr"]);
    }
}