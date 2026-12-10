use anyhow::{Context, Result};
use reqwest::Client;
use serde::Deserialize;

use crate::models::{CastMember, EpisodeItem, HomeFeed, MediaDetail, MediaItem, SeasonSummary};

const TMDB_BASE: &str = "https://api.themoviedb.org/3";
const IMG_POSTER: &str = "https://image.tmdb.org/t/p/w500";
const IMG_BACKDROP: &str = "https://image.tmdb.org/t/p/original";
const IMG_PROFILE: &str = "https://image.tmdb.org/t/p/w185";
const IMG_STILL: &str = "https://image.tmdb.org/t/p/w500";

#[derive(Clone)]
pub struct TmdbClient {
    http: Client,
    api_key: String,
}

impl TmdbClient {
    pub fn new(api_key: String) -> Result<Self> {
        let http = Client::builder()
            .user_agent("Velvet/0.1.0")
            .timeout(std::time::Duration::from_secs(15))
            .build()?;
        Ok(Self { http, api_key })
    }

    async fn get_json<T: for<'de> Deserialize<'de>>(&self, path: &str, extra_query: &[(&str, &str)]) -> Result<T> {
        let url = format!("{TMDB_BASE}{path}");
        let mut req = self.http.get(&url).query(&[("api_key", self.api_key.as_str()), ("language", "en-US")]);
        if !extra_query.is_empty() {
            req = req.query(extra_query);
        }
        let resp = req.send().await.with_context(|| format!("TMDB GET {path} failed"))?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("TMDB {path} returned HTTP {status}: {body}");
        }
        resp.json::<T>().await.with_context(|| format!("TMDB JSON decode failed for {path}"))
    }

    pub async fn get_home_feed(&self) -> Result<HomeFeed> {
        let (t_all, t_mov, t_tv, top_mov, top_tv, now_play) = tokio::try_join!(
            self.fetch_list("/trending/all/day", None, &[]),
            self.fetch_list("/trending/movie/week", Some("movie"), &[]),
            self.fetch_list("/trending/tv/week", Some("tv"), &[]),
            self.fetch_list("/movie/top_rated", Some("movie"), &[]),
            self.fetch_list("/tv/top_rated", Some("tv"), &[]),
            self.fetch_list("/movie/now_playing", Some("movie"), &[]),
        )?;

        let today = today_ymd();
        let filter_released = |items: Vec<MediaItem>| -> Vec<MediaItem> {
            items
                .into_iter()
                .filter(|m| is_released_on(m.release_date.as_deref(), &today))
                .collect()
        };

        let t_all = filter_released(t_all);
        let t_mov = filter_released(t_mov);
        let t_tv = filter_released(t_tv);
        let top_mov = filter_released(top_mov);
        let top_tv = filter_released(top_tv);
        let now_play = filter_released(now_play);

        let mut featured: Vec<MediaItem> = Vec::new();
        for list in [&t_all, &t_mov, &t_tv, &now_play, &top_mov, &top_tv] {
            for item in list {
                if featured.len() >= 12 {
                    break;
                }
                if item.backdrop_url.is_some()
                    && !item.overview.trim().is_empty()
                    && !featured
                        .iter()
                        .any(|f| f.id == item.id && f.media_type == item.media_type)
                {
                    featured.push(item.clone());
                }
            }
        }

        let hero = featured
            .first()
            .cloned()
            .or_else(|| t_all.first().cloned())
            .or_else(|| t_mov.first().cloned());

        Ok(HomeFeed {
            hero,
            featured,
            trending_all: t_all,
            trending_movies: t_mov,
            trending_tv: t_tv,
            top_rated_movies: top_mov,
            top_rated_tv: top_tv,
            now_playing: now_play,
        })
    }

    async fn fetch_list(
        &self,
        path: &str,
        forced_type: Option<&str>,
        extra: &[(&str, &str)],
    ) -> Result<Vec<MediaItem>> {
        let page: TmdbListResponse = self.get_json(path, extra).await?;
        Ok(page
            .results
            .into_iter()
            .filter_map(|raw| raw.into_media_item(forced_type))
            .collect())
    }

    pub async fn search(&self, query: &str, page: u32) -> Result<Vec<MediaItem>> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let page_str = page.max(1).to_string();
        self.fetch_list(
            "/search/multi",
            None,
            &[("query", q), ("page", &page_str), ("include_adult", "false")],
        )
        .await
    }

    pub async fn get_detail(&self, media_type: &str, id: u64) -> Result<MediaDetail> {
        let kind = if media_type == "tv" { "tv" } else { "movie" };
        let path = format!("/{kind}/{id}");
        let raw: TmdbDetailResponse = self
            .get_json(
                &path,
                &[
                    ("append_to_response", "credits,external_ids,recommendations,images,videos"),
                    ("include_image_language", "en,null"),
                    ("include_video_language", "en,null"),
                ],
            )
            .await?;

        let title = raw.title.or(raw.name).unwrap_or_else(|| "Untitled".into());
        let release_date = raw.release_date.or(raw.first_air_date);
        let year = release_date
            .as_deref()
            .and_then(|d| d.split('-').next())
            .filter(|y| !y.is_empty())
            .map(String::from);

        let runtime = raw
            .runtime
            .or_else(|| raw.episode_run_time.as_ref().and_then(|v| v.first().copied()));

        let logo_url = raw
            .images
            .as_ref()
            .and_then(|imgs| imgs.logos.first())
            .map(|l| format!("https://image.tmdb.org/t/p/w500{}", l.file_path));

        let cast = raw
            .credits
            .map(|c| {
                c.cast
                    .into_iter()
                    .take(12)
                    .map(|m| CastMember {
                        id: m.id,
                        name: m.name,
                        character: m.character.unwrap_or_default(),
                        profile_url: m.profile_path.map(|p| format!("{IMG_PROFILE}{p}")),
                    })
                    .collect()
            })
            .unwrap_or_default();

        let seasons = raw
            .seasons
            .unwrap_or_default()
            .into_iter()
            .filter(|s| s.season_number > 0)
            .map(|s| SeasonSummary {
                season_number: s.season_number,
                name: s.name,
                episode_count: s.episode_count,
                air_date: s.air_date,
                poster_url: s.poster_path.map(|p| format!("{IMG_POSTER}{p}")),
            })
            .collect();

        let today = today_ymd();
        let recommendations = raw
            .recommendations
            .map(|r| {
                r.results
                    .into_iter()
                    .filter_map(|item| item.into_media_item(Some(kind)))
                    .filter(|m| is_released_on(m.release_date.as_deref(), &today))
                    .take(16)
                    .collect()
            })
            .unwrap_or_default();

        let trailer_key = raw
            .videos
            .as_ref()
            .and_then(|v| pick_best_youtube_trailer(&v.results));

        let imdb_id = raw
            .imdb_id
            .filter(|s| !s.is_empty())
            .or_else(|| raw.external_ids.and_then(|e| e.imdb_id).filter(|s| !s.is_empty()));

        Ok(MediaDetail {
            id: raw.id,
            media_type: kind.to_string(),
            imdb_id,
            title,
            tagline: raw.tagline.filter(|s| !s.trim().is_empty()),
            overview: raw.overview.unwrap_or_default(),
            poster_url: raw.poster_path.map(|p| format!("{IMG_POSTER}{p}")),
            backdrop_url: raw.backdrop_path.map(|p| format!("{IMG_BACKDROP}{p}")),
            logo_url,
            release_date,
            year,
            runtime,
            rating: raw.vote_average.unwrap_or(0.0),
            vote_count: raw.vote_count.unwrap_or(0),
            genres: raw.genres.into_iter().map(|g| g.name).collect(),
            cast,
            seasons,
            recommendations,
            trailer_key,
        })
    }

    pub async fn get_season_episodes(&self, tv_id: u64, season_number: u32) -> Result<Vec<EpisodeItem>> {
        let path = format!("/tv/{tv_id}/season/{season_number}");
        let raw: TmdbSeasonResponse = self.get_json(&path, &[]).await?;
        Ok(raw
            .episodes
            .into_iter()
            .map(|e| EpisodeItem {
                episode_number: e.episode_number,
                season_number: e.season_number,
                name: e.name,
                overview: e.overview.unwrap_or_default(),
                still_url: e.still_path.map(|p| format!("{IMG_STILL}{p}")),
                air_date: e.air_date,
                runtime: e.runtime,
                rating: e.vote_average.unwrap_or(0.0),
            })
            .collect())
    }
}

