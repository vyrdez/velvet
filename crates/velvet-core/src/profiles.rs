use anyhow::{Result, bail};
use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
};
use rand_core::OsRng;
use serde::{Deserialize, Serialize};

use crate::models::{HomeFeed, MediaItem};

pub const MAX_PROFILES: usize = 5;
pub const DEFAULT_AVATAR_COUNT: u8 = 5;
pub const DEFAULT_UI_LANG: &str = "en";
pub const DEFAULT_AUDIO_LANG: &str = "Original";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvatarPreset {
    pub id: u8,
    pub name: &'static str,
    pub default_accent_hex: &'static str,
}

pub const AVATAR_PRESETS: [AvatarPreset; 5] = [
    AvatarPreset {
        id: 0,
        name: "Crimson",
        default_accent_hex: "#E50914",
    },
    AvatarPreset {
        id: 1,
        name: "Cobalt",
        default_accent_hex: "#2E7CF6",
    },
    AvatarPreset {
        id: 2,
        name: "Amber",
        default_accent_hex: "#F59E0B",
    },
    AvatarPreset {
        id: 3,
        name: "Emerald",
        default_accent_hex: "#10B981",
    },
    AvatarPreset {
        id: 4,
        name: "Violet",
        default_accent_hex: "#8B5CF6",
    },
];

