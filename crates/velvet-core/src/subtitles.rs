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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Resolution {
    Uhd4k,
    P1080,
    P720,
}

const EDITION_TOKENS: &[&str] = &[
    "extended",
    "directors",
    "imax",
    "theatrical",
    "unrated",
    "remastered",
    "proper",
    "repack",
];

#[derive(Debug, Clone)]
struct ReleaseFingerprint {
    source: SourceFamily,
    service: Option<&'static str>,
    group: Option<String>,
    is_pal_25fps: bool,
    editions: Vec<&'static str>,
    resolution: Option<Resolution>,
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
                editions: Vec::new(),
                resolution: None,
                filename_for_query: None,
            };
        }
        let first_line = raw.lines().next().unwrap_or(raw).trim();
        let low = raw.to_lowercase();
        let tokens = tokenize_lower(&low);
        let source = detect_source_family(&low);
        let service = detect_service(&low);
        let group = extract_release_group(first_line);
        let is_pal_25fps = low.contains("25fps") || low.contains(".pal.") || low.contains(" pal ");
        let editions = detect_editions(&low, &tokens);
        let resolution = detect_resolution(&tokens);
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
            editions,
            resolution,
            filename_for_query,
        }
    }
}

fn tokenize_lower(low: &str) -> Vec<String> {
    low.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn detect_resolution(tokens: &[String]) -> Option<Resolution> {
    if tokens.iter().any(|t| t == "2160p" || t == "4k" || t == "uhd") {
        Some(Resolution::Uhd4k)
    } else if tokens.iter().any(|t| t == "1080p") {
        Some(Resolution::P1080)
    } else if tokens.iter().any(|t| t == "720p") {
        Some(Resolution::P720)
    } else {
        None
    }
}

fn detect_editions(low: &str, tokens: &[String]) -> Vec<&'static str> {
    let mut found = Vec::new();
    for &ed in EDITION_TOKENS {
        let matched = if ed == "directors" {
            tokens.iter().any(|t| t == "directors")
                || low.contains("director's")
                || tokens
                    .windows(2)
                    .any(|w| w == ["director", "cut"] || w == ["director", "s"])
        } else {
            tokens.iter().any(|t| t == ed)
        };
        if matched {
            found.push(ed);
        }
    }
    found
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

#[derive(Debug, Clone, Copy)]
struct ReleaseMatchResult {
    bonus: i32,
    is_synced: bool,
}

#[cfg_attr(not(test), allow(dead_code))]
fn score_release_match(
    fp: &ReleaseFingerprint,
    cand_text: &str,
    cand_group_opt: Option<&str>,
    cand_format_opt: Option<&str>,
    cand_fps_milli: Option<u32>,
    os_match_kind: Option<&str>,
) -> i32 {
    evaluate_release_match(
        fp,
        cand_text,
        cand_group_opt,
        cand_format_opt,
        cand_fps_milli,
        os_match_kind,
    )
    .bonus
}

fn evaluate_release_match(
    fp: &ReleaseFingerprint,
    cand_text: &str,
    cand_group_opt: Option<&str>,
    cand_format_opt: Option<&str>,
    cand_fps_milli: Option<u32>,
    os_match_kind: Option<&str>,
) -> ReleaseMatchResult {
    let mut bonus = 0_i32;
    let mut hash_matched = false;
    let mut filename_matched = false;
    let mut group_matched = false;

    // 1. OpenSubtitles server-side hash / filename match signal
    match os_match_kind {
        Some("h") => {
            bonus += 200;
            hash_matched = true;
        }
        Some("n") => {
            bonus += 110;
            filename_matched = true;
        }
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
    let tokens = tokenize_lower(&low);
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
        if cand_grp.as_deref() == Some(want_grp) || tokens.iter().any(|t| t == want_grp) {
            bonus += 220;
            group_matched = true;
        }
    }

    // 6. Edition / cut alignment (extended, directors, imax, theatrical, unrated, remastered, proper, repack)
    let cand_editions = detect_editions(&low, &tokens);
    let is_cut_edition = |ed: &str| !matches!(ed, "proper" | "repack");
    if !fp.editions.is_empty() {
        for &ed in &fp.editions {
            if cand_editions.contains(&ed) {
                bonus += if is_cut_edition(ed) { 120 } else { 70 };
            }
        }
        let fp_has_cut = fp.editions.iter().any(|ed| is_cut_edition(ed));
        if fp_has_cut
            && cand_editions
                .iter()
                .any(|ed| is_cut_edition(ed) && !fp.editions.contains(ed))
        {
            bonus -= 95;
        }
    } else if cand_editions
        .iter()
        .any(|ed| matches!(*ed, "extended" | "directors" | "unrated" | "imax"))
    {
        bonus -= 35;
    }

    // 7. Resolution consistency bonus when explicit on both stream and candidate (4k/2160p/1080p)
    if let (Some(want_res), Some(cand_res)) = (fp.resolution, detect_resolution(&tokens)) {
        if want_res == cand_res {
            bonus += 45;
        } else {
            bonus -= 20;
        }
    }

    // 8. Explicit sync / retail indicators
    let explicitly_synced = tokens
        .iter()
        .any(|t| matches!(t.as_str(), "sync" | "synced" | "resync" | "resynced" | "retail"));
    if explicitly_synced {
        bonus += 75;
    }

    ReleaseMatchResult {
        bonus,
        is_synced: hash_matched || filename_matched || group_matched || explicitly_synced,
    }
}

fn is_hearing_impaired_meta(lower_meta: &str) -> bool {
    lower_meta.contains("sdh")
        || lower_meta.contains(".hi.")
        || lower_meta.contains("_hi_")
        || lower_meta.contains("[hi]")
        || lower_meta.contains("(hi)")
        || lower_meta.contains("-hi.")
        || lower_meta.contains("hearing impaired")
}

fn format_release_name(candidates: &[Option<&str>], fallback_tag: &str) -> Option<String> {
    let raw = candidates
        .iter()
        .flatten()
        .map(|s| s.trim())
        .find(|s| !s.is_empty());

    let cleaned = match raw {
        Some(text) => {
            let base = text.rsplit(['/', '\\']).next().unwrap_or(text).trim();
            let mut stem = base;
            for ext in [".srt", ".vtt", ".ass", ".ssa", ".sub"] {
                if let Some(split_idx) = stem.len().checked_sub(ext.len())
                    && split_idx > 0
                    && stem
                        .get(split_idx..)
                        .is_some_and(|tail| tail.eq_ignore_ascii_case(ext))
                {
                    stem = &stem[..split_idx];
                    break;
                }
            }
            let collapsed: String = stem.split_whitespace().collect::<Vec<_>>().join(" ");
            if collapsed.is_empty() {
                fallback_tag.to_string()
            } else {
                collapsed
            }
        }
        None => fallback_tag.to_string(),
    };

    const MAX_CHARS: usize = 48;
    let char_count = cleaned.chars().count();
    let final_name = if char_count > MAX_CHARS {
        let prefix: String = cleaned.chars().take(MAX_CHARS - 3).collect();
        format!("{}...", prefix.trim_end())
    } else {
        cleaned
    };

    if final_name.is_empty() {
        None
    } else {
        Some(final_name)
    }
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

        let (os_res, gd_res, wz_res) = tokio::join!(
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
            },
            self.fetch_wyzie(is_series, imdb_id, season, episode, &fp),
        );

        let os_count = os_res.len();
        let gd_count = gd_res.len();
        let wz_count = wz_res.len();

        let mut all_candidates = Vec::with_capacity(os_count + gd_count + wz_count);
        all_candidates.extend(os_res);
        all_candidates.extend(gd_res);
        all_candidates.extend(wz_res);

        let deduped = rank_and_filter_subtitles(all_candidates);

        let best_summary = deduped
            .first()
            .map(|s| {
                format!(
                    "{} ({}, score={}, synced={})",
                    s.display_name, s.provider, s.score, s.is_synced
                )
            })
            .unwrap_or_else(|| "none".to_string());

        info!(
            imdb_id = %imdb_id,
            media_type = %media_type,
            release_source = ?fp.source,
            release_group = ?fp.group,
            opensubtitles_count = os_count,
            gestdown_count = gd_count,
            wyzie_count = wz_count,
            returned_candidates = deduped.len(),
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
            let hearing_impaired = is_hearing_impaired_meta(&lower_meta);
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
            if hearing_impaired {
                score -= 25;
            }
            // Slight preference for earlier entries returned by Stremio OpenSubtitles v3
            score += (16_i32 - (idx as i32).min(16)) / 2;

            let match_eval = evaluate_release_match(
                fp,
                &combined_meta,
                sub.release_group.as_deref(),
                sub.release_format.as_deref(),
                sub.fps_milli,
                sub.match_kind.as_deref(),
            );
            score += match_eval.bonus;

            let id = if sub.id.trim().is_empty() {
                format!("osv3_{code}_{idx}")
            } else {
                format!("osv3_{}", sub.id)
            };

            let release_name = format_release_name(
                &[
                    sub.movie_release_name.as_deref(),
                    sub.subtitle_file_name.as_deref(),
                ],
                "OpenSubtitles",
            );

            out.push(ExternalSubtitle {
                id,
                provider: "opensubtitles-v3".to_string(),
                lang_code: code.to_string(),
                display_name: display_name.to_string(),
                url: sub.url,
                score,
                release_name,
                fps_milli: sub.fps_milli,
                is_synced: match_eval.is_synced,
                hearing_impaired,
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

            let version_text = sub.version.as_deref().unwrap_or("");
            let hearing_impaired =
                sub.hearing_impaired || is_hearing_impaired_meta(&version_text.to_lowercase());
            let mut score = 505;
            if sub.corrected {
                score += 20;
            }
            if sub.hd {
                score += 10;
            }
            if hearing_impaired {
                score -= 40;
            }
            // Cap popularity bonus so release-matched subs always beat mismatched high-download HDTV subs
            score += (sub.download_count.min(2000) / 100) as i32;

            let match_eval = evaluate_release_match(fp, version_text, None, None, None, None);
            score += match_eval.bonus;

            let release_name = format_release_name(&[sub.version.as_deref()], "Gestdown");

            out.push(ExternalSubtitle {
                id: format!("gd_{}", sub.subtitle_id),
                provider: "gestdown".to_string(),
                lang_code: code.to_string(),
                display_name: display_name.to_string(),
                url: full_url,
                score,
                release_name,
                fps_milli: None,
                is_synced: match_eval.is_synced,
                hearing_impaired,
            });
        }
        out
    }

    async fn fetch_wyzie(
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
        let url = if is_series {
            match (season, episode) {
                (Some(s), Some(e)) => format!(
                    "https://sub.wyzie.ru/search?id={}&season={s}&episode={e}",
                    urlencoding::encode(imdb)
                ),
                _ => return Vec::new(),
            }
        } else {
            format!(
                "https://sub.wyzie.ru/search?id={}",
                urlencoding::encode(imdb)
            )
        };

        let resp = match self
            .http
            .get(&url)
            .header("Accept", "application/json")
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                warn!(error = %e, url = %url, "Wyzie subtitle request failed");
                return Vec::new();
            }
        };
        if !resp.status().is_success() {
            warn!(status = %resp.status(), url = %url, "Wyzie subtitle non-200");
            return Vec::new();
        }

        let body = match resp.text().await {
            Ok(t) => t,
            Err(e) => {
                warn!(error = %e, url = %url, "Wyzie subtitle body read failed");
                return Vec::new();
            }
        };

        match parse_wyzie_json(&body, fp) {
            Ok(items) => items,
            Err(e) => {
                warn!(error = %e, url = %url, "Wyzie subtitle JSON parse failed");
                Vec::new()
            }
        }
    }
}

