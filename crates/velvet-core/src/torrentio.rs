use std::collections::{HashMap, HashSet};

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

    pub fn http_client(&self) -> &Client {
        &self.http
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

    let first_line = filename
        .as_deref()
        .or_else(|| title.lines().next())
        .unwrap_or("");
    let release_group = parse_release_group(first_line);
    let (dub_langs, is_multi_audio) = parse_dub_and_multi(&name, &title, filename.as_deref());

    let is_mp4 = filename
        .as_deref()
        .map(|f| f.to_lowercase().ends_with(".mp4"))
        .unwrap_or(false);
    let is_browser_friendly = is_mp4 && hdr.is_none() && codec.as_deref() != Some("HEVC");

    // Score tuned for native mpv playback: highest quality tier first, stacked enhancements
    // (DV/HDR, AV1/HEVC, 10-bit, Atmos/TrueHD/DTS/DDP, BluRay/WEB-DL), and healthy swarm.
    let quality_pts: i64 = match quality.as_str() {
        "4K" => 1000,
        "1440p" => 750,
        "1080p" => 500,
        "720p" => 250,
        _ => 50,
    };
    let enh_pts = compute_enhancement_bonus(
        hdr.as_deref(),
        codec.as_deref(),
        audio.as_deref(),
        &upper,
    );
    let seeder_pts: i64 = if seeders == 0 {
        -500
    } else if seeders < 8 {
        -180 + ((seeders as f64).ln_1p() * 52.0) as i64
    } else {
        ((seeders.min(500) as f64).ln_1p() * 58.0) as i64
    };
    let remux_penalty: i64 = if upper.contains("REMUX") { -35 } else { 0 };
    let size_pts: i64 = match size_bytes {
        Some(b) if b > 38 * 1024 * 1024 * 1024 => -90, // Huge 40GB+ remuxes stall P2P startup
        Some(b) if b > 26 * 1024 * 1024 * 1024 => -25,
        Some(b) if quality == "4K" && (1024 * 1024 * 1024..=20 * 1024 * 1024 * 1024).contains(&b) => 20,
        _ => 0,
    };
    let score = quality_pts + enh_pts + seeder_pts + remux_penalty + size_pts;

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
        direct_url: None,
        is_debrid_cached: false,
        debrid_provider: None,
        dub_langs,
        is_multi_audio,
        release_group,
        http_headers: Vec::new(),
        is_http_cdn: false,
        http_backend_name: None,
        http_backend_priority: None,
    })
}

fn compute_enhancement_bonus(
    hdr: Option<&str>,
    codec: Option<&str>,
    audio: Option<&str>,
    upper: &str,
) -> i64 {
    let hdr_pts = match hdr {
        Some("DV + HDR") => 85,
        Some("Dolby Vision") => 78,
        Some("HDR10+") => 72,
        Some("HDR") => 60,
        Some(_) => 50,
        None => 0,
    };
    let codec_pts = match codec {
        Some("AV1") => 45,
        Some("HEVC") => 40,
        _ => 0,
    };
    let audio_pts = match audio {
        Some("Atmos") => 40,
        Some("TrueHD") => 32,
        Some("DTS") => 22,
        Some("DDP 5.1") => 16,
        Some("AAC") => 4,
        _ => 0,
    };
    let ten_bit_pts = if upper.contains("10BIT") || upper.contains("10-BIT") || upper.contains("HI10P") {
        14
    } else {
        0
    };
    let master_pts = if upper.contains("BLURAY") || upper.contains("BLU-RAY") {
        18
    } else if upper.contains("WEB-DL") || upper.contains("WEBDL") {
        14
    } else if upper.contains("WEBRIP") {
        4
    } else if has_token(upper, "CAM")
        || has_token(upper, "TS")
        || has_token(upper, "HDTS")
        || upper.contains("HDCAM")
        || upper.contains("TELESYNC")
    {
        -300
    } else {
        0
    };
    hdr_pts + codec_pts + audio_pts + ten_bit_pts + master_pts
}

