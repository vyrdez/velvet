use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::{Client, StatusCode};
use rusty_chromaprint::{Configuration, Fingerprinter, match_fingerprints};
use serde::{Deserialize, Serialize};

pub const THEINTRODB_BASE_URL: &str = "https://api.theintrodb.org/v4/media";
pub const MAX_INTRO_SCAN_SECS: f64 = 600.0;
pub const FALLBACK_SKIP_SECS: u64 = 10;
pub const FALLBACK_SKIP_MS: u64 = FALLBACK_SKIP_SECS * 1000;

const MIN_SAMPLE_RATE: u32 = 1000;
const MIN_FINGERPRINT_MATCH_SECS: f64 = 4.0;
const FINGERPRINT_MERGE_GAP_SECS: f64 = 1.0;
pub const MIN_INTRO_DURATION_MS: u64 = 20_000;
pub const MAX_INTRO_DURATION_MS: u64 = 115_000;
pub const MAX_INTRO_START_MS: u64 = 420_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SegmentKind {
    Intro,
    Recap,
    Credits,
    Preview,
}

impl SegmentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Intro => "intro",
            Self::Recap => "recap",
            Self::Credits => "credits",
            Self::Preview => "preview",
        }
    }

    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "intro" => Some(Self::Intro),
            "recap" => Some(Self::Recap),
            "credits" => Some(Self::Credits),
            "preview" => Some(Self::Preview),
            _ => None,
        }
    }

    pub fn skip_label(self) -> &'static str {
        match self {
            Self::Intro => "Skip Intro",
            Self::Recap => "Skip Recap",
            Self::Credits => "Skip Credits",
            Self::Preview => "Skip Preview",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentSource {
    TheIntroDb,
    Chapters,
    Fingerprint,
    Manual,
}

impl SegmentSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TheIntroDb => "theintrodb",
            Self::Chapters => "chapters",
            Self::Fingerprint => "fingerprint",
            Self::Manual => "manual",
        }
    }

    pub fn from_db_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "theintrodb" => Self::TheIntroDb,
            "chapters" => Self::Chapters,
            "fingerprint" => Self::Fingerprint,
            _ => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSegment {
    pub kind: SegmentKind,
    pub start_ms: u64,
    pub end_ms: u64,
    pub source: SegmentSource,
}

impl MediaSegment {
    /// True when a segment (typically `Credits` from TheIntroDB) runs until media EOF
    /// and its exact end timestamp was not yet known when parsed.
    pub fn is_open_ended(&self) -> bool {
        self.end_ms == 0 && self.start_ms > 0
    }

    pub fn effective_end_ms(&self, duration_ms: Option<u64>) -> Option<u64> {
        if self.end_ms > self.start_ms {
            Some(self.end_ms)
        } else if self.is_open_ended() {
            duration_ms.filter(|&d| d > self.start_ms)
        } else {
            None
        }
    }

    pub fn is_active_at(&self, position_ms: u64, duration_ms: Option<u64>) -> bool {
        if position_ms < self.start_ms {
            return false;
        }
        match self.effective_end_ms(duration_ms) {
            Some(end) => position_ms < end,
            None => self.is_open_ended() && self.kind == SegmentKind::Credits,
        }
    }

