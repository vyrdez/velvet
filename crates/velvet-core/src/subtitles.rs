use std::collections::HashMap;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use reqwest::Client;
use serde::Deserialize;
use tracing::{info, warn};

use crate::models::ExternalSubtitle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourceFamily {
    Unknown,
    Web,
    BluRay,
    Hdtv,
    Dvd,
}

#[derive(Debug, Clone)]
struct ReleaseFingerprint {
    source: SourceFamily,
    service: Option<&'static str>,
    group: Option<String>,
    is_pal_25fps: bool,
    filename_for_query: Option<String>,
}

impl ReleaseFingerprint {
    fn from_hint(hint: Option<&str>) -> Self {
        let raw = hint.unwrap_or("").trim();
        if raw.is_empty() {
            return Self {
                source: SourceFamily::Unknown,
                service: None,
                group: None,
                is_pal_25fps: false,
                filename_for_query: None,
            };
        }
        let first_line = raw.lines().next().unwrap_or(raw).trim();
        let low = raw.to_lowercase();
        let source = detect_source_family(&low);
        let service = detect_service(&low);
        let group = extract_release_group(first_line);
        let is_pal_25fps = low.contains("25fps") || low.contains(".pal.") || low.contains(" pal ");
        let filename_for_query = if first_line.len() >= 6 && first_line.len() <= 180 {
            Some(first_line.to_owned())
        } else {
            None
        };

        Self {
            source,
            service,
            group,
            is_pal_25fps,
            filename_for_query,
        }
    }
}

fn detect_source_family(low: &str) -> SourceFamily {
    if low.contains("web-dl")
        || low.contains("webdl")
        || low.contains("web.dl")
        || low.contains("webrip")
        || low.contains("web-rip")
        || low.contains(".web.")
        || low.contains(" web ")
        || low.ends_with(" web")
    {
        SourceFamily::Web
    } else if low.contains("bluray")
        || low.contains("blu-ray")
        || low.contains("blu.ray")
        || low.contains("bdrip")
        || low.contains("brrip")
        || low.contains("remux")
        || low.contains("bdremux")
    {
        SourceFamily::BluRay
    } else if low.contains("hdtv")
        || low.contains("pdtv")
        || low.contains("dsr")
        || low.contains("0tv")
        || low.contains("tvrip")
    {
        SourceFamily::Hdtv
    } else if low.contains("dvdrip") || low.contains("dvd-rip") || low.contains(".dvd.") {
        SourceFamily::Dvd
    } else {
        SourceFamily::Unknown
    }
}

fn detect_service(low: &str) -> Option<&'static str> {
    let services: &[(&[&str], &'static str)] = &[
        (&[".nf.", " nf ", "netflix"], "nf"),
        (&[".amzn.", " amzn ", "amazon"], "amzn"),
        (&[".dsnp.", " dsnp ", "disney"], "dsnp"),
        (&[".atvp.", " atvp ", "appletv", "apple.tv"], "atvp"),
        (&[".max.", ".hmax.", " hmax ", "hbo"], "max"),
        (&[".hulu.", " hulu "], "hulu"),
        (&[".pcok.", " pcok ", "peacock"], "pcok"),
        (&[".pmtp.", " pmtp ", "paramount"], "pmtp"),
        (&[".stan.", " stan "], "stan"),
        (&[".bbc.", "iplayer"], "bbc"),
    ];
    for (needles, canonical) in services {
        if needles.iter().any(|n| low.contains(n)) {
            return Some(*canonical);
        }
    }
    None
}

fn extract_release_group(name: &str) -> Option<String> {
    let base = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .trim();
    let stem = base
        .strip_suffix(".mkv")
        .or_else(|| base.strip_suffix(".mp4"))
        .or_else(|| base.strip_suffix(".avi"))
        .or_else(|| base.strip_suffix(".srt"))
        .unwrap_or(base);
    // Strip trailing bracket tags like [eztv] or (2024)
    let cleaned = stem.split(['[', '(']).next().unwrap_or(stem).trim_end();
    let (_, tail) = cleaned.rsplit_once('-')?;
    let grp: String = tail
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_lowercase();
    if grp.len() < 2 || grp.len() > 24 {
        return None;
    }
    let ignored = [
        "dl", "rip", "ray", "x264", "x265", "h264", "h265", "hevc", "avc", "aac", "ac3", "dts",
        "atmos", "hdr", "hdr10", "dv", "10bit", "8bit", "1080p", "2160p", "720p", "4k", "web",
        "bluray", "hdtv", "dvd", "proper", "repack",
    ];
    if ignored.contains(&grp.as_str()) {
        return None;
    }
    Some(grp)
}

