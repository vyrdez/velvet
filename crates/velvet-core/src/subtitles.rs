use std::collections::HashMap;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use reqwest::Client;
use serde::Deserialize;
use tracing::{info, warn};

use crate::models::ExternalSubtitle;

#[derive(Clone)]
pub struct SubtitleClient {
    http: Client,
}

impl SubtitleClient {
    pub fn new() -> Result<Self> {
        let http = Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent("Velvet/1.0")
            .build()
            .context("build subtitle http client")?;
        Ok(Self { http })
    }

    pub async fn fetch_subtitles(
        &self,
        media_type: &str,
        imdb_id: &str,
        tmdb_id: u64,
        title: &str,
        season: Option<u32>,
        episode: Option<u32>,
    ) -> Vec<ExternalSubtitle> {
        let start = Instant::now();
        let is_series = matches!(media_type, "tv" | "series");

        let (os_res, gd_res) = tokio::join!(
            self.fetch_opensubtitles_v3(is_series, imdb_id, season, episode),
            async {
                if is_series {
                    if let (Some(s), Some(e)) = (season, episode) {
                        self.fetch_gestdown(tmdb_id, title, s, e).await
                    } else {
                        Vec::new()
                    }
                } else {
                    Vec::new()
                }
            }
        );

        let os_count = os_res.len();
        let gd_count = gd_res.len();

        let mut best_by_lang: HashMap<String, ExternalSubtitle> = HashMap::new();
        for candidate in os_res.into_iter().chain(gd_res.into_iter()) {
            best_by_lang
                .entry(candidate.lang_code.clone())
                .and_modify(|existing| {
                    if candidate.score > existing.score {
                        *existing = candidate.clone();
                    }
                })
                .or_insert(candidate);
        }

        let mut deduped: Vec<ExternalSubtitle> = best_by_lang.into_values().collect();
        deduped.sort_by(|a, b| {
            let rank = |code: &str| if code == "en" { 0u8 } else { 1u8 };
            rank(&a.lang_code)
                .cmp(&rank(&b.lang_code))
                .then_with(|| a.display_name.cmp(&b.display_name))
        });

        let best_summary = deduped
            .first()
            .map(|s| format!("{} ({}, score={})", s.display_name, s.provider, s.score))
            .unwrap_or_else(|| "none".to_string());

        info!(
            imdb_id = %imdb_id,
            media_type = %media_type,
            opensubtitles_count = os_count,
            gestdown_count = gd_count,
            deduped_languages = deduped.len(),
            best_track = %best_summary,
            elapsed_ms = start.elapsed().as_millis() as u64,
            "Subtitle providers fetched"
        );

        deduped
    }

    pub async fn download_subtitle(&self, url: &str) -> Result<String> {
        let start = Instant::now();
        let resp = self
            .http
            .get(url)
            .send()
            .await
            .with_context(|| format!("GET subtitle {url}"))?;
        let status = resp.status();
        if !status.is_success() {
            anyhow::bail!("Subtitle download failed with HTTP {status}");
        }
        let bytes = resp.bytes().await.context("read subtitle bytes")?;
        let text = match std::str::from_utf8(&bytes) {
            Ok(s) => s.to_owned(),
            Err(_) => String::from_utf8_lossy(&bytes).into_owned(),
        };
        let cleaned = text.trim_start_matches('\u{feff}').to_owned();
        info!(
            url = %url,
            bytes = bytes.len(),
            latency_ms = start.elapsed().as_millis() as u64,
            "External subtitle downloaded"
        );
        Ok(cleaned)
    }