/// Scores release-level playback enhancements (Dolby Vision/HDR, HEVC/AV1, 10-bit,
/// Atmos/TrueHD/DTS/DDP, BluRay/WEB-DL) uniformly across all quality tiers.
pub fn enhancement_score(src: &StreamSource) -> i64 {
    let upper = src.title.to_uppercase();
    compute_enhancement_bonus(
        src.hdr.as_deref(),
        src.codec.as_deref(),
        src.audio.as_deref(),
        &upper,
    )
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
        if let (Some(num_s), Some(unit_s)) = (parts.next(), parts.next())
            && let Ok(val) = num_s.parse::<f64>()
        {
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

/// Normalizes audio/dub language names and ISO codes to uppercase 2-letter tags (`FR`, `ES`, `JP`, etc.).
/// Returns `None` for `"Original"` or unrecognized tokens.
pub fn normalize_audio_tag(raw: &str) -> Option<&'static str> {
    let cleaned = raw.trim().to_ascii_uppercase();
    if cleaned.is_empty() || cleaned == "ORIGINAL" || cleaned == "ORIG" {
        return None;
    }
    let base = cleaned
        .split(|c: char| c == '-' || c == '_' || c.is_whitespace())
        .next()
        .unwrap_or("");
    match base {
        "EN" | "ENG" | "ENGLISH" => Some("EN"),
        "FR" | "FRE" | "FRA" | "FRENCH" | "TRUEFRENCH" | "VFF" | "VFQ" | "VF2" => Some("FR"),
        "ES" | "ESP" | "SPA" | "SPANISH" | "CASTELLANO" | "LATINO" | "LAT" => Some("ES"),
        "DE" | "DEU" | "GER" | "GERMAN" => Some("DE"),
        "IT" | "ITA" | "ITALIAN" => Some("IT"),
        "PT" | "POR" | "PORTUGUESE" | "PTBR" | "BRA" => Some("PT"),
        "JP" | "JA" | "JPN" | "JAPANESE" => Some("JP"),
        "KO" | "KOR" | "KOREAN" => Some("KO"),
        "ZH" | "ZHO" | "CHI" | "CHINESE" | "MANDARIN" | "CANTONESE" | "CHS" | "CHT" => Some("ZH"),
        "RU" | "RUS" | "RUSSIAN" => Some("RU"),
        "HI" | "HIN" | "HINDI" => Some("HI"),
        "AR" | "ARA" | "ARABIC" => Some("AR"),
        "ID" | "IND" | "INDONESIAN" => Some("ID"),
        "PL" | "POL" | "POLISH" => Some("PL"),
        "NL" | "NLD" | "DUT" | "DUTCH" => Some("NL"),
        "TR" | "TUR" | "TURKISH" => Some("TR"),
        "TH" | "THA" | "THAI" => Some("TH"),
        "VI" | "VIE" | "VIETNAMESE" => Some("VI"),
        _ => None,
    }
}

fn push_unique_lang(langs: &mut Vec<String>, code: &'static str) {
    if !langs.iter().any(|existing| existing == code) {
        langs.push(code.to_string());
    }
}

fn extract_emoji_flags(text: &str, langs: &mut Vec<String>) {
    let flag_map = [
        ("🇬🇧", "EN"),
        ("🇺🇸", "EN"),
        ("🇦🇺", "EN"),
        ("🇨🇦", "EN"),
        ("🇫🇷", "FR"),
        ("🇪🇸", "ES"),
        ("🇲🇽", "ES"),
        ("🇦🇷", "ES"),
        ("🇩🇪", "DE"),
        ("🇦🇹", "DE"),
        ("🇮🇹", "IT"),
        ("🇵🇹", "PT"),
        ("🇧🇷", "PT"),
        ("🇯🇵", "JP"),
        ("🇰🇷", "KO"),
        ("🇨🇳", "ZH"),
        ("🇹🇼", "ZH"),
        ("🇭🇰", "ZH"),
        ("🇷🇺", "RU"),
        ("🇮🇳", "HI"),
        ("🇸🇦", "AR"),
        ("🇦🇪", "AR"),
        ("🇪🇬", "AR"),
        ("🇮🇩", "ID"),
        ("🇵🇱", "PL"),
        ("🇳🇱", "NL"),
        ("🇹🇷", "TR"),
        ("🇹🇭", "TH"),
        ("🇻🇳", "VI"),
    ];
    for (flag, code) in flag_map {
        if text.contains(flag) {
            push_unique_lang(langs, code);
        }
    }
}

fn is_unambiguous_long_lang_token(tok: &str) -> Option<&'static str> {
    match tok {
        "ENG" | "ENGLISH" => Some("EN"),
        "TRUEFRENCH" | "FRENCH" | "VFF" | "VFQ" | "VF2" | "FRE" | "FRA" => Some("FR"),
        "SPANISH" | "CASTELLANO" | "LATINO" | "SPA" | "ESP" => Some("ES"),
        "GERMAN" | "DEU" | "GER" => Some("DE"),
        "ITALIAN" | "ITA" => Some("IT"),
        "PORTUGUESE" | "PTBR" | "POR" => Some("PT"),
        "JAPANESE" | "JPN" => Some("JP"),
        "KOREAN" | "KOR" => Some("KO"),
        "CHINESE" | "MANDARIN" | "CANTONESE" | "ZHO" | "CHI" | "CHS" | "CHT" => Some("ZH"),
        "RUSSIAN" | "RUS" => Some("RU"),
        "HINDI" | "HIN" => Some("HI"),
        "ARABIC" | "ARA" => Some("AR"),
        "INDONESIAN" | "IND" => Some("ID"),
        "POLISH" | "POL" => Some("PL"),
        "DUTCH" | "NLD" | "DUT" => Some("NL"),
        "TURKISH" | "TUR" => Some("TR"),
        "THAI" | "THA" => Some("TH"),
        "VIETNAMESE" | "VIE" => Some("VI"),
        _ => None,
    }
}