    pub fn skip_target_ms(&self, duration_ms: Option<u64>) -> Option<u64> {
        self.effective_end_ms(duration_ms)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TheIntroDbQuery {
    pub tmdb_id: Option<u64>,
    pub imdb_id: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub duration_ms: Option<u64>,
}

impl TheIntroDbQuery {
    pub fn episode(tmdb_id: u64, season: u32, episode: u32) -> Self {
        Self {
            tmdb_id: Some(tmdb_id),
            imdb_id: None,
            season: Some(season),
            episode: Some(episode),
            duration_ms: None,
        }
    }

    pub fn movie(tmdb_id: u64) -> Self {
        Self {
            tmdb_id: Some(tmdb_id),
            ..Default::default()
        }
    }

    pub fn with_imdb_id(mut self, imdb_id: impl Into<String>) -> Self {
        let trimmed = imdb_id.into().trim().to_string();
        if !trimmed.is_empty() {
            self.imdb_id = Some(trimmed);
        }
        self
    }

    pub fn with_duration_ms(mut self, duration_ms: u64) -> Self {
        if duration_ms > 0 {
            self.duration_ms = Some(duration_ms);
        }
        self
    }
}

pub fn build_theintrodb_url(query: &TheIntroDbQuery) -> Option<String> {
    build_theintrodb_url_with_base(THEINTRODB_BASE_URL, query)
}

fn build_theintrodb_url_with_base(base_url: &str, query: &TheIntroDbQuery) -> Option<String> {
    let mut params = Vec::with_capacity(3);
    if let Some(tmdb_id) = query.tmdb_id.filter(|&id| id > 0) {
        params.push(format!("tmdb_id={tmdb_id}"));
    } else {
        let imdb = query
            .imdb_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())?;
        params.push(format!("imdb_id={}", urlencoding::encode(imdb)));
    }

    if let (Some(season), Some(episode)) = (query.season, query.episode) {
        params.push(format!("season={season}"));
        params.push(format!("episode={episode}"));
    }

    Some(format!("{base_url}?{}", params.join("&")))
}

#[derive(Debug, Deserialize)]
struct RawTheIntroDbResponse {
    #[serde(default)]
    intro: Vec<RawTheIntroDbSegment>,
    #[serde(default)]
    recap: Vec<RawTheIntroDbSegment>,
    #[serde(default)]
    credits: Vec<RawTheIntroDbSegment>,
    #[serde(default)]
    preview: Vec<RawTheIntroDbSegment>,
}

#[derive(Debug, Deserialize)]
struct RawTheIntroDbSegment {
    start_ms: Option<u64>,
    end_ms: Option<u64>,
}

/// Parses TheIntroDB v4 `/v4/media` JSON into normalized segments.
///
/// Discards zero-length markers (e.g. `0..0`) and preserves open-ended `credits`
/// (`end_ms: null`) using `duration_ms` when known or `end_ms = 0` otherwise.
pub fn parse_theintrodb_response(
    json_body: &str,
    duration_ms: Option<u64>,
) -> Result<Vec<MediaSegment>> {
    let raw: RawTheIntroDbResponse =
        serde_json::from_str(json_body).context("Failed to parse TheIntroDB v4 response JSON")?;

    let mut out = Vec::new();
    let groups = [
        (SegmentKind::Recap, raw.recap),
        (SegmentKind::Intro, raw.intro),
        (SegmentKind::Credits, raw.credits),
        (SegmentKind::Preview, raw.preview),
    ];

    for (kind, entries) in groups {
        for entry in entries {
            let start_ms = entry.start_ms.unwrap_or(0);
            let end_ms = match entry.end_ms {
                Some(end) if end > start_ms => end,
                Some(_) => continue,
                None => {
                    if let Some(dur) = duration_ms.filter(|&d| d > start_ms) {
                        dur
                    } else if kind == SegmentKind::Credits && start_ms > 0 {
                        0
                    } else {
                        continue;
                    }
                }
            };
            out.push(MediaSegment {
                kind,
                start_ms,
                end_ms,
                source: SegmentSource::TheIntroDb,
            });
        }
    }

    out.sort_by_key(|s| s.start_ms);
    Ok(out)
}

#[derive(Clone)]
pub struct IntroClient {
    http: Client,
}

impl IntroClient {
    pub fn new() -> Result<Self> {
        let http = Client::builder()
            .timeout(Duration::from_secs(5))
            .user_agent("Velvet/0.1 (https://github.com/vyrdez/velvet)")
            .build()
            .context("Failed to build TheIntroDB HTTP client")?;
        Ok(Self { http })
    }

    pub async fn fetch_theintrodb(&self, query: &TheIntroDbQuery) -> Result<Vec<MediaSegment>> {
        self.fetch_theintrodb_from_base(THEINTRODB_BASE_URL, query)
            .await
    }

