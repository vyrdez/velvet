use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use anyhow::{Context, Result};
use futures::stream::{self, StreamExt};
use reqwest::Client;
use serde::Deserialize;

use crate::models::{
    AnimeKind, AnimeSeason, CastMember, CatalogRow, CatalogScope, EpisodeItem, HomeFeed,
    ItemFeatures, MediaDetail, MediaItem, RowSource, SeasonSummary,
};
use crate::store::VelvetStore;

const TMDB_BASE: &str = "https://api.themoviedb.org/3";
const IMG_POSTER: &str = "https://image.tmdb.org/t/p/w500";
const IMG_BACKDROP: &str = "https://image.tmdb.org/t/p/original";
const IMG_PROFILE: &str = "https://image.tmdb.org/t/p/w185";
const IMG_STILL: &str = "https://image.tmdb.org/t/p/w500";

pub const STUDIO_GHIBLI_ID: u32 = 10342;
pub const STUDIO_KYOTO_ANIMATION_ID: u32 = 5438;
pub const STUDIO_MAPPA_ID: u32 = 21444;
pub const STUDIO_UFOTABLE_ID: u32 = 5887;
pub const STUDIO_MADHOUSE_ID: u32 = 3464;
pub const STUDIO_BONES_ID: u32 = 2849;
pub const STUDIO_WIT_ID: u32 = 31058;
pub const STUDIO_A1_PICTURES_ID: u32 = 13113;
pub const STUDIO_CLOVERWORKS_ID: u32 = 121589;
pub const STUDIO_PRODUCTION_IG_ID: u32 = 529;
pub const STUDIO_TRIGGER_ID: u32 = 50942;
pub const STUDIO_TOEI_ANIMATION_ID: u32 = 5542;
pub const STUDIO_SUNRISE_ID: u32 = 3153;
pub const STUDIO_COMIX_WAVE_ID: u32 = 12968;

#[derive(Debug, Clone, Copy)]
struct AnimeStudioDef {
    id: u32,
    slug: &'static str,
    name: &'static str,
    movie_primary: bool,
}

const ANIME_STUDIO_POOL: &[AnimeStudioDef] = &[
    AnimeStudioDef { id: STUDIO_GHIBLI_ID, slug: "ghibli", name: "Studio Ghibli", movie_primary: true },
    AnimeStudioDef { id: STUDIO_KYOTO_ANIMATION_ID, slug: "kyoto_animation", name: "Kyoto Animation", movie_primary: false },
    AnimeStudioDef { id: STUDIO_MAPPA_ID, slug: "mappa", name: "MAPPA", movie_primary: false },
    AnimeStudioDef { id: STUDIO_UFOTABLE_ID, slug: "ufotable", name: "Ufotable", movie_primary: false },
    AnimeStudioDef { id: STUDIO_MADHOUSE_ID, slug: "madhouse", name: "Madhouse", movie_primary: false },
    AnimeStudioDef { id: STUDIO_BONES_ID, slug: "bones", name: "Bones", movie_primary: false },
    AnimeStudioDef { id: STUDIO_WIT_ID, slug: "wit_studio", name: "Wit Studio", movie_primary: false },
    AnimeStudioDef { id: STUDIO_A1_PICTURES_ID, slug: "a1_pictures", name: "A-1 Pictures", movie_primary: false },
    AnimeStudioDef { id: STUDIO_CLOVERWORKS_ID, slug: "cloverworks", name: "CloverWorks", movie_primary: false },
    AnimeStudioDef { id: STUDIO_PRODUCTION_IG_ID, slug: "production_ig", name: "Production I.G", movie_primary: false },
    AnimeStudioDef { id: STUDIO_TRIGGER_ID, slug: "trigger", name: "Studio Trigger", movie_primary: false },
    AnimeStudioDef { id: STUDIO_TOEI_ANIMATION_ID, slug: "toei", name: "Toei Animation", movie_primary: false },
    AnimeStudioDef { id: STUDIO_SUNRISE_ID, slug: "sunrise", name: "Sunrise", movie_primary: false },
    AnimeStudioDef { id: STUDIO_COMIX_WAVE_ID, slug: "comix_wave", name: "CoMix Wave Films", movie_primary: true },
];

fn pick_random_anime_studios(kind: AnimeKind, count: usize) -> Vec<AnimeStudioDef> {
    let mut pool: Vec<AnimeStudioDef> = ANIME_STUDIO_POOL.to_vec();
    let mut x = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x517c_c1b7_2722_0a95)
        ^ match kind {
            AnimeKind::Seasons => 0x9E37_79B9_7F4A_7C15,
            AnimeKind::Movies => 0xBF58_476D_1CE4_E5B9,
        };
    // Fisher-Yates shuffle using splitmix64 step
    for i in (1..pool.len()).rev() {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let j = (z as usize) % (i + 1);
        pool.swap(i, j);
    }
    pool.truncate(count);
    pool
}

type CinemetaSeasonCache = std::sync::Arc<std::sync::RwLock<HashMap<(u64, u32), Vec<EpisodeItem>>>>;

pub fn tmdb_language_tag(app_lang: &str) -> &'static str {
    let base = app_lang
        .trim()
        .split(['-', '_'])
        .next()
        .unwrap_or("en")
        .to_ascii_lowercase();
    match base.as_str() {
        "es" => "es-ES",
        "fr" => "fr-FR",
        "id" => "id-ID",
        "ko" => "ko-KR",
        "ja" => "ja-JP",
        "zh" => "zh-CN",
        _ => "en-US",
    }
}

#[derive(Clone)]
pub struct TmdbClient {
    http: Client,
    api_key: std::sync::Arc<std::sync::RwLock<String>>,
    language: std::sync::Arc<std::sync::RwLock<String>>,
    cinemeta_seasons: CinemetaSeasonCache,
}

impl TmdbClient {
    pub fn new(api_key: String) -> Result<Self> {
        let http = Client::builder()
            .user_agent("Velvet/0.1.0")
            .timeout(std::time::Duration::from_secs(15))
            .build()?;
        Ok(Self {
            http,
            api_key: std::sync::Arc::new(std::sync::RwLock::new(api_key)),
            language: std::sync::Arc::new(std::sync::RwLock::new("en-US".to_owned())),
            cinemeta_seasons: std::sync::Arc::new(std::sync::RwLock::new(HashMap::new())),
        })
    }

    pub fn set_api_key(&self, api_key: String) {
        if let Ok(mut guard) = self.api_key.write() {
            *guard = api_key;
        }
    }

    pub fn set_language(&self, app_lang: &str) {
        let tag = tmdb_language_tag(app_lang);
        if let Ok(mut guard) = self.language.write() {
            *guard = tag.to_owned();
        }
        if let Ok(mut guard) = self.cinemeta_seasons.write() {
            guard.clear();
        }
    }