fn is_short_dub_code(tok: &str) -> Option<&'static str> {
    match tok {
        "EN" => Some("EN"),
        "FR" => Some("FR"),
        "ES" => Some("ES"),
        "DE" => Some("DE"),
        "IT" => Some("IT"),
        "PT" => Some("PT"),
        "JP" | "JA" => Some("JP"),
        "KO" => Some("KO"),
        "ZH" => Some("ZH"),
        "RU" => Some("RU"),
        "HI" => Some("HI"),
        "AR" => Some("AR"),
        "ID" => Some("ID"),
        "PL" => Some("PL"),
        "NL" => Some("NL"),
        "TR" => Some("TR"),
        "TH" => Some("TH"),
        "VI" => Some("VI"),
        _ => None,
    }
}

fn is_release_anchor_token(tok: &str) -> bool {
    if matches!(
        tok,
        "2160P" | "1440P" | "1080P" | "720P" | "480P" | "4K" | "UHD" | "QHD" | "MULTI" | "DUAL"
            | "MULTIAUDIO" | "DUALAUDIO" | "WEB" | "WEBRIP" | "BLURAY" | "BDRIP" | "BRRIP"
            | "HDTV" | "REMUX" | "DUB" | "DUBBED"
    ) {
        return true;
    }
    if tok.len() == 4
        && (tok.starts_with("19") || tok.starts_with("20"))
        && tok.chars().all(|c| c.is_ascii_digit())
    {
        return true;
    }
    // Season/Episode tokens like S01, S01E02
    tok.len() >= 3
        && tok.starts_with('S')
        && tok.as_bytes()[1].is_ascii_digit()
        && tok.as_bytes()[2].is_ascii_digit()
}

fn scan_bracket_short_codes(text: &str, langs: &mut Vec<String>) {
    for (open, close) in [('[', ']'), ('(', ')')] {
        let mut rest = text;
        while let Some(s) = rest.find(open) {
            let after = &rest[s + 1..];
            let Some(e) = after.find(close) else {
                break;
            };
            let inner = &after[..e];
            for tok in inner.split(|c: char| !c.is_ascii_alphanumeric()) {
                let up = tok.to_ascii_uppercase();
                if up == "VOSTFR" || up == "SUBFRENCH" || up == "SUBESP" {
                    continue;
                }
                if let Some(code) = is_unambiguous_long_lang_token(&up).or_else(|| is_short_dub_code(&up)) {
                    push_unique_lang(langs, code);
                }
            }
            rest = &after[e + 1..];
        }
    }
}