    async fn fetch_opensubtitles_v3(
        &self,
        is_series: bool,
        imdb_id: &str,
        season: Option<u32>,
        episode: Option<u32>,
    ) -> Vec<ExternalSubtitle> {
        let imdb = imdb_id.trim();
        if imdb.is_empty() {
            return Vec::new();
        }
        let url = if is_series {
            match (season, episode) {
                (Some(s), Some(e)) => {
                    format!("https://opensubtitles-v3.strem.io/subtitles/series/{imdb}:{s}:{e}.json")
                }
                _ => return Vec::new(),
            }
        } else {
            format!("https://opensubtitles-v3.strem.io/subtitles/movie/{imdb}.json")
        };

        let resp = match self.http.get(&url).send().await {
            Ok(r) => r,
            Err(e) => {
                warn!(error = %e, url = %url, "OpenSubtitles v3 request failed");
                return Vec::new();
            }
        };
        if !resp.status().is_success() {
            warn!(status = %resp.status(), url = %url, "OpenSubtitles v3 non-200");
            return Vec::new();
        }

        let payload: OpenSubtitlesResponse = match resp.json().await {
            Ok(p) => p,
            Err(e) => {
                warn!(error = %e, url = %url, "OpenSubtitles v3 JSON parse failed");
                return Vec::new();
            }
        };

        let mut out = Vec::new();
        for (idx, sub) in payload.subtitles.into_iter().enumerate() {
            let Some((code, display_name)) = normalize_lang(&sub.lang) else {
                continue;
            };
            if sub.url.trim().is_empty() {
                continue;
            }
            let lower_url = sub.url.to_lowercase();
            let mut score = 510;
            if lower_url.contains("utf8") || lower_url.contains("utf-8") || lower_url.ends_with(".srt") {
                score += 25;
            }
            if lower_url.contains("forced") || lower_url.contains("signs") {
                score -= 80;
            }
            if lower_url.contains("sdh") || lower_url.contains("hi") {
                score -= 25;
            }
            // Slight preference for earlier entries returned by Stremio OpenSubtitles v3 (popularity-ranked)
            score += (20_i32 - (idx as i32).min(20)) / 2;

            let id = if sub.id.trim().is_empty() {
                format!("osv3_{code}_{idx}")
            } else {
                format!("osv3_{}", sub.id)
            };

            out.push(ExternalSubtitle {
                id,
                provider: "opensubtitles-v3".to_string(),
                lang_code: code.to_string(),
                display_name: display_name.to_string(),
                url: sub.url,
                score,
            });
        }
        out
    }

    async fn fetch_gestdown(
        &self,
        tmdb_id: u64,
        title: &str,
        season: u32,
        episode: u32,
    ) -> Vec<ExternalSubtitle> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        let search_url = format!(
            "https://api.gestdown.info/shows/search/{}",
            urlencoding::encode(trimmed)
        );
        let resp = match self
            .http
            .get(&search_url)
            .header("Accept", "application/json")
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                warn!(status = %r.status(), "Gestdown show search non-200");
                return Vec::new();
            }
            Err(e) => {
                warn!(error = %e, "Gestdown show search failed");
                return Vec::new();
            }
        };

        let search_data: GestdownSearchResponse = match resp.json().await {
            Ok(p) => p,
            Err(e) => {
                warn!(error = %e, "Gestdown show search JSON parse failed");
                return Vec::new();
            }
        };

        let Some(show) = search_data
            .shows
            .into_iter()
            .find(|s| s.tmdb_id == Some(tmdb_id))
        else {
            return Vec::new();
        };

        let (en_subs, id_subs) = tokio::join!(
            self.fetch_gestdown_lang(&show.id, season, episode, "en"),
            self.fetch_gestdown_lang(&show.id, season, episode, "id"),
        );

        let mut out = en_subs;
        out.extend(id_subs);
        out
    }

    async fn fetch_gestdown_lang(
        &self,
        show_id: &str,
        season: u32,
        episode: u32,
        lang: &str,
    ) -> Vec<ExternalSubtitle> {
        let url = format!(
            "https://api.gestdown.info/subtitles/get/{show_id}/{season}/{episode}/{lang}"
        );
        let resp = match self
            .http
            .get(&url)
            .header("Accept", "application/json")
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r,
            _ => return Vec::new(),
        };

        let data: GestdownSubtitlesResponse = match resp.json().await {
            Ok(p) => p,
            Err(_) => return Vec::new(),
        };

        let mut out = Vec::new();
        for sub in data.matching_subtitles {
            if !sub.completed {
                continue;
            }
            let Some((code, display_name)) = normalize_lang(
                sub.language.as_deref().unwrap_or(lang),
            ) else {
                continue;
            };
            if sub.download_uri.trim().is_empty() {
                continue;
            }
            let full_url = if sub.download_uri.starts_with("http") {
                sub.download_uri
            } else {
                format!("https://api.gestdown.info{}", sub.download_uri)
            };

            let mut score = 515;
            if sub.corrected {
                score += 25;
            }
            if sub.hd {
                score += 10;
            }
            if sub.hearing_impaired {
                score -= 40;
            }
            score += (sub.download_count.min(5000) / 100) as i32;

            out.push(ExternalSubtitle {
                id: format!("gd_{}", sub.subtitle_id),
                provider: "gestdown".to_string(),
                lang_code: code.to_string(),
                display_name: display_name.to_string(),
                url: full_url,
                score,
            });
        }
        out
    }
}

