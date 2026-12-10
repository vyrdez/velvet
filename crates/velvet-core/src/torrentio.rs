use anyhow::{Context, Result};
use reqwest::Client;
use serde::Deserialize;

use crate::models::StreamSource;

const TORRENTIO_BASE: &str = "https://torrentio.strem.fun/sort=seeders|qualityfilter=scr,cam,3d";

#[derive(Clone)]
pub struct TorrentioClient {
    http: Client,
}

impl TorrentioClient {
    pub fn new() -> Result<Self> {
        let http = Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Velvet/0.1.0")
            .timeout(std::time::Duration::from_secs(15))
            .build()?;
        Ok(Self { http })
    }

    pub async fn resolve_streams(
        &self,
        media_type: &str,
        imdb_id: &str,
        season: Option<u32>,
        episode: Option<u32>,
    ) -> Result<Vec<StreamSource>> {
        let (stremio_type, stremio_id) = if media_type == "tv" {
            let s = season.unwrap_or(1);
            let e = episode.unwrap_or(1);
            ("series", format!("{imdb_id}:{s}:{e}"))
        } else {
            ("movie", imdb_id.to_string())
        };

        let url = format!("{TORRENTIO_BASE}/stream/{stremio_type}/{stremio_id}.json");
        let resp = self
            .http
            .get(&url)
            .send()
            .await
            .with_context(|| format!("Torrentio GET failed: {url}"))?;

        if !resp.status().is_success() {
            anyhow::bail!("Torrentio returned HTTP {}", resp.status());
        }

        let payload: TorrentioResponse = resp.json().await.context("Invalid Torrentio JSON")?;
        let parsed: Vec<StreamSource> = payload
            .streams
            .into_iter()
            .filter_map(parse_stream)
            .collect();

        // Two-pass per-tier balanced retention (MAX_TOTAL = 40) so 1440p and 720p are never starved
        const MAX_TOTAL: usize = 40;
        let cmp_desc = |a: &StreamSource, b: &StreamSource| {
            b.score
                .cmp(&a.score)
                .then_with(|| b.seeders.cmp(&a.seeders))
        };

        let mut tier_4k = Vec::new();
        let mut tier_1440p = Vec::new();
        let mut tier_1080p = Vec::new();
        let mut tier_720p = Vec::new();
        let mut tier_other = Vec::new();

        for src in parsed {
            match src.quality.as_str() {
                "4K" => tier_4k.push(src),
                "1440p" => tier_1440p.push(src),
                "1080p" => tier_1080p.push(src),
                "720p" => tier_720p.push(src),
                _ => tier_other.push(src),
            }
        }

        tier_4k.sort_by(cmp_desc);
        tier_1440p.sort_by(cmp_desc);
        tier_1080p.sort_by(cmp_desc);
        tier_720p.sort_by(cmp_desc);
        tier_other.sort_by(cmp_desc);

        // Pass 1: guaranteed per-tier quotas (12x 4K, 6x 1440p, 12x 1080p, 8x 720p)
        let mut retained = Vec::with_capacity(MAX_TOTAL);
        let mut overflow = Vec::new();
        for (mut bucket, quota) in [
            (tier_4k, 12usize),
            (tier_1440p, 6usize),
            (tier_1080p, 12usize),
            (tier_720p, 8usize),
            (tier_other, 0usize),
        ] {
            let take_n = quota.min(bucket.len());
            retained.extend(bucket.drain(..take_n));
            overflow.extend(bucket);
        }

        // Pass 2: fill remaining slots up to MAX_TOTAL from highest-scored leftovers
        if retained.len() < MAX_TOTAL {
            overflow.sort_by(cmp_desc);
            retained.extend(overflow.into_iter().take(MAX_TOTAL - retained.len()));
        }

        retained.sort_by(cmp_desc);
        Ok(retained)
    }
}