fn parse_dub_and_multi(name: &str, title: &str, filename: Option<&str>) -> (Vec<String>, bool) {
    let mut langs = Vec::new();
    let mut is_multi_audio = false;

    extract_emoji_flags(name, &mut langs);
    extract_emoji_flags(title, &mut langs);

    let title_first = title.lines().next().unwrap_or("");
    let meta_lines = title
        .split_once('\n')
        .map(|(_, rest)| rest)
        .unwrap_or("");
    let release_line = filename.unwrap_or(title_first);

    // 1. Metadata & pack header lines: both long and 2-letter language tokens are explicit audio tags
    for segment in [name, meta_lines] {
        let up = segment.to_ascii_uppercase();
        if up.contains("MULTI AUDIO")
            || up.contains("MULTI-AUDIO")
            || up.contains("DUAL AUDIO")
            || up.contains("DUAL-AUDIO")
            || up.contains("2AUDIO")
        {
            is_multi_audio = true;
        }
        let toks: Vec<&str> = up
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|t| !t.is_empty())
            .collect();
        for (idx, &tok) in toks.iter().enumerate() {
            if tok == "VOSTFR" || tok == "SUBFRENCH" || tok == "MULTISUBS" || tok == "MULTISUB" {
                continue;
            }
            if matches!(
                tok,
                "MULTI" | "MULTIAUDIO" | "DUAL" | "DUALAUDIO" | "2AUDIO" | "3AUDIO" | "4AUDIO"
            ) {
                let next_is_sub = toks.get(idx + 1).is_some_and(|n| {
                    matches!(*n, "SUB" | "SUBS" | "SUBTITLE" | "SUBTITLES" | "TEXT")
                });
                if !next_is_sub {
                    is_multi_audio = true;
                }
                continue;
            }
            if let Some(code) = is_unambiguous_long_lang_token(tok).or_else(|| is_short_dub_code(tok)) {
                push_unique_lang(&mut langs, code);
            }
        }
    }

    // 2. Release filename: protect leading title words ("La Casa de Papel", "It Follows") from
    // short 2-letter false positives by matching 2-letter codes only inside brackets or after release anchors.
    let rel_up = release_line.to_ascii_uppercase();
    if rel_up.contains("MULTI AUDIO")
        || rel_up.contains("MULTI-AUDIO")
        || rel_up.contains("DUAL AUDIO")
        || rel_up.contains("DUAL-AUDIO")
        || rel_up.contains("2AUDIO")
    {
        is_multi_audio = true;
    }
    scan_bracket_short_codes(release_line, &mut langs);

    let mut past_anchor = false;
    let rel_toks: Vec<&str> = rel_up
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    for (idx, &tok) in rel_toks.iter().enumerate() {
        if tok == "VOSTFR" || tok == "SUBFRENCH" || tok == "SUBESP" || tok == "MULTISUBS" || tok == "MULTISUB" {
            continue;
        }
        if matches!(
            tok,
            "MULTI" | "MULTIAUDIO" | "DUAL" | "DUALAUDIO" | "2AUDIO" | "3AUDIO" | "4AUDIO"
        ) {
            let next_is_sub = rel_toks.get(idx + 1).is_some_and(|n| {
                matches!(*n, "SUB" | "SUBS" | "SUBTITLE" | "SUBTITLES" | "TEXT")
            });
            if !next_is_sub {
                is_multi_audio = true;
            }
            past_anchor = true;
            continue;
        }
        if let Some(code) = is_unambiguous_long_lang_token(tok) {
            push_unique_lang(&mut langs, code);
        } else if past_anchor && let Some(code) = is_short_dub_code(tok) {
            push_unique_lang(&mut langs, code);
        }
        if is_release_anchor_token(tok) {
            past_anchor = true;
        }
    }

    if langs.len() >= 2 {
        is_multi_audio = true;
    }

    (langs, is_multi_audio)
}

fn is_ignored_group_token(lower: &str) -> bool {
    matches!(
        lower,
        "dl" | "rip" | "ray" | "x264" | "x265" | "h264" | "h265" | "hevc" | "avc" | "av1"
            | "aac" | "ac3" | "eac3" | "ddp" | "dts" | "atmos" | "truehd" | "ma" | "hdr"
            | "hdr10" | "dv" | "10bit" | "8bit" | "1080p" | "2160p" | "1440p" | "720p"
            | "480p" | "4k" | "uhd" | "qhd" | "web" | "bluray" | "bdrip" | "brrip" | "hdtv"
            | "dvd" | "proper" | "repack" | "remux" | "multi" | "dual" | "dub" | "dubbed"
            | "vostfr" | "sub" | "subs" | "audio"
    )
}

pub fn parse_release_group(name: &str) -> Option<String> {
    let base = name
        .lines()
        .next()
        .unwrap_or(name)
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .trim();
    let stem = [".mkv", ".mp4", ".avi", ".mov", ".m4v", ".ts", ".webm"]
        .iter()
        .find_map(|ext| base.strip_suffix(ext).or_else(|| {
            base.to_ascii_lowercase()
                .ends_with(ext)
                .then(|| &base[..base.len() - ext.len()])
        }))
        .unwrap_or(base);

    // Strip trailing bracket metadata like [eztv] or (2024)
    let without_trailing_brackets = stem.split(['[', '(']).next().unwrap_or(stem).trim_end();
    if let Some((_, tail)) = without_trailing_brackets.rsplit_once('-') {
        let grp: String = tail
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        let low = grp.to_ascii_lowercase();
        if (2..=24).contains(&grp.len())
            && !grp.chars().all(|c| c.is_ascii_digit())
            && !is_ignored_group_token(&low)
        {
            return Some(grp);
        }
    }

    // Fallback for anime/fansub style leading brackets: "[SubsPlease] Title - 01 (1080p)"
    let trimmed = stem.trim_start();
    if let Some(after) = trimmed.strip_prefix('[')
        && let Some((cand, _)) = after.split_once(']')
    {
        let grp: String = cand
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        let low = grp.to_ascii_lowercase();
        if (2..=24).contains(&grp.len())
            && !grp.chars().all(|c| c.is_ascii_digit())
            && !is_ignored_group_token(&low)
            && normalize_audio_tag(&grp).is_none()
        {
            return Some(grp);
        }
    }

    None
}