const MAX_CANDIDATES_PER_LANG: usize = 5;

fn rank_and_filter_subtitles(candidates: Vec<ExternalSubtitle>) -> Vec<ExternalSubtitle> {
    let mut by_lang_url: HashMap<(String, String), ExternalSubtitle> = HashMap::new();
    for cand in candidates {
        let norm_url = cand.url.trim().to_string();
        if norm_url.is_empty() {
            continue;
        }
        let key = (cand.lang_code.clone(), norm_url);
        by_lang_url
            .entry(key)
            .and_modify(|existing| {
                let better = (cand.score, cand.is_synced, cand.release_name.is_some())
                    > (
                        existing.score,
                        existing.is_synced,
                        existing.release_name.is_some(),
                    );
                if better {
                    *existing = cand.clone();
                }
            })
            .or_insert(cand);
    }

    let mut by_lang: HashMap<String, Vec<ExternalSubtitle>> = HashMap::new();
    for sub in by_lang_url.into_values() {
        by_lang.entry(sub.lang_code.clone()).or_default().push(sub);
    }

    let mut retained = Vec::new();
    for (_, mut list) in by_lang {
        list.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| b.is_synced.cmp(&a.is_synced))
                .then_with(|| a.hearing_impaired.cmp(&b.hearing_impaired))
                .then_with(|| a.id.cmp(&b.id))
        });
        list.truncate(MAX_CANDIDATES_PER_LANG);
        retained.extend(list);
    }

    retained.sort_by(|a, b| {
        let rank = |code: &str| if code == "en" { 0u8 } else { 1u8 };
        rank(&a.lang_code)
            .cmp(&rank(&b.lang_code))
            .then_with(|| a.display_name.cmp(&b.display_name))
            .then_with(|| b.score.cmp(&a.score))
            .then_with(|| b.is_synced.cmp(&a.is_synced))
            .then_with(|| a.hearing_impaired.cmp(&b.hearing_impaired))
            .then_with(|| a.id.cmp(&b.id))
    });

    retained
}