    fn current_language(&self) -> String {
        self.language
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "en-US".to_owned())
    }

    fn current_api_key(&self) -> String {
        self.api_key
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    async fn get_json<T: for<'de> Deserialize<'de>>(&self, path: &str, extra_query: &[(&str, &str)]) -> Result<T> {
        let lang = self.current_language();
        self.get_json_with_lang(path, &lang, extra_query).await
    }

    async fn get_json_with_lang<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        lang: &str,
        extra_query: &[(&str, &str)],
    ) -> Result<T> {
        let url = format!("{TMDB_BASE}{path}");
        let api_key = self.current_api_key();
        let mut req = self
            .http
            .get(&url)
            .query(&[("api_key", api_key.as_str()), ("language", lang)]);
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
        self.get_home_feed_progressive(|_| {}).await
    }

    pub async fn get_home_feed_progressive<F>(&self, mut on_core_ready: F) -> Result<HomeFeed>
    where
        F: FnMut(HomeFeed) + Send,
    {
        #[derive(Clone, Copy)]
        struct CatalogQuery {
            path: &'static str,
            forced_type: Option<&'static str>,
            extra: &'static [(&'static str, &'static str)],
            two_pages: bool,
        }

        // Stage 1: Core 6 endpoints first (12 concurrent requests) so uncached cold start
        // paints Hero + Featured + Trending + Top Rated + Now Playing in one roundtrip.
        let (raw_t_all, raw_t_mov, raw_t_tv, raw_top_mov, raw_top_tv, raw_now_play) =
            tokio::try_join!(
                self.fetch_list_2pages("/trending/all/day", None, &[]),
                self.fetch_list_2pages("/trending/movie/week", Some("movie"), &[]),
                self.fetch_list_2pages("/trending/tv/week", Some("tv"), &[]),
                self.fetch_list_2pages("/movie/top_rated", Some("movie"), &[]),
                self.fetch_list_2pages("/tv/top_rated", Some("tv"), &[]),
                self.fetch_list_2pages("/movie/now_playing", Some("movie"), &[]),
            )?;

        let today = today_ymd();
        let filter_released = |items: Vec<MediaItem>| -> Vec<MediaItem> {
            items
                .into_iter()
                .filter(|m| is_released_on(m.release_date.as_deref(), &today))
                .collect()
        };
        let dedup_list = |items: Vec<MediaItem>| -> Vec<MediaItem> {
            let mut seen: HashSet<(String, u64)> = HashSet::with_capacity(items.len());
            items
                .into_iter()
                .filter(|m| seen.insert((m.media_type.clone(), m.id)))
                .collect()
        };

        let raw_t_all = dedup_list(filter_released(raw_t_all));
        let raw_t_mov = dedup_list(filter_released(raw_t_mov));
        let raw_t_tv = dedup_list(filter_released(raw_t_tv));
        let raw_top_mov = dedup_list(filter_released(raw_top_mov));
        let raw_top_tv = dedup_list(filter_released(raw_top_tv));
        let raw_now_play = dedup_list(filter_released(raw_now_play));

        let mut extracted_anime_movies: Vec<MediaItem> = Vec::new();
        let mut extracted_anime_tv: Vec<MediaItem> = Vec::new();
        for list in [
            &raw_t_all,
            &raw_t_mov,
            &raw_t_tv,
            &raw_now_play,
            &raw_top_mov,
            &raw_top_tv,
        ] {
            for item in list {
                if item.is_animation() {
                    if item.media_type == "tv" {
                        extracted_anime_tv.push(item.clone());
                    } else {
                        extracted_anime_movies.push(item.clone());
                    }
                }
            }
        }

        let live_action_only = |items: Vec<MediaItem>| -> Vec<MediaItem> {
            let filtered: Vec<MediaItem> =
                items.iter().filter(|m| !m.is_animation()).cloned().collect();
            if filtered.is_empty() { items } else { filtered }
        };

        let base_seed = session_seed();
        let row_seed = |salt: u64| base_seed ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15);

        let t_all = live_action_only(raw_t_all);
        let mut t_mov = live_action_only(raw_t_mov);
        let mut t_tv = live_action_only(raw_t_tv);
        let mut top_mov = live_action_only(raw_top_mov);
        let mut top_tv = live_action_only(raw_top_tv);
        let mut now_play = live_action_only(raw_now_play);

        shuffle_with_seed(&mut top_mov, row_seed(1));
        shuffle_with_seed(&mut top_tv, row_seed(2));
        shuffle_with_seed(&mut now_play, row_seed(3));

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

        let mut core_diversified_mov = t_mov.clone();
        let mut core_diversified_now = now_play.clone();
        let mut core_diversified_top_mov = top_mov.clone();
        diversify_rows_leading(
            &mut [
                &mut core_diversified_mov,
                &mut core_diversified_now,
                &mut core_diversified_top_mov,
            ],
            10,
        );
        let mut core_diversified_tv = t_tv.clone();
        let mut core_diversified_top_tv = top_tv.clone();
        diversify_rows_leading(
            &mut [&mut core_diversified_tv, &mut core_diversified_top_tv],
            10,
        );

        on_core_ready(HomeFeed {
            hero: hero.clone(),
            featured: featured.clone(),
            trending_all: t_all.clone(),
            trending_movies: core_diversified_mov,
            trending_tv: core_diversified_tv,
            top_rated_movies: core_diversified_top_mov,
            top_rated_tv: core_diversified_top_tv,
            now_playing: core_diversified_now,
            anime_movies: dedup_list(extracted_anime_movies.clone()),
            anime_tv: dedup_list(extracted_anime_tv.clone()),
            ..HomeFeed::default()
        });

        const CATALOG_QUERIES: &[CatalogQuery] = &[
            // 0: popular_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("sort_by", "popularity.desc"),
                    ("without_genres", "16"),
                    ("vote_count.gte", "100"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 1: popular_tv
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("sort_by", "popularity.desc"),
                    ("without_genres", "16"),
                    ("vote_count.gte", "100"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 2: action_movies (split pure Action, genre 28)
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "28"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 3: scifi_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "878"),
                    ("without_genres", "16"),
                    ("without_keywords", "9715,9717,180547,849,209568"),
                    ("without_companies", "420,9993,128064,7505"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "250"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 4: comedy_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "35"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 5: drama_crime_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "18|80"),
                    ("without_genres", "16"),
                    ("sort_by", "vote_average.desc"),
                    ("vote_count.gte", "400"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 6: horror_mystery_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "27|9648"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 7: anime_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "100"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 8: crime_drama_tv
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "80|18"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 9: scifi_fantasy_tv
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "10765"),
                    ("without_genres", "16"),
                    ("without_keywords", "9715,9717,180547,849,209568"),
                    ("without_companies", "420,9993,128064,7505"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "100"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 10: comedy_tv
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "35"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "100"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 11: action_adventure_tv
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "10759"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "100"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 12: mystery_tv
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "9648"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "80"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 13: anime_tv
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "100"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 14: thriller_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "53"),
                    ("without_genres", "16"),
                    ("sort_by", "vote_average.desc"),
                    ("vote_count.gte", "400"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 15: fantasy_adventure_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "12|14"),
                    ("without_genres", "16"),
                    ("without_keywords", "9715,9717,180547,849,209568"),
                    ("without_companies", "420,9993,128064,7505"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "200"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 16: romance_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "10749"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "200"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 17: classics_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("without_genres", "16"),
                    ("primary_release_date.gte", "1985-01-01"),
                    ("primary_release_date.lte", "2012-12-31"),
                    ("sort_by", "vote_average.desc"),
                    ("vote_count.gte", "1500"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 18: international_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("without_genres", "16"),
                    ("with_original_language", "ko|ja|fr|es|de"),
                    ("sort_by", "vote_average.desc"),
                    ("vote_count.gte", "300"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 19: documentary_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "99"),
                    ("without_genres", "16"),
                    ("sort_by", "vote_average.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 20: kdrama_intl_tv
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("without_genres", "16"),
                    ("with_original_language", "ko|es|de|fr"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "120"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 21: thriller_tv
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "80|9648"),
                    ("without_genres", "16"),
                    ("sort_by", "vote_average.desc"),
                    ("vote_count.gte", "250"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 22: docuseries_tv
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "99"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "60"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 23: miniseries_tv
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("without_genres", "16"),
                    ("with_type", "2"),
                    ("sort_by", "vote_average.desc"),
                    ("vote_count.gte", "100"),
                    ("include_adult", "false"),
                ],
                two_pages: true,
            },
            // 24: medieval_fantasy_a (merges with Query B for ~30-40 titles)
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "14|12"),
                    ("without_genres", "16,878"),
                    ("with_keywords", "12554|41645|177912|2343|10466|616"),
                    ("without_keywords", "9715,9717,180547,849,209568"),
                    ("without_companies", "420,9993,128064,7505"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "250"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 25: medieval_fantasy_b
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "12|36|14"),
                    ("without_genres", "16,878"),
                    ("with_keywords", "41645|10466|177912|12554|14643"),
                    ("without_keywords", "9715,9717,180547,849,209568"),
                    ("without_companies", "420,9993,128064,7505"),
                    ("sort_by", "vote_average.desc"),
                    ("vote_count.gte", "300"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 26: medieval_fantasy_tv_a (merges with Query B for ~30-40 titles)
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "10765|10759|18"),
                    ("without_genres", "16,35"),
                    ("with_keywords", "12554|41645|177912|2343|10466|616|14643"),
                    ("without_keywords", "9715,9717,180547,849,209568,4565,4458,9882"),
                    ("without_companies", "420,9993,128064,7505"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 27: medieval_fantasy_tv_b
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "10765|10759|18"),
                    ("without_genres", "16,35"),
                    ("with_keywords", "41645|10466|177912|12554|14643"),
                    ("without_keywords", "9715,9717,180547,849,209568,4565,4458,9882"),
                    ("without_companies", "420,9993,128064,7505"),
                    ("sort_by", "vote_average.desc"),
                    ("vote_count.gte", "200"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 28: adventure_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "12"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 29: fantasy_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "14"),
                    ("without_genres", "16"),
                    ("without_keywords", "9715,9717,180547,849,209568"),
                    ("without_companies", "420,9993,128064,7505"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 30: drama_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "18"),
                    ("without_genres", "16"),
                    ("sort_by", "vote_average.desc"),
                    ("vote_count.gte", "400"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 31: crime_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "80"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "200"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 32: horror_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "27"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 33: mystery_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "9648"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 34: action_tv (10759 + action keywords)
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "10759"),
                    ("with_keywords", "9715|9748|180547|10292|417|3070|158718"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "50"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 35: adventure_tv (10759 + adventure keywords)
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "10759"),
                    ("with_keywords", "12554|41645|6917|158130|14643|177912"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "50"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 36: scifi_tv (10765 + scifi keywords)
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "10765"),
                    ("with_keywords", "4565|9882|1612|4458|12190|310|10085"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "50"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 37: fantasy_tv (10765 + fantasy keywords)
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "10765"),
                    ("with_keywords", "12554|41645|177912|2343|10466|616|14643"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "50"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 38: drama_tv
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "18"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 39: crime_tv
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "80"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "100"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 40: horror_tv
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "10765|9648"),
                    ("with_keywords", "9713|12999|315058|6152|15001|10333"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "40"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 41: korean_series (live-action)
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_origin_country", "KR"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "50"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 42: japanese_series (live-action)
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_origin_country", "JP"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "30"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 43: asian_series (live-action, excluding KR & JP)
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    (
                        "with_origin_country",
                        crate::country::ASIAN_ORIGIN_COUNTRIES_EXCLUDING_KR_JP,
                    ),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "40"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 44: airing_now_anime
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "16"),
                    ("with_original_language", "ja"),
                    ("with_status", "0"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "10"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 45: anime_studio_ghibli
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_genres", "16"),
                    ("with_companies", "10342"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "50"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 46: anime_studio_kyoto_animation
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "16"),
                    ("with_companies", "5438"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "10"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 47: anime_studio_mappa
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "16"),
                    ("with_companies", "21444"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "10"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 48: anime_studio_ufotable
            CatalogQuery {
                path: "/discover/tv",
                forced_type: Some("tv"),
                extra: &[
                    ("with_genres", "16"),
                    ("with_companies", "5887"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "10"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 49: on_the_air_tv (for latest_releases)
            CatalogQuery {
                path: "/tv/on_the_air",
                forced_type: Some("tv"),
                extra: &[],
                two_pages: false,
            },
            // 50: korean_movies
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_origin_country", "KR"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "50"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 51: japanese_movies (live-action)
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    ("with_origin_country", "JP"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "30"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
            // 52: asian_movies (live-action, excluding KR & JP)
            CatalogQuery {
                path: "/discover/movie",
                forced_type: Some("movie"),
                extra: &[
                    (
                        "with_origin_country",
                        crate::country::ASIAN_ORIGIN_COUNTRIES_EXCLUDING_KR_JP,
                    ),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "30"),
                    ("include_adult", "false"),
                ],
                two_pages: false,
            },
        ];

        // Bounded concurrency (<= 16 queries × 2 pages = 32 in-flight HTTP requests).
        let fetched: Vec<(usize, Result<Vec<MediaItem>>)> =
            stream::iter(0..CATALOG_QUERIES.len())
                .map(|idx| async move {
                    let q = CATALOG_QUERIES[idx];
                    let res = if q.two_pages {
                        self.fetch_list_2pages(q.path, q.forced_type, q.extra).await
                    } else {
                        self.fetch_list(q.path, q.forced_type, q.extra).await
                    };
                    (idx, res)
                })
                .buffer_unordered(16)
                .collect()
                .await;

        let mut catalog: Vec<Result<Vec<MediaItem>>> =
            (0..CATALOG_QUERIES.len()).map(|_| Ok(Vec::new())).collect();
        for (idx, res) in fetched {
            catalog[idx] = res;
        }
        let mut catalog_iter = catalog.into_iter();
        let mut next_res = || catalog_iter.next().unwrap_or_else(|| Ok(Vec::new()));

        let popular_movies_res = next_res();
        let popular_tv_res = next_res();
        let action_movies_res = next_res();
        let scifi_movies_res = next_res();
        let comedy_movies_res = next_res();
        let drama_crime_movies_res = next_res();
        let horror_mystery_movies_res = next_res();
        let anime_movies_res = next_res();
        let crime_drama_tv_res = next_res();
        let scifi_fantasy_tv_res = next_res();
        let comedy_tv_res = next_res();
        let action_adventure_tv_res = next_res();
        let mystery_tv_res = next_res();
        let anime_tv_res = next_res();
        let thriller_movies_res = next_res();
        let fantasy_adventure_movies_res = next_res();
        let romance_movies_res = next_res();
        let classics_movies_res = next_res();
        let international_movies_res = next_res();
        let documentary_movies_res = next_res();
        let kdrama_intl_tv_res = next_res();
        let thriller_tv_res = next_res();
        let docuseries_tv_res = next_res();
        let miniseries_tv_res = next_res();
        let medieval_fantasy_a_res = next_res();
        let medieval_fantasy_b_res = next_res();
        let medieval_fantasy_tv_a_res = next_res();
        let medieval_fantasy_tv_b_res = next_res();
        let adventure_movies_res = next_res();
        let fantasy_movies_res = next_res();
        let drama_movies_res = next_res();
        let crime_movies_res = next_res();
        let horror_movies_res = next_res();
        let mystery_movies_res = next_res();
        let action_tv_res = next_res();
        let adventure_tv_res = next_res();
        let scifi_tv_res = next_res();
        let fantasy_tv_res = next_res();
        let drama_tv_res = next_res();
        let crime_tv_res = next_res();
        let horror_tv_res = next_res();
        let korean_series_res = next_res();
        let japanese_series_res = next_res();
        let asian_series_res = next_res();
        let airing_now_anime_res = next_res();
        let anime_studio_ghibli_res = next_res();
        let anime_studio_kyoto_animation_res = next_res();
        let anime_studio_mappa_res = next_res();
        let anime_studio_ufotable_res = next_res();
        let on_the_air_tv_res = next_res();
        let korean_movies_res = next_res();
        let japanese_movies_res = next_res();
        let asian_movies_res = next_res();

        let mut popular_movies = dedup_list(filter_released(popular_movies_res.unwrap_or_default()));
        let mut popular_tv = dedup_list(filter_released(popular_tv_res.unwrap_or_default()));
        let mut action_movies = dedup_list(filter_released(action_movies_res.unwrap_or_default()));
        let mut scifi_movies = dedup_list(filter_released(scifi_movies_res.unwrap_or_default()));
        let mut comedy_movies = dedup_list(filter_released(comedy_movies_res.unwrap_or_default()));
        let mut drama_crime_movies =
            dedup_list(filter_released(drama_crime_movies_res.unwrap_or_default()));
        let mut horror_mystery_movies =
            dedup_list(filter_released(horror_mystery_movies_res.unwrap_or_default()));
        let mut crime_drama_tv = dedup_list(filter_released(crime_drama_tv_res.unwrap_or_default()));
        let mut scifi_fantasy_tv =
            dedup_list(filter_released(scifi_fantasy_tv_res.unwrap_or_default()));
        let mut comedy_tv = dedup_list(filter_released(comedy_tv_res.unwrap_or_default()));
        let mut action_adventure_tv =
            dedup_list(filter_released(action_adventure_tv_res.unwrap_or_default()));
        let mut mystery_tv = dedup_list(filter_released(mystery_tv_res.unwrap_or_default()));

        let mut thriller_movies =
            dedup_list(filter_released(thriller_movies_res.unwrap_or_default()));
        let mut fantasy_adventure_movies =
            dedup_list(filter_released(fantasy_adventure_movies_res.unwrap_or_default()));
        let mut medieval_a = filter_released(medieval_fantasy_a_res.unwrap_or_default()).into_iter();
        let mut medieval_b = filter_released(medieval_fantasy_b_res.unwrap_or_default()).into_iter();
        let mut medieval_combined = Vec::new();
        loop {
            let a = medieval_a.next();
            let b = medieval_b.next();
            if a.is_none() && b.is_none() {
                break;
            }
            if let Some(item) = a {
                medieval_combined.push(item);
            }
            if let Some(item) = b {
                medieval_combined.push(item);
            }
        }
        let mut medieval_fantasy_movies = dedup_list(medieval_combined);
        let mut medieval_tv_a =
            filter_released(medieval_fantasy_tv_a_res.unwrap_or_default()).into_iter();
        let mut medieval_tv_b =
            filter_released(medieval_fantasy_tv_b_res.unwrap_or_default()).into_iter();
        let mut medieval_tv_combined = Vec::new();
        loop {
            let a = medieval_tv_a.next();
            let b = medieval_tv_b.next();
            if a.is_none() && b.is_none() {
                break;
            }
            if let Some(item) = a {
                medieval_tv_combined.push(item);
            }
            if let Some(item) = b {
                medieval_tv_combined.push(item);
            }
        }
        let mut medieval_fantasy_tv = dedup_list(medieval_tv_combined);
        let mut romance_movies = dedup_list(filter_released(romance_movies_res.unwrap_or_default()));
        let mut classics_movies =
            dedup_list(filter_released(classics_movies_res.unwrap_or_default()));
        let mut international_movies =
            dedup_list(filter_released(international_movies_res.unwrap_or_default()));
        let mut documentary_movies =
            dedup_list(filter_released(documentary_movies_res.unwrap_or_default()));
        let mut kdrama_intl_tv = dedup_list(filter_released(kdrama_intl_tv_res.unwrap_or_default()));
        let mut thriller_tv = dedup_list(filter_released(thriller_tv_res.unwrap_or_default()));
        let mut docuseries_tv = dedup_list(filter_released(docuseries_tv_res.unwrap_or_default()));
        let mut miniseries_tv = dedup_list(filter_released(miniseries_tv_res.unwrap_or_default()));
        let mut adventure_movies =
            dedup_list(filter_released(adventure_movies_res.unwrap_or_default()));
        let mut fantasy_movies =
            dedup_list(filter_released(fantasy_movies_res.unwrap_or_default()));
        let mut drama_movies = dedup_list(filter_released(drama_movies_res.unwrap_or_default()));
        let mut crime_movies = dedup_list(filter_released(crime_movies_res.unwrap_or_default()));
        let mut horror_movies = dedup_list(filter_released(horror_movies_res.unwrap_or_default()));
        let mut mystery_movies =
            dedup_list(filter_released(mystery_movies_res.unwrap_or_default()));
        let mut action_tv = dedup_list(filter_released(action_tv_res.unwrap_or_default()));
        let mut adventure_tv = dedup_list(filter_released(adventure_tv_res.unwrap_or_default()));
        let mut scifi_tv = dedup_list(filter_released(scifi_tv_res.unwrap_or_default()));
        let mut fantasy_tv = dedup_list(filter_released(fantasy_tv_res.unwrap_or_default()));
        let mut drama_tv = dedup_list(filter_released(drama_tv_res.unwrap_or_default()));
        let mut crime_tv = dedup_list(filter_released(crime_tv_res.unwrap_or_default()));
        let mut horror_tv = dedup_list(filter_released(horror_tv_res.unwrap_or_default()));
        let mut korean_series = dedup_list(filter_released(korean_series_res.unwrap_or_default()));
        let mut japanese_series =
            dedup_list(filter_released(japanese_series_res.unwrap_or_default()));
        let mut asian_series = dedup_list(filter_released(asian_series_res.unwrap_or_default()));
        let mut korean_movies = dedup_list(filter_released(korean_movies_res.unwrap_or_default()));
        let mut japanese_movies =
            dedup_list(filter_released(japanese_movies_res.unwrap_or_default()));
        let mut asian_movies = dedup_list(filter_released(asian_movies_res.unwrap_or_default()));
        let mut airing_now_anime = {
            let (cur_y, cur_season) = current_anime_season_and_year();
            let (cur_start, cur_end) = cur_season.date_bounds(cur_y);
            let seasonal = self
                .fetch_list(
                    "/discover/tv",
                    Some("tv"),
                    &[
                        ("with_genres", "16"),
                        ("with_original_language", "ja|ko"),
                        ("first_air_date.gte", cur_start.as_str()),
                        ("first_air_date.lte", cur_end.as_str()),
                        ("sort_by", "popularity.desc"),
                        ("vote_count.gte", "1"),
                        ("include_adult", "false"),
                    ],
                )
                .await
                .unwrap_or_default();
            if !seasonal.is_empty() {
                dedup_list(seasonal)
            } else {
                dedup_list(filter_released(airing_now_anime_res.unwrap_or_default()))
            }
        };
        let mut anime_studio_ghibli =
            dedup_list(filter_released(anime_studio_ghibli_res.unwrap_or_default()));
        let mut anime_studio_kyoto_animation = dedup_list(filter_released(
            anime_studio_kyoto_animation_res.unwrap_or_default(),
        ));
        let mut anime_studio_mappa =
            dedup_list(filter_released(anime_studio_mappa_res.unwrap_or_default()));
        let mut anime_studio_ufotable =
            dedup_list(filter_released(anime_studio_ufotable_res.unwrap_or_default()));

        let on_the_air_tv = live_action_only(dedup_list(filter_released(
            on_the_air_tv_res.unwrap_or_default(),
        )));
        let mut latest_combined = Vec::with_capacity(now_play.len() + on_the_air_tv.len());
        let mut now_iter = now_play.iter().cloned();
        let mut air_iter = on_the_air_tv.into_iter();
        loop {
            let m = now_iter.next();
            let t = air_iter.next();
            if m.is_none() && t.is_none() {
                break;
            }
            if let Some(item) = m {
                latest_combined.push(item);
            }
            if let Some(item) = t {
                latest_combined.push(item);
            }
        }
        let latest_releases = dedup_list(latest_combined);

        extracted_anime_movies.extend(filter_released(anime_movies_res.unwrap_or_default()));
        let mut anime_movies = dedup_list(extracted_anime_movies);

        extracted_anime_tv.extend(filter_released(anime_tv_res.unwrap_or_default()));
        let mut anime_tv = dedup_list(extracted_anime_tv);

        // Session-seeded randomization for all non-Top-10 rows so every launch feels fresh.
        shuffle_with_seed(&mut popular_movies, row_seed(4));
        shuffle_with_seed(&mut popular_tv, row_seed(5));
        shuffle_with_seed(&mut action_movies, row_seed(6));
        shuffle_with_seed(&mut scifi_movies, row_seed(7));
        shuffle_with_seed(&mut comedy_movies, row_seed(8));
        shuffle_with_seed(&mut drama_crime_movies, row_seed(9));
        shuffle_with_seed(&mut horror_mystery_movies, row_seed(10));
        shuffle_with_seed(&mut anime_movies, row_seed(11));
        shuffle_with_seed(&mut crime_drama_tv, row_seed(12));
        shuffle_with_seed(&mut scifi_fantasy_tv, row_seed(13));
        shuffle_with_seed(&mut comedy_tv, row_seed(14));
        shuffle_with_seed(&mut action_adventure_tv, row_seed(15));
        shuffle_with_seed(&mut mystery_tv, row_seed(16));
        shuffle_with_seed(&mut anime_tv, row_seed(17));
        shuffle_with_seed(&mut thriller_movies, row_seed(18));
        shuffle_with_seed(&mut fantasy_adventure_movies, row_seed(19));
        shuffle_with_seed(&mut romance_movies, row_seed(20));
        shuffle_with_seed(&mut classics_movies, row_seed(21));
        shuffle_with_seed(&mut international_movies, row_seed(22));
        shuffle_with_seed(&mut documentary_movies, row_seed(23));
        shuffle_with_seed(&mut kdrama_intl_tv, row_seed(24));
        shuffle_with_seed(&mut thriller_tv, row_seed(25));
        shuffle_with_seed(&mut docuseries_tv, row_seed(26));
        shuffle_with_seed(&mut miniseries_tv, row_seed(27));
        shuffle_with_seed(&mut medieval_fantasy_movies, row_seed(28));
        shuffle_with_seed(&mut medieval_fantasy_tv, row_seed(29));
        shuffle_with_seed(&mut adventure_movies, row_seed(30));
        shuffle_with_seed(&mut fantasy_movies, row_seed(31));
        shuffle_with_seed(&mut drama_movies, row_seed(32));
        shuffle_with_seed(&mut crime_movies, row_seed(33));
        shuffle_with_seed(&mut horror_movies, row_seed(34));
        shuffle_with_seed(&mut mystery_movies, row_seed(35));
        shuffle_with_seed(&mut action_tv, row_seed(36));
        shuffle_with_seed(&mut adventure_tv, row_seed(37));
        shuffle_with_seed(&mut scifi_tv, row_seed(38));
        shuffle_with_seed(&mut fantasy_tv, row_seed(39));
        shuffle_with_seed(&mut drama_tv, row_seed(40));
        shuffle_with_seed(&mut crime_tv, row_seed(41));
        shuffle_with_seed(&mut horror_tv, row_seed(42));
        shuffle_with_seed(&mut korean_series, row_seed(43));
        shuffle_with_seed(&mut japanese_series, row_seed(44));
        shuffle_with_seed(&mut asian_series, row_seed(45));
        shuffle_with_seed(&mut airing_now_anime, row_seed(46));
        shuffle_with_seed(&mut anime_studio_ghibli, row_seed(47));
        shuffle_with_seed(&mut anime_studio_kyoto_animation, row_seed(48));
        shuffle_with_seed(&mut anime_studio_mappa, row_seed(49));
        shuffle_with_seed(&mut anime_studio_ufotable, row_seed(50));
        shuffle_with_seed(&mut korean_movies, row_seed(51));
        shuffle_with_seed(&mut japanese_movies, row_seed(52));
        shuffle_with_seed(&mut asian_movies, row_seed(53));

        // Cross-row leading-slot diversity so rows never open with the same posters.
        diversify_rows_leading(
            &mut [
                &mut t_mov,
                &mut popular_movies,
                &mut now_play,
                &mut action_movies,
                &mut adventure_movies,
                &mut thriller_movies,
                &mut scifi_movies,
                &mut fantasy_movies,
                &mut medieval_fantasy_movies,
                &mut fantasy_adventure_movies,
                &mut comedy_movies,
                &mut drama_movies,
                &mut crime_movies,
                &mut drama_crime_movies,
                &mut romance_movies,
                &mut horror_movies,
                &mut mystery_movies,
                &mut horror_mystery_movies,
                &mut classics_movies,
                &mut international_movies,
                &mut korean_movies,
                &mut japanese_movies,
                &mut asian_movies,
                &mut documentary_movies,
                &mut top_mov,
            ],
            10,
        );
        diversify_rows_leading(
            &mut [
                &mut t_tv,
                &mut popular_tv,
                &mut crime_drama_tv,
                &mut drama_tv,
                &mut crime_tv,
                &mut thriller_tv,
                &mut scifi_tv,
                &mut fantasy_tv,
                &mut scifi_fantasy_tv,
                &mut medieval_fantasy_tv,
                &mut action_tv,
                &mut adventure_tv,
                &mut action_adventure_tv,
                &mut comedy_tv,
                &mut horror_tv,
                &mut mystery_tv,
                &mut korean_series,
                &mut japanese_series,
                &mut asian_series,
                &mut kdrama_intl_tv,
                &mut miniseries_tv,
                &mut docuseries_tv,
                &mut top_tv,
            ],
            10,
        );

        Ok(HomeFeed {
            hero,
            featured,
            trending_all: t_all,
            trending_movies: t_mov,
            trending_tv: t_tv,
            top_rated_movies: top_mov,
            top_rated_tv: top_tv,
            now_playing: now_play,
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
            local_country_series: Vec::new(),
            korean_movies,
            japanese_movies,
            asian_movies,
            local_country_movies: Vec::new(),
            thriller_tv,
            docuseries_tv,
            miniseries_tv,
        })
    }

    pub async fn fetch_local_country_series(
        &self,
        country_code: &str,
        page: u32,
    ) -> Result<Vec<MediaItem>> {
        let code = country_code.trim().to_ascii_uppercase();
        if code.len() != 2 || !code.chars().all(|c| c.is_ascii_alphabetic()) {
            return Ok(Vec::new());
        }
        let page_str = page.max(1).to_string();
        let items = self
            .fetch_list(
                "/discover/tv",
                Some("tv"),
                &[
                    ("with_origin_country", code.as_str()),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "15"),
                    ("include_adult", "false"),
                    ("page", page_str.as_str()),
                ],
            )
            .await?;
        let today = today_ymd();
        Ok(dedup_media_items(
            items
                .into_iter()
                .filter(|m| is_released_on(m.release_date.as_deref(), &today))
                .collect(),
        ))
    }

    pub async fn fetch_local_country_movies(
        &self,
        country_code: &str,
        page: u32,
    ) -> Result<Vec<MediaItem>> {
        let code = country_code.trim().to_ascii_uppercase();
        if code.len() != 2 || !code.chars().all(|c| c.is_ascii_alphabetic()) {
            return Ok(Vec::new());
        }
        let page_str = page.max(1).to_string();
        let items = self
            .fetch_list(
                "/discover/movie",
                Some("movie"),
                &[
                    ("with_origin_country", code.as_str()),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "15"),
                    ("include_adult", "false"),
                    ("page", page_str.as_str()),
                ],
            )
            .await?;
        let today = today_ymd();
        Ok(dedup_media_items(
            items
                .into_iter()
                .filter(|m| is_released_on(m.release_date.as_deref(), &today))
                .collect(),
        ))
    }

    async fn fetch_list(
        &self,
        path: &str,
        forced_type: Option<&str>,
        extra: &[(&str, &str)],
    ) -> Result<Vec<MediaItem>> {
        let cur_lang = self.current_language();
        let page: TmdbListResponse = self.get_json_with_lang(path, &cur_lang, extra).await?;
        let mut items: Vec<MediaItem> = page
            .results
            .into_iter()
            .filter_map(|raw| raw.into_media_item(forced_type))
            .collect();

        if cur_lang != "en-US" {
            let needs_fallback = items.iter().any(|m| {
                m.overview.trim().is_empty() || title_needs_en_fallback(&m.title, &cur_lang)
            });
            if needs_fallback
                && let Ok(en_page) = self
                    .get_json_with_lang::<TmdbListResponse>(path, "en-US", extra)
                    .await
            {
                let en_by_id: HashMap<(String, u64), MediaItem> = en_page
                    .results
                    .into_iter()
                    .filter_map(|raw| raw.into_media_item(forced_type))
                    .map(|m| ((m.media_type.clone(), m.id), m))
                    .collect();
                for item in &mut items {
                    if let Some(en) = en_by_id.get(&(item.media_type.clone(), item.id)) {
                        if item.overview.trim().is_empty() && !en.overview.trim().is_empty() {
                            item.overview = en.overview.clone();
                        }
                        if title_needs_en_fallback(&item.title, &cur_lang)
                            && !en.title.trim().is_empty()
                        {
                            item.title = en.title.clone();
                        }
                    }
                }
            }
        }

        Ok(items)
    }

    async fn fetch_list_2pages(
        &self,
        path: &str,
        forced_type: Option<&str>,
        extra: &[(&str, &str)],
    ) -> Result<Vec<MediaItem>> {
        let base_page = extra
            .iter()
            .rev()
            .find(|(k, _)| *k == "page")
            .and_then(|(_, v)| v.parse::<u32>().ok())
            .unwrap_or(1)
            .max(1);
        let p1_str = base_page.to_string();
        let p2_str = (base_page + 1).to_string();

        let mut params1: Vec<(&str, &str)> = extra
            .iter()
            .copied()
            .filter(|(k, _)| *k != "page")
            .collect();
        let mut params2 = params1.clone();
        params1.push(("page", &p1_str));
        params2.push(("page", &p2_str));

        let (p1_res, p2_res) = tokio::join!(
            self.fetch_list(path, forced_type, &params1),
            self.fetch_list(path, forced_type, &params2),
        );

        let mut items = p1_res?;
        if let Ok(p2) = p2_res {
            items.extend(p2);
        }
        let mut seen: HashSet<(String, u64)> = HashSet::with_capacity(items.len());
        items.retain(|m| seen.insert((m.media_type.clone(), m.id)));
        Ok(items)
    }

    async fn fetch_catalog_row_spec(&self, spec: CatalogRowSpec) -> CatalogRow {
        let param_refs: Vec<(&str, &str)> = spec
            .params
            .iter()
            .map(|(k, v)| (*k, v.as_str()))
            .collect();
        let items = self
            .fetch_list(spec.path, spec.forced_type, &param_refs)
            .await
            .unwrap_or_default();
        let items = dedup_media_items(items);
        CatalogRow {
            id: spec.id,
            title: spec.title,
            items,
            source: spec.source,
        }
    }

    pub async fn fetch_row_page(&self, source: &RowSource, page: u32) -> Result<Vec<MediaItem>> {
        if let RowSource::DetailFranchise {
            media_type,
            id,
            collection_id,
        } = source
        {
            if page != 1 {
                return Ok(Vec::new());
            }
            return self
                .fetch_franchise_items(media_type, *id, *collection_id)
                .await;
        }
        let today = today_ymd();
        let Some(query) = build_row_page_query(source, page, &today) else {
            return Ok(Vec::new());
        };
        let param_refs: Vec<(&str, &str)> = query
            .params
            .iter()
            .map(|(k, v)| (*k, v.as_str()))
            .collect();
        let mut items = self
            .fetch_list(&query.path, query.forced_type, &param_refs)
            .await?;
        if query.filter_released {
            items.retain(|m| is_released_on(m.release_date.as_deref(), &today));
        }
        items = dedup_media_items(items);
        if query.live_action_only {
            let filtered: Vec<MediaItem> =
                items.iter().filter(|m| !m.is_animation()).cloned().collect();
            if !filtered.is_empty() {
                items = filtered;
            }
        }
        Ok(items)
    }

    pub async fn fetch_anime_catalog(
        &self,
        kind: AnimeKind,
        year: Option<u16>,
        season: AnimeSeason,
        page: u32,
    ) -> Result<Vec<MediaItem>> {
        let (path, forced_type) = match kind {
            AnimeKind::Seasons => ("/discover/tv", "tv"),
            AnimeKind::Movies => ("/discover/movie", "movie"),
        };
        let page_str = page.max(1).to_string();
        let mut params: Vec<(&str, String)> = vec![
            ("with_genres", "16".to_string()),
            ("with_original_language", "ja|ko".to_string()),
            ("sort_by", "popularity.desc".to_string()),
            ("include_adult", "false".to_string()),
            ("page", page_str),
        ];

        match kind {
            AnimeKind::Seasons => {
                let effective_year = year.or_else(|| {
                    if season != AnimeSeason::All {
                        Some(current_anime_year())
                    } else {
                        None
                    }
                });
                if let Some(y) = effective_year {
                    let (start, end) = season.date_bounds(y);
                    params.push(("air_date.gte", start));
                    params.push(("air_date.lte", end));
                }
            }
            AnimeKind::Movies => {
                if let Some(y) = year {
                    params.push(("primary_release_date.gte", format!("{y}-01-01")));
                    params.push(("primary_release_date.lte", format!("{y}-12-31")));
                }
            }
        }

        let param_refs: Vec<(&str, &str)> =
            params.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let items = self
            .fetch_list(path, Some(forced_type), &param_refs)
            .await?;
        Ok(dedup_media_items(items))
    }

    pub async fn fetch_anime_rows(
        &self,
        kind: AnimeKind,
        year: Option<u16>,
        season: AnimeSeason,
    ) -> Result<Vec<CatalogRow>> {
        if year.is_none() && season == AnimeSeason::All {
            let today = today_ymd();
            let (path, forced_type, date_sort, date_lte_key, action_genre, fantasy_genre, scifi_genre) =
                match kind {
                    AnimeKind::Seasons => (
                        "/discover/tv",
                        Some("tv"),
                        "first_air_date.desc",
                        "first_air_date.lte",
                        "16,10759",
                        "16,10765",
                        "16,10765",
                    ),
                    AnimeKind::Movies => (
                        "/discover/movie",
                        Some("movie"),
                        "primary_release_date.desc",
                        "primary_release_date.lte",
                        "16,28",
                        "16,14",
                        "16,878",
                    ),
                };
            let kind_tag = match kind {
                AnimeKind::Seasons => "seasons",
                AnimeKind::Movies => "movies",
            };

            let (action_genre_id, fantasy_genre_id) = match kind {
                AnimeKind::Seasons => (10759, 10765),
                AnimeKind::Movies => (28, 14),
            };

            let s0 = CatalogRowSpec {
                id: format!("anime_{kind_tag}_trending"),
                title: "Trending Anime".to_string(),
                path,
                forced_type,
                params: vec![
                    ("with_genres", "16".into()),
                    ("with_original_language", "ja".into()),
                    ("sort_by", "popularity.desc".into()),
                    ("vote_count.gte", "20".into()),
                    ("include_adult", "false".into()),
                    ("page", "1".into()),
                ],
                source: RowSource::AnimePopular { kind, year, season },
            };
            let s1 = CatalogRowSpec {
                id: format!("anime_{kind_tag}_latest"),
                title: "Latest Releases".to_string(),
                path,
                forced_type,
                params: vec![
                    ("with_genres", "16".into()),
                    ("with_original_language", "ja".into()),
                    ("sort_by", date_sort.into()),
                    (date_lte_key, today),
                    ("vote_count.gte", "10".into()),
                    ("include_adult", "false".into()),
                    ("page", "1".into()),
                ],
                source: RowSource::AnimeLatest { kind, year, season },
            };
            let s2 = CatalogRowSpec {
                id: format!("anime_{kind_tag}_top_rated"),
                title: "Top Rated Anime".to_string(),
                path,
                forced_type,
                params: vec![
                    ("with_genres", "16".into()),
                    ("with_original_language", "ja".into()),
                    ("sort_by", "vote_average.desc".into()),
                    ("vote_count.gte", "150".into()),
                    ("include_adult", "false".into()),
                    ("page", "1".into()),
                ],
                source: RowSource::AnimeTopRated { kind, year, season },
            };
            let s3 = CatalogRowSpec {
                id: format!("anime_{kind_tag}_action"),
                title: "Action & Shonen".to_string(),
                path,
                forced_type,
                params: vec![
                    ("with_genres", action_genre.into()),
                    ("with_original_language", "ja".into()),
                    ("sort_by", "popularity.desc".into()),
                    ("vote_count.gte", "20".into()),
                    ("include_adult", "false".into()),
                    ("page", "1".into()),
                ],
                source: RowSource::AnimeGenre {
                    kind,
                    genre_id: action_genre_id,
                    year,
                    season,
                },
            };
            let s4 = CatalogRowSpec {
                id: format!("anime_{kind_tag}_fantasy"),
                title: "Fantasy & Isekai".to_string(),
                path,
                forced_type,
                params: vec![
                    ("with_genres", fantasy_genre.into()),
                    ("with_original_language", "ja".into()),
                    ("sort_by", "popularity.desc".into()),
                    ("vote_count.gte", "20".into()),
                    ("include_adult", "false".into()),
                    ("page", "1".into()),
                ],
                source: RowSource::AnimeGenre {
                    kind,
                    genre_id: fantasy_genre_id,
                    year,
                    season,
                },
            };
            let s5 = CatalogRowSpec {
                id: format!("anime_{kind_tag}_scifi"),
                title: "Sci-Fi & Mecha".to_string(),
                path,
                forced_type,
                params: vec![
                    ("with_genres", scifi_genre.into()),
                    ("with_original_language", "ja".into()),
                    (
                        "sort_by",
                        if kind == AnimeKind::Seasons {
                            "vote_average.desc".into()
                        } else {
                            "popularity.desc".into()
                        },
                    ),
                    ("vote_count.gte", "30".into()),
                    ("include_adult", "false".into()),
                    ("page", "1".into()),
                ],
                source: RowSource::AnimeGenre {
                    kind,
                    genre_id: 878,
                    year,
                    season,
                },
            };

            let (cur_season_y, cur_season) = current_anime_season_and_year();
            let (cur_season_start, cur_season_end) = cur_season.date_bounds(cur_season_y);
            let s6 = CatalogRowSpec {
                id: format!("anime_{kind_tag}_airing_now"),
                title: "Airing Now Anime".to_string(),
                path: "/discover/tv",
                forced_type: Some("tv"),
                params: vec![
                    ("with_genres", "16".into()),
                    ("with_original_language", "ja|ko".into()),
                    ("first_air_date.gte", cur_season_start),
                    ("first_air_date.lte", cur_season_end),
                    ("sort_by", "popularity.desc".into()),
                    ("vote_count.gte", "1".into()),
                    ("include_adult", "false".into()),
                    ("page", "1".into()),
                ],
                source: RowSource::AiringNowAnime,
            };
            let s7 = CatalogRowSpec {
                id: format!("anime_{kind_tag}_comedy"),
                title: "Comedy & Slice of Life".to_string(),
                path,
                forced_type,
                params: vec![
                    ("with_genres", "16,35".into()),
                    ("with_original_language", "ja".into()),
                    ("sort_by", "popularity.desc".into()),
                    ("vote_count.gte", "20".into()),
                    ("include_adult", "false".into()),
                    ("page", "1".into()),
                ],
                source: RowSource::AnimeGenre {
                    kind,
                    genre_id: 35,
                    year,
                    season,
                },
            };
            let s8 = CatalogRowSpec {
                id: format!("anime_{kind_tag}_drama_mystery"),
                title: "Drama & Mystery Anime".to_string(),
                path,
                forced_type,
                params: vec![
                    ("with_genres", "16,18".into()),
                    ("with_original_language", "ja".into()),
                    ("sort_by", "vote_average.desc".into()),
                    ("vote_count.gte", "30".into()),
                    ("include_adult", "false".into()),
                    ("page", "1".into()),
                ],
                source: RowSource::AnimeGenre {
                    kind,
                    genre_id: 18,
                    year,
                    season,
                },
            };
            let selected_studios = pick_random_anime_studios(kind, 8);
            let studio_specs: Vec<CatalogRowSpec> = selected_studios
                .into_iter()
                .map(|st| {
                    let use_movie = matches!(kind, AnimeKind::Movies) || st.movie_primary;
                    let (st_path, st_forced_type, min_votes) = if use_movie {
                        ("/discover/movie", Some("movie"), "25")
                    } else {
                        ("/discover/tv", Some("tv"), "10")
                    };
                    CatalogRowSpec {
                        id: format!("anime_{kind_tag}_studio_{}", st.slug),
                        title: st.name.to_string(),
                        path: st_path,
                        forced_type: st_forced_type,
                        params: vec![
                            ("with_genres", "16".into()),
                            ("with_companies", st.id.to_string()),
                            ("sort_by", "popularity.desc".into()),
                            ("vote_count.gte", min_votes.into()),
                            ("include_adult", "false".into()),
                            ("page", "1".into()),
                        ],
                        source: RowSource::AnimeStudio { studio_id: st.id },
                    }
                })
                .collect();

            let (r0, r1, r2, r3, r4, r5, r6, r7, r8) = tokio::join!(
                self.fetch_catalog_row_spec(s0),
                self.fetch_catalog_row_spec(s1),
                self.fetch_catalog_row_spec(s2),
                self.fetch_catalog_row_spec(s3),
                self.fetch_catalog_row_spec(s4),
                self.fetch_catalog_row_spec(s5),
                self.fetch_catalog_row_spec(s6),
                self.fetch_catalog_row_spec(s7),
                self.fetch_catalog_row_spec(s8),
            );
            let studio_rows = futures::future::join_all(
                studio_specs
                    .into_iter()
                    .map(|spec| self.fetch_catalog_row_spec(spec)),
            )
            .await;

            let mut out: Vec<CatalogRow> = [r0, r6, r1, r2, r3, r4, r5, r7, r8]
                .into_iter()
                .filter(|r| !r.items.is_empty())
                .collect();
            let mut studio_count = 0usize;
            for sr in studio_rows {
                if !sr.items.is_empty() && studio_count < 6 {
                    out.push(sr);
                    studio_count += 1;
                }
            }
            return Ok(out);
        }

        let (path, forced_type) = match kind {
            AnimeKind::Seasons => ("/discover/tv", Some("tv")),
            AnimeKind::Movies => ("/discover/movie", Some("movie")),
        };

        let label = match kind {
            AnimeKind::Seasons => {
                let y = year.unwrap_or_else(current_anime_year);
                if season == AnimeSeason::All {
                    format!("{y}")
                } else {
                    format!("{} {y}", season.label())
                }
            }
            AnimeKind::Movies => match year {
                Some(y) => format!("{y}"),
                None => season.label().to_string(),
            },
        };

        let mut top_params: Vec<(&str, String)> = vec![
            ("with_genres", "16".into()),
            (
                "with_original_language",
                if kind == AnimeKind::Seasons {
                    "ja|ko".into()
                } else {
                    "ja".into()
                },
            ),
            ("sort_by", "vote_average.desc".into()),
            ("vote_count.gte", "5".into()),
            ("include_adult", "false".into()),
            ("page", "1".into()),
        ];
        match kind {
            AnimeKind::Seasons => {
                let y = year.unwrap_or_else(current_anime_year);
                let (start, end) = season.date_bounds(y);
                top_params.push(("air_date.gte", start));
                top_params.push(("air_date.lte", end));
            }
            AnimeKind::Movies => {
                if let Some(y) = year {
                    top_params.push(("primary_release_date.gte", format!("{y}-01-01")));
                    top_params.push(("primary_release_date.lte", format!("{y}-12-31")));
                }
            }
        }
        let top_spec = CatalogRowSpec {
            id: format!("anime_filtered_top_{label}"),
            title: format!("Top Rated in {label}"),
            path,
            forced_type,
            params: top_params,
            source: RowSource::AnimeTopRated { kind, year, season },
        };

        let (pop1_res, top_row, pop2_res) = tokio::join!(
            self.fetch_anime_catalog(kind, year, season, 1),
            self.fetch_catalog_row_spec(top_spec),
            self.fetch_anime_catalog(kind, year, season, 2),
        );

        let mut rows = Vec::with_capacity(3);
        let pop1 = pop1_res.unwrap_or_default();
        if !pop1.is_empty() {
            rows.push(CatalogRow {
                id: format!("anime_filtered_popular_{label}"),
                title: format!("Popular in {label}"),
                items: pop1,
                source: RowSource::AnimePopular { kind, year, season },
            });
        }
        if !top_row.items.is_empty() {
            rows.push(top_row);
        }
        let pop2 = pop2_res.unwrap_or_default();
        if !pop2.is_empty() {
            rows.push(CatalogRow {
                id: format!("anime_filtered_more_{label}"),
                title: format!("More Anime ({label})"),
                items: pop2,
                source: RowSource::AnimePopular { kind, year, season },
            });
        }
        Ok(rows)
    }

    pub async fn fetch_catalog_batch(
        &self,
        scope: CatalogScope,
        batch_index: u32,
    ) -> Result<Vec<CatalogRow>> {
        let [s0, s1, s2] = build_catalog_batch_specs(scope, batch_index);
        let (r0, r1, r2) = tokio::join!(
            self.fetch_catalog_row_spec(s0),
            self.fetch_catalog_row_spec(s1),
            self.fetch_catalog_row_spec(s2),
        );
        Ok([r0, r1, r2]
            .into_iter()
            .filter(|r| !r.items.is_empty())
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
        let mut detail = self.get_detail_raw(media_type, id).await?;
        if let Some(ref imdb_id) = detail.imdb_id {
            detail.imdb_rating = self.fetch_imdb_rating(&detail.media_type, imdb_id).await;
        }
        Ok(detail)
    }

    pub async fn get_detail_raw(&self, media_type: &str, id: u64) -> Result<MediaDetail> {
        let kind = if media_type == "tv" { "tv" } else { "movie" };
        let path = format!("/{kind}/{id}");
        let append = if kind == "tv" {
            "credits,external_ids,recommendations,similar,images,videos,content_ratings"
        } else {
            "credits,external_ids,recommendations,similar,images,videos,release_dates"
        };
        let cur_lang = self.current_language();
        let short_lang = cur_lang.split('-').next().unwrap_or("en");
        let img_langs = if short_lang == "en" {
            "en,null".to_owned()
        } else {
            format!("{short_lang},en,null")
        };
        let raw: TmdbDetailResponse = self
            .get_json_with_lang(
                &path,
                &cur_lang,
                &[
                    ("append_to_response", append),
                    ("include_image_language", img_langs.as_str()),
                    ("include_video_language", "en,id,ja,ko,es,fr,de,zh,pt,it,hi,null"),
                ],
            )
            .await?;

        let mut title = raw.title.or(raw.name).unwrap_or_else(|| "Untitled".into());
        let mut english_title: Option<String> = None;
        let mut tagline = raw.tagline.filter(|s| !s.trim().is_empty());
        let mut overview = raw.overview.unwrap_or_default();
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

        let mut seasons: Vec<SeasonSummary> = raw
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
        let collection_id = raw.belongs_to_collection.as_ref().map(|c| c.id);
        let collection_name = raw
            .belongs_to_collection
            .as_ref()
            .map(|c| c.name.trim().to_string())
            .filter(|s| !s.is_empty());

        let mut recommendations = merge_detail_recommendations(
            raw.recommendations,
            raw.similar,
            kind,
            raw.id,
            &today,
        );

        let mut trailer_key = raw
            .videos
            .as_ref()
            .and_then(|v| pick_best_youtube_trailer(&v.results));

        if cur_lang != "en-US" {
            let recs_need_fallback = recommendations.iter().any(|m| {
                m.overview.trim().is_empty() || title_needs_en_fallback(&m.title, &cur_lang)
            });
            if (overview.trim().is_empty()
                || tagline.is_none()
                || title_needs_en_fallback(&title, &cur_lang)
                || trailer_key.is_none()
                || recs_need_fallback)
                && let Ok(en_raw) = self
                    .get_json_with_lang::<TmdbDetailResponse>(
                        &path,
                        "en-US",
                        &[
                            ("append_to_response", "recommendations,similar,videos"),
                            ("include_video_language", "en,id,ja,ko,es,fr,de,zh,pt,it,hi,null"),
                        ],
                    )
                    .await
            {
                if overview.trim().is_empty()
                    && let Some(en_ov) = en_raw.overview.filter(|s| !s.trim().is_empty())
                {
                    overview = en_ov;
                }
                if tagline.is_none() {
                    tagline = en_raw.tagline.filter(|s| !s.trim().is_empty());
                }
                if let Some(en_title) = en_raw
                    .title
                    .or(en_raw.name)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                {
                    if title_needs_en_fallback(&title, &cur_lang) {
                        title = en_title.clone();
                    }
                    if en_title != title {
                        english_title = Some(en_title);
                    }
                }
                if trailer_key.is_none() {
                    trailer_key = en_raw
                        .videos
                        .as_ref()
                        .and_then(|v| pick_best_youtube_trailer(&v.results));
                }
                if recs_need_fallback {
                    let en_recs: HashMap<(String, u64), MediaItem> = merge_detail_recommendations(
                        en_raw.recommendations,
                        en_raw.similar,
                        kind,
                        raw.id,
                        &today,
                    )
                    .into_iter()
                    .map(|m| ((m.media_type.clone(), m.id), m))
                    .collect();
                    for rec in &mut recommendations {
                        if let Some(en) = en_recs.get(&(rec.media_type.clone(), rec.id)) {
                            if rec.overview.trim().is_empty() && !en.overview.trim().is_empty() {
                                rec.overview = en.overview.clone();
                            }
                            if title_needs_en_fallback(&rec.title, &cur_lang)
                                && !en.title.trim().is_empty()
                            {
                                rec.title = en.title.clone();
                            }
                        }
                    }
                }
            }
        }

        let imdb_id = raw
            .imdb_id
            .filter(|s| !s.is_empty())
            .or_else(|| raw.external_ids.and_then(|e| e.imdb_id).filter(|s| !s.is_empty()));

        // Reconcile multi-cour TV season splits (e.g., Frieren S1 + S2 on Stremio/Torrentio vs
        // TMDB's merged single Season 1) using Cinemeta so Season tabs & Torrentio queries match.
        if kind == "tv"
            && let Some(ref imdb) = imdb_id
            && let Some((cm_seasons, mut cm_eps_by_season)) =
                self.fetch_cinemeta_seasons(imdb, &seasons).await
            && cm_seasons.len() > seasons.len()
        {
            let tmdb_season_nums: Vec<u32> = seasons.iter().map(|s| s.season_number).collect();
            let tmdb_eps_results = stream::iter(tmdb_season_nums)
                .map(|snum| self.fetch_tmdb_season_localized(raw.id, snum))
                .buffered(4)
                .collect::<Vec<_>>()
                .await;
            let mut flat_tmdb_eps: Vec<EpisodeItem> = tmdb_eps_results
                .into_iter()
                .filter_map(Result::ok)
                .flatten()
                .collect();
            flat_tmdb_eps.sort_by_key(|e| (e.season_number, e.episode_number));
            overlay_tmdb_episodes_onto_cinemeta(&mut cm_eps_by_season, &flat_tmdb_eps);
            if let Ok(mut guard) = self.cinemeta_seasons.write() {
                for (snum, eps) in cm_eps_by_season {
                    guard.insert((raw.id, snum), eps);
                }
            }
            seasons = cm_seasons;
        }

        let certification = if kind == "tv" {
            raw.content_ratings
                .as_ref()
                .and_then(|r| pick_tv_certification(&r.results))
        } else {
            raw.release_dates
                .as_ref()
                .and_then(|r| pick_movie_certification(&r.results))
        };

        let mut franchise_items = if let Some(cid) = collection_id {
            self.fetch_collection_parts(cid, kind, raw.id, &today)
                .await
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        let franchise_roots: Vec<String> = [Some(title.as_str()), english_title.as_deref()]
            .into_iter()
            .flatten()
            .map(normalize_franchise_title)
            .filter(|r| r.len() >= 3)
            .collect();

        let (matched_franchise, filtered_recs) = partition_franchise_from_recommendations(
            recommendations,
            &franchise_items,
            &franchise_roots,
        );
        recommendations = filtered_recs;
        let mut seen_franchise: HashSet<(String, u64)> = franchise_items
            .iter()
            .map(|m| (m.media_type.clone(), m.id))
            .collect();
        for item in matched_franchise {
            if seen_franchise.insert((item.media_type.clone(), item.id)) {
                franchise_items.push(item);
            }
        }

        Ok(MediaDetail {
            id: raw.id,
            media_type: kind.to_string(),
            imdb_id,
            original_language: raw
                .original_language
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty()),
            title,
            english_title,
            tagline,
            overview,
            poster_url: raw.poster_path.map(|p| format!("{IMG_POSTER}{p}")),
            backdrop_url: raw.backdrop_path.map(|p| format!("{IMG_BACKDROP}{p}")),
            logo_url,
            release_date,
            year,
            runtime,
            rating: raw.vote_average.unwrap_or(0.0),
            imdb_rating: None,
            imdb_votes: None,
            vote_count: raw.vote_count.unwrap_or(0),
            genres: raw.genres.into_iter().map(|g| g.name).collect(),
            cast,
            seasons,
            recommendations,
            franchise_items,
            collection_id,
            collection_name,
            trailer_key,
            certification,
        })
    }

    async fn fetch_collection_parts(
        &self,
        collection_id: u64,
        self_kind: &str,
        self_id: u64,
        today: &str,
    ) -> Result<Vec<MediaItem>> {
        let path = format!("/collection/{collection_id}");
        let cur_lang = self.current_language();
        let resp: TmdbCollectionResponse = self.get_json_with_lang(&path, &cur_lang, &[]).await?;
        let mut parts: Vec<MediaItem> = resp
            .parts
            .into_iter()
            .filter_map(|raw| raw.into_media_item(Some("movie")))
            .filter(|m| !(m.media_type == self_kind && m.id == self_id))
            .filter(|m| is_released_on(m.release_date.as_deref(), today))
            .collect();
        parts.sort_by(|a, b| a.release_date.cmp(&b.release_date));
        Ok(dedup_media_items(parts))
    }

    pub async fn fetch_franchise_items(
        &self,
        media_type: &str,
        id: u64,
        collection_id: Option<u64>,
    ) -> Result<Vec<MediaItem>> {
        let today = today_ymd();
        if let Some(cid) = collection_id {
            let parts = self
                .fetch_collection_parts(cid, media_type, id, &today)
                .await?;
            if !parts.is_empty() {
                return Ok(parts);
            }
        }
        let detail = self.get_detail_raw(media_type, id).await?;
        Ok(detail.franchise_items)
    }

    pub async fn fetch_external_imdb_id(&self, media_type: &str, id: u64) -> Option<String> {
        let kind = if media_type == "tv" { "tv" } else { "movie" };
        let url = format!("{TMDB_BASE}/{kind}/{id}/external_ids");
        let api_key = self.current_api_key();
        let resp = self
            .http
            .get(&url)
            .query(&[("api_key", api_key.as_str())])
            .timeout(std::time::Duration::from_secs(3))
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let parsed: TmdbExternalIds = resp.json().await.ok()?;
        parsed
            .imdb_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    pub async fn find_by_imdb_id(&self, imdb_id: &str) -> Result<Option<MediaItem>> {
        self.find_by_imdb_id_for_type(imdb_id, "movie").await
    }

    pub async fn find_by_imdb_id_for_type(
        &self,
        imdb_id: &str,
        media_type: &str,
    ) -> Result<Option<MediaItem>> {
        let trimmed = imdb_id.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let url = format!("{TMDB_BASE}/find/{trimmed}");
        let api_key = self.current_api_key();
        let resp = self
            .http
            .get(&url)
            .query(&[
                ("api_key", api_key.as_str()),
                ("external_source", "imdb_id"),
            ])
            .timeout(std::time::Duration::from_secs(3))
            .send()
            .await?;
        if !resp.status().is_success() {
            return Ok(None);
        }
        let v: serde_json::Value = resp.json().await?;
        let prefer_tv = media_type.trim().eq_ignore_ascii_case("tv")
            || media_type.trim().eq_ignore_ascii_case("series");
        let order = if prefer_tv {
            [("tv_results", "tv"), ("movie_results", "movie")]
        } else {
            [("movie_results", "movie"), ("tv_results", "tv")]
        };
        for (key, mtype) in order {
            if let Some(first) = v.get(key).and_then(|arr| arr.as_array()).and_then(|a| a.first())
                && let Some(id) = first.get("id").and_then(|x| x.as_u64())
            {
                let title = first
                    .get("title")
                    .or_else(|| first.get("name"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_owned();
                let date = first
                    .get("release_date")
                    .or_else(|| first.get("first_air_date"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("");
                let year = date.get(0..4).map(str::to_owned);
                return Ok(Some(MediaItem {
                    id,
                    media_type: mtype.to_owned(),
                    title,
                    year,
                    release_date: (!date.is_empty()).then(|| date.to_owned()),
                    overview: String::new(),
                    poster_url: None,
                    backdrop_url: None,
                    rating: 0.0,
                    vote_count: 0,
                    genre_ids: Vec::new(),
                    certification: None,
                    imdb_rating: None,
                    imdb_votes: None,
                }));
            }
        }
        Ok(None)
    }

    pub async fn fetch_imdb_rating(&self, media_type: &str, imdb_id: &str) -> Option<f64> {
        let trimmed = imdb_id.trim();
        if trimmed.is_empty() {
            return None;
        }
        let cinemeta_kind = if media_type == "tv" { "series" } else { "movie" };
        let url = format!("https://v3-cinemeta.strem.io/meta/{cinemeta_kind}/{trimmed}.json");
        let resp = self
            .http
            .get(&url)
            .timeout(std::time::Duration::from_secs(3))
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let parsed: CinemetaMetaResponse = resp.json().await.ok()?;
        let raw = parsed.meta?.imdb_rating?;
        parse_imdb_rating_value(&raw)
    }

    async fn fetch_cinemeta_seasons(
        &self,
        imdb_id: &str,
        fallback_posters: &[SeasonSummary],
    ) -> Option<(Vec<SeasonSummary>, HashMap<u32, Vec<EpisodeItem>>)> {
        let url = format!("https://v3-cinemeta.strem.io/meta/series/{imdb_id}.json");
        let resp = self
            .http
            .get(&url)
            .timeout(std::time::Duration::from_secs(4))
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let parsed: CinemetaMetaResponse = resp.json().await.ok()?;
        let meta = parsed.meta?;
        let poster_fallback = fallback_posters.first().and_then(|s| s.poster_url.clone());
        build_cinemeta_seasons(&meta.videos, poster_fallback)
    }

    pub async fn fetch_certification(&self, media_type: &str, id: u64) -> Result<Option<String>> {
        if media_type == "tv" {
            let path = format!("/tv/{id}/content_ratings");
            let raw: TmdbContentRatings = self.get_json(&path, &[]).await?;
            Ok(pick_tv_certification(&raw.results))
        } else {
            let path = format!("/movie/{id}/release_dates");
            let raw: TmdbReleaseDates = self.get_json(&path, &[]).await?;
            Ok(pick_movie_certification(&raw.results))
        }
    }

    pub async fn enrich_items_certifications(
        &self,
        items: &mut [MediaItem],
        store: Option<&VelvetStore>,
    ) {
        let mut unique: Vec<(String, u64)> = Vec::new();
        for item in items.iter() {
            if item.certification.is_none()
                && !unique
                    .iter()
                    .any(|(t, id)| *id == item.id && t == &item.media_type)
            {
                unique.push((item.media_type.clone(), item.id));
            }
        }
        if unique.is_empty() {
            return;
        }
        let resolved = self.resolve_certifications_batch(&unique, store).await;
        for item in items.iter_mut() {
            if item.certification.is_none()
                && let Some(cert) = resolved.get(&(item.media_type.clone(), item.id))
            {
                item.certification = cert.clone();
            }
        }
    }

    pub async fn enrich_home_feed_certifications(
        &self,
        feed: &mut HomeFeed,
        store: Option<&VelvetStore>,
    ) {
        let mut unique: Vec<(String, u64)> = Vec::new();
        let mut collect = |list: &[MediaItem]| {
            for item in list {
                if item.certification.is_none()
                    && !unique
                        .iter()
                        .any(|(t, id)| *id == item.id && t == &item.media_type)
                {
                    unique.push((item.media_type.clone(), item.id));
                }
            }
        };
        collect(&feed.featured);
        collect(&feed.trending_all);
        collect(&feed.trending_movies);
        collect(&feed.trending_tv);
        collect(&feed.top_rated_movies);
        collect(&feed.top_rated_tv);
        collect(&feed.now_playing);
        collect(&feed.popular_movies);
        collect(&feed.popular_tv);
        collect(&feed.action_movies);
        collect(&feed.scifi_movies);
        collect(&feed.comedy_movies);
        collect(&feed.drama_crime_movies);
        collect(&feed.horror_mystery_movies);
        collect(&feed.anime_movies);
        collect(&feed.crime_drama_tv);
        collect(&feed.scifi_fantasy_tv);
        collect(&feed.comedy_tv);
        collect(&feed.action_adventure_tv);
        collect(&feed.mystery_tv);
        collect(&feed.anime_tv);
        collect(&feed.thriller_movies);
        collect(&feed.fantasy_adventure_movies);
        collect(&feed.medieval_fantasy_movies);
        collect(&feed.medieval_fantasy_tv);
        collect(&feed.romance_movies);
        collect(&feed.classics_movies);
        collect(&feed.international_movies);
        collect(&feed.documentary_movies);
        collect(&feed.kdrama_intl_tv);
        collect(&feed.thriller_tv);
        collect(&feed.docuseries_tv);
        collect(&feed.miniseries_tv);
        if let Some(h) = feed.hero.as_ref()
            && h.certification.is_none()
            && !unique.iter().any(|(t, id)| *id == h.id && t == &h.media_type)
        {
            unique.push((h.media_type.clone(), h.id));
        }

        if unique.is_empty() {
            return;
        }
        let resolved = self.resolve_certifications_batch(&unique, store).await;
        let apply = |list: &mut [MediaItem]| {
            for item in list.iter_mut() {
                if item.certification.is_none()
                    && let Some(cert) = resolved.get(&(item.media_type.clone(), item.id))
                {
                    item.certification = cert.clone();
                }
            }
        };
        apply(&mut feed.featured);
        apply(&mut feed.trending_all);
        apply(&mut feed.trending_movies);
        apply(&mut feed.trending_tv);
        apply(&mut feed.top_rated_movies);
        apply(&mut feed.top_rated_tv);
        apply(&mut feed.now_playing);
        apply(&mut feed.popular_movies);
        apply(&mut feed.popular_tv);
        apply(&mut feed.action_movies);
        apply(&mut feed.scifi_movies);
        apply(&mut feed.comedy_movies);
        apply(&mut feed.drama_crime_movies);
        apply(&mut feed.horror_mystery_movies);
        apply(&mut feed.anime_movies);
        apply(&mut feed.crime_drama_tv);
        apply(&mut feed.scifi_fantasy_tv);
        apply(&mut feed.comedy_tv);
        apply(&mut feed.action_adventure_tv);
        apply(&mut feed.mystery_tv);
        apply(&mut feed.anime_tv);
        apply(&mut feed.thriller_movies);
        apply(&mut feed.fantasy_adventure_movies);
        apply(&mut feed.medieval_fantasy_movies);
        apply(&mut feed.medieval_fantasy_tv);
        apply(&mut feed.romance_movies);
        apply(&mut feed.classics_movies);
        apply(&mut feed.international_movies);
        apply(&mut feed.documentary_movies);
        apply(&mut feed.kdrama_intl_tv);
        apply(&mut feed.thriller_tv);
        apply(&mut feed.docuseries_tv);
        apply(&mut feed.miniseries_tv);
        if let Some(h) = feed.hero.as_mut()
            && h.certification.is_none()
            && let Some(cert) = resolved.get(&(h.media_type.clone(), h.id))
        {
            h.certification = cert.clone();
        }
    }

    async fn resolve_certifications_batch(
        &self,
        keys: &[(String, u64)],
        store: Option<&VelvetStore>,
    ) -> HashMap<(String, u64), Option<String>> {
        let mut out: HashMap<(String, u64), Option<String>> = HashMap::new();
        let mut missing: Vec<(String, u64)> = Vec::new();

        for (media_type, id) in keys {
            if let Some(s) = store
                && let Ok(Some(cached)) = s.get_cached_certification(media_type, *id)
            {
                out.insert((media_type.clone(), *id), cached);
                continue;
            }
            missing.push((media_type.clone(), *id));
        }

        let fetched: Vec<(String, u64, Option<String>)> = stream::iter(missing)
            .map(|(mt, id)| async move {
                let cert = self.fetch_certification(&mt, id).await.ok().flatten();
                (mt, id, cert)
            })
            .buffer_unordered(12)
            .collect()
            .await;

        for (mt, id, cert) in fetched {
            if let Some(s) = store {
                let _ = s.put_cached_certification(&mt, id, cert.as_deref());
            }
            out.insert((mt, id), cert);
        }
        out
    }

    pub async fn get_season_episodes(&self, tv_id: u64, season_number: u32) -> Result<Vec<EpisodeItem>> {
        if let Ok(guard) = self.cinemeta_seasons.read()
            && let Some(cached_eps) = guard.get(&(tv_id, season_number))
        {
            return Ok(cached_eps.clone());
        }
        self.fetch_tmdb_season_localized(tv_id, season_number).await
    }

    async fn fetch_tmdb_season_localized(
        &self,
        tv_id: u64,
        season_number: u32,
    ) -> Result<Vec<EpisodeItem>> {
        let path = format!("/tv/{tv_id}/season/{season_number}");
        let cur_lang = self.current_language();
        let raw: TmdbSeasonResponse = self.get_json_with_lang(&path, &cur_lang, &[]).await?;
        let mut episodes: Vec<EpisodeItem> = raw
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
            .collect();

        if cur_lang != "en-US" {
            let needs_fallback = episodes.iter().any(|ep| {
                ep.overview.trim().is_empty()
                    || title_needs_en_fallback(&ep.name, &cur_lang)
                    || ep.name.starts_with("Episode ")
            });
            if needs_fallback
                && let Ok(en_raw) = self
                    .get_json_with_lang::<TmdbSeasonResponse>(&path, "en-US", &[])
                    .await
            {
                let en_by_ep: HashMap<u32, TmdbEpisode> = en_raw
                    .episodes
                    .into_iter()
                    .map(|e| (e.episode_number, e))
                    .collect();
                for ep in &mut episodes {
                    if let Some(en) = en_by_ep.get(&ep.episode_number) {
                        if ep.overview.trim().is_empty()
                            && let Some(ref en_ov) = en.overview
                            && !en_ov.trim().is_empty()
                        {
                            ep.overview = en_ov.clone();
                        }
                        if (title_needs_en_fallback(&ep.name, &cur_lang)
                            || ep.name.starts_with("Episode "))
                            && !en.name.trim().is_empty()
                        {
                            ep.name = en.name.clone();
                        }
                        if ep.still_url.is_none() {
                            ep.still_url = en.still_path.as_ref().map(|p| format!("{IMG_STILL}{p}"));
                        }
                        if ep.runtime.is_none() {
                            ep.runtime = en.runtime;
                        }
                        if ep.rating <= 0.0
                            && let Some(r) = en.vote_average
                        {
                            ep.rating = r;
                        }
                    }
                }
            }
        }

        Ok(episodes)
    }

    pub async fn fetch_item_features(&self, media_type: &str, id: u64) -> Result<ItemFeatures> {
        let kind = if media_type == "tv" { "tv" } else { "movie" };
        let path = format!("/{kind}/{id}");
        let raw: TmdbItemFeaturesResponse = self
            .get_json(&path, &[("append_to_response", "keywords,credits")])
            .await?;

        let genre_ids = raw.genres.into_iter().map(|g| g.id).collect();

        let keyword_ids = raw
            .keywords
            .map(|kw| {
                let list = if !kw.keywords.is_empty() {
                    kw.keywords
                } else {
                    kw.results
                };
                list.into_iter().take(12).map(|k| k.id).collect()
            })
            .unwrap_or_default();

        let top_cast_ids = raw
            .credits
            .as_ref()
            .map(|c| c.cast.iter().take(5).map(|m| m.id).collect())
            .unwrap_or_default();

        let mut director_ids: Vec<u64> = Vec::new();
        if kind == "tv" {
            for creator in raw.created_by.unwrap_or_default() {
                if !director_ids.contains(&creator.id) {
                    director_ids.push(creator.id);
                    if director_ids.len() >= 3 {
                        break;
                    }
                }
            }
        } else if let Some(credits) = raw.credits.as_ref() {
            for crew in &credits.crew {
                if crew.job.as_deref() == Some("Director") && !director_ids.contains(&crew.id) {
                    director_ids.push(crew.id);
                    if director_ids.len() >= 3 {
                        break;
                    }
                }
            }
        }

        let original_language = raw
            .original_language
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());

        let release_date = raw.release_date.or(raw.first_air_date);
        let decade = parse_decade(release_date.as_deref());

        let runtime_mins = raw.runtime.filter(|&r| r > 0).or_else(|| {
            raw.episode_run_time
                .as_ref()
                .and_then(|v| v.first().copied())
                .filter(|&r| r > 0)
        });
        let runtime_bucket = classify_runtime_bucket(runtime_mins);

        Ok(ItemFeatures {
            media_type: kind.to_string(),
            media_id: id,
            genre_ids,
            keyword_ids,
            top_cast_ids,
            director_ids,
            original_language,
            decade,
            runtime_bucket,
        })
    }

    pub async fn fetch_recommendations_and_similar(
        &self,
        media_type: &str,
        id: u64,
    ) -> Result<Vec<(MediaItem, f64)>> {
        let kind = if media_type == "tv" { "tv" } else { "movie" };
        let rec_path = format!("/{kind}/{id}/recommendations");
        let sim_path = format!("/{kind}/{id}/similar");
        let (recs, sims) = tokio::try_join!(
            self.fetch_list(&rec_path, Some(kind), &[]),
            self.fetch_list(&sim_path, Some(kind), &[]),
        )?;

        let today = today_ymd();
        let mut by_key: HashMap<(String, u64), (MediaItem, f64)> = HashMap::new();
        let mut order: Vec<(String, u64)> = Vec::new();

        for (idx, item) in recs
            .into_iter()
            .filter(|m| is_released_on(m.release_date.as_deref(), &today))
            .enumerate()
        {
            let strength = 1.0 - (idx as f64 / 25.0).min(0.6);
            let key = (item.media_type.clone(), item.id);
            if let Some(existing) = by_key.get_mut(&key) {
                if strength > existing.1 {
                    existing.1 = strength;
                }
            } else {
                order.push(key.clone());
                by_key.insert(key, (item, strength));
            }
        }

        for (idx, item) in sims
            .into_iter()
            .filter(|m| is_released_on(m.release_date.as_deref(), &today))
            .enumerate()
        {
            let strength = 0.75 - (idx as f64 / 30.0).min(0.5);
            let key = (item.media_type.clone(), item.id);
            if let Some(existing) = by_key.get_mut(&key) {
                if strength > existing.1 {
                    existing.1 = strength;
                }
            } else {
                order.push(key.clone());
                by_key.insert(key, (item, strength));
            }
        }

        let mut out: Vec<(MediaItem, f64)> = order
            .into_iter()
            .filter_map(|k| by_key.remove(&k))
            .collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1));
        Ok(out)
    }

    pub async fn discover_genre_page(
        &self,
        media_type: &str,
        genre_id: Option<u64>,
        page: u32,
        sort_by: Option<&str>,
    ) -> Result<Vec<MediaItem>> {
        self.discover_browse_page(media_type, genre_id, None, None, page, sort_by)
            .await
    }

    pub async fn discover_browse_page(
        &self,
        media_type: &str,
        genre_id: Option<u64>,
        origin_country: Option<&str>,
        without_genres: Option<&str>,
        page: u32,
        sort_by: Option<&str>,
    ) -> Result<Vec<MediaItem>> {
        let genre_slice: &[u64] = match &genre_id {
            Some(gid) => std::slice::from_ref(gid),
            None => &[],
        };
        self.discover_by_genres_sorted(
            media_type,
            genre_slice,
            origin_country,
            without_genres,
            page,
            sort_by,
        )
        .await
    }

    pub async fn discover_by_genres(
        &self,
        media_type: &str,
        genre_ids: &[u64],
        page: u32,
    ) -> Result<Vec<MediaItem>> {
        self.discover_by_genres_sorted(media_type, genre_ids, None, None, page, None)
            .await
    }

    async fn discover_by_genres_sorted(
        &self,
        media_type: &str,
        genre_ids: &[u64],
        origin_country: Option<&str>,
        without_genres: Option<&str>,
        page: u32,
        sort_by: Option<&str>,
    ) -> Result<Vec<MediaItem>> {
        let kind = if media_type == "tv" { "tv" } else { "movie" };
        let path = format!("/discover/{kind}");
        let page_str = page.max(1).to_string();
        let (genres_str, keywords_filter) = resolve_discover_genre_query(kind, genre_ids);
        let country_filter = origin_country.map(str::trim).filter(|s| !s.is_empty());
        let exclude_genres = without_genres.map(str::trim).filter(|s| !s.is_empty());

        let sort_str = sort_by
            .filter(|s| !s.is_empty())
            .unwrap_or("popularity.desc");
        let is_newest_sort = sort_str.starts_with("primary_release_date.desc")
            || sort_str.starts_with("first_air_date.desc");
        let min_votes = if country_filter.is_some() {
            if sort_str.starts_with("vote_average") {
                "50"
            } else if is_newest_sort {
                "5"
            } else {
                "15"
            }
        } else if keywords_filter.is_some() {
            if sort_str.starts_with("vote_average") {
                "50"
            } else if is_newest_sort {
                "5"
            } else {
                "25"
            }
        } else if sort_str.starts_with("vote_average") {
            "200"
        } else if is_newest_sort {
            "10"
        } else {
            "50"
        };

        let today = today_ymd();
        let mut query: Vec<(&str, &str)> = vec![
            ("sort_by", sort_str),
            ("vote_count.gte", min_votes),
            ("include_adult", "false"),
            ("page", &page_str),
        ];
        if is_newest_sort {
            let date_lte_key = if kind == "tv" {
                "first_air_date.lte"
            } else {
                "primary_release_date.lte"
            };
            query.push((date_lte_key, &today));
        }
        if !genres_str.is_empty() {
            query.push(("with_genres", &genres_str));
        }
        if let Some(keywords) = keywords_filter {
            query.push(("with_keywords", keywords));
        }
        if let Some(country) = country_filter {
            query.push(("with_origin_country", country));
        }
        if let Some(exclude) = exclude_genres {
            query.push(("without_genres", exclude));
        }

        let items = self.fetch_list(&path, Some(kind), &query).await?;
        Ok(items
            .into_iter()
            .filter(|m| is_released_on(m.release_date.as_deref(), &today))
            .collect())
    }

    pub async fn fetch_onboarding_catalog(&self) -> Result<Vec<MediaItem>> {
        let (pop_mov, pop_tv, top_mov) = tokio::try_join!(
            self.fetch_list("/movie/popular", Some("movie"), &[]),
            self.fetch_list("/tv/popular", Some("tv"), &[]),
            self.fetch_list("/movie/top_rated", Some("movie"), &[]),
        )?;

        let today = today_ymd();
        let filter_valid = |items: Vec<MediaItem>| -> Vec<MediaItem> {
            items
                .into_iter()
                .filter(|m| {
                    m.poster_url.is_some() && is_released_on(m.release_date.as_deref(), &today)
                })
                .collect()
        };

        let lists = [
            filter_valid(pop_mov),
            filter_valid(pop_tv),
            filter_valid(top_mov),
        ];
        let max_len = lists.iter().map(Vec::len).max().unwrap_or(0);
        let mut seen: HashSet<(String, u64)> = HashSet::new();
        let mut out: Vec<MediaItem> = Vec::with_capacity(30);

        'outer: for i in 0..max_len {
            for list in &lists {
                if let Some(item) = list.get(i)
                    && seen.insert((item.media_type.clone(), item.id))
                {
                    out.push(item.clone());
                    if out.len() >= 30 {
                        break 'outer;
                    }
                }
            }
        }
        Ok(out)
    }

    pub async fn enrich_item_features_batch(
        &self,
        keys: &[(String, u64)],
        store: Option<&VelvetStore>,
    ) -> HashMap<(String, u64), ItemFeatures> {
        let mut out: HashMap<(String, u64), ItemFeatures> = HashMap::new();
        let mut missing: Vec<(String, u64)> = Vec::new();
        let mut queued: HashSet<(String, u64)> = HashSet::new();

        for (media_type, id) in keys {
            let key = (media_type.clone(), *id);
            if out.contains_key(&key) || !queued.insert(key.clone()) {
                continue;
            }
            if let Some(s) = store
                && let Ok(Some(cached)) = s.get_cached_item_features(media_type, *id)
            {
                out.insert(key, cached);
                continue;
            }
            missing.push(key);
        }

        let fetched: Vec<Option<(String, u64, ItemFeatures)>> = stream::iter(missing)
            .map(|(mt, id)| async move {
                let feat = self.fetch_item_features(&mt, id).await.ok()?;
                Some((mt, id, feat))
            })
            .buffer_unordered(12)
            .collect()
            .await;

        for (mt, id, features) in fetched.into_iter().flatten() {
            if let Some(s) = store {
                let _ = s.put_cached_item_features(&features);
            }
            out.insert((mt, id), features);
        }
        out
    }
}

#[derive(Deserialize)]
struct CinemetaMetaResponse {
    meta: Option<CinemetaMeta>,
}

#[derive(Deserialize)]
struct CinemetaMeta {
    #[serde(rename = "imdbRating")]
    imdb_rating: Option<serde_json::Value>,
    #[serde(default)]
    videos: Vec<CinemetaVideo>,
}

#[derive(Deserialize)]
struct CinemetaVideo {
    #[serde(default)]
    season: u32,
    #[serde(default)]
    episode: u32,
    #[serde(default)]
    number: u32,
    name: Option<String>,
    overview: Option<String>,
    description: Option<String>,
    thumbnail: Option<String>,
    released: Option<String>,
    #[serde(rename = "firstAired")]
    first_aired: Option<String>,
}

type CinemetaSeasonSplit = (Vec<SeasonSummary>, HashMap<u32, Vec<EpisodeItem>>);

fn build_cinemeta_seasons(
    videos: &[CinemetaVideo],
    poster_fallback: Option<String>,
) -> Option<CinemetaSeasonSplit> {
    let mut by_season: HashMap<u32, Vec<EpisodeItem>> = HashMap::new();
    for v in videos {
        if v.season == 0 {
            continue;
        }
        let ep_num = if v.episode > 0 { v.episode } else { v.number };
        if ep_num == 0 {
            continue;
        }
        let air_raw = v.released.as_deref().or(v.first_aired.as_deref());
        let air_date = air_raw
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(10).collect());
        let overview = v
            .overview
            .as_deref()
            .or(v.description.as_deref())
            .unwrap_or("")
            .trim()
            .to_string();
        let name = v
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| format!("Episode {ep_num}"));

        by_season.entry(v.season).or_default().push(EpisodeItem {
            episode_number: ep_num,
            season_number: v.season,
            name,
            overview,
            still_url: v.thumbnail.clone().filter(|s| !s.trim().is_empty()),
            air_date,
            runtime: None,
            rating: 0.0,
        });
    }
    if by_season.is_empty() {
        return None;
    }
    let mut season_nums: Vec<u32> = by_season.keys().copied().collect();
    season_nums.sort_unstable();
    let mut summaries = Vec::with_capacity(season_nums.len());
    for snum in season_nums {
        if let Some(eps) = by_season.get_mut(&snum) {
            eps.sort_by_key(|e| e.episode_number);
            eps.dedup_by_key(|e| e.episode_number);
            let air_date = eps.first().and_then(|e| e.air_date.clone());
            summaries.push(SeasonSummary {
                season_number: snum,
                name: format!("Season {snum}"),
                episode_count: eps.len() as u32,
                air_date,
                poster_url: poster_fallback.clone(),
            });
        }
    }
    Some((summaries, by_season))
}

fn overlay_tmdb_episodes_onto_cinemeta(
    cm_eps_by_season: &mut HashMap<u32, Vec<EpisodeItem>>,
    tmdb_eps: &[EpisodeItem],
) {
    if tmdb_eps.is_empty() {
        return;
    }
    let mut season_nums: Vec<u32> = cm_eps_by_season.keys().copied().collect();
    season_nums.sort_unstable();
    let mut idx = 0usize;
    for snum in season_nums {
        if let Some(eps) = cm_eps_by_season.get_mut(&snum) {
            for cm_ep in eps.iter_mut() {
                if let Some(tmdb_ep) = tmdb_eps.get(idx) {
                    let tmdb_name = tmdb_ep.name.trim();
                    if !tmdb_name.is_empty()
                        && !(tmdb_name.starts_with("Episode ")
                            && !cm_ep.name.starts_with("Episode "))
                    {
                        cm_ep.name = tmdb_ep.name.clone();
                    }
                    if !tmdb_ep.overview.trim().is_empty() {
                        cm_ep.overview = tmdb_ep.overview.clone();
                    }
                    if tmdb_ep.still_url.is_some() {
                        cm_ep.still_url = tmdb_ep.still_url.clone();
                    }
                    if cm_ep.runtime.is_none() {
                        cm_ep.runtime = tmdb_ep.runtime;
                    }
                    if cm_ep.rating <= 0.0 && tmdb_ep.rating > 0.0 {
                        cm_ep.rating = tmdb_ep.rating;
                    }
                    if cm_ep.air_date.is_none() {
                        cm_ep.air_date = tmdb_ep.air_date.clone();
                    }
                }
                idx += 1;
            }
        }
    }
}

fn is_latin_letter(c: char) -> bool {
    c.is_ascii_alphabetic()
        || matches!(
            c,
            '\u{00C0}'..='\u{00D6}'
                | '\u{00D8}'..='\u{00F6}'
                | '\u{00F8}'..='\u{024F}'
                | '\u{1E00}'..='\u{1EFF}'
        )
}

fn is_hangul(c: char) -> bool {
    matches!(
        c,
        '\u{AC00}'..='\u{D7AF}'
            | '\u{1100}'..='\u{11FF}'
            | '\u{3130}'..='\u{318F}'
            | '\u{A960}'..='\u{A97F}'
            | '\u{D7B0}'..='\u{D7FF}'
    )
}

fn is_kana(c: char) -> bool {
    matches!(
        c,
        '\u{3040}'..='\u{309F}'
            | '\u{30A0}'..='\u{30FF}'
            | '\u{31F0}'..='\u{31FF}'
            | '\u{FF65}'..='\u{FF9F}'
    )
}

fn is_han(c: char) -> bool {
    matches!(
        c,
        '\u{4E00}'..='\u{9FFF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{20000}'..='\u{2A6DF}'
    )
}

fn is_cyrillic(c: char) -> bool {
    matches!(
        c,
        '\u{0400}'..='\u{04FF}'
            | '\u{0500}'..='\u{052F}'
            | '\u{2DE0}'..='\u{2DFF}'
            | '\u{A640}'..='\u{A69F}'
    )
}

fn is_arabic(c: char) -> bool {
    matches!(
        c,
        '\u{0600}'..='\u{06FF}'
            | '\u{0750}'..='\u{077F}'
            | '\u{08A0}'..='\u{08FF}'
            | '\u{FB50}'..='\u{FDFF}'
            | '\u{FE70}'..='\u{FEFF}'
    )
}

fn is_thai(c: char) -> bool {
    matches!(c, '\u{0E00}'..='\u{0E7F}')
}

fn title_needs_en_fallback(title: &str, tmdb_lang: &str) -> bool {
    let mut has_latin = false;
    let mut has_hangul = false;
    let mut has_kana = false;
    let mut has_han = false;
    let mut has_cyrillic = false;
    let mut has_arabic = false;
    let mut has_thai = false;

    for c in title.chars() {
        if is_latin_letter(c) {
            has_latin = true;
        } else if is_hangul(c) {
            has_hangul = true;
        } else if is_kana(c) {
            has_kana = true;
        } else if is_han(c) {
            has_han = true;
        } else if is_cyrillic(c) {
            has_cyrillic = true;
        } else if is_arabic(c) {
            has_arabic = true;
        } else if is_thai(c) {
            has_thai = true;
        }
    }

    let lang = tmdb_lang.trim().to_ascii_lowercase();
    if lang.starts_with("ja") {
        has_hangul || has_cyrillic || has_arabic || has_thai || !(has_kana || has_han || has_latin)
    } else if lang.starts_with("ko") {
        has_kana || has_cyrillic || has_arabic || has_thai || !(has_hangul || has_latin)
    } else if lang.starts_with("zh") {
        has_hangul
            || has_kana
            || has_cyrillic
            || has_arabic
            || has_thai
            || !(has_han || has_latin)
    } else {
        !has_latin
    }
}

fn parse_imdb_rating_value(val: &serde_json::Value) -> Option<f64> {
    let score = match val {
        serde_json::Value::Number(n) => n.as_f64()?,
        serde_json::Value::String(s) => s.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    if score.is_finite() && score > 0.0 && score <= 10.0 {
        Some(score)
    } else {
        None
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
            certification: None,
            imdb_rating: None,
            imdb_votes: None,
        })
    }
}

#[derive(Deserialize)]
struct TmdbDetailResponse {
    id: u64,
    imdb_id: Option<String>,
    #[serde(default)]
    original_language: Option<String>,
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
    similar: Option<TmdbListResponse>,
    images: Option<TmdbImages>,
    videos: Option<TmdbVideos>,
    release_dates: Option<TmdbReleaseDates>,
    content_ratings: Option<TmdbContentRatings>,
    belongs_to_collection: Option<TmdbCollectionRef>,
}

#[derive(Deserialize)]
struct TmdbCollectionRef {
    id: u64,
    name: String,
}

#[derive(Deserialize)]
struct TmdbCollectionResponse {
    #[allow(dead_code)]
    id: u64,
    #[allow(dead_code)]
    name: String,
    #[serde(default)]
    parts: Vec<TmdbRawItem>,
}

#[derive(Deserialize)]
struct TmdbReleaseDates {
    #[serde(default)]
    results: Vec<TmdbReleaseDateCountry>,
}

#[derive(Deserialize)]
struct TmdbReleaseDateCountry {
    iso_3166_1: String,
    #[serde(default)]
    release_dates: Vec<TmdbReleaseDateEntry>,
}

#[derive(Deserialize)]
struct TmdbReleaseDateEntry {
    certification: Option<String>,
}

#[derive(Deserialize)]
struct TmdbContentRatings {
    #[serde(default)]
    results: Vec<TmdbContentRatingEntry>,
}

#[derive(Deserialize)]
struct TmdbContentRatingEntry {
    iso_3166_1: String,
    rating: Option<String>,
}

fn pick_movie_certification(countries: &[TmdbReleaseDateCountry]) -> Option<String> {
    for preferred in ["US", "GB", "ID"] {
        if let Some(cert) = countries
            .iter()
            .filter(|c| c.iso_3166_1.eq_ignore_ascii_case(preferred))
            .flat_map(|c| c.release_dates.iter())
            .filter_map(|e| e.certification.as_deref())
            .map(str::trim)
            .find(|s| !s.is_empty())
        {
            return Some(cert.to_string());
        }
    }
    countries
        .iter()
        .flat_map(|c| c.release_dates.iter())
        .filter_map(|e| e.certification.as_deref())
        .map(str::trim)
        .find(|s| !s.is_empty())
        .map(String::from)
}

fn pick_tv_certification(entries: &[TmdbContentRatingEntry]) -> Option<String> {
    for preferred in ["US", "GB", "ID"] {
        if let Some(cert) = entries
            .iter()
            .filter(|e| e.iso_3166_1.eq_ignore_ascii_case(preferred))
            .filter_map(|e| e.rating.as_deref())
            .map(str::trim)
            .find(|s| !s.is_empty())
        {
            return Some(cert.to_string());
        }
    }
    entries
        .iter()
        .filter_map(|e| e.rating.as_deref())
        .map(str::trim)
        .find(|s| !s.is_empty())
        .map(String::from)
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
    #[serde(default)]
    iso_639_1: Option<String>,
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

#[derive(Deserialize)]
struct TmdbItemFeaturesResponse {
    #[serde(default)]
    genres: Vec<TmdbIdOnly>,
    keywords: Option<TmdbKeywordsWrapper>,
    credits: Option<TmdbFeatureCredits>,
    created_by: Option<Vec<TmdbIdOnly>>,
    original_language: Option<String>,
    release_date: Option<String>,
    first_air_date: Option<String>,
    runtime: Option<u32>,
    episode_run_time: Option<Vec<u32>>,
}

#[derive(Deserialize)]
struct TmdbIdOnly {
    id: u64,
}

#[derive(Deserialize, Default)]
struct TmdbKeywordsWrapper {
    #[serde(default)]
    keywords: Vec<TmdbIdOnly>,
    #[serde(default)]
    results: Vec<TmdbIdOnly>,
}

#[derive(Deserialize, Default)]
struct TmdbFeatureCredits {
    #[serde(default)]
    cast: Vec<TmdbIdOnly>,
    #[serde(default)]
    crew: Vec<TmdbCrewMember>,
}

#[derive(Deserialize)]
struct TmdbCrewMember {
    id: u64,
    job: Option<String>,
}

fn parse_decade(date: Option<&str>) -> Option<u16> {
    let year: u16 = date?.trim().split('-').next()?.parse().ok()?;
    if year < 1800 {
        return None;
    }
    Some((year / 10) * 10)
}

fn classify_runtime_bucket(runtime_mins: Option<u32>) -> Option<String> {
    let mins = runtime_mins.filter(|&m| m > 0)?;
    let bucket = if mins < 45 {
        "short"
    } else if mins <= 105 {
        "medium"
    } else if mins <= 150 {
        "long"
    } else {
        "epic"
    };
    Some(bucket.to_string())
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

pub fn current_anime_year() -> u16 {
    let ymd = today_ymd();
    ymd.get(0..4)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(2026)
}

pub fn max_selectable_anime_year() -> u16 {
    let ymd = today_ymd();
    let y = ymd
        .get(0..4)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(2026);
    let m = ymd
        .get(5..7)
        .and_then(|s| s.parse::<u8>().ok())
        .unwrap_or(1);
    if m >= 10 { y.saturating_add(1) } else { y }
}

pub fn current_anime_season_and_year() -> (u16, AnimeSeason) {
    let ymd = today_ymd();
    let y = ymd
        .get(0..4)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(2026);
    let m = ymd
        .get(5..7)
        .and_then(|s| s.parse::<u8>().ok())
        .unwrap_or(1);
    let season = match m {
        1..=3 => AnimeSeason::Winter,
        4..=6 => AnimeSeason::Spring,
        7..=9 => AnimeSeason::Summer,
        _ => AnimeSeason::Fall,
    };
    (y, season)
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

fn xorshift64_star(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    x.wrapping_mul(0x2545_f491_4f6c_dd1d)
}

fn session_seed() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let lo = nanos as u64;
    let hi = (nanos >> 64) as u64;
    lo ^ hi.rotate_left(17) ^ 0x517c_c1b7_2722_0a95
}

/// Fast zero-dependency Fisher-Yates shuffle using xorshift64*.
pub fn shuffle_with_seed(items: &mut [MediaItem], seed: u64) {
    if items.len() <= 1 {
        return;
    }
    let mut state = if seed == 0 {
        0x9e37_79b9_7f4a_7c15
    } else {
        seed
    };
    let _ = xorshift64_star(&mut state);
    for i in (1..items.len()).rev() {
        let j = (xorshift64_star(&mut state) as usize) % (i + 1);
        items.swap(i, j);
    }
}

/// Rotates items already seen in the first `leading_window` positions of earlier rows
/// to the tail of subsequent rows so no two rows open with the same posters.
pub fn diversify_rows_leading(rows: &mut [&mut Vec<MediaItem>], leading_window: usize) {
    if leading_window == 0 {
        return;
    }
    let mut seen_leading: HashSet<(String, u64)> = HashSet::new();
    for row in rows.iter_mut() {
        if !seen_leading.is_empty() && row.len() > 1 {
            let mut fresh = Vec::with_capacity(row.len());
            let mut colliding = Vec::new();
            for item in row.drain(..) {
                if seen_leading.contains(&(item.media_type.clone(), item.id)) {
                    colliding.push(item);
                } else {
                    fresh.push(item);
                }
            }
            fresh.extend(colliding);
            **row = fresh;
        }
        for item in row.iter().take(leading_window) {
            seen_leading.insert((item.media_type.clone(), item.id));
        }
    }
}

fn merge_detail_recommendations(
    recommendations: Option<TmdbListResponse>,
    similar: Option<TmdbListResponse>,
    kind: &str,
    self_id: u64,
    today: &str,
) -> Vec<MediaItem> {
    let mut seen: HashSet<(String, u64)> = HashSet::new();
    seen.insert((kind.to_string(), self_id));

    recommendations
        .into_iter()
        .flat_map(|r| r.results)
        .chain(similar.into_iter().flat_map(|s| s.results))
        .filter_map(|item| item.into_media_item(Some(kind)))
        .filter(|m| is_released_on(m.release_date.as_deref(), today))
        .filter(|m| seen.insert((m.media_type.clone(), m.id)))
        .take(40)
        .collect()
}

/// Normalizes a movie/series title to its franchise root for matching sequels/spin-offs
/// (e.g. `"John Wick: Chapter 4"` -> `"john wick"`, `"Dune: Part Two"` -> `"dune"`).
pub fn normalize_franchise_title(title: &str) -> String {
    let lower = title.trim().to_ascii_lowercase();
    let head = lower
        .split([':', '–', '—'])
        .next()
        .unwrap_or(&lower)
        .trim();
    let mut words: Vec<&str> = head
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();

    // Strip leading article for consistent matching.
    if words.len() > 2 && matches!(words.first().copied(), Some("the" | "a" | "an")) {
        words.remove(0);
    }

    // Strip trailing sequel markers (numbers, roman numerals, "part", "chapter", "season").
    while let Some(&last) = words.last() {
        let is_roman = matches!(
            last,
            "i" | "ii" | "iii" | "iv" | "v" | "vi" | "vii" | "viii" | "ix" | "x"
        );
        let is_num = last.chars().all(|c| c.is_ascii_digit());
        let is_marker = matches!(last, "part" | "chapter" | "season" | "vol" | "volume");
        if words.len() > 1 && (is_roman || is_num || is_marker) {
            words.pop();
        } else {
            break;
        }
    }
    words.join(" ")
}

pub fn is_same_franchise(title_a: &str, title_b: &str) -> bool {
    let norm_a = normalize_franchise_title(title_a);
    let norm_b = normalize_franchise_title(title_b);
    norm_a.len() >= 3 && norm_a == norm_b
}

/// Splits `recommendations` into `(matched_franchise, non_franchise_recommendations)`,
/// excluding any item already in `collection_parts` or sharing a normalized franchise root.
pub fn partition_franchise_from_recommendations(
    recommendations: Vec<MediaItem>,
    collection_parts: &[MediaItem],
    franchise_roots: &[String],
) -> (Vec<MediaItem>, Vec<MediaItem>) {
    let collection_keys: HashSet<(String, u64)> = collection_parts
        .iter()
        .map(|m| (m.media_type.clone(), m.id))
        .collect();

    let mut matched = Vec::new();
    let mut rest = Vec::with_capacity(recommendations.len());

    for item in recommendations {
        let key = (item.media_type.clone(), item.id);
        if collection_keys.contains(&key) {
            continue;
        }
        let item_root = normalize_franchise_title(&item.title);
        let is_franchise = !item_root.is_empty()
            && franchise_roots.iter().any(|root| {
                !root.is_empty()
                    && (item_root == *root
                        || (root.len() >= 5
                            && item_root.starts_with(root)
                            && item_root[root.len()..].starts_with(' ')))
            });
        if is_franchise {
            matched.push(item);
        } else {
            rest.push(item);
        }
    }
    (matched, rest)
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
            let lang_bonus = match v.iso_639_1.as_deref() {
                Some("en") => 15,
                Some("ja") | Some("ko") => 5,
                _ => 0,
            };
            base + lang_bonus + if v.official { 20 } else { 0 }
        })
        .map(|v| v.key.clone())
}

type CatalogPoolEntry = (
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
    &'static [(&'static str, &'static str)],
);

const MAX_ROW_PAGE: u32 = 25;

struct RowPageQuery {
    path: Cow<'static, str>,
    forced_type: Option<&'static str>,
    params: Vec<(&'static str, String)>,
    filter_released: bool,
    live_action_only: bool,
}

fn push_anime_date_bounds(
    params: &mut Vec<(&'static str, String)>,
    kind: AnimeKind,
    year: Option<u16>,
    season: AnimeSeason,
) {
    match kind {
        AnimeKind::Seasons => {
            let effective_year = year.or_else(|| {
                if season != AnimeSeason::All {
                    Some(current_anime_year())
                } else {
                    None
                }
            });
            if let Some(y) = effective_year {
                let (start, end) = season.date_bounds(y);
                params.push(("air_date.gte", start));
                params.push(("air_date.lte", end));
            }
        }
        AnimeKind::Movies => {
            if let Some(y) = year {
                params.push(("primary_release_date.gte", format!("{y}-01-01")));
                params.push(("primary_release_date.lte", format!("{y}-12-31")));
            }
        }
    }
}

fn build_row_page_query(source: &RowSource, page: u32, today: &str) -> Option<RowPageQuery> {
    if page == 0 || page > MAX_ROW_PAGE {
        return None;
    }
    let page_str = page.to_string();
    let p = |pairs: &[(&'static str, &str)]| -> Vec<(&'static str, String)> {
        let mut out: Vec<(&'static str, String)> = pairs
            .iter()
            .map(|(k, v)| (*k, (*v).to_string()))
            .collect();
        out.push(("page", page_str.clone()));
        out
    };

    match source {
        RowSource::Static => None,
        RowSource::TrendingAll => Some(RowPageQuery {
            path: Cow::Borrowed("/trending/all/day"),
            forced_type: None,
            params: p(&[]),
            filter_released: true,
            live_action_only: true,
        }),
        RowSource::TrendingMovies => Some(RowPageQuery {
            path: Cow::Borrowed("/trending/movie/week"),
            forced_type: Some("movie"),
            params: p(&[]),
            filter_released: true,
            live_action_only: true,
        }),
        RowSource::TrendingTv => Some(RowPageQuery {
            path: Cow::Borrowed("/trending/tv/week"),
            forced_type: Some("tv"),
            params: p(&[]),
            filter_released: true,
            live_action_only: true,
        }),
        RowSource::NowPlayingMovies => Some(RowPageQuery {
            path: Cow::Borrowed("/movie/now_playing"),
            forced_type: Some("movie"),
            params: p(&[]),
            filter_released: true,
            live_action_only: true,
        }),
        RowSource::OnTheAirTv => Some(RowPageQuery {
            path: Cow::Borrowed("/tv/on_the_air"),
            forced_type: Some("tv"),
            params: p(&[]),
            filter_released: false,
            live_action_only: false,
        }),
        RowSource::PopularMovies => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/movie"),
            forced_type: Some("movie"),
            params: p(&[
                ("sort_by", "popularity.desc"),
                ("without_genres", "16"),
                ("vote_count.gte", "100"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::PopularTv => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/tv"),
            forced_type: Some("tv"),
            params: p(&[
                ("sort_by", "popularity.desc"),
                ("without_genres", "16"),
                ("vote_count.gte", "100"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::TopRatedMovies => Some(RowPageQuery {
            path: Cow::Borrowed("/movie/top_rated"),
            forced_type: Some("movie"),
            params: p(&[]),
            filter_released: true,
            live_action_only: true,
        }),
        RowSource::TopRatedTv => Some(RowPageQuery {
            path: Cow::Borrowed("/tv/top_rated"),
            forced_type: Some("tv"),
            params: p(&[]),
            filter_released: true,
            live_action_only: true,
        }),
        RowSource::UpcomingMovies => Some(RowPageQuery {
            path: Cow::Borrowed("/movie/upcoming"),
            forced_type: Some("movie"),
            params: p(&[]),
            filter_released: false,
            live_action_only: false,
        }),
        RowSource::AiringTodayTv => Some(RowPageQuery {
            path: Cow::Borrowed("/tv/airing_today"),
            forced_type: Some("tv"),
            params: p(&[]),
            filter_released: false,
            live_action_only: false,
        }),
        RowSource::DiscoverMovie { genre_id } => {
            let params = match *genre_id {
                28 => p(&[
                    ("with_genres", "28"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ]),
                12 => p(&[
                    ("with_genres", "12"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ]),
                14 => p(&[
                    ("with_genres", "14"),
                    ("without_genres", "16"),
                    ("without_keywords", "9715,9717,180547,849,209568"),
                    ("without_companies", "420,9993,128064,7505"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ]),
                878 => p(&[
                    ("with_genres", "878"),
                    ("without_genres", "16"),
                    ("without_keywords", "9715,9717,180547,849,209568"),
                    ("without_companies", "420,9993,128064,7505"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "250"),
                    ("include_adult", "false"),
                ]),
                35 => p(&[
                    ("with_genres", "35"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ]),
                18 => p(&[
                    ("with_genres", "18"),
                    ("without_genres", "16"),
                    ("sort_by", "vote_average.desc"),
                    ("vote_count.gte", "400"),
                    ("include_adult", "false"),
                ]),
                80 => p(&[
                    ("with_genres", "80"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "200"),
                    ("include_adult", "false"),
                ]),
                27 => p(&[
                    ("with_genres", "27"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ]),
                9648 => p(&[
                    ("with_genres", "9648"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ]),
                53 => p(&[
                    ("with_genres", "53"),
                    ("without_genres", "16"),
                    ("sort_by", "vote_average.desc"),
                    ("vote_count.gte", "400"),
                    ("include_adult", "false"),
                ]),
                10749 => p(&[
                    ("with_genres", "10749"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "200"),
                    ("include_adult", "false"),
                ]),
                99 => p(&[
                    ("with_genres", "99"),
                    ("without_genres", "16"),
                    ("sort_by", "vote_average.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ]),
                16 => p(&[
                    ("with_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "100"),
                    ("include_adult", "false"),
                ]),
                other => {
                    let g = other.to_string();
                    vec![
                        ("with_genres", g),
                        ("without_genres", "16".into()),
                        ("sort_by", "popularity.desc".into()),
                        ("vote_count.gte", "100".into()),
                        ("include_adult", "false".into()),
                        ("page", page_str),
                    ]
                }
            };
            Some(RowPageQuery {
                path: Cow::Borrowed("/discover/movie"),
                forced_type: Some("movie"),
                params,
                filter_released: true,
                live_action_only: false,
            })
        }
        RowSource::DiscoverTv { genre_id } => {
            let params = match *genre_id {
                18 => p(&[
                    ("with_genres", "18"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "150"),
                    ("include_adult", "false"),
                ]),
                80 => p(&[
                    ("with_genres", "80"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "100"),
                    ("include_adult", "false"),
                ]),
                10765 => p(&[
                    ("with_genres", "10765"),
                    ("without_genres", "16"),
                    ("without_keywords", "9715,9717,180547,849,209568"),
                    ("without_companies", "420,9993,128064,7505"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "100"),
                    ("include_adult", "false"),
                ]),
                35 => p(&[
                    ("with_genres", "35"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "100"),
                    ("include_adult", "false"),
                ]),
                10759 => p(&[
                    ("with_genres", "10759"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "100"),
                    ("include_adult", "false"),
                ]),
                9648 => p(&[
                    ("with_genres", "9648"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "80"),
                    ("include_adult", "false"),
                ]),
                53 => p(&[
                    ("with_genres", "80|9648"),
                    ("without_genres", "16"),
                    ("sort_by", "vote_average.desc"),
                    ("vote_count.gte", "250"),
                    ("include_adult", "false"),
                ]),
                99 => p(&[
                    ("with_genres", "99"),
                    ("without_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "60"),
                    ("include_adult", "false"),
                ]),
                16 => p(&[
                    ("with_genres", "16"),
                    ("sort_by", "popularity.desc"),
                    ("vote_count.gte", "100"),
                    ("include_adult", "false"),
                ]),
                other => {
                    let g = other.to_string();
                    vec![
                        ("with_genres", g),
                        ("without_genres", "16".into()),
                        ("sort_by", "popularity.desc".into()),
                        ("vote_count.gte", "80".into()),
                        ("include_adult", "false".into()),
                        ("page", page_str),
                    ]
                }
            };
            Some(RowPageQuery {
                path: Cow::Borrowed("/discover/tv"),
                forced_type: Some("tv"),
                params,
                filter_released: true,
                live_action_only: false,
            })
        }
        RowSource::MedievalFantasyMovies => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/movie"),
            forced_type: Some("movie"),
            params: p(&[
                ("with_genres", "14|12"),
                ("without_genres", "16,878"),
                ("with_keywords", "12554|41645|177912|2343|10466|616"),
                ("without_keywords", "9715,9717,180547,849,209568"),
                ("without_companies", "420,9993,128064,7505"),
                ("sort_by", "popularity.desc"),
                ("vote_count.gte", "250"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::MedievalFantasyTv => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/tv"),
            forced_type: Some("tv"),
            params: p(&[
                ("with_genres", "10765|10759|18"),
                ("without_genres", "16,35"),
                ("with_keywords", "12554|41645|177912|2343|10466|616|14643"),
                ("without_keywords", "9715,9717,180547,849,209568,4565,4458,9882"),
                ("without_companies", "420,9993,128064,7505"),
                ("sort_by", "popularity.desc"),
                ("vote_count.gte", "150"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::ClassicsMovies => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/movie"),
            forced_type: Some("movie"),
            params: p(&[
                ("without_genres", "16"),
                ("primary_release_date.gte", "1985-01-01"),
                ("primary_release_date.lte", "2012-12-31"),
                ("sort_by", "vote_average.desc"),
                ("vote_count.gte", "1500"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::InternationalMovies => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/movie"),
            forced_type: Some("movie"),
            params: p(&[
                ("without_genres", "16"),
                ("with_original_language", "ko|ja|fr|es|de"),
                ("sort_by", "vote_average.desc"),
                ("vote_count.gte", "300"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::KdramaIntlTv => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/tv"),
            forced_type: Some("tv"),
            params: p(&[
                ("without_genres", "16"),
                ("with_original_language", "ko|es|de|fr"),
                ("sort_by", "popularity.desc"),
                ("vote_count.gte", "120"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::MiniseriesTv => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/tv"),
            forced_type: Some("tv"),
            params: p(&[
                ("without_genres", "16"),
                ("with_type", "2"),
                ("sort_by", "vote_average.desc"),
                ("vote_count.gte", "100"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::AnimePopular { kind, year, season } => {
            let (kind, year, season) = (*kind, *year, *season);
            let (path, forced_type) = match kind {
                AnimeKind::Seasons => ("/discover/tv", Some("tv")),
                AnimeKind::Movies => ("/discover/movie", Some("movie")),
            };
            let mut params = vec![
                ("with_genres", "16".into()),
                ("with_original_language", "ja".into()),
                ("sort_by", "popularity.desc".into()),
                ("include_adult", "false".into()),
                ("page", page_str),
            ];
            if year.is_none() && season == AnimeSeason::All {
                params.push(("vote_count.gte", "20".into()));
            } else {
                push_anime_date_bounds(&mut params, kind, year, season);
            }
            Some(RowPageQuery {
                path: Cow::Borrowed(path),
                forced_type,
                params,
                filter_released: false,
                live_action_only: false,
            })
        }
        RowSource::AnimeTopRated { kind, year, season } => {
            let (kind, year, season) = (*kind, *year, *season);
            let (path, forced_type) = match kind {
                AnimeKind::Seasons => ("/discover/tv", Some("tv")),
                AnimeKind::Movies => ("/discover/movie", Some("movie")),
            };
            let is_filtered = year.is_some() || season != AnimeSeason::All;
            let mut params = vec![
                ("with_genres", "16".into()),
                ("with_original_language", "ja".into()),
                ("sort_by", "vote_average.desc".into()),
                ("vote_count.gte", if is_filtered { "10" } else { "150" }.into()),
                ("include_adult", "false".into()),
                ("page", page_str),
            ];
            if is_filtered {
                push_anime_date_bounds(&mut params, kind, year, season);
            }
            Some(RowPageQuery {
                path: Cow::Borrowed(path),
                forced_type,
                params,
                filter_released: false,
                live_action_only: false,
            })
        }
        RowSource::AnimeLatest { kind, year, season } => {
            let (kind, year, season) = (*kind, *year, *season);
            let (path, forced_type, date_sort, date_lte_key) = match kind {
                AnimeKind::Seasons => (
                    "/discover/tv",
                    Some("tv"),
                    "first_air_date.desc",
                    "first_air_date.lte",
                ),
                AnimeKind::Movies => (
                    "/discover/movie",
                    Some("movie"),
                    "primary_release_date.desc",
                    "primary_release_date.lte",
                ),
            };
            let mut params = vec![
                ("with_genres", "16".into()),
                ("with_original_language", "ja".into()),
                ("sort_by", date_sort.into()),
                ("vote_count.gte", "10".into()),
                ("include_adult", "false".into()),
                ("page", page_str),
            ];
            if year.is_some() || season != AnimeSeason::All {
                push_anime_date_bounds(&mut params, kind, year, season);
            } else {
                params.push((date_lte_key, today.to_string()));
            }
            Some(RowPageQuery {
                path: Cow::Borrowed(path),
                forced_type,
                params,
                filter_released: false,
                live_action_only: false,
            })
        }
        RowSource::AnimeGenre {
            kind,
            genre_id,
            year,
            season,
        } => {
            let (kind, genre_id, year, season) = (*kind, *genre_id, *year, *season);
            let (path, forced_type) = match kind {
                AnimeKind::Seasons => ("/discover/tv", Some("tv")),
                AnimeKind::Movies => ("/discover/movie", Some("movie")),
            };
            let (with_genres, sort_by, min_votes) = if kind == AnimeKind::Seasons && genre_id == 878
            {
                ("16,10765".to_string(), "vote_average.desc", "30")
            } else if genre_id == 16 {
                ("16".to_string(), "popularity.desc", "20")
            } else {
                (
                    format!("16,{genre_id}"),
                    "popularity.desc",
                    if genre_id == 878 { "30" } else { "20" },
                )
            };
            let mut params = vec![
                ("with_genres", with_genres),
                ("with_original_language", "ja".into()),
                ("sort_by", sort_by.into()),
                ("vote_count.gte", min_votes.into()),
                ("include_adult", "false".into()),
                ("page", page_str),
            ];
            if year.is_some() || season != AnimeSeason::All {
                push_anime_date_bounds(&mut params, kind, year, season);
            }
            Some(RowPageQuery {
                path: Cow::Borrowed(path),
                forced_type,
                params,
                filter_released: false,
                live_action_only: false,
            })
        }
        RowSource::DetailRecommendations { media_type, id } => {
            let kind = if media_type == "tv" { "tv" } else { "movie" };
            Some(RowPageQuery {
                path: Cow::Owned(format!("/{kind}/{id}/recommendations")),
                forced_type: Some(kind),
                params: p(&[]),
                filter_released: true,
                live_action_only: false,
            })
        }
        RowSource::DetailSimilar { media_type, id } => {
            let kind = if media_type == "tv" { "tv" } else { "movie" };
            Some(RowPageQuery {
                path: Cow::Owned(format!("/{kind}/{id}/similar")),
                forced_type: Some(kind),
                params: p(&[]),
                filter_released: true,
                live_action_only: false,
            })
        }
        RowSource::LatestReleases => Some(RowPageQuery {
            path: Cow::Borrowed("/movie/now_playing"),
            forced_type: Some("movie"),
            params: p(&[]),
            filter_released: true,
            live_action_only: true,
        }),
        RowSource::ActionTv => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/tv"),
            forced_type: Some("tv"),
            params: p(&[
                ("with_genres", "10759"),
                ("with_keywords", "9715|9748|180547|10292|417|3070|158718"),
                ("without_genres", "16"),
                ("sort_by", "popularity.desc"),
                ("vote_count.gte", "50"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::AdventureTv => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/tv"),
            forced_type: Some("tv"),
            params: p(&[
                ("with_genres", "10759"),
                ("with_keywords", "12554|41645|6917|158130|14643|177912"),
                ("without_genres", "16"),
                ("sort_by", "popularity.desc"),
                ("vote_count.gte", "50"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::SciFiTv => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/tv"),
            forced_type: Some("tv"),
            params: p(&[
                ("with_genres", "10765"),
                ("with_keywords", "4565|9882|1612|4458|12190|310|10085"),
                ("without_genres", "16"),
                ("sort_by", "popularity.desc"),
                ("vote_count.gte", "50"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::FantasyTv => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/tv"),
            forced_type: Some("tv"),
            params: p(&[
                ("with_genres", "10765"),
                ("with_keywords", "12554|41645|177912|2343|10466|616|14643"),
                ("without_genres", "16"),
                ("sort_by", "popularity.desc"),
                ("vote_count.gte", "50"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::HorrorTv => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/tv"),
            forced_type: Some("tv"),
            params: p(&[
                ("with_genres", "10765|9648"),
                ("with_keywords", "9713|12999|315058|6152|15001|10333"),
                ("without_genres", "16"),
                ("sort_by", "popularity.desc"),
                ("vote_count.gte", "40"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::KoreanSeries => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/tv"),
            forced_type: Some("tv"),
            params: p(&[
                ("with_origin_country", "KR"),
                ("without_genres", "16"),
                ("sort_by", "popularity.desc"),
                ("vote_count.gte", "50"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::JapaneseSeries => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/tv"),
            forced_type: Some("tv"),
            params: p(&[
                ("with_origin_country", "JP"),
                ("without_genres", "16"),
                ("sort_by", "popularity.desc"),
                ("vote_count.gte", "30"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::AsianSeries => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/tv"),
            forced_type: Some("tv"),
            params: p(&[
                (
                    "with_origin_country",
                    crate::country::ASIAN_ORIGIN_COUNTRIES_EXCLUDING_KR_JP,
                ),
                ("without_genres", "16"),
                ("sort_by", "popularity.desc"),
                ("vote_count.gte", "40"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::LocalCountrySeries { country_code } => {
            let code = country_code.trim().to_ascii_uppercase();
            if code.len() != 2 || !code.chars().all(|c| c.is_ascii_alphabetic()) {
                return None;
            }
            Some(RowPageQuery {
                path: Cow::Borrowed("/discover/tv"),
                forced_type: Some("tv"),
                params: vec![
                    ("with_origin_country", code),
                    ("without_genres", "16".into()),
                    ("sort_by", "popularity.desc".into()),
                    ("vote_count.gte", "15".into()),
                    ("include_adult", "false".into()),
                    ("page", page_str),
                ],
                filter_released: true,
                live_action_only: false,
            })
        }
        RowSource::KoreanMovies => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/movie"),
            forced_type: Some("movie"),
            params: p(&[
                ("with_origin_country", "KR"),
                ("sort_by", "popularity.desc"),
                ("vote_count.gte", "50"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::JapaneseMovies => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/movie"),
            forced_type: Some("movie"),
            params: p(&[
                ("with_origin_country", "JP"),
                ("without_genres", "16"),
                ("sort_by", "popularity.desc"),
                ("vote_count.gte", "30"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::AsianMovies => Some(RowPageQuery {
            path: Cow::Borrowed("/discover/movie"),
            forced_type: Some("movie"),
            params: p(&[
                (
                    "with_origin_country",
                    crate::country::ASIAN_ORIGIN_COUNTRIES_EXCLUDING_KR_JP,
                ),
                ("without_genres", "16"),
                ("sort_by", "popularity.desc"),
                ("vote_count.gte", "30"),
                ("include_adult", "false"),
            ]),
            filter_released: true,
            live_action_only: false,
        }),
        RowSource::LocalCountryMovies { country_code } => {
            let code = country_code.trim().to_ascii_uppercase();
            if code.len() != 2 || !code.chars().all(|c| c.is_ascii_alphabetic()) {
                return None;
            }
            Some(RowPageQuery {
                path: Cow::Borrowed("/discover/movie"),
                forced_type: Some("movie"),
                params: vec![
                    ("with_origin_country", code),
                    ("sort_by", "popularity.desc".into()),
                    ("vote_count.gte", "15".into()),
                    ("include_adult", "false".into()),
                    ("page", page_str),
                ],
                filter_released: true,
                live_action_only: false,
            })
        }
        RowSource::AiringNowAnime => {
            let (cur_season_y, cur_season) = current_anime_season_and_year();
            let (cur_season_start, cur_season_end) = cur_season.date_bounds(cur_season_y);
            Some(RowPageQuery {
                path: Cow::Borrowed("/discover/tv"),
                forced_type: Some("tv"),
                params: vec![
                    ("with_genres", "16".into()),
                    ("with_original_language", "ja|ko".into()),
                    ("first_air_date.gte", cur_season_start),
                    ("first_air_date.lte", cur_season_end),
                    ("sort_by", "popularity.desc".into()),
                    ("vote_count.gte", "1".into()),
                    ("include_adult", "false".into()),
                ],
                filter_released: false,
                live_action_only: false,
            })
        }
        RowSource::AnimeStudio { studio_id } => {
            let (path, forced_type, min_votes) =
                if *studio_id == STUDIO_GHIBLI_ID || *studio_id == STUDIO_COMIX_WAVE_ID {
                    ("/discover/movie", Some("movie"), "25")
                } else {
                    ("/discover/tv", Some("tv"), "10")
                };
            Some(RowPageQuery {
                path: Cow::Borrowed(path),
                forced_type,
                params: vec![
                    ("with_genres", "16".into()),
                    ("with_companies", studio_id.to_string()),
                    ("sort_by", "popularity.desc".into()),
                    ("vote_count.gte", min_votes.into()),
                    ("include_adult", "false".into()),
                    ("page", page_str),
                ],
                filter_released: false,
                live_action_only: false,
            })
        }
        RowSource::DetailFranchise { .. } => None,
    }
}

struct CatalogRowSpec {
    id: String,
    title: String,
    path: &'static str,
    forced_type: Option<&'static str>,
    params: Vec<(&'static str, String)>,
    source: RowSource,
}

fn dedup_media_items(items: Vec<MediaItem>) -> Vec<MediaItem> {
    let mut seen: HashSet<(String, u64)> = HashSet::with_capacity(items.len());
    items
        .into_iter()
        .filter(|m| seen.insert((m.media_type.clone(), m.id)))
        .collect()
}

fn build_catalog_batch_specs(scope: CatalogScope, batch_index: u32) -> [CatalogRowSpec; 3] {
    let spec = |id: String,
                title: &str,
                path: &'static str,
                forced_type: Option<&'static str>,
                params: Vec<(&'static str, String)>| CatalogRowSpec {
        id,
        title: title.to_string(),
        path,
        forced_type,
        params,
        source: RowSource::Static,
    };

    match scope {
        CatalogScope::Home => match batch_index {
            0 => [
                spec("home_b0_trending".into(), "Trending Now", "/trending/all/day", None, vec![("page", "1".into())]),
                spec("home_b0_latest".into(), "Latest Releases", "/movie/now_playing", Some("movie"), vec![("page", "1".into())]),
                spec("home_b0_top_rated".into(), "Top Rated Worldwide", "/movie/top_rated", Some("movie"), vec![("page", "1".into())]),
            ],
            1 => [
                spec("home_b1_action".into(), "Action & Adventure Hits", "/discover/movie", Some("movie"), vec![
                    ("with_genres", "28|12".into()), ("without_genres", "16".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "150".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("home_b1_scifi".into(), "Sci-Fi & Cyberpunk", "/discover/movie", Some("movie"), vec![
                    ("with_genres", "878".into()), ("without_genres", "16".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "150".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("home_b1_thrillers".into(), "Critically Acclaimed Thrillers", "/discover/movie", Some("movie"), vec![
                    ("with_genres", "53".into()), ("without_genres", "16".into()),
                    ("sort_by", "vote_average.desc".into()), ("vote_count.gte", "300".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
            ],
            2 => [
                spec("home_b2_crime".into(), "Crime & Mystery", "/discover/movie", Some("movie"), vec![
                    ("with_genres", "80|9648".into()), ("without_genres", "16".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "150".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("home_b2_drama".into(), "Award-Winning Dramas", "/discover/movie", Some("movie"), vec![
                    ("with_genres", "18".into()), ("without_genres", "16".into()),
                    ("sort_by", "vote_average.desc".into()), ("vote_count.gte", "500".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("home_b2_comedy".into(), "Comedy Favorites", "/discover/movie", Some("movie"), vec![
                    ("with_genres", "35".into()), ("without_genres", "16".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "150".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
            ],
            3 => [
                spec("home_b3_horror".into(), "Horror & Supernatural", "/discover/movie", Some("movie"), vec![
                    ("with_genres", "27".into()), ("without_genres", "16".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "150".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("home_b3_intl".into(), "International Cinema", "/discover/movie", Some("movie"), vec![
                    ("with_original_language", "ko|ja|fr|es|de".into()), ("without_genres", "16".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "100".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("home_b3_docs".into(), "Documentaries & True Stories", "/discover/movie", Some("movie"), vec![
                    ("with_genres", "99".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "50".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
            ],
            n => {
                let page = (2 + (n - 4)).min(500).to_string();
                let pool: &[CatalogPoolEntry] = &[
                    ("hidden_gems", "Hidden Gems", "/discover/movie", Some("movie"), &[
                        ("without_genres", "16"), ("sort_by", "vote_average.desc"),
                        ("vote_count.gte", "200"), ("vote_count.lte", "2500"), ("include_adult", "false"),
                    ]),
                    ("more_trending", "More Trending", "/trending/all/week", None, &[]),
                    ("more_top_rated", "More Top Rated", "/discover/movie", Some("movie"), &[
                        ("without_genres", "16"), ("sort_by", "vote_average.desc"),
                        ("vote_count.gte", "400"), ("include_adult", "false"),
                    ]),
                    ("more_latest", "More Latest Releases", "/discover/tv", Some("tv"), &[
                        ("without_genres", "16"), ("sort_by", "popularity.desc"),
                        ("vote_count.gte", "50"), ("include_adult", "false"),
                    ]),
                ];
                let base = ((n - 4) as usize * 3) % pool.len();
                let make_item = |slot: usize| {
                    let (key, title, path, forced_type, extra) = pool[(base + slot) % pool.len()];
                    let mut p: Vec<(&'static str, String)> =
                        extra.iter().map(|(k, v)| (*k, (*v).to_string())).collect();
                    p.push(("page", page.clone()));
                    spec(format!("home_b{n}_{key}"), title, path, forced_type, p)
                };
                [make_item(0), make_item(1), make_item(2)]
            }
        },
        CatalogScope::TvShows => match batch_index {
            0 => [
                spec("tv_b0_trending".into(), "Trending TV Today", "/trending/tv/day", Some("tv"), vec![("page", "1".into())]),
                spec("tv_b0_latest".into(), "Latest TV Releases", "/tv/on_the_air", Some("tv"), vec![("page", "1".into())]),
                spec("tv_b0_top_rated".into(), "Top Rated Series", "/tv/top_rated", Some("tv"), vec![("page", "1".into())]),
            ],
            1 => [
                spec("tv_b1_scifi".into(), "Sci-Fi & Fantasy Series", "/discover/tv", Some("tv"), vec![
                    ("with_genres", "10765".into()), ("without_genres", "16".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "100".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("tv_b1_crime".into(), "Crime & Thriller Series", "/discover/tv", Some("tv"), vec![
                    ("with_genres", "80|9648".into()), ("without_genres", "16".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "100".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("tv_b1_comedy".into(), "Comedy Series", "/discover/tv", Some("tv"), vec![
                    ("with_genres", "35".into()), ("without_genres", "16".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "100".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
            ],
            2 => [
                spec("tv_b2_action".into(), "Action & Adventure Series", "/discover/tv", Some("tv"), vec![
                    ("with_genres", "10759".into()), ("without_genres", "16".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "100".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("tv_b2_asian".into(), "Korean & Asian Dramas", "/discover/tv", Some("tv"), vec![
                    ("with_original_language", "ko|ja|zh".into()), ("without_genres", "16".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "50".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("tv_b2_docs".into(), "Documentary & True Crime", "/discover/tv", Some("tv"), vec![
                    ("with_genres", "99".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "30".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
            ],
            n => {
                let page = (2 + (n - 3)).min(500).to_string();
                [
                    spec(format!("tv_b{n}_popular"), "More Popular Series", "/discover/tv", Some("tv"), vec![
                        ("without_genres", "16".into()), ("sort_by", "popularity.desc".into()),
                        ("vote_count.gte", "80".into()), ("include_adult", "false".into()),
                        ("page", page.clone()),
                    ]),
                    spec(format!("tv_b{n}_top_rated"), "More Top Rated Series", "/discover/tv", Some("tv"), vec![
                        ("without_genres", "16".into()), ("sort_by", "vote_average.desc".into()),
                        ("vote_count.gte", "200".into()), ("include_adult", "false".into()),
                        ("page", page.clone()),
                    ]),
                    spec(format!("tv_b{n}_drama"), "Acclaimed Drama Series", "/discover/tv", Some("tv"), vec![
                        ("with_genres", "18".into()), ("without_genres", "16".into()),
                        ("sort_by", "popularity.desc".into()), ("vote_count.gte", "100".into()),
                        ("include_adult", "false".into()), ("page", page),
                    ]),
                ]
            }
        },
        CatalogScope::Movies => match batch_index {
            0 => [
                spec("movies_b0_trending".into(), "Trending Movies", "/trending/movie/week", Some("movie"), vec![("page", "1".into())]),
                spec("movies_b0_latest".into(), "Latest Movie Releases", "/movie/now_playing", Some("movie"), vec![("page", "1".into())]),
                spec("movies_b0_top_rated".into(), "Top Rated Films", "/movie/top_rated", Some("movie"), vec![("page", "1".into())]),
            ],
            1 => [
                spec("movies_b1_action".into(), "Action Blockbusters", "/discover/movie", Some("movie"), vec![
                    ("with_genres", "28".into()), ("without_genres", "16".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "200".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("movies_b1_scifi".into(), "Sci-Fi & Mind-Benders", "/discover/movie", Some("movie"), vec![
                    ("with_genres", "878".into()), ("without_genres", "16".into()),
                    ("sort_by", "vote_average.desc".into()), ("vote_count.gte", "250".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("movies_b1_thriller".into(), "Thrillers & Suspense", "/discover/movie", Some("movie"), vec![
                    ("with_genres", "53".into()), ("without_genres", "16".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "150".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
            ],
            2 => [
                spec("movies_b2_horror".into(), "Horror & Dark Cinema", "/discover/movie", Some("movie"), vec![
                    ("with_genres", "27".into()), ("without_genres", "16".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "150".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("movies_b2_comedy".into(), "Comedy & Feel-Good", "/discover/movie", Some("movie"), vec![
                    ("with_genres", "35".into()), ("without_genres", "16".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "150".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("movies_b2_drama".into(), "Drama & Biography", "/discover/movie", Some("movie"), vec![
                    ("with_genres", "18".into()), ("without_genres", "16".into()),
                    ("sort_by", "vote_average.desc".into()), ("vote_count.gte", "300".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
            ],
            n => {
                let page = (2 + (n - 3)).min(500).to_string();
                [
                    spec(format!("movies_b{n}_popular"), "More Popular Movies", "/discover/movie", Some("movie"), vec![
                        ("without_genres", "16".into()), ("sort_by", "popularity.desc".into()),
                        ("vote_count.gte", "150".into()), ("include_adult", "false".into()),
                        ("page", page.clone()),
                    ]),
                    spec(format!("movies_b{n}_gems"), "Hidden Film Gems", "/discover/movie", Some("movie"), vec![
                        ("without_genres", "16".into()), ("sort_by", "vote_average.desc".into()),
                        ("vote_count.gte", "200".into()), ("vote_count.lte", "2500".into()),
                        ("include_adult", "false".into()), ("page", page.clone()),
                    ]),
                    spec(format!("movies_b{n}_top_rated"), "More Top Rated Films", "/discover/movie", Some("movie"), vec![
                        ("without_genres", "16".into()), ("sort_by", "vote_average.desc".into()),
                        ("vote_count.gte", "400".into()), ("include_adult", "false".into()),
                        ("page", page),
                    ]),
                ]
            }
        },
        CatalogScope::Anime => match batch_index {
            0 => [
                spec("anime_b0_action".into(), "Action & Shonen", "/discover/tv", Some("tv"), vec![
                    ("with_genres", "16,10759".into()), ("with_original_language", "ja".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "30".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("anime_b0_fantasy".into(), "Fantasy & Adventure", "/discover/tv", Some("tv"), vec![
                    ("with_genres", "16,10765".into()), ("with_original_language", "ja".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "30".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("anime_b0_romance".into(), "Romance & Slice of Life", "/discover/tv", Some("tv"), vec![
                    ("with_genres", "16,35".into()), ("with_original_language", "ja".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "20".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
            ],
            1 => [
                spec("anime_b1_scifi".into(), "Sci-Fi & Mecha", "/discover/tv", Some("tv"), vec![
                    ("with_genres", "16,10765".into()), ("with_original_language", "ja".into()),
                    ("sort_by", "vote_average.desc".into()), ("vote_count.gte", "50".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("anime_b1_mystery".into(), "Mystery & Psychological", "/discover/tv", Some("tv"), vec![
                    ("with_genres", "16,9648".into()), ("with_original_language", "ja".into()),
                    ("sort_by", "popularity.desc".into()), ("vote_count.gte", "20".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
                spec("anime_b1_films".into(), "Acclaimed Anime Films", "/discover/movie", Some("movie"), vec![
                    ("with_genres", "16".into()), ("with_original_language", "ja".into()),
                    ("sort_by", "vote_average.desc".into()), ("vote_count.gte", "100".into()),
                    ("include_adult", "false".into()), ("page", "1".into()),
                ]),
            ],
            n => {
                let page = (2 + (n - 2)).min(500).to_string();
                [
                    spec(format!("anime_b{n}_popular"), "More Popular Anime", "/discover/tv", Some("tv"), vec![
                        ("with_genres", "16".into()), ("with_original_language", "ja".into()),
                        ("sort_by", "popularity.desc".into()), ("vote_count.gte", "20".into()),
                        ("include_adult", "false".into()), ("page", page.clone()),
                    ]),
                    spec(format!("anime_b{n}_top_rated"), "Top Rated Anime Gems", "/discover/tv", Some("tv"), vec![
                        ("with_genres", "16".into()), ("with_original_language", "ja".into()),
                        ("sort_by", "vote_average.desc".into()), ("vote_count.gte", "80".into()),
                        ("include_adult", "false".into()), ("page", page.clone()),
                    ]),
                    spec(format!("anime_b{n}_movies"), "More Anime Films", "/discover/movie", Some("movie"), vec![
                        ("with_genres", "16".into()), ("with_original_language", "ja".into()),
                        ("sort_by", "popularity.desc".into()), ("vote_count.gte", "20".into()),
                        ("include_adult", "false".into()), ("page", page),
                    ]),
                ]
            }
        },
    }
}

/// Maps canonical browse genre IDs to TMDB `/discover/{kind}` `with_genres` and optional
/// `with_keywords` parameters. Movies pass canonical TMDB IDs through directly; TV translates
/// movie-only canonical IDs (`28` Action, `12` Adventure, `878` Sci-Fi, `14` Fantasy, `53`
/// Thriller, `27` Horror, `10749` Romance) to valid TMDB TV genre/keyword filters so every
/// shared Browse genre tab loads real TV results and never returns empty.
fn resolve_discover_genre_query(kind: &str, genre_ids: &[u64]) -> (String, Option<&'static str>) {
    if kind != "tv" {
        let joined = genre_ids
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join("|");
        return (joined, None);
    }

    if let [single] = genre_ids {
        return match *single {
            // Action TV: 10759 Action & Adventure + action keywords
            28 => (
                "10759".to_owned(),
                Some("9715|9748|180547|10292|417|3070|158718"),
            ),
            // Adventure TV: 10759 Action & Adventure + adventure keywords
            12 => (
                "10759".to_owned(),
                Some("12554|41645|6917|158130|14643|177912"),
            ),
            // Sci-Fi TV: 10765 Sci-Fi & Fantasy + sci-fi keywords
            878 => (
                "10765".to_owned(),
                Some("4565|9882|1612|4458|12190|310|10085"),
            ),
            // Fantasy TV: 10765 Sci-Fi & Fantasy + fantasy keywords
            14 => (
                "10765".to_owned(),
                Some("12554|41645|177912|2343|10466|616|14643"),
            ),
            // Thriller TV: Crime (80) or Mystery (9648) — matches thriller_tv catalog row
            53 => ("80|9648".to_owned(), None),
            // Horror TV: Sci-Fi & Fantasy (10765) or Mystery (9648) + horror keywords
            27 => (
                "10765|9648".to_owned(),
                Some("9713|12999|315058|6152|15001|10333"),
            ),
            // Romance TV: Drama (18) or Comedy (35) + TMDB romance/love keywords
            10749 => ("18|35".to_owned(), Some("9840|9673")),
            other => (other.to_string(), None),
        };
    }

    let mut mapped: Vec<String> = Vec::with_capacity(genre_ids.len());
    for &gid in genre_ids {
        let token = match gid {
            28 | 12 => "10759".to_owned(),
            878 | 14 => "10765".to_owned(),
            53 => "80|9648".to_owned(),
            27 => "10765|9648".to_owned(),
            10749 => "18|35".to_owned(),
            other => other.to_string(),
        };
        if !mapped.contains(&token) {
            mapped.push(token);
        }
    }
    (mapped.join("|"), None)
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
            TmdbVideo { key: "clip1".into(), site: "YouTube".into(), kind: "Clip".into(), official: true, iso_639_1: Some("en".into()) },
            TmdbVideo { key: "teaser1".into(), site: "YouTube".into(), kind: "Teaser".into(), official: true, iso_639_1: Some("en".into()) },
            TmdbVideo { key: "unofficial".into(), site: "YouTube".into(), kind: "Trailer".into(), official: false, iso_639_1: Some("en".into()) },
            TmdbVideo { key: "ja_official".into(), site: "YouTube".into(), kind: "Trailer".into(), official: true, iso_639_1: Some("ja".into()) },
            TmdbVideo { key: "official_tr".into(), site: "YouTube".into(), kind: "Trailer".into(), official: true, iso_639_1: Some("en".into()) },
            TmdbVideo { key: "vimeo_tr".into(), site: "Vimeo".into(), kind: "Trailer".into(), official: true, iso_639_1: Some("en".into()) },
        ];
        assert_eq!(pick_best_youtube_trailer(&vids).as_deref(), Some("official_tr"));
        let non_en = vec![
            TmdbVideo { key: "ja_tr".into(), site: "YouTube".into(), kind: "Trailer".into(), official: true, iso_639_1: Some("ja".into()) },
        ];
        assert_eq!(pick_best_youtube_trailer(&non_en).as_deref(), Some("ja_tr"));
    }

    #[test]
    fn cinemeta_seasons_split_multi_cour_anime() {
        let videos = vec![
            CinemetaVideo {
                season: 0,
                episode: 1,
                number: 1,
                name: Some("Special".into()),
                overview: None,
                description: None,
                thumbnail: None,
                released: None,
                first_aired: None,
            },
            CinemetaVideo {
                season: 1,
                episode: 1,
                number: 1,
                name: Some("The Journey's End".into()),
                overview: Some("Ep 1".into()),
                description: None,
                thumbnail: Some("https://episodes.metahub.space/tt22248376/1/1/w780.jpg".into()),
                released: Some("2023-09-29T14:00:00Z".into()),
                first_aired: None,
            },
            CinemetaVideo {
                season: 2,
                episode: 8,
                number: 8,
                name: Some("A Magnificent End".into()),
                overview: None,
                description: Some("S2 Ep 8".into()),
                thumbnail: Some("https://episodes.metahub.space/tt22248376/2/8/w780.jpg".into()),
                released: None,
                first_aired: Some("2026-03-06T14:00:00Z".into()),
            },
        ];
        let (summaries, by_season) =
            build_cinemeta_seasons(&videos, None).expect("cinemeta multi-season split");
        assert_eq!(summaries.len(), 2);
        assert_eq!(summaries[0].season_number, 1);
        assert_eq!(summaries[0].episode_count, 1);
        assert_eq!(summaries[1].season_number, 2);
        assert_eq!(summaries[1].episode_count, 1);
        let s2 = &by_season[&2];
        assert_eq!(s2[0].episode_number, 8);
        assert_eq!(s2[0].name, "A Magnificent End");
        assert_eq!(s2[0].air_date.as_deref(), Some("2026-03-06"));
    }

    #[test]
    fn parses_decade_and_runtime_buckets() {
        assert_eq!(parse_decade(Some("1999-03-31")), Some(1990));
        assert_eq!(parse_decade(Some("2024-01-01")), Some(2020));
        assert_eq!(parse_decade(Some("")), None);
        assert_eq!(parse_decade(None), None);

        assert_eq!(classify_runtime_bucket(Some(0)), None);
        assert_eq!(classify_runtime_bucket(Some(30)).as_deref(), Some("short"));
        assert_eq!(classify_runtime_bucket(Some(45)).as_deref(), Some("medium"));
        assert_eq!(classify_runtime_bucket(Some(105)).as_deref(), Some("medium"));
        assert_eq!(classify_runtime_bucket(Some(106)).as_deref(), Some("long"));
        assert_eq!(classify_runtime_bucket(Some(150)).as_deref(), Some("long"));
        assert_eq!(classify_runtime_bucket(Some(151)).as_deref(), Some("epic"));
        assert_eq!(classify_runtime_bucket(None), None);
    }

    #[test]
    fn deserializes_movie_and_tv_item_features_responses() {
        let movie_json = r#"{
            "genres": [{"id": 28}, {"id": 878}],
            "keywords": {"keywords": [{"id": 101}, {"id": 102}]},
            "credits": {
                "cast": [{"id": 1}, {"id": 2}, {"id": 3}, {"id": 4}, {"id": 5}, {"id": 6}],
                "crew": [
                    {"id": 50, "job": "Producer"},
                    {"id": 51, "job": "Director"}
                ]
            },
            "original_language": "en",
            "release_date": "2010-07-16",
            "runtime": 148
        }"#;
        let movie: TmdbItemFeaturesResponse = serde_json::from_str(movie_json).unwrap();
        assert_eq!(movie.genres.len(), 2);
        assert_eq!(movie.keywords.unwrap().keywords.len(), 2);
        assert_eq!(movie.credits.as_ref().unwrap().cast.len(), 6);
        assert_eq!(movie.credits.as_ref().unwrap().crew.len(), 2);

        let tv_json = r#"{
            "genres": [{"id": 18}],
            "keywords": {"results": [{"id": 201}, {"id": 202}]},
            "credits": {"cast": [{"id": 10}], "crew": []},
            "created_by": [{"id": 99}],
            "original_language": "ko",
            "first_air_date": "2021-09-17",
            "episode_run_time": [55]
        }"#;
        let tv: TmdbItemFeaturesResponse = serde_json::from_str(tv_json).unwrap();
        assert_eq!(tv.keywords.unwrap().results.len(), 2);
        assert_eq!(tv.created_by.unwrap().len(), 1);
        assert_eq!(tv.episode_run_time.unwrap(), vec![55]);
    }

    fn make_media(id: u64, media_type: &str) -> MediaItem {
        MediaItem {
            id,
            media_type: media_type.to_string(),
            title: format!("Title {id}"),
            overview: "Overview".to_string(),
            poster_url: None,
            backdrop_url: None,
            release_date: Some("2024-01-01".to_string()),
            year: Some("2024".to_string()),
            rating: 7.5,
            vote_count: 100,
            genre_ids: vec![28],
            certification: None,
            imdb_rating: None,
            imdb_votes: None,
        }
    }

    #[test]
    fn shuffle_with_seed_is_deterministic_and_preserves_elements() {
        let base: Vec<MediaItem> = (1..=15).map(|i| make_media(i, "movie")).collect();
        let mut a = base.clone();
        let mut b = base.clone();
        let mut c = base.clone();

        shuffle_with_seed(&mut a, 12345);
        shuffle_with_seed(&mut b, 12345);
        shuffle_with_seed(&mut c, 99999);

        let ids = |v: &[MediaItem]| v.iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(ids(&a), ids(&b));
        assert_ne!(ids(&a), ids(&base));
        assert_ne!(ids(&a), ids(&c));

        let mut sorted = ids(&a);
        sorted.sort_unstable();
        assert_eq!(sorted, (1..=15).collect::<Vec<_>>());
    }

    #[test]
    fn diversify_rows_leading_rotates_collisions_to_tail() {
        let mut row1: Vec<MediaItem> = (1..=6).map(|i| make_media(i, "movie")).collect();
        let mut row2: Vec<MediaItem> = vec![1, 2, 3, 7, 8, 9]
            .into_iter()
            .map(|i| make_media(i, "movie"))
            .collect();
        let mut row3: Vec<MediaItem> = vec![7, 8, 1, 10, 11, 12]
            .into_iter()
            .map(|i| make_media(i, "movie"))
            .collect();

        diversify_rows_leading(&mut [&mut row1, &mut row2, &mut row3], 4);

        let ids = |v: &[MediaItem]| v.iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(ids(&row1), vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(ids(&row2), vec![7, 8, 9, 1, 2, 3]);
        assert_eq!(ids(&row3), vec![10, 11, 12, 7, 8, 1]);
    }

    #[test]
    fn merge_detail_recommendations_dedups_excludes_self_and_caps_at_40() {
        let raw_item = |id: u64, date: &str| TmdbRawItem {
            id,
            media_type: Some("movie".into()),
            title: Some(format!("M{id}")),
            name: None,
            overview: Some("desc".into()),
            poster_path: None,
            backdrop_path: None,
            release_date: Some(date.into()),
            first_air_date: None,
            vote_average: Some(7.5),
            vote_count: Some(200),
            genre_ids: Some(vec![28]),
        };

        let recs = TmdbListResponse {
            results: (1..=20)
                .map(|i| raw_item(i, if i == 2 { "2099-01-01" } else { "2024-01-01" }))
                .collect(),
        };
        let sim = TmdbListResponse {
            results: (15..=50).map(|i| raw_item(i, "2024-01-01")).collect(),
        };

        let merged = merge_detail_recommendations(Some(recs), Some(sim), "movie", 1, "2026-12-11");
        assert_eq!(merged.len(), 40);
        // Self (id=1) and unreleased (id=2) must be excluded.
        assert!(!merged.iter().any(|m| m.id == 1 || m.id == 2));
        // Deduplicated: no duplicate IDs.
        let unique: HashSet<u64> = merged.iter().map(|m| m.id).collect();
        assert_eq!(unique.len(), 40);
        // Recommendations come before similar.
        assert_eq!(merged[0].id, 3);
    }

    #[test]
    fn catalog_batch_specs_cover_all_scopes_and_deep_pagination() {
        for scope in [
            CatalogScope::Home,
            CatalogScope::TvShows,
            CatalogScope::Movies,
            CatalogScope::Anime,
        ] {
            for batch in 0..=6 {
                let specs = build_catalog_batch_specs(scope, batch);
                assert_eq!(specs.len(), 3);
                let ids: HashSet<&str> = specs.iter().map(|s| s.id.as_str()).collect();
                assert_eq!(ids.len(), 3, "duplicate row ids in {scope:?} batch {batch}");
                for spec in &specs {
                    assert!(!spec.title.is_empty());
                    assert!(spec.path.starts_with('/'));
                }
            }
        }

        let home_b0 = build_catalog_batch_specs(CatalogScope::Home, 0);
        assert_eq!(home_b0[0].title, "Trending Now");
        assert_eq!(home_b0[1].title, "Latest Releases");
        assert_eq!(home_b0[2].title, "Top Rated Worldwide");

        let home_b4 = build_catalog_batch_specs(CatalogScope::Home, 4);
        assert!(home_b4[0].params.iter().any(|(k, v)| *k == "page" && v == "2"));
        let home_b5 = build_catalog_batch_specs(CatalogScope::Home, 5);
        assert!(home_b5[0].params.iter().any(|(k, v)| *k == "page" && v == "3"));

        let tv_b3 = build_catalog_batch_specs(CatalogScope::TvShows, 3);
        assert!(tv_b3[0].params.iter().any(|(k, v)| *k == "page" && v == "2"));

        let movies_b3 = build_catalog_batch_specs(CatalogScope::Movies, 3);
        assert!(movies_b3[0].params.iter().any(|(k, v)| *k == "page" && v == "2"));
    }

    #[tokio::test]
    async fn fetch_row_page_handles_static_and_out_of_bounds_pages() {
        let client = TmdbClient::new("test_key".into()).unwrap();

        let static_res = client.fetch_row_page(&RowSource::Static, 1).await.unwrap();
        assert!(static_res.is_empty());

        let page_zero = client.fetch_row_page(&RowSource::TrendingAll, 0).await.unwrap();
        assert!(page_zero.is_empty());

        let page_too_high = client
            .fetch_row_page(&RowSource::PopularMovies, MAX_ROW_PAGE + 1)
            .await
            .unwrap();
        assert!(page_too_high.is_empty());
    }

    #[test]
    fn build_row_page_query_matches_endpoints_and_filters() {
        assert!(build_row_page_query(&RowSource::Static, 1, "2026-12-13").is_none());
        assert!(build_row_page_query(&RowSource::TrendingAll, 0, "2026-12-13").is_none());
        assert!(build_row_page_query(&RowSource::TrendingAll, 26, "2026-12-13").is_none());

        let trending = build_row_page_query(&RowSource::TrendingAll, 3, "2026-12-13").unwrap();
        assert_eq!(trending.path, "/trending/all/day");
        assert!(trending.params.iter().any(|(k, v)| *k == "page" && v == "3"));
        assert!(trending.filter_released);
        assert!(trending.live_action_only);

        let medieval_tv =
            build_row_page_query(&RowSource::MedievalFantasyTv, 2, "2026-12-13").unwrap();
        assert_eq!(medieval_tv.path, "/discover/tv");
        assert_eq!(medieval_tv.forced_type, Some("tv"));
        assert!(medieval_tv
            .params
            .iter()
            .any(|(k, v)| *k == "with_genres" && v == "10765|10759|18"));

        let anime_winter = build_row_page_query(
            &RowSource::AnimePopular {
                kind: AnimeKind::Seasons,
                year: Some(2025),
                season: AnimeSeason::Winter,
            },
            4,
            "2026-12-13",
        )
        .unwrap();
        assert_eq!(anime_winter.path, "/discover/tv");
        assert!(anime_winter
            .params
            .iter()
            .any(|(k, v)| *k == "with_genres" && v == "16"));
        assert!(anime_winter
            .params
            .iter()
            .any(|(k, v)| *k == "with_original_language" && v == "ja"));
        assert!(anime_winter
            .params
            .iter()
            .any(|(k, v)| *k == "air_date.gte" && v == "2025-01-01"));
        assert!(anime_winter
            .params
            .iter()
            .any(|(k, v)| *k == "air_date.lte" && v == "2025-03-31"));
        assert!(anime_winter.params.iter().any(|(k, v)| *k == "page" && v == "4"));

        let anime_scifi_tv = build_row_page_query(
            &RowSource::AnimeGenre {
                kind: AnimeKind::Seasons,
                genre_id: 878,
                year: None,
                season: AnimeSeason::All,
            },
            2,
            "2026-12-13",
        )
        .unwrap();
        assert!(anime_scifi_tv
            .params
            .iter()
            .any(|(k, v)| *k == "with_genres" && v == "16,10765"));
        assert!(anime_scifi_tv
            .params
            .iter()
            .any(|(k, v)| *k == "sort_by" && v == "vote_average.desc"));

        let anime_latest = build_row_page_query(
            &RowSource::AnimeLatest {
                kind: AnimeKind::Movies,
                year: None,
                season: AnimeSeason::All,
            },
            2,
            "2026-12-13",
        )
        .unwrap();
        assert_eq!(anime_latest.path, "/discover/movie");
        assert!(anime_latest
            .params
            .iter()
            .any(|(k, v)| *k == "primary_release_date.lte" && v == "2026-12-13"));

        let recs = build_row_page_query(
            &RowSource::DetailRecommendations {
                media_type: "tv".into(),
                id: 209867,
            },
            2,
            "2026-12-13",
        )
        .unwrap();
        assert_eq!(recs.path, "/tv/209867/recommendations");
        assert_eq!(recs.forced_type, Some("tv"));
        assert!(recs.filter_released);
        assert!(!recs.live_action_only);
        assert!(recs.params.iter().any(|(k, v)| *k == "page" && v == "2"));

        let similar = build_row_page_query(
            &RowSource::DetailSimilar {
                media_type: "movie".into(),
                id: 603,
            },
            3,
            "2026-12-13",
        )
        .unwrap();
        assert_eq!(similar.path, "/movie/603/similar");
        assert_eq!(similar.forced_type, Some("movie"));
        assert!(similar.filter_released);
        assert!(!similar.live_action_only);
        assert!(similar.params.iter().any(|(k, v)| *k == "page" && v == "3"));
    }

    #[test]
    fn script_aware_title_fallback_checks_scripts_per_language() {
        for lang in ["en-US", "es-ES", "fr-FR", "id-ID"] {
            assert!(!title_needs_en_fallback("Inception", lang));
            assert!(!title_needs_en_fallback("Élite", lang));
            assert!(!title_needs_en_fallback("Attack on Titan (進撃の巨人)", lang));
            assert!(title_needs_en_fallback("천천히 강렬하게", lang));
            assert!(title_needs_en_fallback("葬送のフリーレン", lang));
            assert!(title_needs_en_fallback("Москва", lang));
            assert!(title_needs_en_fallback("1917", lang));
            assert!(title_needs_en_fallback("", lang));
        }

        assert!(!title_needs_en_fallback("葬送のフリーレン", "ja-JP"));
        assert!(!title_needs_en_fallback("Frieren", "ja-JP"));
        assert!(title_needs_en_fallback("천천히 강렬하게", "ja-JP"));
        assert!(title_needs_en_fallback("기생충 (Parasite)", "ja-JP"));
        assert!(title_needs_en_fallback("1917", "ja-JP"));

        assert!(!title_needs_en_fallback("오징어 게임", "ko-KR"));
        assert!(!title_needs_en_fallback("Squid Game", "ko-KR"));
        assert!(title_needs_en_fallback("葬送のフリーレン", "ko-KR"));
        assert!(title_needs_en_fallback("1917", "ko-KR"));

        assert!(!title_needs_en_fallback("葬送的芙莉莲", "zh-CN"));
        assert!(!title_needs_en_fallback("Frieren", "zh-CN"));
        assert!(title_needs_en_fallback("葬送のフリーレン", "zh-CN"));
        assert!(title_needs_en_fallback("천천히 강렬하게", "zh-CN"));
        assert!(title_needs_en_fallback("1917", "zh-CN"));
    }

    #[test]
    fn localized_tmdb_episodes_overlay_onto_cinemeta_split_by_overall_index() {
        let mut cm_eps: HashMap<u32, Vec<EpisodeItem>> = HashMap::from([
            (
                1,
                vec![
                    EpisodeItem {
                        episode_number: 1,
                        season_number: 1,
                        name: "The Journey's End".into(),
                        overview: "EN S1E1".into(),
                        still_url: Some("https://cm/1_1.jpg".into()),
                        air_date: Some("2023-09-29".into()),
                        runtime: None,
                        rating: 0.0,
                    },
                    EpisodeItem {
                        episode_number: 2,
                        season_number: 1,
                        name: "It Didn't Have to Be Magic".into(),
                        overview: "EN S1E2".into(),
                        still_url: None,
                        air_date: Some("2023-09-29".into()),
                        runtime: None,
                        rating: 0.0,
                    },
                ],
            ),
            (
                2,
                vec![EpisodeItem {
                    episode_number: 1,
                    season_number: 2,
                    name: "Shall We Go Then?".into(),
                    overview: "EN S2E1".into(),
                    still_url: None,
                    air_date: Some("2026-01-16".into()),
                    runtime: None,
                    rating: 0.0,
                }],
            ),
        ]);

        let tmdb_eps = vec![
            EpisodeItem {
                episode_number: 1,
                season_number: 1,
                name: "冒険の終わり".into(),
                overview: "JA S1E1".into(),
                still_url: Some("https://tmdb/1.jpg".into()),
                air_date: Some("2023-09-29".into()),
                runtime: Some(25),
                rating: 8.6,
            },
            EpisodeItem {
                episode_number: 2,
                season_number: 1,
                name: "Episode 2".into(),
                overview: "JA S1E2".into(),
                still_url: Some("https://tmdb/2.jpg".into()),
                air_date: Some("2023-09-29".into()),
                runtime: Some(24),
                rating: 8.4,
            },
            EpisodeItem {
                episode_number: 29,
                season_number: 1,
                name: "では、行きましょうか".into(),
                overview: "JA S2E1".into(),
                still_url: Some("https://tmdb/29.jpg".into()),
                air_date: Some("2026-01-16".into()),
                runtime: Some(24),
                rating: 8.9,
            },
        ];

        overlay_tmdb_episodes_onto_cinemeta(&mut cm_eps, &tmdb_eps);

        let s1 = &cm_eps[&1];
        assert_eq!(s1[0].season_number, 1);
        assert_eq!(s1[0].episode_number, 1);
        assert_eq!(s1[0].name, "冒険の終わり");
        assert_eq!(s1[0].overview, "JA S1E1");
        assert_eq!(s1[0].still_url.as_deref(), Some("https://tmdb/1.jpg"));
        assert_eq!(s1[0].runtime, Some(25));
        assert!((s1[0].rating - 8.6).abs() < 1e-6);

        // TMDB placeholder "Episode 2" does not clobber Cinemeta's real name, while still_url falls back.
        assert_eq!(s1[1].name, "It Didn't Have to Be Magic");
        assert_eq!(s1[1].overview, "JA S1E2");
        assert_eq!(s1[1].still_url.as_deref(), Some("https://tmdb/2.jpg"));

        // Cinemeta S2E1 keeps (2, 1) for Torrentio while receiving TMDB ep 29 metadata.
        let s2 = &cm_eps[&2];
        assert_eq!(s2[0].season_number, 2);
        assert_eq!(s2[0].episode_number, 1);
        assert_eq!(s2[0].name, "では、行きましょうか");
        assert_eq!(s2[0].overview, "JA S2E1");
        assert_eq!(s2[0].still_url.as_deref(), Some("https://tmdb/29.jpg"));
        assert_eq!(s2[0].runtime, Some(24));
        assert!((s2[0].rating - 8.9).abs() < 1e-6);
    }

    #[test]
    fn franchise_matching_extracts_sequels_and_excludes_from_recommendations() {
        assert_eq!(normalize_franchise_title("John Wick: Chapter 4"), "john wick");
        assert_eq!(normalize_franchise_title("John Wick 2"), "john wick");
        assert_eq!(normalize_franchise_title("Dune: Part Two"), "dune");
        assert!(is_same_franchise("The Lord of the Rings: The Two Towers", "The Lord of the Rings: The Return of the King"));

        let make_item = |id: u64, title: &str| MediaItem {
            id,
            media_type: "movie".into(),
            title: title.into(),
            overview: String::new(),
            poster_url: None,
            backdrop_url: None,
            release_date: Some("2020-01-01".into()),
            year: Some("2020".into()),
            rating: 8.0,
            imdb_rating: None,
            imdb_votes: None,
            vote_count: 1000,
            genre_ids: vec![28],
            certification: None,
        };

        let collection_parts = vec![make_item(10, "John Wick: Chapter 2")];
        let recs = vec![
            make_item(10, "John Wick: Chapter 2"),
            make_item(11, "John Wick: Chapter 3 - Parabellum"),
            make_item(20, "Nobody"),
        ];
        let roots = vec![normalize_franchise_title("John Wick")];

        let (matched, rest) =
            partition_franchise_from_recommendations(recs, &collection_parts, &roots);
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].id, 11);
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].id, 20);
    }

    #[test]
    fn build_row_page_query_supports_split_regional_and_studio_sources() {
        let action_tv = build_row_page_query(&RowSource::ActionTv, 1, "2026-12-17").unwrap();
        assert_eq!(action_tv.path, "/discover/tv");
        assert!(action_tv.params.iter().any(|(k, v)| *k == "with_genres" && v == "10759"));
        assert!(action_tv.params.iter().any(|(k, _)| *k == "with_keywords"));
        assert!(action_tv.params.iter().any(|(k, v)| *k == "without_genres" && v == "16"));

        let fantasy_tv = build_row_page_query(&RowSource::FantasyTv, 1, "2026-12-17").unwrap();
        assert!(fantasy_tv.params.iter().any(|(k, v)| *k == "with_genres" && v == "10765"));
        assert!(fantasy_tv.params.iter().any(|(k, _)| *k == "with_keywords"));

        let korean = build_row_page_query(&RowSource::KoreanSeries, 1, "2026-12-17").unwrap();
        assert!(korean.params.iter().any(|(k, v)| *k == "with_origin_country" && v == "KR"));
        assert!(korean.params.iter().any(|(k, v)| *k == "without_genres" && v == "16"));

        let japanese = build_row_page_query(&RowSource::JapaneseSeries, 1, "2026-12-17").unwrap();
        assert!(japanese.params.iter().any(|(k, v)| *k == "with_origin_country" && v == "JP"));
        assert!(japanese.params.iter().any(|(k, v)| *k == "without_genres" && v == "16"));

        let local = build_row_page_query(
            &RowSource::LocalCountrySeries {
                country_code: "id".into(),
            },
            1,
            "2026-12-17",
        )
        .unwrap();
        assert!(local.params.iter().any(|(k, v)| *k == "with_origin_country" && v == "ID"));
        assert!(local.params.iter().any(|(k, v)| *k == "without_genres" && v == "16"));

        let korean_movies =
            build_row_page_query(&RowSource::KoreanMovies, 1, "2026-12-17").unwrap();
        assert_eq!(korean_movies.path, "/discover/movie");
        assert!(korean_movies.params.iter().any(|(k, v)| *k == "with_origin_country" && v == "KR"));

        let japanese_movies =
            build_row_page_query(&RowSource::JapaneseMovies, 1, "2026-12-17").unwrap();
        assert_eq!(japanese_movies.path, "/discover/movie");
        assert!(japanese_movies.params.iter().any(|(k, v)| *k == "with_origin_country" && v == "JP"));
        assert!(japanese_movies.params.iter().any(|(k, v)| *k == "without_genres" && v == "16"));

        let local_movies = build_row_page_query(
            &RowSource::LocalCountryMovies {
                country_code: "in".into(),
            },
            1,
            "2026-12-17",
        )
        .unwrap();
        assert_eq!(local_movies.path, "/discover/movie");
        assert!(local_movies.params.iter().any(|(k, v)| *k == "with_origin_country" && v == "IN"));

        let ghibli = build_row_page_query(
            &RowSource::AnimeStudio {
                studio_id: STUDIO_GHIBLI_ID,
            },
            1,
            "2026-12-17",
        )
        .unwrap();
        assert_eq!(ghibli.path, "/discover/movie");
        assert!(ghibli.params.iter().any(|(k, v)| *k == "with_companies" && v == "10342"));
    }

    #[test]
    fn asian_row_queries_exclude_korea_and_japan() {
        let asian_series = build_row_page_query(&RowSource::AsianSeries, 1, "2026-12-17").unwrap();
        assert_eq!(asian_series.path, "/discover/tv");
        assert!(asian_series.params.iter().any(|(k, v)| {
            *k == "with_origin_country"
                && v == crate::country::ASIAN_ORIGIN_COUNTRIES_EXCLUDING_KR_JP
        }));
        assert!(asian_series.params.iter().any(|(k, v)| *k == "without_genres" && v == "16"));

        let asian_movies = build_row_page_query(&RowSource::AsianMovies, 1, "2026-12-17").unwrap();
        assert_eq!(asian_movies.path, "/discover/movie");
        assert!(asian_movies.params.iter().any(|(k, v)| {
            *k == "with_origin_country"
                && v == crate::country::ASIAN_ORIGIN_COUNTRIES_EXCLUDING_KR_JP
        }));
        assert!(asian_movies.params.iter().any(|(k, v)| *k == "without_genres" && v == "16"));

        for query in [&asian_series, &asian_movies] {
            for (k, v) in &query.params {
                assert_ne!(*k, "with_original_language");
                for token in v.split('|') {
                    assert_ne!(token, "KR");
                    assert_ne!(token, "JP");
                    assert_ne!(token, "ko");
                    assert_ne!(token, "ja");
                }
            }
        }
    }

    #[test]
    fn resolve_discover_genre_query_maps_all_canonical_tv_genres() {
        assert_eq!(
            resolve_discover_genre_query("tv", &[28]),
            (
                "10759".to_owned(),
                Some("9715|9748|180547|10292|417|3070|158718")
            )
        );
        assert_eq!(
            resolve_discover_genre_query("tv", &[12]),
            (
                "10759".to_owned(),
                Some("12554|41645|6917|158130|14643|177912")
            )
        );
        assert_eq!(
            resolve_discover_genre_query("tv", &[878]),
            (
                "10765".to_owned(),
                Some("4565|9882|1612|4458|12190|310|10085")
            )
        );
        assert_eq!(
            resolve_discover_genre_query("tv", &[14]),
            (
                "10765".to_owned(),
                Some("12554|41645|177912|2343|10466|616|14643")
            )
        );
        assert_eq!(
            resolve_discover_genre_query("tv", &[53]),
            ("80|9648".to_owned(), None)
        );
        assert_eq!(
            resolve_discover_genre_query("tv", &[27]),
            (
                "10765|9648".to_owned(),
                Some("9713|12999|315058|6152|15001|10333")
            )
        );
        assert_eq!(
            resolve_discover_genre_query("tv", &[10749]),
            ("18|35".to_owned(), Some("9840|9673"))
        );
        assert_eq!(
            resolve_discover_genre_query("tv", &[18]),
            ("18".to_owned(), None)
        );
        assert_eq!(
            resolve_discover_genre_query("movie", &[53]),
            ("53".to_owned(), None)
        );
    }
}