fn lookup_source_health(src: &StreamSource, source_health: &HashMap<String, f64>) -> Option<f64> {
    if source_health.is_empty() {
        return None;
    }
    if let Some(grp) = src.release_group.as_deref() {
        let low = grp.to_ascii_lowercase();
        for key in [grp.to_string(), low.clone(), format!("group:{low}")] {
            if let Some(val) = source_health.get(&key) {
                return Some(*val);
            }
        }
    }
    let prov_low = src.provider.to_ascii_lowercase();
    for key in [src.provider.clone(), prov_low.clone(), format!("provider:{prov_low}")] {
        if let Some(val) = source_health.get(&key) {
            return Some(*val);
        }
    }
    source_health.get(&src.info_hash.to_ascii_lowercase()).copied()
}

fn health_to_score_delta(val: f64) -> i64 {
    if !val.is_finite() {
        return 0;
    }
    if val < 0.0 {
        (val.clamp(-1.0, 0.0) * 120.0).round() as i64
    } else if val <= 1.0 {
        ((val - 0.5) * 160.0).round() as i64
    } else {
        val.clamp(0.0, 100.0).round() as i64
    }
}

/// Re-scores and ranks `sources` using profile preferred audio, historical source health,
/// and Debrid cached availability (cached Debrid sources always rank first).
pub fn rank_sources_with_context(
    sources: &mut [StreamSource],
    preferred_audio_lang: Option<&str>,
    source_health: &HashMap<String, f64>,
    debrid_cached: &HashSet<String>,
) {
    let target_lang = preferred_audio_lang.and_then(normalize_audio_tag);

    for src in sources.iter_mut() {
        let hash_low = src.info_hash.trim().to_ascii_lowercase();
        let cached_now = src.is_debrid_cached || debrid_cached.contains(&hash_low);
        if cached_now {
            src.is_debrid_cached = true;
            src.score += 1000;
        }

        let healthy_non_cam = (cached_now || src.seeders >= 5) && enhancement_score(src) > -200;
        let has_multi = src.is_multi_audio || src.dub_langs.len() >= 2;
        if let Some(want) = target_lang {
            if src
                .dub_langs
                .iter()
                .any(|l| normalize_audio_tag(l) == Some(want))
            {
                src.score += 220;
            } else if has_multi {
                src.score += 180;
            } else if !src.dub_langs.is_empty() {
                src.score -= 220;
            }
        } else if has_multi && healthy_non_cam {
            // Prioritize healthy multilingual servers from the beginning so switching dubs uses embedded tracks seamlessly
            src.score += 220;
        } else if !src.dub_langs.is_empty()
            && !src.is_multi_audio
            && !src
                .dub_langs
                .iter()
                .any(|l| normalize_audio_tag(l) == Some("EN"))
        {
            // Keep explicit foreign-only dubs (e.g. PL/RU-only) below Original/EN when no dub preference is set
            src.score -= 200;
        }

        if let Some(health) = lookup_source_health(src, source_health) {
            src.score += health_to_score_delta(health);
        }
    }

    sources.sort_by(|a, b| {
        b.is_debrid_cached
            .cmp(&a.is_debrid_cached)
            .then_with(|| b.score.cmp(&a.score))
            .then_with(|| b.seeders.cmp(&a.seeders))
    });
}

fn is_cam_or_telesync_release(src: &StreamSource) -> bool {
    const BANNED_TOKENS: [&str; 10] = [
        "CAM", "CAMRIP", "HDCAM", "TS", "HDTS", "TELESYNC", "TC", "TELECINE", "SCR", "DVDSCR",
    ];
    let check = |text: &str| {
        let upper = text.to_uppercase();
        BANNED_TOKENS.iter().any(|tok| has_token(&upper, tok))
    };
    check(&src.title) || src.filename.as_deref().is_some_and(check)
}

fn matches_preferred_codec(src: &StreamSource, prefer_codec: &str) -> bool {
    let target = match prefer_codec.trim().to_ascii_lowercase().as_str() {
        "hevc" | "h265" | "h.265" | "x265" => "HEVC",
        "av1" => "AV1",
        "h264" | "h.264" | "x264" | "avc" => "H.264",
        _ => return false,
    };
    src.codec
        .as_deref()
        .is_some_and(|c| c.eq_ignore_ascii_case(target))
}