#[derive(Deserialize)]
struct TmdbListResponse {
    results: Vec<TmdbRawItem>,
}

#[derive(Deserialize)]
struct TmdbRawItem {
    id: u64,
    media_type: Option<String>,
    title: Option<String>,
    name: Option<String>,
    overview: Option<String>,
    poster_path: Option<String>,
    backdrop_path: Option<String>,
    release_date: Option<String>,
    first_air_date: Option<String>,
    vote_average: Option<f64>,
    vote_count: Option<u64>,
    genre_ids: Option<Vec<u64>>,
}

impl TmdbRawItem {
    fn into_media_item(self, forced_type: Option<&str>) -> Option<MediaItem> {
        let media_type = forced_type
            .map(String::from)
            .or(self.media_type)
            .unwrap_or_else(|| "movie".into());

        if media_type != "movie" && media_type != "tv" {
            return None;
        }
        let title = self.title.or(self.name)?;
        let release_date = self.release_date.or(self.first_air_date);
        let year = release_date
            .as_deref()
            .and_then(|d| d.split('-').next())
            .filter(|y| !y.is_empty())
            .map(String::from);

        Some(MediaItem {
            id: self.id,
            media_type,
            title,
            overview: self.overview.unwrap_or_default(),
            poster_url: self.poster_path.map(|p| format!("{IMG_POSTER}{p}")),
            backdrop_url: self.backdrop_path.map(|p| format!("{IMG_BACKDROP}{p}")),
            release_date,
            year,
            rating: self.vote_average.unwrap_or(0.0),
            vote_count: self.vote_count.unwrap_or(0),
            genre_ids: self.genre_ids.unwrap_or_default(),
        })
    }
}