    async fn fetch_theintrodb_from_base(
        &self,
        base_url: &str,
        query: &TheIntroDbQuery,
    ) -> Result<Vec<MediaSegment>> {
        let Some(url) = build_theintrodb_url_with_base(base_url, query) else {
            return Ok(Vec::new());
        };

        let resp = self
            .http
            .get(&url)
            .send()
            .await
            .with_context(|| format!("Failed to request TheIntroDB: {url}"))?;

        if resp.status() == StatusCode::NOT_FOUND {
            return Ok(Vec::new());
        }

        let resp = resp
            .error_for_status()
            .with_context(|| format!("TheIntroDB returned non-success status for {url}"))?;

        let body = resp
            .text()
            .await
            .context("Failed to read TheIntroDB response body")?;
        parse_theintrodb_response(&body, query.duration_ms)
    }
}

/// Layer 2: Detects intro, recap, credits, and preview segments from container chapters.
///
/// Chapter boundaries are bounded by the next chapter timestamp and/or `duration_secs`.
pub fn detect_segments_from_chapters(
    chapters: &[(String, f64)],
    duration_secs: f64,
) -> Vec<MediaSegment> {
    let valid_duration = if duration_secs.is_finite() && duration_secs > 0.0 {
        Some(duration_secs)
    } else {
        None
    };

    let mut sorted: Vec<(usize, &str, f64)> = chapters
        .iter()
        .enumerate()
        .filter(|(_, (_, t))| t.is_finite())
        .map(|(idx, (title, t))| (idx, title.as_str(), t.max(0.0)))
        .collect();

    sorted.sort_by(|a, b| a.2.total_cmp(&b.2).then_with(|| a.0.cmp(&b.0)));

    let mut out = Vec::new();
    for i in 0..sorted.len() {
        let (_, title, start_secs) = sorted[i];
        let Some(kind) = classify_chapter_title(title) else {
            continue;
        };
        if let Some(dur) = valid_duration
            && start_secs >= dur
        {
            continue;
        }

        let next_secs = sorted
            .iter()
            .skip(i + 1)
            .map(|item| item.2)
            .find(|&t| t > start_secs);

        let end_secs = match (next_secs, valid_duration) {
            (Some(next), Some(dur)) => Some(next.min(dur)),
            (Some(next), None) => Some(next),
            (None, Some(dur)) => Some(dur),
            (None, None) => None,
        };

        let start_ms = (start_secs * 1000.0).round() as u64;
        let end_ms = match end_secs {
            Some(end) if end > start_secs => {
                let ms = (end * 1000.0).round() as u64;
                if ms > start_ms { ms } else { continue }
            }
            None if kind == SegmentKind::Credits && start_ms > 0 => 0,
            _ => continue,
        };

        out.push(MediaSegment {
            kind,
            start_ms,
            end_ms,
            source: SegmentSource::Chapters,
        });
    }

    out
}

fn classify_chapter_title(title: &str) -> Option<SegmentKind> {
    let low = title.trim().to_ascii_lowercase();
    if low.is_empty() {
        return None;
    }
    let tokens: Vec<&str> = low
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return None;
    }

    if tokens
        .iter()
        .any(|&t| t == "recap" || t == "previously")
    {
        return Some(SegmentKind::Recap);
    }

    if tokens
        .iter()
        .any(|&t| t == "intro" || t == "opening" || is_short_tag(t, "op"))
    {
        return Some(SegmentKind::Intro);
    }

    if tokens.iter().any(|&t| {
        t == "credits" || t == "ending" || t == "outro" || is_short_tag(t, "ed")
    }) {
        return Some(SegmentKind::Credits);
    }

    if tokens.contains(&"preview") {
        return Some(SegmentKind::Preview);
    }

    None
}

fn is_short_tag(token: &str, prefix: &str) -> bool {
    if token == prefix {
        return true;
    }
    token
        .strip_prefix(prefix)
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
}

pub fn default_fingerprint_frame_secs() -> f64 {
    Configuration::preset_test2().item_duration_in_seconds() as f64
}