fn score_release_match(
    fp: &ReleaseFingerprint,
    cand_text: &str,
    cand_group_opt: Option<&str>,
    cand_format_opt: Option<&str>,
    cand_fps_milli: Option<u32>,
    os_match_kind: Option<&str>,
) -> i32 {
    let mut bonus = 0_i32;

    // 1. OpenSubtitles server-side hash / filename match signal
    match os_match_kind {
        Some("h") => bonus += 180,
        Some("n") => bonus += 110,
        _ => {}
    }

    // 2. FPS compatibility: penalize 25fps PAL subtitles on 23.976fps streams (major progressive drift!)
    if let Some(fps) = cand_fps_milli {
        if (24800..=25200).contains(&fps) {
            if fp.is_pal_25fps {
                bonus += 60;
            } else {
                bonus -= 150;
            }
        } else if (23900..=24100).contains(&fps) && !fp.is_pal_25fps {
            bonus += 30;
        }
    }

    let low = cand_text.to_lowercase();
    let cand_source = cand_format_opt
        .map(|f| detect_source_family(&f.to_lowercase()))
        .filter(|s| *s != SourceFamily::Unknown)
        .unwrap_or_else(|| detect_source_family(&low));

    // 3. Source family alignment (WEB-DL vs BluRay vs HDTV vs DVD)
    if fp.source != SourceFamily::Unknown && cand_source != SourceFamily::Unknown {
        if fp.source == cand_source {
            bonus += 140;
        } else {
            // WEB-DL and BluRay sometimes share timing on modern shows, whereas HDTV/DVD almost never do
            let both_hd_digital = matches!(
                (fp.source, cand_source),
                (SourceFamily::Web, SourceFamily::BluRay) | (SourceFamily::BluRay, SourceFamily::Web)
            );
            bonus += if both_hd_digital { -45 } else { -160 };
        }
    } else if fp.source == SourceFamily::Unknown && matches!(cand_source, SourceFamily::Web | SourceFamily::BluRay) {
        // Most Torrentio streams are WEB-DL / BluRay; prefer them over HDTV/DVD when hint is missing
        bonus += 35;
    } else if fp.source == SourceFamily::Unknown && matches!(cand_source, SourceFamily::Hdtv | SourceFamily::Dvd) {
        bonus -= 35;
    }

    // 4. Streaming service alignment (NF, AMZN, DSNP, ATVP, MAX, HULU)
    if let (Some(want_svc), Some(cand_svc)) = (fp.service, detect_service(&low)) {
        if want_svc == cand_svc {
            bonus += 100;
        } else {
            bonus -= 20;
        }
    }

    // 5. Release group exact match (e.g. FLUX, NTb, CtrlHD, DEMAND, SYNCOPY)
    if let Some(want_grp) = fp.group.as_deref() {
        let cand_grp = cand_group_opt
            .map(|g| g.trim().to_lowercase())
            .filter(|g| !g.is_empty())
            .or_else(|| extract_release_group(cand_text));
        if cand_grp.as_deref() == Some(want_grp) || low.contains(want_grp) {
            bonus += 220;
        }
    }

    bonus
}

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

    #[allow(clippy::too_many_arguments)]
    pub async fn fetch_subtitles(
        &self,
        media_type: &str,
        imdb_id: &str,
        tmdb_id: u64,
        title: &str,
        season: Option<u32>,
        episode: Option<u32>,
        release_hint: Option<&str>,
    ) -> Vec<ExternalSubtitle> {
        let start = Instant::now();
        let is_series = matches!(media_type, "tv" | "series");
        let fp = ReleaseFingerprint::from_hint(release_hint);

        let (os_res, gd_res) = tokio::join!(
            self.fetch_opensubtitles_v3(is_series, imdb_id, season, episode, &fp),
            async {
                if is_series {
                    if let (Some(s), Some(e)) = (season, episode) {
                        self.fetch_gestdown(tmdb_id, title, s, e, &fp).await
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
        for candidate in os_res.into_iter().chain(gd_res) {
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
            release_source = ?fp.source,
            release_group = ?fp.group,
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
        fp: &ReleaseFingerprint,
    ) -> Vec<ExternalSubtitle> {
        let imdb = imdb_id.trim();
        if imdb.is_empty() {
            return Vec::new();
        }
        let base_id = if is_series {
            match (season, episode) {
                (Some(s), Some(e)) => format!("series/{imdb}:{s}:{e}"),
                _ => return Vec::new(),
            }
        } else {
            format!("movie/{imdb}")
        };
        let url = if let Some(fname) = fp.filename_for_query.as_deref() {
            format!(
                "https://opensubtitles-v3.strem.io/subtitles/{base_id}/filename={}.json",
                urlencoding::encode(fname)
            )
        } else {
            format!("https://opensubtitles-v3.strem.io/subtitles/{base_id}.json")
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
            let combined_meta = format!(
                "{} {} {}",
                sub.subtitle_file_name.as_deref().unwrap_or(""),
                sub.movie_release_name.as_deref().unwrap_or(""),
                sub.url
            );
            let lower_meta = combined_meta.to_lowercase();
            let mut score = 510;
            if lower_meta.contains("utf8")
                || lower_meta.contains("utf-8")
                || lower_meta.ends_with(".srt")
            {
                score += 20;
            }
            if lower_meta.contains("forced") || lower_meta.contains("signs") {
                score -= 90;
            }
            if lower_meta.contains("sdh")
                || lower_meta.contains(".hi.")
                || lower_meta.contains("_hi_")
            {
                score -= 25;
            }
            // Slight preference for earlier entries returned by Stremio OpenSubtitles v3
            score += (16_i32 - (idx as i32).min(16)) / 2;

            score += score_release_match(
                fp,
                &combined_meta,
                sub.release_group.as_deref(),
                sub.release_format.as_deref(),
                sub.fps_milli,
                sub.match_kind.as_deref(),
            );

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
        fp: &ReleaseFingerprint,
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
            self.fetch_gestdown_lang(&show.id, season, episode, "en", fp),
            self.fetch_gestdown_lang(&show.id, season, episode, "id", fp),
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
        fp: &ReleaseFingerprint,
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

            let mut score = 505;
            if sub.corrected {
                score += 20;
            }
            if sub.hd {
                score += 10;
            }
            if sub.hearing_impaired {
                score -= 40;
            }
            // Cap popularity bonus so release-matched subs always beat mismatched high-download HDTV subs
            score += (sub.download_count.min(2000) / 100) as i32;

            let version_text = sub.version.as_deref().unwrap_or("");
            score += score_release_match(fp, version_text, None, None, None, None);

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
    #[serde(default, rename = "subtitleFileName")]
    subtitle_file_name: Option<String>,
    #[serde(default, rename = "movieReleaseName")]
    movie_release_name: Option<String>,
    #[serde(default, rename = "releaseGroup")]
    release_group: Option<String>,
    #[serde(default, rename = "releaseFormat")]
    release_format: Option<String>,
    #[serde(default, rename = "fpsMilli")]
    fps_milli: Option<u32>,
    #[serde(default, rename = "m")]
    match_kind: Option<String>,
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
    version: Option<String>,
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

    #[test]
    fn release_match_prefers_synced_web_dl_over_hdtv_25fps() {
        let fp = ReleaseFingerprint::from_hint(Some(
            "The.Last.of.Us.S01E01.1080p.MAX.WEB-DL.DDP5.1.H.264-FLUX.mkv",
        ));
        let good = score_release_match(
            &fp,
            "The.Last.of.Us.S01E01.1080p.MAX.WEB-DL-FLUX.srt",
            Some("FLUX"),
            Some("WEB-DL"),
            Some(23976),
            Some("n"),
        );
        let bad_hdtv_pal = score_release_match(
            &fp,
            "The.Last.of.Us.S01E01.720p.HDTV-0tv.srt",
            Some("0tv"),
            Some("HDTV"),
            Some(25000),
            Some("i"),
        );
        assert!(
            good > bad_hdtv_pal + 500,
            "Expected release-matched 23.976fps WEB-DL ({good}) >> HDTV 25fps ({bad_hdtv_pal})"
        );
    }

    #[tokio::test]
    async fn live_opensubtitles_v3_dune_part_two() {
        let client = SubtitleClient::new().expect("subtitle client");
        let subs = client
            .fetch_subtitles(
                "movie",
                "tt15239678",
                693134,
                "Dune: Part Two",
                None,
                None,
                Some("Dune.Part.Two.2024.2160p.WEB-DL.DDP5.1.Atmos.DV.HDR.H.265-FLUX.mkv"),
            )
            .await;
        assert!(
            !subs.is_empty(),
            "Expected live OpenSubtitles v3 results for tt15239678"
        );
        assert_eq!(subs[0].lang_code, "en");
        assert_eq!(subs[0].display_name, "English");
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
    }
}