/// Filters and stably boosts stream candidates according to Harbor playback/source settings:
/// - Excludes CAM/TS/HDCAM/TELESYNC/HDTS/TC/SCR releases when `exclude_cam_ts` is `true`.
/// - Excludes streams larger than `max_stream_gb` when `max_stream_gb > 0.0`.
/// - Stably boosts streams matching `prefer_codec` (when not `"auto"`) and HDR/Dolby Vision
///   when `prefer_hdr` is `true`.
pub fn filter_streams_by_settings(
    streams: Vec<StreamSource>,
    exclude_cam_ts: bool,
    max_stream_gb: f32,
    prefer_codec: &str,
    prefer_hdr: bool,
) -> Vec<StreamSource> {
    let max_bytes: Option<u64> = if max_stream_gb.is_finite() && max_stream_gb > 0.0 {
        Some((f64::from(max_stream_gb) * 1024.0 * 1024.0 * 1024.0) as u64)
    } else {
        None
    };

    let mut filtered: Vec<StreamSource> = streams
        .into_iter()
        .filter(|src| {
            if exclude_cam_ts && is_cam_or_telesync_release(src) {
                return false;
            }
            if let (Some(limit), Some(size)) = (max_bytes, src.size_bytes)
                && size > limit
            {
                return false;
            }
            true
        })
        .collect();

    let want_codec = !prefer_codec.trim().is_empty()
        && !prefer_codec.trim().eq_ignore_ascii_case("auto");
    if want_codec || prefer_hdr {
        let boost_for = |src: &StreamSource| -> i64 {
            let mut b = 0_i64;
            if want_codec && matches_preferred_codec(src, prefer_codec) {
                b += 150;
            }
            if prefer_hdr && src.hdr.is_some() {
                b += 100;
            }
            b
        };
        // Preserve incoming ladder bucket order (HTTP #1, HTTP #2, Debrid, P2P) while boosting
        // preferred codec/HDR within each bucket so P2P HDR torrents never jump ahead of HTTP/CDN.
        let mut bucket_order: Vec<(bool, Option<usize>, bool, bool)> = Vec::new();
        let bucket_key = |s: &StreamSource| -> (bool, Option<usize>, bool, bool) {
            let is_4k_hdr_deb =
                !s.is_http_cdn && s.is_debrid_cached && s.quality == "4K" && s.hdr.is_some();
            (
                s.is_http_cdn,
                s.http_backend_priority,
                is_4k_hdr_deb,
                s.is_debrid_cached,
            )
        };
        let mut tagged: Vec<(usize, StreamSource)> = filtered
            .into_iter()
            .map(|src| {
                let key = bucket_key(&src);
                let g = bucket_order.iter().position(|k| *k == key).unwrap_or_else(|| {
                    bucket_order.push(key);
                    bucket_order.len() - 1
                });
                (g, src)
            })
            .collect();
        tagged.sort_by(|(ga, a), (gb, b)| {
            let sa = a.score.saturating_add(boost_for(a));
            let sb = b.score.saturating_add(boost_for(b));
            ga.cmp(gb).then_with(|| sb.cmp(&sa))
        });
        filtered = tagged.into_iter().map(|(_, s)| s).collect();
    }

    filtered
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_stream(hash: &str, name: &str, title: &str, filename: Option<&str>) -> TorrentioRawStream {
        TorrentioRawStream {
            name: Some(name.to_string()),
            title: Some(title.to_string()),
            info_hash: Some(hash.to_string()),
            file_idx: Some(0),
            sources: vec![],
            behavior_hints: filename.map(|f| BehaviorHints {
                filename: Some(f.to_string()),
            }),
        }
    }

    #[test]
    fn parses_multi_dual_dub_langs_and_release_group_without_title_false_positives() {
        let s1 = parse_stream(raw_stream(
            "1111111111111111111111111111111111111111",
            "Torrentio\n1080p",
            "La.Casa.de.Papel.S01E01.1080p.NF.WEB-DL.DDP5.1.H264-FLUX\n👤 320 💾 2.1 GB ⚙ Torrentio",
            None,
        ))
        .unwrap();
        assert_eq!(s1.release_group.as_deref(), Some("FLUX"));
        assert!(!s1.dub_langs.contains(&"DE".to_string()));
        assert!(!s1.is_multi_audio);

        let s2 = parse_stream(raw_stream(
            "2222222222222222222222222222222222222222",
            "Torrentio\n1080p",
            "Dune.Part.Two.2024.MULTi.TRUEFRENCH.1080p.WEB.H264-TFA\n👤 90 💾 4.5 GB ⚙ Torrentio\n🇬🇧 / 🇫🇷",
            None,
        ))
        .unwrap();
        assert!(s2.is_multi_audio);
        assert!(s2.dub_langs.contains(&"FR".to_string()));
        assert!(s2.dub_langs.contains(&"EN".to_string()));
        assert_eq!(s2.release_group.as_deref(), Some("TFA"));

        let s3 = parse_stream(raw_stream(
            "3333333333333333333333333333333333333333",
            "Torrentio\n1080p",
            "[SubsPlease] Frieren - 01.DUAL.JP.ES.1080p.mkv\n👤 140 💾 1.4 GB ⚙ Nyaa",
            None,
        ))
        .unwrap();
        assert!(s3.is_multi_audio);
        assert_eq!(s3.dub_langs, vec!["JP".to_string(), "ES".to_string()]);
        assert_eq!(s3.release_group.as_deref(), Some("SubsPlease"));

        // VOSTFR is French subtitles, not a French dub
        let s4 = parse_stream(raw_stream(
            "4444444444444444444444444444444444444444",
            "Torrentio\n1080p",
            "Anime.2024.VOSTFR.1080p.WEB-DL-KIRA\n👤 50 💾 1.2 GB",
            None,
        ))
        .unwrap();
        assert!(!s4.dub_langs.contains(&"FR".to_string()));
    }

    #[test]
    fn rank_sources_with_context_boosts_dub_multi_health_and_ranks_debrid_first() {
        let mut en_only = parse_stream(raw_stream(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "Torrentio\n1080p",
            "Movie.2024.1080p.WEB-DL.H264-BADGRP\n👤 500 💾 3.5 GB ⚙ Torrentio",
            None,
        ))
        .unwrap();
        let mut multi_generic = parse_stream(raw_stream(
            "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            "Torrentio\n1080p",
            "Movie.2024.MULTI.1080p.WEB-DL.H264-GOODGRP\n👤 120 💾 3.8 GB ⚙ Torrentio",
            None,
        ))
        .unwrap();
        let mut fr_dub = parse_stream(raw_stream(
            "cccccccccccccccccccccccccccccccccccccccc",
            "Torrentio\n1080p",
            "Movie.2024.TRUEFRENCH.1080p.WEB-DL.H264-GOODGRP\n👤 80 💾 3.6 GB ⚙ Torrentio",
            None,
        ))
        .unwrap();
        let mut debrid_720 = parse_stream(raw_stream(
            "dddddddddddddddddddddddddddddddddddddddd",
            "Torrentio\n720p",
            "Movie.2024.720p.WEB-DL.H264-OKGRP\n👤 10 💾 1.5 GB ⚙ Torrentio",
            None,
        ))
        .unwrap();

        // Normalize starting scores so test isolates context deltas cleanly
        en_only.score = 400;
        multi_generic.score = 400;
        fr_dub.score = 400;
        debrid_720.score = 200;

        let mut sources = vec![en_only, multi_generic, fr_dub, debrid_720];
        let health = HashMap::from([
            ("goodgrp".to_string(), 0.95),
            ("badgrp".to_string(), 0.10),
        ]);
        let cached = HashSet::from(["dddddddddddddddddddddddddddddddddddddddd".to_string()]);

        rank_sources_with_context(&mut sources, Some("French"), &health, &cached);

        assert_eq!(sources[0].info_hash, "dddddddddddddddddddddddddddddddddddddddd");
        assert!(sources[0].is_debrid_cached);
        assert_eq!(sources[1].info_hash, "cccccccccccccccccccccccccccccccccccccccc");
        assert_eq!(sources[2].info_hash, "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        assert_eq!(sources[3].info_hash, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    }

    #[test]
    fn enhancements_beat_stripped_high_seeder_rips_in_every_tier() {
        for q in ["4K", "1440p", "1080p", "720p"] {
            let plain = parse_stream(raw_stream(
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                &format!("Torrentio\n{q}"),
                &format!("Movie.2025.{q}.WEBRip.x264.AAC5.1-[YTS.MX]\n👤 3500 💾 2.0 GB ⚙ YTS"),
                None,
            ))
            .unwrap();
            let enhanced = parse_stream(raw_stream(
                "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                &format!("Torrentio\n{q}"),
                &format!("Movie.2025.{q}.BluRay.HEVC.10bit.HDR.Atmos-NTb\n👤 40 💾 5.8 GB ⚙ Torrentio"),
                None,
            ))
            .unwrap();
            assert!(
                enhanced.score > plain.score,
                "Expected enhanced {q} ({}) to outscore stripped x264 ({})",
                enhanced.score,
                plain.score
            );
        }
    }

    #[test]
    fn healthy_multilingual_servers_rank_first_without_false_multisub_triggers() {
        let mut multisubs = parse_stream(raw_stream(
            "1111111111111111111111111111111111111111",
            "Torrentio\n1080p",
            "Movie.2025.1080p.WEB-DL.MULTI-SUBS.H264-ENONLY\n👤 400 💾 3.0 GB ⚙ Torrentio",
            None,
        ))
        .unwrap();
        assert!(!multisubs.is_multi_audio);

        let mut single_hdr = parse_stream(raw_stream(
            "2222222222222222222222222222222222222222",
            "Torrentio\n1080p",
            "Movie.2025.1080p.BluRay.HEVC.HDR.Atmos-SOLO\n👤 250 💾 6.5 GB ⚙ Torrentio",
            None,
        ))
        .unwrap();
        single_hdr.score = 620;

        let mut healthy_multi = parse_stream(raw_stream(
            "3333333333333333333333333333333333333333",
            "Torrentio\n1080p",
            "Movie.2025.1080p.MULTI.WEB-DL.HEVC.DDP5.1-GRP\n👤 60 💾 4.8 GB ⚙ Torrentio",
            None,
        ))
        .unwrap();
        healthy_multi.score = 590;

        let mut dead_multi = parse_stream(raw_stream(
            "4444444444444444444444444444444444444444",
            "Torrentio\n1080p",
            "Movie.2025.1080p.MULTI.WEB-DL.H264-DEAD\n👤 1 💾 3.1 GB ⚙ Torrentio",
            None,
        ))
        .unwrap();
        dead_multi.score = 350;

        multisubs.score = 520;
        let mut sources = vec![multisubs, single_hdr, healthy_multi, dead_multi];
        rank_sources_with_context(&mut sources, None, &HashMap::new(), &HashSet::new());

        assert_eq!(sources[0].info_hash, "3333333333333333333333333333333333333333");
        assert_eq!(sources[3].info_hash, "4444444444444444444444444444444444444444");
    }

    #[test]
    fn filter_streams_by_settings_excludes_cam_ts_enforces_gb_cap_and_boosts_codec_hdr() {
        let mk = |id: &str, title: &str, size_gb: f64, codec: Option<&str>, hdr: Option<&str>, score: i64| {
            StreamSource {
                id: id.to_string(),
                info_hash: "1111111111111111111111111111111111111111".to_string(),
                title: title.to_string(),
                filename: Some(title.to_string()),
                quality: "1080p".to_string(),
                codec: codec.map(String::from),
                hdr: hdr.map(String::from),
                size_bytes: Some((size_gb * 1024.0 * 1024.0 * 1024.0) as u64),
                score,
                ..Default::default()
            }
        };

        let streams = vec![
            mk("cam", "Movie.2025.HDCAM.x264-GRP.mkv", 1.5, Some("H.264"), None, 600),
            mk("ts", "Movie.2025.HDTS.TELESYNC.mkv", 2.0, Some("H.264"), None, 600),
            mk("scr", "Movie.2025.SCR.x264.mkv", 1.8, Some("H.264"), None, 600),
            mk("huge", "Movie.2025.2160p.REMUX.HEVC.HDR.mkv", 45.0, Some("HEVC"), Some("HDR"), 900),
            mk("h264", "Movie.2025.1080p.WEB-DL.H264.mkv", 4.0, Some("H.264"), None, 550),
            mk("hevc_sdr", "Movie.2025.1080p.WEB-DL.HEVC.mkv", 3.5, Some("HEVC"), None, 540),
            mk("hevc_hdr", "Movie.2025.1080p.WEB-DL.HEVC.DV.mkv", 5.0, Some("HEVC"), Some("Dolby Vision"), 530),
            // Must NOT be falsely excluded by "CAM" or "TS" substring inside normal words
            mk("safe_word", "Camelot.Pets.2025.1080p.AV1.mkv", 3.0, Some("AV1"), None, 500),
        ];

        let out = filter_streams_by_settings(streams.clone(), true, 10.0, "hevc", true);
        let ids: Vec<&str> = out.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["hevc_hdr", "hevc_sdr", "h264", "safe_word"]);

        // With exclude_cam_ts=false and max_stream_gb=0.0 (unlimited), all 8 survive
        let all = filter_streams_by_settings(streams, false, 0.0, "auto", false);
        assert_eq!(all.len(), 8);
    }

    #[test]
    fn filter_streams_by_settings_preserves_http_cdn_priority_ahead_of_hdr_p2p() {
        let http_1080 = StreamSource {
            id: "http-1080".to_string(),
            quality: "1080p".to_string(),
            score: 520,
            is_http_cdn: true,
            http_backend_priority: Some(0),
            ..Default::default()
        };
        let p2p_4k_hdr = StreamSource {
            id: "p2p-4k-hdr".to_string(),
            quality: "4K".to_string(),
            hdr: Some("HDR".to_string()),
            codec: Some("HEVC".to_string()),
            score: 1200,
            seeders: 200,
            ..Default::default()
        };
        let filtered =
            filter_streams_by_settings(vec![http_1080, p2p_4k_hdr], true, 0.0, "hevc", true);
        assert_eq!(filtered[0].id, "http-1080");
        assert_eq!(filtered[1].id, "p2p-4k-hdr");
    }
}