/// Layer 3: Computes a Chromaprint audio fingerprint from interleaved 16-bit PCM samples.
pub fn compute_pcm_fingerprint(
    samples: &[i16],
    sample_rate: u32,
    channels: u16,
) -> Result<Vec<u32>> {
    if channels == 0 {
        bail!("PCM audio must have at least 1 channel");
    }
    if sample_rate <= MIN_SAMPLE_RATE {
        bail!("PCM sample rate must be > {MIN_SAMPLE_RATE} Hz (got {sample_rate})");
    }
    if !samples.len().is_multiple_of(channels as usize) {
        bail!(
            "PCM sample length {} is not divisible by {} channels",
            samples.len(),
            channels
        );
    }
    if samples.is_empty() {
        return Ok(Vec::new());
    }

    let config = Configuration::preset_test2();
    let mut fingerprinter = Fingerprinter::new(&config);
    fingerprinter
        .start(sample_rate, u32::from(channels))
        .map_err(|e| anyhow::anyhow!("Chromaprint initialization failed: {e:?}"))?;
    fingerprinter.consume(samples);
    fingerprinter.finish();
    Ok(fingerprinter.fingerprint().to_vec())
}

/// Layer 3: Finds the matching intro window `(start_ms, end_ms)` in `fp_a` against `fp_b`,
/// scanning at most the first `MAX_INTRO_SCAN_SECS` (10 minutes) of both episodes.
pub fn find_matching_intro_window(
    fp_a: &[u32],
    fp_b: &[u32],
    frame_secs: f64,
) -> Option<(u64, u64)> {
    if fp_a.is_empty() || fp_b.is_empty() || !frame_secs.is_finite() || frame_secs <= 0.0 {
        return None;
    }

    let max_frames = (MAX_INTRO_SCAN_SECS / frame_secs).ceil() as usize;
    let slice_a = &fp_a[..fp_a.len().min(max_frames)];
    let slice_b = &fp_b[..fp_b.len().min(max_frames)];
    if slice_a.len() < 8 || slice_b.len() < 8 {
        return None;
    }

    let config = Configuration::preset_test2();
    let segments = match_fingerprints(slice_a, slice_b, &config).ok()?;
    if segments.is_empty() {
        return None;
    }

    let max_gap_frames = (FINGERPRINT_MERGE_GAP_SECS / frame_secs).round() as usize;
    let mut merged: Vec<(usize, usize, usize, f64)> = Vec::new();
    for seg in segments {
        if let Some(last) = merged.last_mut() {
            let gap_a = seg.offset1.saturating_sub(last.0 + last.2);
            let gap_b = seg.offset2.saturating_sub(last.1 + last.2);
            let drift = gap_a.abs_diff(gap_b);
            if seg.offset1 >= last.0 + last.2
                && seg.offset2 >= last.1 + last.2
                && gap_a <= max_gap_frames
                && gap_b <= max_gap_frames
                && drift <= 2
            {
                let new_end1 = seg.offset1 + seg.items_count;
                let new_len = new_end1 - last.0;
                last.3 = ((last.3 * last.2 as f64) + (seg.score * seg.items_count as f64))
                    / new_len as f64;
                last.2 = new_len;
                continue;
            }
        }
        merged.push((seg.offset1, seg.offset2, seg.items_count, seg.score));
    }

    let min_frames = (MIN_FINGERPRINT_MATCH_SECS / frame_secs).ceil().max(4.0) as usize;
    let best = merged
        .into_iter()
        .filter(|&(_, _, count, _)| count >= min_frames)
        .max_by(|a, b| {
            a.2.cmp(&b.2)
                .then_with(|| b.3.total_cmp(&a.3))
        })?;

    let start_ms = (best.0 as f64 * frame_secs * 1000.0).round() as u64;
    let end_ms = ((best.0 + best.2) as f64 * frame_secs * 1000.0).round() as u64;
    (end_ms > start_ms).then_some((start_ms, end_ms))
}