#[derive(Deserialize)]
struct OpenSubtitlesResponse {
    #[serde(default)]
    subtitles: Vec<OpenSubtitleItem>,
}

#[derive(Deserialize)]
struct OpenSubtitleItem {
    #[serde(default)]
    id: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    lang: String,
}

#[derive(Deserialize)]
struct GestdownSearchResponse {
    #[serde(default)]
    shows: Vec<GestdownShow>,
}

#[derive(Deserialize)]
struct GestdownShow {
    id: String,
    #[serde(rename = "tmdbId")]
    tmdb_id: Option<u64>,
}

#[derive(Deserialize)]
struct GestdownSubtitlesResponse {
    #[serde(default, rename = "matchingSubtitles")]
    matching_subtitles: Vec<GestdownSubItem>,
}

#[derive(Deserialize)]
struct GestdownSubItem {
    #[serde(default, rename = "subtitleId")]
    subtitle_id: String,
    #[serde(default)]
    completed: bool,
    #[serde(default, rename = "hearingImpaired")]
    hearing_impaired: bool,
    #[serde(default)]
    corrected: bool,
    #[serde(default)]
    hd: bool,
    #[serde(default, rename = "downloadUri")]
    download_uri: String,
    language: Option<String>,
    #[serde(default, rename = "downloadCount")]
    download_count: u64,
}