fn parse_wyzie_json(body: &str, fp: &ReleaseFingerprint) -> Result<Vec<ExternalSubtitle>> {
    let parsed: WyzieResponse = serde_json::from_str(body).context("decode wyzie payload")?;
    let items = match parsed {
        WyzieResponse::List(v) => v,
        WyzieResponse::Wrapped { subtitles } => subtitles,
    };

    let mut out = Vec::new();
    for (idx, sub) in items.into_iter().enumerate() {
        let url = sub.url.trim().to_string();
        if url.is_empty() {
            continue;
        }
        let lang = sub
            .language
            .as_deref()
            .and_then(normalize_lang)
            .or_else(|| sub.display.as_deref().and_then(normalize_lang));
        let Some((code, display_name)) = lang else {
            continue;
        };

        let raw_source = sub
            .source
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let source_low = raw_source.map(str::to_lowercase);
        let provider = match source_low.as_deref() {
            Some(src) => format!("wyzie-{src}"),
            None => "wyzie".to_string(),
        };
        let fallback_tag = wyzie_source_label(source_low.as_deref());

        let combined_meta = format!(
            "{} {} {} {} {}",
            sub.release.as_deref().unwrap_or(""),
            sub.file_name.as_deref().unwrap_or(""),
            sub.format.as_deref().unwrap_or(""),
            sub.encoding.as_deref().unwrap_or(""),
            url
        );
        let lower_meta = combined_meta.to_lowercase();
        let hearing_impaired =
            sub.is_hearing_impaired || is_hearing_impaired_meta(&lower_meta);

        let mut score = 508;
        if lower_meta.contains("utf8")
            || lower_meta.contains("utf-8")
            || sub.format.as_deref().is_some_and(|f| f.eq_ignore_ascii_case("srt"))
            || lower_meta.ends_with(".srt")
        {
            score += 20;
        }
        if lower_meta.contains("forced") || lower_meta.contains("signs") {
            score -= 90;
        }
        if hearing_impaired {
            score -= 25;
        }
        score += (12_i32 - (idx as i32).min(12)) / 2;

        let fps_milli = parse_fps_milli(sub.fps.as_ref());
        let match_eval = evaluate_release_match(
            fp,
            &combined_meta,
            None,
            sub.format.as_deref(),
            fps_milli,
            None,
        );
        score += match_eval.bonus;

        let id_suffix = value_to_compact_id(sub.id.as_ref())
            .unwrap_or_else(|| format!("{code}_{idx}"));
        let id = match source_low.as_deref() {
            Some(src) => format!("wyzie_{src}_{id_suffix}"),
            None => format!("wyzie_{id_suffix}"),
        };

        let release_name = format_release_name(
            &[sub.release.as_deref(), sub.file_name.as_deref()],
            fallback_tag,
        );

        out.push(ExternalSubtitle {
            id,
            provider,
            lang_code: code.to_string(),
            display_name: display_name.to_string(),
            url,
            score,
            release_name,
            fps_milli,
            is_synced: match_eval.is_synced,
            hearing_impaired,
        });
    }
    Ok(out)
}