/// Encodes a Chromaprint `Vec<u32>` into little-endian bytes for SQLite `BLOB` storage.
pub fn encode_fingerprint_blob(fp: &[u32]) -> Vec<u8> {
    let mut blob = Vec::with_capacity(std::mem::size_of_val(fp));
    for &word in fp {
        blob.extend_from_slice(&word.to_le_bytes());
    }
    blob
}

/// Decodes little-endian SQLite `BLOB` bytes back into a Chromaprint `Vec<u32>`.
pub fn decode_fingerprint_blob(blob: &[u8]) -> Result<Vec<u32>> {
    let (chunks, remainder) = blob.as_chunks::<4>();
    if !remainder.is_empty() {
        bail!(
            "Corrupt fingerprint blob length {} (expected multiple of 4)",
            blob.len()
        );
    }
    Ok(chunks.iter().copied().map(u32::from_le_bytes).collect())
}

/// Fallback `+10s` skip target in milliseconds when all detection layers miss.
pub fn fallback_skip_target_ms(position_ms: u64, duration_ms: Option<u64>) -> u64 {
    let target = position_ms.saturating_add(FALLBACK_SKIP_MS);
    match duration_ms.filter(|&d| d > 0) {
        Some(dur) => target.min(dur),
        None => target,
    }
}

/// Fallback `+10s` skip target in seconds when all detection layers miss.
pub fn fallback_skip_target_secs(position_secs: f64, duration_secs: Option<f64>) -> f64 {
    let pos = if position_secs.is_finite() {
        position_secs.max(0.0)
    } else {
        0.0
    };
    let target = pos + FALLBACK_SKIP_SECS as f64;
    match duration_secs.filter(|d| d.is_finite() && *d > 0.0) {
        Some(dur) => target.min(dur),
        None => target,
    }
}