#[derive(Deserialize)]
struct TmdbDetailResponse {
    id: u64,
    imdb_id: Option<String>,
    title: Option<String>,
    name: Option<String>,
    tagline: Option<String>,
    overview: Option<String>,
    poster_path: Option<String>,
    backdrop_path: Option<String>,
    release_date: Option<String>,
    first_air_date: Option<String>,
    runtime: Option<u32>,
    episode_run_time: Option<Vec<u32>>,
    vote_average: Option<f64>,
    vote_count: Option<u64>,
    #[serde(default)]
    genres: Vec<TmdbGenre>,
    credits: Option<TmdbCredits>,
    external_ids: Option<TmdbExternalIds>,
    seasons: Option<Vec<TmdbSeasonSummary>>,
    recommendations: Option<TmdbListResponse>,
    images: Option<TmdbImages>,
    videos: Option<TmdbVideos>,
}

#[derive(Deserialize)]
struct TmdbVideos {
    #[serde(default)]
    results: Vec<TmdbVideo>,
}

#[derive(Deserialize)]
struct TmdbVideo {
    key: String,
    site: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    official: bool,
}

#[derive(Deserialize)]
struct TmdbGenre {
    name: String,
}

#[derive(Deserialize)]
struct TmdbCredits {
    #[serde(default)]
    cast: Vec<TmdbCast>,
}

#[derive(Deserialize)]
struct TmdbCast {
    id: u64,
    name: String,
    character: Option<String>,
    profile_path: Option<String>,
}

#[derive(Deserialize)]
struct TmdbExternalIds {
    imdb_id: Option<String>,
}

#[derive(Deserialize)]
struct TmdbSeasonSummary {
    season_number: u32,
    name: String,
    episode_count: u32,
    air_date: Option<String>,
    poster_path: Option<String>,
}

#[derive(Deserialize)]
struct TmdbImages {
    #[serde(default)]
    logos: Vec<TmdbImage>,
}

#[derive(Deserialize)]
struct TmdbImage {
    file_path: String,
}

#[derive(Deserialize)]
struct TmdbSeasonResponse {
    #[serde(default)]
    episodes: Vec<TmdbEpisode>,
}

#[derive(Deserialize)]
struct TmdbEpisode {
    episode_number: u32,
    season_number: u32,
    name: String,
    overview: Option<String>,
    still_path: Option<String>,
    air_date: Option<String>,
    runtime: Option<u32>,
    vote_average: Option<f64>,
}

/// Returns today's UTC date formatted as `YYYY-MM-DD`.
pub fn today_ymd() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    // Howard Hinnant's civil-from-days algorithm
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

/// Returns true only if `release_date` (`YYYY-MM-DD`) is present and on or before `today_ymd`.
pub fn is_released_on(release_date: Option<&str>, today_ymd: &str) -> bool {
    let Some(raw) = release_date else {
        return false;
    };
    let trimmed = raw.trim();
    if trimmed.len() < 10 {
        return false;
    }
    let ymd = &trimmed[..10];
    ymd.as_bytes()[4] == b'-' && ymd.as_bytes()[7] == b'-' && ymd <= today_ymd
}

fn pick_best_youtube_trailer(videos: &[TmdbVideo]) -> Option<String> {
    videos
        .iter()
        .filter(|v| v.site.eq_ignore_ascii_case("youtube") && !v.key.trim().is_empty())
        .max_by_key(|v| {
            let k = v.kind.to_lowercase();
            let base = if k == "trailer" {
                100
            } else if k == "teaser" {
                60
            } else if k == "clip" {
                20
            } else {
                5
            };
            base + if v.official { 20 } else { 0 }
        })
        .map(|v| v.key.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_unreleased_titles() {
        assert!(is_released_on(Some("2021-12-15"), "2026-12-10"));
        assert!(is_released_on(Some("2026-12-10"), "2026-12-10"));
        assert!(!is_released_on(Some("2026-12-18"), "2026-12-10"));
        assert!(!is_released_on(Some("2027-05-01"), "2026-12-10"));
        assert!(!is_released_on(Some(""), "2026-12-10"));
        assert!(!is_released_on(None, "2026-12-10"));
        let today = today_ymd();
        assert_eq!(today.len(), 10);
        assert_eq!(&today[4..5], "-");
        assert_eq!(&today[7..8], "-");
    }

    #[test]
    fn picks_official_youtube_trailer_first() {
        let vids = vec![
            TmdbVideo { key: "clip1".into(), site: "YouTube".into(), kind: "Clip".into(), official: true },
            TmdbVideo { key: "teaser1".into(), site: "YouTube".into(), kind: "Teaser".into(), official: true },
            TmdbVideo { key: "unofficial".into(), site: "YouTube".into(), kind: "Trailer".into(), official: false },
            TmdbVideo { key: "official_tr".into(), site: "YouTube".into(), kind: "Trailer".into(), official: true },
            TmdbVideo { key: "vimeo_tr".into(), site: "Vimeo".into(), kind: "Trailer".into(), official: true },
        ];
        assert_eq!(pick_best_youtube_trailer(&vids).as_deref(), Some("official_tr"));
    }
}