fn wyzie_source_label(source_low: Option<&str>) -> &'static str {
    match source_low {
        Some("opensubtitles") => "OpenSubtitles",
        Some("subdl") => "SubDL",
        Some("subsource") => "SubSource",
        Some("podnapisi") => "Podnapisi",
        _ => "Wyzie",
    }
}

fn value_to_compact_id(v: Option<&serde_json::Value>) -> Option<String> {
    match v {
        Some(serde_json::Value::String(s)) => {
            let trimmed = s.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        }
        Some(serde_json::Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn parse_fps_milli(v: Option<&serde_json::Value>) -> Option<u32> {
    let f = match v {
        Some(serde_json::Value::Number(n)) => n.as_f64()?,
        Some(serde_json::Value::String(s)) => s.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    if !(10.0..=120.0).contains(&f) {
        return None;
    }
    Some((f * 1000.0).round() as u32)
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

#[derive(Deserialize)]
#[serde(untagged)]
enum WyzieResponse {
    List(Vec<WyzieSubItem>),
    Wrapped {
        #[serde(default)]
        subtitles: Vec<WyzieSubItem>,
    },
}

#[derive(Deserialize)]
struct WyzieSubItem {
    #[serde(default)]
    id: Option<serde_json::Value>,
    #[serde(default)]
    url: String,
    #[serde(default)]
    display: Option<String>,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    release: Option<String>,
    #[serde(default, rename = "fileName", alias = "filename")]
    file_name: Option<String>,
    #[serde(default, rename = "isHearingImpaired")]
    is_hearing_impaired: bool,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    encoding: Option<String>,
    #[serde(default)]
    fps: Option<serde_json::Value>,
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

#[derive(Debug, Clone, PartialEq)]
pub struct SubtitleCue {
    pub start_secs: f64,
    pub end_secs: f64,
    pub text: String,
}

/// Parses `.srt`, `.vtt`, and basic `.ass`/`.ssa` subtitle text into sorted [`SubtitleCue`]s.
pub fn parse_subtitle_cues(raw: &str) -> Vec<SubtitleCue> {
    let normalized = raw.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let trimmed = normalized.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let mut cues = if trimmed.contains("[Events]") || trimmed.lines().any(|l| l.trim_start().starts_with("Dialogue:")) {
        parse_ass_cues(&normalized)
    } else {
        parse_srt_or_vtt_cues(&normalized)
    };

    cues.retain(|c| c.start_secs.is_finite() && c.end_secs.is_finite() && c.end_secs > c.start_secs && !c.text.is_empty());
    cues.sort_by(|a, b| a.start_secs.total_cmp(&b.start_secs).then_with(|| a.end_secs.total_cmp(&b.end_secs)));
    cues
}

fn parse_srt_or_vtt_cues(input: &str) -> Vec<SubtitleCue> {
    let mut cues = Vec::new();
    let lines: Vec<&str> = input.lines().collect();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i].trim();
        if line.is_empty() || line.starts_with("WEBVTT") || line.starts_with("NOTE") || line.starts_with("STYLE") {
            if line.starts_with("NOTE") || line.starts_with("STYLE") {
                while i < lines.len() && !lines[i].trim().is_empty() {
                    i += 1;
                }
            } else {
                i += 1;
            }
            continue;
        }

        if let Some((start_secs, end_secs)) = parse_timing_line(line) {
            i += 1;
            let mut text_lines = Vec::new();
            while i < lines.len() && !lines[i].trim().is_empty() {
                text_lines.push(lines[i]);
                i += 1;
            }
            let text = clean_cue_text(&text_lines.join("\n"));
            if !text.is_empty() {
                cues.push(SubtitleCue { start_secs, end_secs, text });
            }
        } else {
            i += 1;
        }
    }

    cues
}

fn parse_ass_cues(input: &str) -> Vec<SubtitleCue> {
    let mut cues = Vec::new();
    let mut start_idx = 1usize;
    let mut end_idx = 2usize;
    let mut text_idx = 9usize;

    for line in input.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Format:") {
            for (idx, col) in rest.split(',').enumerate() {
                match col.trim().to_ascii_lowercase().as_str() {
                    "start" => start_idx = idx,
                    "end" => end_idx = idx,
                    "text" => text_idx = idx,
                    _ => {}
                }
            }
        } else if let Some(rest) = trimmed.strip_prefix("Dialogue:") {
            let max_idx = start_idx.max(end_idx).max(text_idx);
            let parts: Vec<&str> = rest.splitn(max_idx + 1, ',').collect();
            if parts.len() <= max_idx {
                continue;
            }
            let Some(start_secs) = parse_timestamp_secs(parts[start_idx].trim()) else {
                continue;
            };
            let Some(end_secs) = parse_timestamp_secs(parts[end_idx].trim()) else {
                continue;
            };
            let text = clean_cue_text(parts[text_idx]);
            if !text.is_empty() {
                cues.push(SubtitleCue { start_secs, end_secs, text });
            }
        }
    }

    cues
}

fn parse_timing_line(line: &str) -> Option<(f64, f64)> {
    let (left, right) = line.split_once("-->")?;
    let start_secs = parse_timestamp_secs(left.trim())?;
    let end_token = right.split_whitespace().next()?;
    let end_secs = parse_timestamp_secs(end_token)?;
    Some((start_secs, end_secs))
}

fn parse_timestamp_secs(raw: &str) -> Option<f64> {
    let s = raw.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    match parts.as_slice() {
        [mm, ss] => {
            let m: f64 = mm.parse().ok()?;
            let sec: f64 = ss.parse().ok()?;
            Some(m * 60.0 + sec)
        }
        [hh, mm, ss] => {
            let h: f64 = hh.parse().ok()?;
            let m: f64 = mm.parse().ok()?;
            let sec: f64 = ss.parse().ok()?;
            Some(h * 3600.0 + m * 60.0 + sec)
        }
        _ => None,
    }
}

fn clean_cue_text(raw: &str) -> String {
    let normalized = raw.replace("\\N", "\n").replace("\\n", "\n");
    let mut out = String::with_capacity(normalized.len());
    let mut in_ass_tag = false;
    let mut in_html_tag = false;

    for ch in normalized.chars() {
        match ch {
            '{' if !in_html_tag => in_ass_tag = true,
            '}' if in_ass_tag => in_ass_tag = false,
            '<' if !in_ass_tag => in_html_tag = true,
            '>' if in_html_tag => in_html_tag = false,
            _ if !in_ass_tag && !in_html_tag => out.push(ch),
            _ => {}
        }
    }

    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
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

    #[test]
    fn release_match_scores_edition_resolution_and_is_synced() {
        let fp = ReleaseFingerprint::from_hint(Some(
            "Blade.Runner.2049.2017.IMAX.2160p.WEB-DL.DDP5.1.H.265-FLUX.mkv",
        ));

        let synced_imax_4k = evaluate_release_match(
            &fp,
            "Blade.Runner.2049.IMAX.2160p.WEB-DL-FLUX.Synced.srt",
            None,
            None,
            Some(23976),
            None,
        );
        let mismatched_theatrical_1080 = evaluate_release_match(
            &fp,
            "Blade.Runner.2049.Theatrical.1080p.WEB-DL.srt",
            None,
            None,
            Some(23976),
            None,
        );
        let hash_matched = evaluate_release_match(
            &fp,
            "Blade.Runner.2049.srt",
            None,
            None,
            None,
            Some("h"),
        );
        let filename_matched = evaluate_release_match(
            &fp,
            "Blade.Runner.2049.srt",
            None,
            None,
            None,
            Some("n"),
        );
        let retail_matched = evaluate_release_match(
            &fp,
            "Blade.Runner.2049.Retail.srt",
            None,
            None,
            None,
            None,
        );

        assert!(synced_imax_4k.is_synced);
        assert!(hash_matched.is_synced);
        assert!(filename_matched.is_synced);
        assert!(retail_matched.is_synced);
        assert!(!mismatched_theatrical_1080.is_synced);
        assert!(
            synced_imax_4k.bonus > mismatched_theatrical_1080.bonus + 350,
            "Expected synced IMAX 4K ({}) >> theatrical 1080p ({})",
            synced_imax_4k.bonus,
            mismatched_theatrical_1080.bonus
        );

        // Edition tokens: extended / directors / unrated / remastered / proper / repack
        let fp_ext = ReleaseFingerprint::from_hint(Some(
            "The.Lord.of.the.Rings.Extended.1080p.BluRay.PROPER.REPACK-DON.mkv",
        ));
        let ext_match = evaluate_release_match(
            &fp_ext,
            "LOTR.Extended.1080p.BluRay.REPACK.srt",
            None,
            None,
            None,
            None,
        );
        let unrated_mismatch = evaluate_release_match(
            &fp_ext,
            "LOTR.Unrated.1080p.BluRay.srt",
            None,
            None,
            None,
            None,
        );
        assert!(ext_match.bonus > unrated_mismatch.bonus + 200);
    }

    #[test]
    fn wyzie_json_parses_sources_hi_and_fallbacks() {
        let fp = ReleaseFingerprint::from_hint(Some(
            "Dune.Part.Two.2024.2160p.MA.WEB-DL.DDP5.1.Atmos-FLUX.mkv",
        ));
        let json = r#"[
            {
                "id": 101,
                "url": "https://sub.wyzie.ru/file/101.srt",
                "display": "English",
                "language": "en",
                "release": "Dune.Part.Two.2024.2160p.WEB-DL-FLUX",
                "fileName": "dune2.srt",
                "isHearingImpaired": false,
                "source": "subdl",
                "format": "srt",
                "encoding": "UTF-8",
                "fps": 23.976
            },
            {
                "id": "abc-2",
                "url": "https://sub.wyzie.ru/file/202.srt",
                "display": "Indonesian",
                "language": "id",
                "fileName": "Dune.2.Synced.SDH.srt",
                "isHearingImpaired": true,
                "source": "subsource"
            },
            {
                "id": "303",
                "url": "https://sub.wyzie.ru/file/303.srt",
                "display": "English",
                "source": "podnapisi"
            }
        ]"#;

        let subs = parse_wyzie_json(json, &fp).expect("valid wyzie json");
        assert_eq!(subs.len(), 3);

        assert_eq!(subs[0].id, "wyzie_subdl_101");
        assert_eq!(subs[0].provider, "wyzie-subdl");
        assert_eq!(subs[0].lang_code, "en");
        assert!(subs[0].is_synced);
        assert!(!subs[0].hearing_impaired);
        assert_eq!(subs[0].fps_milli, Some(23976));
        assert_eq!(
            subs[0].release_name.as_deref(),
            Some("Dune.Part.Two.2024.2160p.WEB-DL-FLUX")
        );

        assert_eq!(subs[1].id, "wyzie_subsource_abc-2");
        assert_eq!(subs[1].provider, "wyzie-subsource");
        assert_eq!(subs[1].lang_code, "id");
        assert!(subs[1].is_synced);
        assert!(subs[1].hearing_impaired);
        assert_eq!(subs[1].release_name.as_deref(), Some("Dune.2.Synced.SDH"));

        assert_eq!(subs[2].provider, "wyzie-podnapisi");
        assert_eq!(subs[2].release_name.as_deref(), Some("Podnapisi"));

        assert!(parse_wyzie_json("<html>502 Bad Gateway</html>", &fp).is_err());
    }

    #[test]
    fn rank_and_filter_keeps_top_five_per_language_and_dedups_urls() {
        let mut cands = Vec::new();
        for i in 0..7 {
            cands.push(ExternalSubtitle {
                id: format!("en_{i}"),
                provider: "wyzie-subdl".into(),
                lang_code: "en".into(),
                display_name: "English".into(),
                url: format!("https://example.com/en/{i}.srt"),
                score: 500 + i * 10,
                release_name: format_release_name(
                    &[Some("Very.Long.Release.Name.2024.2160p.WEB-DL.DDP5.1.Atmos.H265-FLUX.srt")],
                    "SubDL",
                ),
                is_synced: i >= 5,
                ..Default::default()
            });
        }
        // Duplicate URL with lower score should be dropped in favor of higher score
        cands.push(ExternalSubtitle {
            id: "en_dup_low".into(),
            provider: "opensubtitles-v3".into(),
            lang_code: "en".into(),
            display_name: "English".into(),
            url: "https://example.com/en/6.srt".into(),
            score: 400,
            ..Default::default()
        });
        cands.push(ExternalSubtitle {
            id: "es_1".into(),
            provider: "wyzie-opensubtitles".into(),
            lang_code: "es".into(),
            display_name: "Spanish".into(),
            url: "https://example.com/es/1.srt".into(),
            score: 620,
            ..Default::default()
        });
        cands.push(ExternalSubtitle {
            id: "fr_1".into(),
            provider: "gestdown".into(),
            lang_code: "fr".into(),
            display_name: "French".into(),
            url: "https://example.com/fr/1.srt".into(),
            score: 700,
            ..Default::default()
        });

        let ranked = rank_and_filter_subtitles(cands);
        // 5 English + 1 French + 1 Spanish = 7
        assert_eq!(ranked.len(), 7);
        // en first, then alphabetical by display_name ("French" before "Spanish")
        assert_eq!(ranked[0].lang_code, "en");
        assert_eq!(ranked[0].score, 560);
        assert_eq!(ranked[4].lang_code, "en");
        assert_eq!(ranked[4].score, 520);
        assert_eq!(ranked[5].display_name, "French");
        assert_eq!(ranked[6].display_name, "Spanish");
        assert!(ranked[0].release_name.as_deref().unwrap().len() <= 48);
        assert_eq!(
            format_release_name(&[Some("Película_test_íab")], "SubDL").as_deref(),
            Some("Película_test_íab")
        );
        assert_eq!(
            format_release_name(&[Some("Película_í.SRT")], "SubDL").as_deref(),
            Some("Película_í")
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
        let mut seen_urls = std::collections::HashSet::new();
        let mut per_lang: HashMap<String, usize> = HashMap::new();
        for s in &subs {
            assert!(
                seen_urls.insert((s.lang_code.clone(), s.url.clone())),
                "Duplicate (lang_code, url): {} {}",
                s.lang_code,
                s.url
            );
            *per_lang.entry(s.lang_code.clone()).or_default() += 1;
            assert!(!s.display_name.contains("opensubtitles"));
            assert!(!s.display_name.contains("gestdown"));
            assert!(!s.display_name.contains("wyzie"));
        }
        assert!(per_lang.values().all(|&count| count <= MAX_CANDIDATES_PER_LANG));
    }

    #[test]
    fn parse_subtitle_cues_supports_srt_vtt_and_ass() {
        let srt = "\u{feff}2\r\n00:00:05,500 --> 00:00:08,000\r\n<i>Second</i>\r\n\r\n1\r\n00:00:01,000 --> 00:00:03,250\r\nFirst\\NLine\r\n";
        let srt_cues = parse_subtitle_cues(srt);
        assert_eq!(srt_cues.len(), 2);
        assert_eq!(srt_cues[0].start_secs, 1.0);
        assert_eq!(srt_cues[0].text, "First\nLine");
        assert_eq!(srt_cues[1].start_secs, 5.5);
        assert_eq!(srt_cues[1].text, "Second");

        let vtt = "WEBVTT\n\nNOTE ignore me\n\n00:12.500 --> 00:15.000 align:start\n<c.yellow>Hello</c> world\n";
        let vtt_cues = parse_subtitle_cues(vtt);
        assert_eq!(vtt_cues.len(), 1);
        assert_eq!(vtt_cues[0].start_secs, 12.5);
        assert_eq!(vtt_cues[0].end_secs, 15.0);
        assert_eq!(vtt_cues[0].text, "Hello world");

        let ass = "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:01:02.50,0:01:05.00,Default,,0,0,0,,{\\i1}Comma, here!{\\i0}\\NNext\n";
        let ass_cues = parse_subtitle_cues(ass);
        assert_eq!(ass_cues.len(), 1);
        assert_eq!(ass_cues[0].start_secs, 62.5);
        assert_eq!(ass_cues[0].end_secs, 65.0);
        assert_eq!(ass_cues[0].text, "Comma, here!\nNext");
    }
}