/// Normalizes ISO-639-1 / ISO-639-2(T/B) codes and common English language names
/// into `(canonical_code, clean_english_display_name)`.
pub fn normalize_lang(raw: &str) -> Option<(&'static str, &'static str)> {
    let cleaned = raw.trim().to_lowercase();
    if cleaned.is_empty() {
        return None;
    }
    let base = cleaned
        .split(|c: char| c == '-' || c == '_' || c.is_whitespace())
        .next()
        .unwrap_or("");

    match base {
        "en" | "eng" | "english" => Some(("en", "English")),
        "id" | "ind" | "in" | "indonesian" => Some(("id", "Indonesian")),
        "ja" | "jpn" | "japanese" => Some(("ja", "Japanese")),
        "es" | "spa" | "spanish" => Some(("es", "Spanish")),
        "fr" | "fra" | "fre" | "french" => Some(("fr", "French")),
        "ko" | "kor" | "korean" => Some(("ko", "Korean")),
        "zh" | "zho" | "chi" | "cmn" | "yue" | "zht" | "zhs" | "chinese" => Some(("zh", "Chinese")),
        "de" | "deu" | "ger" | "german" => Some(("de", "German")),
        "it" | "ita" | "italian" => Some(("it", "Italian")),
        "pt" | "por" | "pob" | "pb" | "portuguese" => Some(("pt", "Portuguese")),
        "ru" | "rus" | "russian" => Some(("ru", "Russian")),
        "ar" | "ara" | "arabic" => Some(("ar", "Arabic")),
        "hi" | "hin" | "hindi" => Some(("hi", "Hindi")),
        "th" | "tha" | "thai" => Some(("th", "Thai")),
        "vi" | "vie" | "vietnamese" => Some(("vi", "Vietnamese")),
        "ms" | "msa" | "may" | "malay" => Some(("ms", "Malay")),
        "nl" | "nld" | "dut" | "dutch" => Some(("nl", "Dutch")),
        "pl" | "pol" | "polish" => Some(("pl", "Polish")),
        "tr" | "tur" | "turkish" => Some(("tr", "Turkish")),
        "sv" | "swe" | "swedish" => Some(("sv", "Swedish")),
        "no" | "nor" | "nob" | "nno" | "norwegian" => Some(("no", "Norwegian")),
        "da" | "dan" | "danish" => Some(("da", "Danish")),
        "fi" | "fin" | "finnish" => Some(("fi", "Finnish")),
        "cs" | "ces" | "cze" | "czech" => Some(("cs", "Czech")),
        "hu" | "hun" | "hungarian" => Some(("hu", "Hungarian")),
        "ro" | "ron" | "rum" | "romanian" => Some(("ro", "Romanian")),
        "el" | "ell" | "gre" | "greek" => Some(("el", "Greek")),
        "he" | "heb" | "iw" | "hebrew" => Some(("he", "Hebrew")),
        "uk" | "ukr" | "ukrainian" => Some(("uk", "Ukrainian")),
        "tl" | "tgl" | "fil" | "filipino" | "tagalog" => Some(("tl", "Filipino")),
        "fa" | "fas" | "per" | "persian" | "farsi" => Some(("fa", "Persian")),
        "bg" | "bul" | "bulgarian" => Some(("bg", "Bulgarian")),
        "hr" | "hrv" | "croatian" => Some(("hr", "Croatian")),
        "sr" | "srp" | "serbian" => Some(("sr", "Serbian")),
        "sk" | "slk" | "slo" | "slovak" => Some(("sk", "Slovak")),
        "sl" | "slv" | "slovenian" => Some(("sl", "Slovenian")),
        "bn" | "ben" | "bengali" => Some(("bn", "Bengali")),
        "ta" | "tam" | "tamil" => Some(("ta", "Tamil")),
        "te" | "tel" | "telugu" => Some(("te", "Telugu")),
        "ur" | "urd" | "urdu" => Some(("ur", "Urdu")),
        "ca" | "cat" | "catalan" => Some(("ca", "Catalan")),
        "et" | "est" | "estonian" => Some(("et", "Estonian")),
        "lv" | "lav" | "latvian" => Some(("lv", "Latvian")),
        "lt" | "lit" | "lithuanian" => Some(("lt", "Lithuanian")),
        "is" | "isl" | "ice" | "icelandic" => Some(("is", "Icelandic")),
        "sq" | "sqi" | "alb" | "albanian" => Some(("sq", "Albanian")),
        "mk" | "mkd" | "mac" | "macedonian" => Some(("mk", "Macedonian")),
        "bs" | "bos" | "bosnian" => Some(("bs", "Bosnian")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn live_opensubtitles_v3_dune_part_two() {
        let client = SubtitleClient::new().expect("subtitle client");
        let subs = client
            .fetch_subtitles("movie", "tt15239678", 693134, "Dune: Part Two", None, None)
            .await;
        assert!(
            !subs.is_empty(),
            "Expected live OpenSubtitles v3 results for tt15239678"
        );
        assert_eq!(subs[0].lang_code, "en");
        assert_eq!(subs[0].display_name, "English");
        // Verify uniqueness per language and clean display names
        let mut seen = std::collections::HashSet::new();
        for s in &subs {
            assert!(
                seen.insert(s.lang_code.clone()),
                "Duplicate language code: {}",
                s.lang_code
            );
            assert!(!s.display_name.contains("opensubtitles"));
            assert!(!s.display_name.contains("gestdown"));
        }
        println!(
            "Live OpenSubtitles v3 tt15239678: {} deduplicated languages -> {:?}",
            subs.len(),
            subs.iter().take(8).map(|s| s.display_name.as_str()).collect::<Vec<_>>()
        );
    }
}