/// Combines ADR-07 layers in priority order:
/// Layer 1 (TheIntroDB) -> Layer 2 (Chapters) -> Layer 3 (Audio Fingerprint `Intro`).
///
/// Higher-priority layers take precedence per `SegmentKind`; lower layers fill missing kinds.
pub fn merge_layered_segments(
    theintrodb: Vec<MediaSegment>,
    chapters: Vec<MediaSegment>,
    fingerprint_window: Option<(u64, u64)>,
) -> Vec<MediaSegment> {
    let mut out = Vec::new();
    let mut covered_kinds = std::collections::HashSet::new();

    for seg in theintrodb {
        covered_kinds.insert(seg.kind);
        out.push(seg);
    }

    let mut chapter_kinds = std::collections::HashSet::new();
    for mut seg in chapters {
        if !covered_kinds.contains(&seg.kind) {
            if seg.kind == SegmentKind::Intro {
                if seg.start_ms > MAX_INTRO_START_MS || seg.end_ms <= seg.start_ms {
                    continue;
                }
                let dur = seg.end_ms - seg.start_ms;
                if dur < MIN_INTRO_DURATION_MS {
                    continue;
                }
                if dur > MAX_INTRO_DURATION_MS {
                    seg.end_ms = seg.start_ms + MAX_INTRO_DURATION_MS;
                }
            }
            chapter_kinds.insert(seg.kind);
            out.push(seg);
        }
    }
    covered_kinds.extend(chapter_kinds);

    if !covered_kinds.contains(&SegmentKind::Intro)
        && let Some((start_ms, end_ms)) = fingerprint_window
        && end_ms > start_ms
        && start_ms <= MAX_INTRO_START_MS
        && end_ms <= (MAX_INTRO_SCAN_SECS * 1000.0) as u64
        && (MIN_INTRO_DURATION_MS..=MAX_INTRO_DURATION_MS).contains(&(end_ms - start_ms))
    {
        out.push(MediaSegment {
            kind: SegmentKind::Intro,
            start_ms,
            end_ms,
            source: SegmentSource::Fingerprint,
        });
    }

    out.sort_by_key(|s| s.start_ms);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn parses_theintrodb_v4_mocked_json_with_nulls_and_zero_recaps() {
        let json = r#"{
            "tvdb_id": 348545,
            "type": "tv",
            "season": 1,
            "episode": 1,
            "intro": [
                { "start_ms": null, "end_ms": 59055 },
                { "start_ms": 1270167, "end_ms": 1360014 }
            ],
            "recap": [
                { "start_ms": 0, "end_ms": 0 },
                { "start_ms": 1000, "end_ms": 22000 }
            ],
            "credits": [
                { "start_ms": 1361548, "end_ms": null }
            ],
            "preview": [
                { "start_ms": 1410000, "end_ms": 1435000 }
            ]
        }"#;

        let segs = parse_theintrodb_response(json, None).expect("parse mocked json");
        assert_eq!(segs.len(), 5);
        assert_eq!(
            segs[0],
            MediaSegment {
                kind: SegmentKind::Intro,
                start_ms: 0,
                end_ms: 59_055,
                source: SegmentSource::TheIntroDb,
            }
        );
        assert_eq!(
            segs[1],
            MediaSegment {
                kind: SegmentKind::Recap,
                start_ms: 1_000,
                end_ms: 22_000,
                source: SegmentSource::TheIntroDb,
            }
        );
        assert_eq!(
            segs[2],
            MediaSegment {
                kind: SegmentKind::Intro,
                start_ms: 1_270_167,
                end_ms: 1_360_014,
                source: SegmentSource::TheIntroDb,
            }
        );
        assert_eq!(
            segs[3],
            MediaSegment {
                kind: SegmentKind::Credits,
                start_ms: 1_361_548,
                end_ms: 0,
                source: SegmentSource::TheIntroDb,
            }
        );
        assert!(segs[3].is_open_ended());
        assert!(segs[3].is_active_at(1_380_000, None));
        assert_eq!(segs[4].kind, SegmentKind::Preview);

        // When total duration is known, open-ended credits resolve to duration_ms.
        let with_dur = parse_theintrodb_response(json, Some(1_440_000)).unwrap();
        let credits = with_dur
            .iter()
            .find(|s| s.kind == SegmentKind::Credits)
            .unwrap();
        assert_eq!(credits.end_ms, 1_440_000);
        assert!(!credits.is_open_ended());
    }

    #[test]
    fn builds_theintrodb_urls_for_tmdb_and_imdb() {
        let q_tmdb = TheIntroDbQuery::episode(1396, 1, 1);
        assert_eq!(
            build_theintrodb_url(&q_tmdb).as_deref(),
            Some("https://api.theintrodb.org/v4/media?tmdb_id=1396&season=1&episode=1")
        );

        let q_imdb = TheIntroDbQuery {
            tmdb_id: None,
            imdb_id: Some("tt0903747".to_string()),
            season: Some(1),
            episode: Some(1),
            duration_ms: None,
        };
        assert_eq!(
            build_theintrodb_url(&q_imdb).as_deref(),
            Some("https://api.theintrodb.org/v4/media?imdb_id=tt0903747&season=1&episode=1")
        );

        assert_eq!(build_theintrodb_url(&TheIntroDbQuery::default()), None);
    }

    #[test]
    fn detects_segments_from_chapters_case_insensitively_without_false_positives() {
        let chapters = vec![
            ("Cold Open".to_string(), 0.0),
            ("Previously On...".to_string(), 12.5),
            ("opening theme".to_string(), 45.0),
            ("Part 1: Prologue".to_string(), 135.0),
            ("Extended Scene".to_string(), 800.0),
            ("End Credits".to_string(), 2400.0),
        ];

        let segs = detect_segments_from_chapters(&chapters, 2520.0);
        assert_eq!(segs.len(), 3);
        assert_eq!(segs[0].kind, SegmentKind::Recap);
        assert_eq!((segs[0].start_ms, segs[0].end_ms), (12_500, 45_000));
        assert_eq!(segs[1].kind, SegmentKind::Intro);
        assert_eq!((segs[1].start_ms, segs[1].end_ms), (45_000, 135_000));
        assert_eq!(segs[2].kind, SegmentKind::Credits);
        assert_eq!((segs[2].start_ms, segs[2].end_ms), (2_400_000, 2_520_000));

        let anime = vec![
            ("OP".to_string(), 90.0),
            ("Episode Body".to_string(), 179.0),
            ("ED".to_string(), 1320.0),
            ("Outro".to_string(), 1410.0),
        ];
        let anime_segs = detect_segments_from_chapters(&anime, 1440.0);
        assert_eq!(anime_segs.len(), 3);
        assert_eq!(anime_segs[0].kind, SegmentKind::Intro);
        assert_eq!((anime_segs[0].start_ms, anime_segs[0].end_ms), (90_000, 179_000));
        assert_eq!(anime_segs[1].kind, SegmentKind::Credits);
        assert_eq!(anime_segs[2].kind, SegmentKind::Credits);
        assert_eq!((anime_segs[2].start_ms, anime_segs[2].end_ms), (1_410_000, 1_440_000));
    }

    fn synth_chord_sequence(
        sample_rate: u32,
        step_secs: f64,
        chords: &[&[f64]],
    ) -> Vec<i16> {
        let samples_per_step = (sample_rate as f64 * step_secs).round() as usize;
        let mut out = Vec::with_capacity(chords.len() * samples_per_step);
        for (step_idx, freqs) in chords.iter().enumerate() {
            for i in 0..samples_per_step {
                let t = (step_idx * samples_per_step + i) as f64 / sample_rate as f64;
                let mut acc = 0.0;
                for &f in *freqs {
                    acc += (TAU * f * t).sin() + 0.35 * (TAU * (2.0 * f) * t).sin();
                }
                let amp = (acc / freqs.len() as f64) * 9000.0;
                out.push(amp.clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16);
            }
        }
        out
    }

    #[test]
    fn chromaprint_finds_matching_intro_window_across_two_episodes() {
        let sample_rate = 11_025_u32;
        let intro_chords: &[&[f64]] = &[
            &[261.63, 329.63, 392.00],
            &[293.66, 369.99, 440.00],
            &[349.23, 440.00, 523.25],
            &[392.00, 493.88, 587.33],
            &[440.00, 523.25, 659.25],
            &[329.63, 415.30, 493.88],
            &[246.94, 311.13, 392.00],
            &[261.63, 329.63, 523.25],
            &[311.13, 392.00, 466.16],
            &[349.23, 440.00, 554.37],
            &[392.00, 493.88, 622.25],
            &[523.25, 659.25, 783.99],
        ];
        let body_a: &[&[f64]] = &[
            &[130.81, 196.00],
            &[146.83, 220.00],
            &[164.81, 246.94],
            &[138.59, 207.65],
            &[155.56, 233.08],
            &[174.61, 261.63],
        ];
        let body_b: &[&[f64]] = &[
            &[698.46, 880.00],
            &[622.25, 830.61],
            &[554.37, 739.99],
            &[493.88, 698.46],
            &[587.33, 783.99],
            &[659.25, 932.33],
        ];

        // Episode A: 6s unique cold open + 12s shared intro + 6s unique body.
        let mut ep_a = synth_chord_sequence(sample_rate, 1.0, body_a);
        ep_a.extend(synth_chord_sequence(sample_rate, 1.0, intro_chords));
        ep_a.extend(synth_chord_sequence(sample_rate, 1.0, body_a));

        // Episode B: 10s unique cold open (longer) + 12s shared intro + 6s unique body.
        let mut ep_b = synth_chord_sequence(sample_rate, 1.0, body_b);
        ep_b.extend(synth_chord_sequence(sample_rate, 1.0, &body_b[..4]));
        ep_b.extend(synth_chord_sequence(sample_rate, 1.0, intro_chords));
        ep_b.extend(synth_chord_sequence(sample_rate, 1.0, body_b));

        let fp_a = compute_pcm_fingerprint(&ep_a, sample_rate, 1).expect("fp_a");
        let fp_b = compute_pcm_fingerprint(&ep_b, sample_rate, 1).expect("fp_b");
        assert!(!fp_a.is_empty());
        assert!(!fp_b.is_empty());

        let frame_secs = default_fingerprint_frame_secs();
        let (start_ms, end_ms) =
            find_matching_intro_window(&fp_a, &fp_b, frame_secs).expect("matched intro window");

        // Shared intro in ep_a starts at 6_000 ms and ends at 18_000 ms.
        assert!(
            (4_000..=8_000).contains(&start_ms),
            "expected start_ms near 6000, got {start_ms}"
        );
        assert!(
            (16_000..=20_000).contains(&end_ms),
            "expected end_ms near 18000, got {end_ms}"
        );

        let blob = encode_fingerprint_blob(&fp_a);
        assert_eq!(decode_fingerprint_blob(&blob).unwrap(), fp_a);

        // Fallback +10s bounds check
        assert_eq!(fallback_skip_target_ms(12_000, Some(60_000)), 22_000);
        assert_eq!(fallback_skip_target_ms(55_000, Some(60_000)), 60_000);
    }

    #[test]
    fn merge_layered_segments_respects_priority() {
        let tidb = vec![MediaSegment {
            kind: SegmentKind::Recap,
            start_ms: 0,
            end_ms: 20_000,
            source: SegmentSource::TheIntroDb,
        }];
        let chapters = vec![MediaSegment {
            kind: SegmentKind::Credits,
            start_ms: 1_200_000,
            end_ms: 1_290_000,
            source: SegmentSource::Chapters,
        }];
        let merged = merge_layered_segments(tidb, chapters, Some((30_000, 115_000)));
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].kind, SegmentKind::Recap);
        assert_eq!(merged[1].kind, SegmentKind::Intro);
        assert_eq!(merged[1].source, SegmentSource::Fingerprint);
        assert_eq!(merged[2].kind, SegmentKind::Credits);
    }

    #[tokio::test]
    #[ignore = "hits live api.theintrodb.org"]
    async fn live_theintrodb_v4_probe() {
        let client = IntroClient::new().expect("client");
        let segs = client
            .fetch_theintrodb(&TheIntroDbQuery::episode(1396, 1, 1))
            .await
            .expect("live TheIntroDB probe");
        assert!(
            segs.iter().any(|s| s.kind == SegmentKind::Intro),
            "expected Breaking Bad S1E1 intro from TheIntroDB v4, got {segs:?}"
        );
    }

    #[test]
    fn merge_layered_segments_enforces_sanity_bounds_and_priority() {
        // Too short (<20s) and too long (>115s) and late (>420s) fingerprint windows are rejected.
        assert!(merge_layered_segments(vec![], vec![], Some((0, 15_000))).is_empty());
        assert!(merge_layered_segments(vec![], vec![], Some((0, 130_000))).is_empty());
        assert!(merge_layered_segments(vec![], vec![], Some((450_000, 510_000))).is_empty());

        // Chapter intro >115s is clamped to 115s and beats fingerprint.
        let chapters = vec![MediaSegment {
            kind: SegmentKind::Intro,
            start_ms: 10_000,
            end_ms: 160_000,
            source: SegmentSource::Chapters,
        }];
        let merged = merge_layered_segments(vec![], chapters, Some((30_000, 115_000)));
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].source, SegmentSource::Chapters);
        assert_eq!(merged[0].end_ms, 125_000);

        // TheIntroDB beats Chapters and Fingerprint.
        let tidb = vec![MediaSegment {
            kind: SegmentKind::Intro,
            start_ms: 5_000,
            end_ms: 95_000,
            source: SegmentSource::TheIntroDb,
        }];
        let merged = merge_layered_segments(
            tidb,
            vec![MediaSegment {
                kind: SegmentKind::Intro,
                start_ms: 10_000,
                end_ms: 90_000,
                source: SegmentSource::Chapters,
            }],
            Some((30_000, 115_000)),
        );
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].source, SegmentSource::TheIntroDb);
    }
}