pub const ACCENT_SWATCHES: [&str; 6] = [
    "#E50914", "#2E7CF6", "#F59E0B", "#10B981", "#8B5CF6", "#EC4899",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MaturityLevel {
    Kids,
    #[default]
    Adults,
}

impl MaturityLevel {
    pub const ALL_VARIANTS: [Self; 2] = [Self::Kids, Self::Adults];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Kids => "Kids",
            Self::Adults => "Adults",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Kids => "Kids (PG-13 / TV-14 & under)",
            Self::Adults => "Adults (Unrestricted)",
        }
    }

    pub fn from_db_str(raw: &str) -> Self {
        match raw.trim().to_ascii_uppercase().as_str() {
            "ALL" | "KIDS" | "13+" | "TEEN13" | "TEEN" => Self::Kids,
            _ => Self::Adults,
        }
    }

    /// Evaluates whether a TMDB certification string is permitted under this maturity level.
    /// Missing/unknown certifications are conservatively hidden on `Kids` profiles.
    pub fn allows_certification(self, certification: Option<&str>) -> bool {
        if self == Self::Adults {
            return true;
        }
        let Some(raw) = certification else {
            return false;
        };
        let norm = raw.trim().to_ascii_uppercase();
        if norm.is_empty() || norm == "NR" || norm == "UNRATED" || norm == "NOT RATED" {
            return false;
        }
        matches!(
            norm.as_str(),
            "G"
                | "PG"
                | "PG-13"
                | "PG13"
                | "TV-Y"
                | "TV-Y7"
                | "TV-Y7-FV"
                | "TV-G"
                | "TV-PG"
                | "TV-14"
                | "U"
                | "12"
                | "12A"
                | "13"
                | "13+"
                | "R13"
                | "SU"
                | "ALL"
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Profile {
    pub id: i64,
    pub name: String,
    pub avatar_id: u8,
    pub accent_hex: String,
    pub has_pin: bool,
    pub maturity_level: MaturityLevel,
    pub preferred_ui_lang: String,
    pub preferred_sub_lang: Option<String>,
    pub preferred_audio_lang: String,
    #[serde(default)]
    pub custom_avatar_path: Option<String>,
    #[serde(default)]
    pub avatar_bg_hex: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Debug, Clone)]
pub struct CreateProfileInput {
    pub name: String,
    pub avatar_id: u8,
    pub accent_hex: String,
    pub pin: Option<String>,
    pub maturity_level: MaturityLevel,
    pub preferred_ui_lang: String,
    pub preferred_sub_lang: Option<String>,
    pub preferred_audio_lang: String,
}

impl Default for CreateProfileInput {
    fn default() -> Self {
        Self {
            name: "New Profile".to_string(),
            avatar_id: 0,
            accent_hex: AVATAR_PRESETS[0].default_accent_hex.to_string(),
            pin: None,
            maturity_level: MaturityLevel::Adults,
            preferred_ui_lang: DEFAULT_UI_LANG.to_string(),
            preferred_sub_lang: None,
            preferred_audio_lang: DEFAULT_AUDIO_LANG.to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum PinUpdate {
    Keep,
    Set(String),
    Clear,
}

#[derive(Debug, Clone)]
pub struct UpdateProfileInput {
    pub name: String,
    pub avatar_id: u8,
    pub accent_hex: String,
    pub pin_update: PinUpdate,
    pub maturity_level: MaturityLevel,
    pub preferred_ui_lang: String,
    pub preferred_sub_lang: Option<String>,
    pub preferred_audio_lang: String,
}

pub fn validate_pin(pin: &str) -> Result<()> {
    if pin.len() != 4 || !pin.bytes().all(|b| b.is_ascii_digit()) {
        bail!("PIN must be exactly 4 digits");
    }
    Ok(())
}

pub fn hash_pin(pin: &str) -> Result<String> {
    validate_pin(pin)?;
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(pin.as_bytes(), &salt)
        .map_err(|e| anyhow::anyhow!("Failed to hash PIN: {e}"))?;
    Ok(hash.to_string())
}

pub fn verify_pin(pin: &str, phc_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc_hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(pin.as_bytes(), &parsed)
        .is_ok()
}

pub fn filter_items_by_maturity(items: Vec<MediaItem>, level: MaturityLevel) -> Vec<MediaItem> {
    if level == MaturityLevel::Adults {
        return items;
    }
    items
        .into_iter()
        .filter(|m| level.allows_certification(m.certification.as_deref()))
        .collect()
}

pub fn filter_home_feed_by_maturity(feed: HomeFeed, level: MaturityLevel) -> HomeFeed {
    if level == MaturityLevel::Adults {
        return feed;
    }
    let featured = filter_items_by_maturity(feed.featured, level);
    let trending_all = filter_items_by_maturity(feed.trending_all, level);
    let trending_movies = filter_items_by_maturity(feed.trending_movies, level);
    let trending_tv = filter_items_by_maturity(feed.trending_tv, level);
    let top_rated_movies = filter_items_by_maturity(feed.top_rated_movies, level);
    let top_rated_tv = filter_items_by_maturity(feed.top_rated_tv, level);
    let now_playing = filter_items_by_maturity(feed.now_playing, level);
    let latest_releases = filter_items_by_maturity(feed.latest_releases, level);
    let popular_movies = filter_items_by_maturity(feed.popular_movies, level);
    let popular_tv = filter_items_by_maturity(feed.popular_tv, level);
    let action_movies = filter_items_by_maturity(feed.action_movies, level);
    let adventure_movies = filter_items_by_maturity(feed.adventure_movies, level);
    let scifi_movies = filter_items_by_maturity(feed.scifi_movies, level);
    let fantasy_movies = filter_items_by_maturity(feed.fantasy_movies, level);
    let comedy_movies = filter_items_by_maturity(feed.comedy_movies, level);
    let drama_movies = filter_items_by_maturity(feed.drama_movies, level);
    let crime_movies = filter_items_by_maturity(feed.crime_movies, level);
    let horror_movies = filter_items_by_maturity(feed.horror_movies, level);
    let mystery_movies = filter_items_by_maturity(feed.mystery_movies, level);
    let drama_crime_movies = filter_items_by_maturity(feed.drama_crime_movies, level);
    let horror_mystery_movies = filter_items_by_maturity(feed.horror_mystery_movies, level);
    let anime_movies = filter_items_by_maturity(feed.anime_movies, level);
    let crime_drama_tv = filter_items_by_maturity(feed.crime_drama_tv, level);
    let scifi_fantasy_tv = filter_items_by_maturity(feed.scifi_fantasy_tv, level);
    let comedy_tv = filter_items_by_maturity(feed.comedy_tv, level);
    let action_adventure_tv = filter_items_by_maturity(feed.action_adventure_tv, level);
    let action_tv = filter_items_by_maturity(feed.action_tv, level);
    let adventure_tv = filter_items_by_maturity(feed.adventure_tv, level);
    let scifi_tv = filter_items_by_maturity(feed.scifi_tv, level);
    let fantasy_tv = filter_items_by_maturity(feed.fantasy_tv, level);
    let drama_tv = filter_items_by_maturity(feed.drama_tv, level);
    let crime_tv = filter_items_by_maturity(feed.crime_tv, level);
    let horror_tv = filter_items_by_maturity(feed.horror_tv, level);
    let mystery_tv = filter_items_by_maturity(feed.mystery_tv, level);
    let anime_tv = filter_items_by_maturity(feed.anime_tv, level);
    let airing_now_anime = filter_items_by_maturity(feed.airing_now_anime, level);
    let anime_studio_ghibli = filter_items_by_maturity(feed.anime_studio_ghibli, level);
    let anime_studio_kyoto_animation =
        filter_items_by_maturity(feed.anime_studio_kyoto_animation, level);
    let anime_studio_mappa = filter_items_by_maturity(feed.anime_studio_mappa, level);
    let anime_studio_ufotable = filter_items_by_maturity(feed.anime_studio_ufotable, level);
    let thriller_movies = filter_items_by_maturity(feed.thriller_movies, level);
    let fantasy_adventure_movies = filter_items_by_maturity(feed.fantasy_adventure_movies, level);
    let medieval_fantasy_movies = filter_items_by_maturity(feed.medieval_fantasy_movies, level);
    let medieval_fantasy_tv = filter_items_by_maturity(feed.medieval_fantasy_tv, level);
    let romance_movies = filter_items_by_maturity(feed.romance_movies, level);
    let classics_movies = filter_items_by_maturity(feed.classics_movies, level);
    let international_movies = filter_items_by_maturity(feed.international_movies, level);
    let documentary_movies = filter_items_by_maturity(feed.documentary_movies, level);
    let kdrama_intl_tv = filter_items_by_maturity(feed.kdrama_intl_tv, level);
    let korean_series = filter_items_by_maturity(feed.korean_series, level);
    let japanese_series = filter_items_by_maturity(feed.japanese_series, level);
    let asian_series = filter_items_by_maturity(feed.asian_series, level);
    let local_country_series = filter_items_by_maturity(feed.local_country_series, level);
    let korean_movies = filter_items_by_maturity(feed.korean_movies, level);
    let japanese_movies = filter_items_by_maturity(feed.japanese_movies, level);
    let asian_movies = filter_items_by_maturity(feed.asian_movies, level);
    let local_country_movies = filter_items_by_maturity(feed.local_country_movies, level);
    let thriller_tv = filter_items_by_maturity(feed.thriller_tv, level);
    let docuseries_tv = filter_items_by_maturity(feed.docuseries_tv, level);
    let miniseries_tv = filter_items_by_maturity(feed.miniseries_tv, level);

    let hero = featured
        .first()
        .cloned()
        .or_else(|| trending_all.first().cloned())
        .or_else(|| trending_movies.first().cloned())
        .or_else(|| trending_tv.first().cloned());

    HomeFeed {
        hero,
        featured,
        trending_all,
        trending_movies,
        trending_tv,
        top_rated_movies,
        top_rated_tv,
        now_playing,
        latest_releases,
        popular_movies,
        popular_tv,
        action_movies,
        adventure_movies,
        scifi_movies,
        fantasy_movies,
        comedy_movies,
        drama_movies,
        crime_movies,
        horror_movies,
        mystery_movies,
        drama_crime_movies,
        horror_mystery_movies,
        anime_movies,
        crime_drama_tv,
        scifi_fantasy_tv,
        comedy_tv,
        action_adventure_tv,
        action_tv,
        adventure_tv,
        scifi_tv,
        fantasy_tv,
        drama_tv,
        crime_tv,
        horror_tv,
        mystery_tv,
        anime_tv,
        airing_now_anime,
        anime_studio_ghibli,
        anime_studio_kyoto_animation,
        anime_studio_mappa,
        anime_studio_ufotable,
        thriller_movies,
        fantasy_adventure_movies,
        medieval_fantasy_movies,
        medieval_fantasy_tv,
        romance_movies,
        classics_movies,
        international_movies,
        documentary_movies,
        kdrama_intl_tv,
        korean_series,
        japanese_series,
        asian_series,
        local_country_series,
        korean_movies,
        japanese_movies,
        asian_movies,
        local_country_movies,
        thriller_tv,
        docuseries_tv,
        miniseries_tv,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn media_with_cert(id: u64, media_type: &str, cert: Option<&str>) -> MediaItem {
        MediaItem {
            id,
            media_type: media_type.to_string(),
            title: format!("Title {id}"),
            overview: "Overview".to_string(),
            poster_url: None,
            backdrop_url: Some("https://example.com/bg.jpg".to_string()),
            release_date: Some("2025-01-01".to_string()),
            year: Some("2025".to_string()),
            rating: 7.5,
            vote_count: 100,
            genre_ids: vec![],
            certification: cert.map(String::from),
            imdb_rating: None,
            imdb_votes: None,
        }
    }

    #[test]
    fn pin_hash_and_verify_roundtrip() {
        assert!(validate_pin("1234").is_ok());
        assert!(validate_pin("123").is_err());
        assert!(validate_pin("12ab").is_err());

        let hash = hash_pin("2580").expect("hash pin");
        assert!(verify_pin("2580", &hash));
        assert!(!verify_pin("0000", &hash));
    }

    #[test]
    fn maturity_13_filters_r_nc17_tvma_and_unknown() {
        let items = vec![
            media_with_cert(1, "movie", Some("G")),
            media_with_cert(2, "movie", Some("PG-13")),
            media_with_cert(3, "tv", Some("TV-14")),
            media_with_cert(4, "movie", Some("R")),
            media_with_cert(5, "movie", Some("NC-17")),
            media_with_cert(6, "tv", Some("TV-MA")),
            media_with_cert(7, "movie", None),
        ];

        let kids = filter_items_by_maturity(items.clone(), MaturityLevel::Kids);
        let kids_ids: Vec<u64> = kids.iter().map(|m| m.id).collect();
        assert_eq!(kids_ids, vec![1, 2, 3]);

        let adult = filter_items_by_maturity(items, MaturityLevel::Adults);
        assert_eq!(adult.len(), 7);
    }

    #[test]
    fn maturity_filters_every_home_row_and_hero() {
        let r_movie = media_with_cert(10, "movie", Some("R"));
        let tv_ma = media_with_cert(11, "tv", Some("TV-MA"));
        let pg13 = media_with_cert(12, "movie", Some("PG-13"));
        let feed = HomeFeed {
            hero: Some(r_movie.clone()),
            featured: vec![r_movie.clone(), pg13.clone()],
            trending_all: vec![r_movie.clone(), tv_ma.clone(), pg13.clone()],
            trending_movies: vec![r_movie.clone(), pg13.clone()],
            trending_tv: vec![tv_ma.clone()],
            top_rated_movies: vec![r_movie.clone(), pg13.clone()],
            top_rated_tv: vec![tv_ma.clone()],
            now_playing: vec![r_movie],
            ..Default::default()
        };

        let filtered = filter_home_feed_by_maturity(feed, MaturityLevel::Kids);
        assert_eq!(filtered.hero.as_ref().map(|m| m.id), Some(12));
        assert_eq!(filtered.featured.len(), 1);
        assert_eq!(filtered.trending_all.len(), 1);
        assert_eq!(filtered.trending_movies.len(), 1);
        assert!(filtered.trending_tv.is_empty());
        assert_eq!(filtered.top_rated_movies.len(), 1);
        assert!(filtered.top_rated_tv.is_empty());
        assert!(filtered.now_playing.is_empty());
    }
}