#[derive(Deserialize)]
struct TorrentioResponse {
    #[serde(default)]
    streams: Vec<TorrentioRawStream>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TorrentioRawStream {
    name: Option<String>,
    title: Option<String>,
    info_hash: Option<String>,
    file_idx: Option<usize>,
    #[serde(default)]
    sources: Vec<String>,
    behavior_hints: Option<BehaviorHints>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BehaviorHints {
    filename: Option<String>,
}

fn parse_stream(raw: TorrentioRawStream) -> Option<StreamSource> {
    let info_hash = raw.info_hash?.trim().to_lowercase();
    if info_hash.len() != 40 {
        return None;
    }

    let name = raw.name.unwrap_or_default();
    let title = raw.title.unwrap_or_default();
    let combined = format!("{name}\n{title}");
    let upper = combined.to_uppercase();
    let filename_upper = raw
        .behavior_hints
        .as_ref()
        .and_then(|b| b.filename.as_deref())
        .or_else(|| title.lines().next())
        .unwrap_or("")
        .to_uppercase();

    // Prefer explicit resolution in filename over Torrentio pack name
    let detect_quality = |s: &str| -> Option<&'static str> {
        if s.contains("2160P") || s.contains("4K") || s.contains("UHD") {
            Some("4K")
        } else if s.contains("1440P") || s.contains("QHD") || has_token(s, "2K") {
            Some("1440p")
        } else if s.contains("1080P") {
            Some("1080p")
        } else if s.contains("720P") {
            Some("720p")
        } else {
            None
        }
    };
    let quality = detect_quality(&filename_upper)
        .or_else(|| detect_quality(&upper))
        .unwrap_or("SD")
        .to_string();

    let has_dv = upper.contains("DOLBY VISION")
        || upper.contains("DOVI")
        || has_token(&upper, "DV");
    let has_hdr10p = upper.contains("HDR10+");
    let has_hdr = upper.contains("HDR10")
        || (!upper.contains("HDRIP") && !upper.contains("HD-RIP") && has_token(&upper, "HDR"));
    let hdr = match (has_dv, has_hdr10p, has_hdr) {
        (true, _, true) => Some("DV + HDR".to_string()),
        (true, _, false) => Some("Dolby Vision".to_string()),
        (false, true, _) => Some("HDR10+".to_string()),
        (false, false, true) => Some("HDR".to_string()),
        _ => None,
    };

    let codec = if upper.contains("AV1") {
        Some("AV1".to_string())
    } else if upper.contains("HEVC") || upper.contains("X265") || upper.contains("H265") || upper.contains("H.265") {
        Some("HEVC".to_string())
    } else if upper.contains("X264") || upper.contains("H264") || upper.contains("H.264") || upper.contains("AVC") {
        Some("H.264".to_string())
    } else {
        None
    };

    let audio = if upper.contains("ATMOS") {
        Some("Atmos".to_string())
    } else if upper.contains("TRUEHD") {
        Some("TrueHD".to_string())
    } else if upper.contains("DTS") {
        Some("DTS".to_string())
    } else if upper.contains("DDP") || upper.contains("DD+") || upper.contains("EAC3") {
        Some("DDP 5.1".to_string())
    } else if upper.contains("AAC") {
        Some("AAC".to_string())
    } else {
        None
    };

    let seeders = parse_seeders(&title);
    let (size_label, size_bytes) = parse_size(&title);
    let provider = parse_provider(&title).unwrap_or_else(|| "Torrentio".to_string());

    let filename = raw
        .behavior_hints
        .and_then(|b| b.filename)
        .or_else(|| title.lines().next().map(|l| l.trim().to_string()));

    let is_mp4 = filename
        .as_deref()
        .map(|f| f.to_lowercase().ends_with(".mp4"))
        .unwrap_or(false);
    let is_browser_friendly = is_mp4 && hdr.is_none() && codec.as_deref() != Some("HEVC");

    // Score tuned for native mpv 4K HDR playback with fast P2P startup & low buffering
    let quality_pts: i64 = match quality.as_str() {
        "4K" => 400,
        "1440p" => 350,
        "1080p" => 300,
        "720p" => 150,
        _ => 50,
    };
    let hdr_pts: i64 = if hdr.is_some() { 40 } else { 0 };
    let seeder_pts: i64 = ((seeders as f64).ln_1p() * 75.0) as i64;
    let codec_pts: i64 = if quality == "4K"
        && matches!(codec.as_deref(), Some("HEVC") | Some("AV1"))
    {
        15
    } else {
        0
    };
    let remux_penalty: i64 = if upper.contains("REMUX") { -40 } else { 0 };
    let size_pts: i64 = match size_bytes {
        Some(b) if b > 38 * 1024 * 1024 * 1024 => -110, // Huge 40GB+ remuxes stall P2P startup
        Some(b) if b > 22 * 1024 * 1024 * 1024 => -45,
        Some(b) if quality == "4K" && b >= 3 * 1024 * 1024 * 1024 && b <= 20 * 1024 * 1024 * 1024 => 30,
        _ => 0,
    };
    let zero_seeder_penalty = if seeders == 0 { -500 } else { 0 };
    let score = quality_pts + hdr_pts + seeder_pts + codec_pts + remux_penalty + size_pts + zero_seeder_penalty;

    let trackers = raw
        .sources
        .into_iter()
        .filter_map(|s| s.strip_prefix("tracker:").map(String::from))
        .collect();

    let display_title = filename
        .clone()
        .unwrap_or_else(|| format!("{quality} · {provider}"));

    Some(StreamSource {
        id: format!("{}:{}", info_hash, raw.file_idx.unwrap_or(0)),
        info_hash,
        file_idx: raw.file_idx,
        title: display_title,
        provider,
        quality,
        hdr,
        codec,
        audio,
        size_label,
        size_bytes,
        seeders,
        filename,
        score,
        is_browser_friendly,
        trackers,
    })
}

fn has_token(haystack: &str, needle: &str) -> bool {
    haystack
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| tok == needle)
}

fn parse_seeders(title: &str) -> u32 {
    // Torrentio encodes seeders after 👤 emoji, e.g. "👤 245 💾 4.21 GB"
    if let Some(pos) = title.find('👤') {
        let rest = title[pos + '👤'.len_utf8()..].trim_start();
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<u32>() {
            return n;
        }
    }
    0
}

fn parse_size(title: &str) -> (Option<String>, Option<u64>) {
    if let Some(pos) = title.find('💾') {
        let rest = title[pos + '💾'.len_utf8()..].trim_start();
        let mut parts = rest.split_whitespace();
        if let (Some(num_s), Some(unit_s)) = (parts.next(), parts.next()) {
            if let Ok(val) = num_s.parse::<f64>() {
                let unit = unit_s.to_uppercase();
                let mult = if unit.starts_with("GB") {
                    1024.0 * 1024.0 * 1024.0
                } else if unit.starts_with("MB") {
                    1024.0 * 1024.0
                } else if unit.starts_with("TB") {
                    1024.0 * 1024.0 * 1024.0 * 1024.0
                } else {
                    1.0
                };
                return (Some(format!("{num_s} {unit_s}")), Some((val * mult) as u64));
            }
        }
    }
    (None, None)
}

fn parse_provider(title: &str) -> Option<String> {
    if let Some(pos) = title.find('⚙') {
        let rest = title[pos + '⚙'.len_utf8()..]
            .trim_start_matches(|c: char| c == '\u{fe0f}' || c.is_whitespace());
        let name = rest.lines().next().unwrap_or("").trim();
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    None
}