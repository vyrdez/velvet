use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Router, routing::get};
use reqwest::header::{CONTENT_RANGE, RANGE};
use serde::Serialize;
use tokio::sync::oneshot;
use velvet_core::debrid::{DebridClient, DebridConfig, DebridProvider};
use velvet_core::models::{HomeFeed, ItemFeatures, MediaItem, SignalEvent, SignalKind};
use velvet_core::reco::{RecoInput, build_personalized_home};
use velvet_core::streamer::StreamEngine;

const TTFF_READ_BYTES: usize = 256 * 1024;
const SEEK_RANGE_BYTES: u64 = 64 * 1024;
const FULL_TRIALS: usize = 3;
const FULL_REBUFFER_SECS: u64 = 60;
const QUICK_TRIALS: usize = 1;
const QUICK_REBUFFER_SECS: u64 = 10;
const STALL_THRESHOLD_MS: f64 = 250.0;

// Budgets from docs/plan/QUALITY_GATES.md
const BUDGET_TTFF_P50_MS: f64 = 1500.0;
const BUDGET_TTFF_P95_MS: f64 = 4000.0;
const BUDGET_DEBRID_TTFF_P50_MS: f64 = 1200.0;
const BUDGET_SEEK_P50_MS: f64 = 1000.0;
const BUDGET_REBUFFER_PCT: f64 = 0.5;
const BUDGET_SMOKE_RECO_MS: f64 = 250.0;
const SMOKE_PAYLOAD_BYTES: usize = 2 * 1024 * 1024;

struct BenchTitle {
    name: &'static str,
    info_hash: &'static str,
    target_bytes_per_sec: u64,
}

const TITLES: &[BenchTitle] = &[
    BenchTitle {
        name: "Big Buck Bunny",
        info_hash: "dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c",
        target_bytes_per_sec: 450 * 1024,
    },
    BenchTitle {
        name: "Sintel",
        info_hash: "08ada5a7a6183aae1e09d831df6748d566095a10",
        target_bytes_per_sec: 500 * 1024,
    },
    BenchTitle {
        name: "Tears of Steel",
        info_hash: "209c8226b299b308beaf2b9cd30b92cab7ee1a20",
        target_bytes_per_sec: 600 * 1024,
    },
];

#[derive(Debug, Clone, Serialize)]
struct TrialResult {
    trial: usize,
    ttff_ms: Option<f64>,
    seek_ms: Option<f64>,
    rebuffer_ratio_pct: Option<f64>,
    stall_count: usize,
    stall_ms: f64,
    watch_ms: f64,
    peers_live: usize,
    error: Option<String>,
}

#[derive(Debug, Serialize)]
struct TitleReport {
    name: String,
    info_hash: String,
    ttff_median_ms: Option<f64>,
    ttff_p95_ms: Option<f64>,
    seek_median_ms: Option<f64>,
    rebuffer_median_pct: Option<f64>,
    peers_median: usize,
    ttff_pass: bool,
    ttff_p95_pass: bool,
    seek_pass: bool,
    rebuffer_pass: bool,
    passed: bool,
    trials: Vec<TrialResult>,
}

#[derive(Debug, Serialize)]
struct DebridReport {
    source: String,
    provider: Option<String>,
    resolve_ms: Option<f64>,
    ttff_median_ms: Option<f64>,
    ttff_p95_ms: Option<f64>,
    seek_median_ms: Option<f64>,
    rebuffer_median_pct: Option<f64>,
    ttff_pass: bool,
    seek_pass: bool,
    rebuffer_pass: bool,
    passed: bool,
    trials: Vec<TrialResult>,
}

#[derive(Debug, Serialize)]
struct Budgets {
    ttff_p50_ms: f64,
    ttff_p95_ms: f64,
    debrid_ttff_p50_ms: f64,
    seek_p50_ms: f64,
    rebuffer_ratio_pct: f64,
}

#[derive(Debug, Serialize)]
struct BenchReport {
    quick: bool,
    prewarm: bool,
    smoke: bool,
    trials_per_test: usize,
    rebuffer_secs: u64,
    budgets: Budgets,
    results: Vec<TitleReport>,
    debrid: Option<DebridReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    smoke_reco_ms: Option<f64>,
    overall_passed: bool,
}

#[derive(Debug, PartialEq, Eq)]
struct CliArgs {
    quick: bool,
    prewarm: bool,
    smoke: bool,
    debrid_url: Option<String>,
    debrid_only: bool,
    json_path: Option<PathBuf>,
    cache_dir: Option<PathBuf>,
}

fn parse_args() -> Result<Option<CliArgs>> {
    parse_args_from(std::env::args().skip(1))
}

fn parse_args_from<I: Iterator<Item = String>>(mut args: I) -> Result<Option<CliArgs>> {
    let mut quick = false;
    let mut prewarm = false;
    let mut smoke = false;
    let mut debrid_url = None;
    let mut debrid_only = false;
    let mut json_path = None;
    let mut cache_dir = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--quick" => quick = true,
            "--prewarm" => prewarm = true,
            "--smoke" => smoke = true,
            "--debrid-only" => debrid_only = true,
            "--debrid-url" => {
                let u = args
                    .next()
                    .context("--debrid-url requires an HTTPS stream URL argument")?;
                debrid_url = Some(u);
            }
            "--json" => {
                let p = args
                    .next()
                    .context("--json requires a file path argument")?;
                json_path = Some(PathBuf::from(p));
            }
            "--cache-dir" => {
                let p = args
                    .next()
                    .context("--cache-dir requires a directory path argument")?;
                cache_dir = Some(PathBuf::from(p));
            }
            "--help" | "-h" => {
                println!(
                    "velvet_bench - Velvet streaming performance benchmark\n\n\
                     USAGE:\n    cargo run -p velvet-core --example velvet_bench --release -- [OPTIONS]\n\n\
                     OPTIONS:\n    --quick              Run 1 trial, 10s rebuffer, first title only\n    \
                     --prewarm            Pre-warm header/EOF before timing P2P TTFF & Seek\n    \
                     --smoke              Fast offline local HTTP range + reco budget CI gate (< 10s)\n    \
                     --debrid-url <url>   Benchmark a direct Debrid HTTPS CDN URL (p50 < 1.2s)\n    \
                     --debrid-only        Skip P2P titles and run only the Debrid suite\n    \
                     --json <path>        Write JSON report with QUALITY_GATES pass/fail\n    \
                     --cache-dir <dir>    Directory for temporary torrent cache (default: temp dir)\n    \
                     -h, --help           Show this help\n\n\
                     ENV (optional Debrid resolve):\n    \
                     VELVET_DEBRID_PROVIDER=real_debrid|torbox|alldebrid\n    \
                     VELVET_DEBRID_API_KEY=<key>\n    \
                     VELVET_DEBRID_HASH=<40-char info_hash> (optional)"
                );
                return Ok(None);
            }
            other => anyhow::bail!("Unknown argument: {other}"),
        }
    }

    Ok(Some(CliArgs {
        quick,
        prewarm,
        smoke,
        debrid_url,
        debrid_only,
        json_path,
        cache_dir,
    }))
}

fn percentile_f64(values: &[f64], pct: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    if sorted.len() == 1 {
        return Some(sorted[0]);
    }
    let rank = pct.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    let lo = rank.floor() as usize;
    let hi = rank.ceil() as usize;
    let frac = rank - lo as f64;
    Some(sorted[lo] * (1.0 - frac) + sorted[hi] * frac)
}

fn median_f64(values: &[f64]) -> Option<f64> {
    percentile_f64(values, 0.5)
}

fn median_usize(values: &[usize]) -> usize {
    if values.is_empty() {
        return 0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted[sorted.len() / 2]
}

async fn run_trial(
    client: &reqwest::Client,
    engine: &StreamEngine,
    title: &BenchTitle,
    trial: usize,
    rebuffer_secs: u64,
    prewarm: bool,
) -> TrialResult {
    let outcome = run_trial_inner(client, engine, title, trial, rebuffer_secs, prewarm).await;
    let _ = engine.stop_stream(title.info_hash).await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    outcome
}

async fn run_trial_inner(
    client: &reqwest::Client,
    engine: &StreamEngine,
    title: &BenchTitle,
    trial: usize,
    rebuffer_secs: u64,
    prewarm: bool,
) -> TrialResult {
    let mut result = TrialResult {
        trial,
        ttff_ms: None,
        seek_ms: None,
        rebuffer_ratio_pct: None,
        stall_count: 0,
        stall_ms: 0.0,
        watch_ms: 0.0,
        peers_live: 0,
        error: None,
    };

    let prepare_and_warm = async {
        let info = engine.prepare_stream(title.info_hash, None, &[]).await?;
        if prewarm {
            let _ = engine
                .warm_stream_range(
                    title.info_hash,
                    Some(info.file_idx),
                    2 * 1024 * 1024,
                    1024 * 1024,
                    0,
                    0,
                )
                .await;
        }
        Ok::<_, anyhow::Error>(info)
    };

    // In --prewarm mode, Detail-page pre-warm happens before user clicks Play (TTFF clock).
    let prewarm_info = if prewarm {
        match tokio::time::timeout(Duration::from_secs(60), prepare_and_warm).await {
            Ok(Ok(info)) => Some(info),
            Ok(Err(e)) => {
                result.error = Some(format!("prewarm prepare_stream failed: {e}"));
                return result;
            }
            Err(_) => {
                result.error = Some("prewarm timed out (60s)".to_string());
                return result;
            }
        }
    } else {
        None
    };

    // 1. TTFF: time until first TTFF_READ_BYTES are readable over HTTP base_url.
    let ttff_start = Instant::now();
    let info = if let Some(info) = prewarm_info {
        info
    } else {
        match tokio::time::timeout(
            Duration::from_secs(45),
            engine.prepare_stream(title.info_hash, None, &[]),
        )
        .await
        {
            Ok(Ok(info)) => info,
            Ok(Err(e)) => {
                result.error = Some(format!("prepare_stream failed: {e}"));
                return result;
            }
            Err(_) => {
                result.error = Some("prepare_stream timed out (45s)".to_string());
                return result;
            }
        }
    };

    let stream_url = format!(
        "{}/stream/{}?file_idx={}",
        engine.base_url(),
        info.info_hash,
        info.file_idx
    );
    let ttff_end_byte = (TTFF_READ_BYTES as u64)
        .min(info.file_size)
        .saturating_sub(1);

    let ttff_res = tokio::time::timeout(Duration::from_secs(45), async {
        let mut resp = client
            .get(&stream_url)
            .header(RANGE, format!("bytes=0-{ttff_end_byte}"))
            .send()
            .await?
            .error_for_status()?;
        let mut read_bytes = 0usize;
        while read_bytes < TTFF_READ_BYTES {
            match resp.chunk().await? {
                Some(chunk) => read_bytes += chunk.len(),
                None => break,
            }
        }
        Ok::<usize, anyhow::Error>(read_bytes)
    })
    .await;

    match ttff_res {
        Ok(Ok(_)) => {
            result.ttff_ms = Some(ttff_start.elapsed().as_secs_f64() * 1000.0);
        }
        Ok(Err(e)) => {
            result.error = Some(format!("TTFF HTTP read failed: {e}"));
            return result;
        }
        Err(_) => {
            result.error = Some("TTFF HTTP read timed out (45s)".to_string());
            return result;
        }
    }

    if let Some(stats) = engine.get_stats(title.info_hash).await {
        result.peers_live = stats.peers_live;
    }

    // 2. Seek: range request at 50% offset, time to first byte.
    let seek_offset = info.file_size / 2;
    let seek_end = (seek_offset + SEEK_RANGE_BYTES - 1).min(info.file_size.saturating_sub(1));
    let seek_start = Instant::now();
    let seek_res = tokio::time::timeout(Duration::from_secs(30), async {
        let mut resp = client
            .get(&stream_url)
            .header(RANGE, format!("bytes={seek_offset}-{seek_end}"))
            .send()
            .await?
            .error_for_status()?;
        while let Some(chunk) = resp.chunk().await? {
            if !chunk.is_empty() {
                return Ok::<(), anyhow::Error>(());
            }
        }
        anyhow::bail!("Seek returned empty body")
    })
    .await;

    match seek_res {
        Ok(Ok(())) => {
            result.seek_ms = Some(seek_start.elapsed().as_secs_f64() * 1000.0);
        }
        Ok(Err(e)) => {
            result.error = Some(format!("Seek failed: {e}"));
            return result;
        }
        Err(_) => {
            result.error = Some("Seek timed out (30s)".to_string());
            return result;
        }
    }

    if let Some(stats) = engine.get_stats(title.info_hash).await {
        result.peers_live = result.peers_live.max(stats.peers_live);
    }

    // 3. Rebuffer: stream for rebuffer_secs at target bitrate and measure stalls.
    let watch_target = Duration::from_secs(rebuffer_secs);
    let mut resp = match tokio::time::timeout(
        Duration::from_secs(30),
        client.get(&stream_url).send(),
    )
    .await
    {
        Ok(Ok(r)) => match r.error_for_status() {
            Ok(ok) => ok,
            Err(e) => {
                result.error = Some(format!("Rebuffer HTTP status error: {e}"));
                return result;
            }
        },
        Ok(Err(e)) => {
            result.error = Some(format!("Rebuffer HTTP request failed: {e}"));
            return result;
        }
        Err(_) => {
            result.error = Some("Rebuffer HTTP connect timed out (30s)".to_string());
            return result;
        }
    };

    let watch_start = Instant::now();
    let mut total_bytes: u64 = 0;
    let mut stall_ms = 0.0;
    let mut stall_count = 0usize;

    loop {
        if watch_start.elapsed() >= watch_target {
            break;
        }

        let chunk_start = Instant::now();
        let remaining = watch_target.saturating_sub(watch_start.elapsed());
        let chunk_res = tokio::time::timeout(
            remaining.max(Duration::from_secs(5)),
            resp.chunk(),
        )
        .await;

        match chunk_res {
            Ok(Ok(Some(chunk))) => {
                total_bytes += chunk.len() as u64;
                let expected = Duration::from_secs_f64(
                    total_bytes as f64 / title.target_bytes_per_sec as f64,
                );
                let elapsed = watch_start.elapsed();
                if elapsed < expected {
                    let sleep_for = (expected - elapsed).min(watch_target.saturating_sub(elapsed));
                    if !sleep_for.is_zero() {
                        tokio::time::sleep(sleep_for).await;
                    }
                } else {
                    let chunk_wait_ms = chunk_start.elapsed().as_secs_f64() * 1000.0;
                    if chunk_wait_ms > STALL_THRESHOLD_MS {
                        stall_count += 1;
                        stall_ms += chunk_wait_ms - STALL_THRESHOLD_MS;
                    }
                }
            }
            Ok(Ok(None)) => break,
            Ok(Err(e)) => {
                result.error = Some(format!("Rebuffer stream read error: {e}"));
                break;
            }
            Err(_) => {
                let wait_ms = chunk_start.elapsed().as_secs_f64() * 1000.0;
                stall_count += 1;
                stall_ms += wait_ms;
                break;
            }
        }
    }

    if let Some(stats) = engine.get_stats(title.info_hash).await {
        result.peers_live = result.peers_live.max(stats.peers_live);
    }

    let watch_ms = watch_start.elapsed().as_secs_f64() * 1000.0;
    result.watch_ms = watch_ms;
    result.stall_ms = stall_ms;
    result.stall_count = stall_count;
    if watch_ms > 0.0 {
        result.rebuffer_ratio_pct = Some((stall_ms / watch_ms) * 100.0);
    }

    result
}

fn fmt_opt_ms(val: Option<f64>) -> String {
    match val {
        Some(v) => format!("{v:.1} ms"),
        None => "ERR".to_string(),
    }
}

fn fmt_opt_pct(val: Option<f64>) -> String {
    match val {
        Some(v) => format!("{v:.2}%"),
        None => "ERR".to_string(),
    }
}

fn parse_total_from_content_range(header_val: &str) -> Option<u64> {
    let (_, total_str) = header_val.rsplit_once('/')?;
    total_str.trim().parse::<u64>().ok()
}

async fn run_http_url_trial(
    client: &reqwest::Client,
    url: &str,
    trial: usize,
    rebuffer_secs: u64,
    target_bytes_per_sec: u64,
) -> TrialResult {
    let mut result = TrialResult {
        trial,
        ttff_ms: None,
        seek_ms: None,
        rebuffer_ratio_pct: None,
        stall_count: 0,
        stall_ms: 0.0,
        watch_ms: 0.0,
        peers_live: 0,
        error: None,
    };

    let ttff_start = Instant::now();
    let mut total_size: Option<u64> = None;
    let ttff_end = (TTFF_READ_BYTES as u64).saturating_sub(1);
    let ttff_res = tokio::time::timeout(Duration::from_secs(30), async {
        let mut resp = client
            .get(url)
            .header(RANGE, format!("bytes=0-{ttff_end}"))
            .send()
            .await?
            .error_for_status()?;
        if let Some(cr) = resp.headers().get(CONTENT_RANGE).and_then(|v| v.to_str().ok()) {
            total_size = parse_total_from_content_range(cr);
        }
        let mut read_bytes = 0usize;
        while read_bytes < TTFF_READ_BYTES {
            match resp.chunk().await? {
                Some(chunk) => read_bytes += chunk.len(),
                None => break,
            }
        }
        Ok::<usize, anyhow::Error>(read_bytes)
    })
    .await;

    match ttff_res {
        Ok(Ok(_)) => result.ttff_ms = Some(ttff_start.elapsed().as_secs_f64() * 1000.0),
        Ok(Err(e)) => {
            result.error = Some(format!("Debrid TTFF failed: {e}"));
            return result;
        }
        Err(_) => {
            result.error = Some("Debrid TTFF timed out (30s)".to_string());
            return result;
        }
    }

    if let Some(file_size) = total_size.filter(|&s| s > SEEK_RANGE_BYTES * 2) {
        let seek_offset = file_size / 2;
        let seek_end = (seek_offset + SEEK_RANGE_BYTES - 1).min(file_size - 1);
        let seek_start = Instant::now();
        let seek_res = tokio::time::timeout(Duration::from_secs(20), async {
            let mut resp = client
                .get(url)
                .header(RANGE, format!("bytes={seek_offset}-{seek_end}"))
                .send()
                .await?
                .error_for_status()?;
            while let Some(chunk) = resp.chunk().await? {
                if !chunk.is_empty() {
                    return Ok::<(), anyhow::Error>(());
                }
            }
            anyhow::bail!("Debrid seek returned empty body")
        })
        .await;
        match seek_res {
            Ok(Ok(())) => result.seek_ms = Some(seek_start.elapsed().as_secs_f64() * 1000.0),
            Ok(Err(e)) => result.error = Some(format!("Debrid seek failed: {e}")),
            Err(_) => result.error = Some("Debrid seek timed out (20s)".to_string()),
        }
    }

    let watch_target = Duration::from_secs(rebuffer_secs);
    let mut resp = match tokio::time::timeout(Duration::from_secs(20), client.get(url).send()).await {
        Ok(Ok(r)) => match r.error_for_status() {
            Ok(ok) => ok,
            Err(e) => {
                result.error = Some(format!("Debrid rebuffer HTTP error: {e}"));
                return result;
            }
        },
        Ok(Err(e)) => {
            result.error = Some(format!("Debrid rebuffer request failed: {e}"));
            return result;
        }
        Err(_) => {
            result.error = Some("Debrid rebuffer connect timed out".to_string());
            return result;
        }
    };

    let watch_start = Instant::now();
    let mut total_bytes: u64 = 0;
    let mut stall_ms = 0.0;
    let mut stall_count = 0usize;
    loop {
        if watch_start.elapsed() >= watch_target {
            break;
        }
        let chunk_start = Instant::now();
        let remaining = watch_target.saturating_sub(watch_start.elapsed());
        match tokio::time::timeout(remaining.max(Duration::from_secs(5)), resp.chunk()).await {
            Ok(Ok(Some(chunk))) => {
                total_bytes += chunk.len() as u64;
                let expected =
                    Duration::from_secs_f64(total_bytes as f64 / target_bytes_per_sec as f64);
                let elapsed = watch_start.elapsed();
                if elapsed < expected {
                    let sleep_for = (expected - elapsed).min(watch_target.saturating_sub(elapsed));
                    if !sleep_for.is_zero() {
                        tokio::time::sleep(sleep_for).await;
                    }
                } else {
                    let chunk_wait_ms = chunk_start.elapsed().as_secs_f64() * 1000.0;
                    if chunk_wait_ms > STALL_THRESHOLD_MS {
                        stall_count += 1;
                        stall_ms += chunk_wait_ms - STALL_THRESHOLD_MS;
                    }
                }
            }
            Ok(Ok(None)) => break,
            Ok(Err(e)) => {
                result.error = Some(format!("Debrid stream read error: {e}"));
                break;
            }
            Err(_) => {
                stall_count += 1;
                stall_ms += chunk_start.elapsed().as_secs_f64() * 1000.0;
                break;
            }
        }
    }

    let watch_ms = watch_start.elapsed().as_secs_f64() * 1000.0;
    result.watch_ms = watch_ms;
    result.stall_ms = stall_ms;
    result.stall_count = stall_count;
    if watch_ms > 0.0 {
        result.rebuffer_ratio_pct = Some((stall_ms / watch_ms) * 100.0);
    }
    result
}

async fn resolve_debrid_suite_target(
    explicit_url: Option<&str>,
) -> Result<Option<(String, Option<String>, Option<f64>)>> {
    if let Some(url) = explicit_url {
        return Ok(Some((url.to_string(), None, None)));
    }
    let Ok(provider_raw) = std::env::var("VELVET_DEBRID_PROVIDER") else {
        return Ok(None);
    };
    let Ok(api_key) = std::env::var("VELVET_DEBRID_API_KEY") else {
        return Ok(None);
    };
    if api_key.trim().is_empty() {
        return Ok(None);
    }
    let provider = DebridProvider::parse(&provider_raw)
        .with_context(|| format!("Unknown VELVET_DEBRID_PROVIDER: {provider_raw}"))?;
    let hash = std::env::var("VELVET_DEBRID_HASH")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| TITLES[0].info_hash.to_string());
    let file_idx = std::env::var("VELVET_DEBRID_FILE_IDX")
        .ok()
        .and_then(|v| v.parse::<usize>().ok());

    let client = DebridClient::new()?;
    let cfg = DebridConfig::new(provider, api_key);
    let t0 = Instant::now();
    let resolved = client.resolve_stream(&cfg, &hash, file_idx, None).await?;
    let resolve_ms = t0.elapsed().as_secs_f64() * 1000.0;
    Ok(Some((
        resolved.direct_url,
        Some(provider.display_name().to_string()),
        Some(resolve_ms),
    )))
}

async fn run_debrid_suite(
    client: &reqwest::Client,
    explicit_url: Option<&str>,
    trials_per_test: usize,
    rebuffer_secs: u64,
) -> Result<Option<DebridReport>> {
    let Some((url, provider, resolve_ms)) = resolve_debrid_suite_target(explicit_url).await? else {
        return Ok(None);
    };

    println!(
        "\n==> Debrid HTTPS Suite (provider={}, resolve={})",
        provider.as_deref().unwrap_or("direct-url"),
        fmt_opt_ms(resolve_ms),
    );

    let mut trials = Vec::with_capacity(trials_per_test);
    for t in 1..=trials_per_test {
        let res = run_http_url_trial(client, &url, t, rebuffer_secs, 500 * 1024).await;
        println!(
            "  debrid trial {t}/{trials_per_test}: ttff={} seek={} rebuffer={} err={}",
            fmt_opt_ms(res.ttff_ms),
            fmt_opt_ms(res.seek_ms),
            fmt_opt_pct(res.rebuffer_ratio_pct),
            res.error.as_deref().unwrap_or("none"),
        );
        trials.push(res);
    }

    let ttffs: Vec<f64> = trials.iter().filter_map(|r| r.ttff_ms).collect();
    let seeks: Vec<f64> = trials.iter().filter_map(|r| r.seek_ms).collect();
    let rebuffers: Vec<f64> = trials.iter().filter_map(|r| r.rebuffer_ratio_pct).collect();

    let ttff_median_ms = median_f64(&ttffs);
    let ttff_p95_ms = percentile_f64(&ttffs, 0.95);
    let seek_median_ms = median_f64(&seeks);
    let rebuffer_median_pct = median_f64(&rebuffers);

    let ttff_pass = ttff_median_ms.is_some_and(|v| v < BUDGET_DEBRID_TTFF_P50_MS);
    let seek_pass = seek_median_ms.is_none_or(|v| v < BUDGET_SEEK_P50_MS);
    let rebuffer_pass = rebuffer_median_pct.is_some_and(|v| v < BUDGET_REBUFFER_PCT);
    let passed = ttff_pass && seek_pass && rebuffer_pass;

    Ok(Some(DebridReport {
        source: url,
        provider,
        resolve_ms,
        ttff_median_ms,
        ttff_p95_ms,
        seek_median_ms,
        rebuffer_median_pct,
        ttff_pass,
        seek_pass,
        rebuffer_pass,
        passed,
        trials,
    }))
}

fn parse_byte_range(range_hdr: &str, total: usize) -> Option<(usize, usize)> {
    let spec = range_hdr.strip_prefix("bytes=")?.split(',').next()?.trim();
    let (start_s, end_s) = spec.split_once('-')?;
    if start_s.is_empty() {
        let suffix: usize = end_s.parse().ok()?;
        if suffix == 0 || total == 0 {
            return None;
        }
        let start = total.saturating_sub(suffix);
        return Some((start, total - 1));
    }
    let start: usize = start_s.parse().ok()?;
    if start >= total {
        return None;
    }
    let end = if end_s.is_empty() {
        total - 1
    } else {
        end_s.parse::<usize>().ok()?.min(total - 1)
    };
    (start <= end).then_some((start, end))
}

async fn serve_smoke_stream(State(payload): State<Bytes>, headers: HeaderMap) -> Response {
    let total = payload.len();
    if let Some(range_val) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        if let Some((start, end)) = parse_byte_range(range_val, total) {
            let chunk = payload.slice(start..=end);
            let len = chunk.len();
            return (
                StatusCode::PARTIAL_CONTENT,
                [
                    (header::ACCEPT_RANGES, "bytes".to_string()),
                    (header::CONTENT_TYPE, "video/x-matroska".to_string()),
                    (header::CONTENT_LENGTH, len.to_string()),
                    (
                        header::CONTENT_RANGE,
                        format!("bytes {start}-{end}/{total}"),
                    ),
                ],
                Body::from(chunk),
            )
                .into_response();
        }
        return (
            StatusCode::RANGE_NOT_SATISFIABLE,
            [(header::CONTENT_RANGE, format!("bytes */{total}"))],
        )
            .into_response();
    }

    (
        StatusCode::OK,
        [
            (header::ACCEPT_RANGES, "bytes".to_string()),
            (header::CONTENT_TYPE, "video/x-matroska".to_string()),
            (header::CONTENT_LENGTH, total.to_string()),
        ],
        Body::from(payload),
    )
        .into_response()
}

fn run_smoke_reco_budget() -> Result<(f64, usize)> {
    const ITEMS: usize = 120;
    const SIGNALS: usize = 250;
    const NOW: u64 = 1_796_900_000;
    let genres_pool: &[&[u64]] = &[&[878, 53], &[16, 35], &[80, 18], &[28, 12]];

    let mut items = Vec::with_capacity(ITEMS);
    let mut features = HashMap::with_capacity(ITEMS);
    for i in 0..ITEMS {
        let id = 10_000 + i as u64;
        let genres = genres_pool[i % genres_pool.len()];
        let media_type = if i % 4 == 2 { "tv" } else { "movie" };
        let item = MediaItem {
            id,
            media_type: media_type.to_string(),
            title: format!("Smoke Title {}", i + 1),
            overview: format!("Synthetic benchmark candidate #{}", i + 1),
            poster_url: None,
            backdrop_url: None,
            release_date: Some("2025-05-01".to_string()),
            year: Some("2025".to_string()),
            rating: 7.2 + ((i % 10) as f64 * 0.15),
            vote_count: 1500 + (i as u64 * 50),
            genre_ids: genres.to_vec(),
            certification: Some("PG-13".to_string()),
            imdb_rating: None,
            imdb_votes: None,
        };
        features.insert(
            (media_type.to_string(), id),
            ItemFeatures {
                media_type: media_type.to_string(),
                media_id: id,
                genre_ids: genres.to_vec(),
                keyword_ids: vec![500 + (i as u64 % 8), 900 + id],
                top_cast_ids: vec![100 + (i as u64 % 5), 200 + (i as u64 % 7)],
                director_ids: vec![50 + (i as u64 % 4)],
                original_language: Some("en".to_string()),
                decade: Some(2020),
                runtime_bucket: Some("medium".to_string()),
            },
        );
        items.push(item);
    }

    let mut signals = Vec::with_capacity(SIGNALS);
    for s in 0..SIGNALS {
        let item = &items[(s * 4) % ITEMS];
        let kind = match s % 5 {
            0 => SignalKind::Completed,
            1 => SignalKind::Love,
            2 => SignalKind::MyList,
            3 => SignalKind::DetailDwell,
            _ => SignalKind::Like,
        };
        signals.push(SignalEvent {
            id: s as i64 + 1,
            profile_id: 1,
            media_type: item.media_type.clone(),
            media_id: item.id,
            kind,
            weight: kind.default_weight(),
            item: Some(item.clone()),
            created_at: NOW.saturating_sub((s as u64 % 30) * 3_600),
        });
    }

    let mut seed_candidates = HashMap::new();
    seed_candidates.insert(
        (items[0].media_type.clone(), items[0].id),
        items.iter().take(40).cloned().map(|it| (it, 0.9)).collect(),
    );

    let base_feed = HomeFeed {
        hero: items.first().cloned(),
        featured: items.iter().take(12).cloned().collect(),
        trending_all: items.iter().take(30).cloned().collect(),
        trending_movies: items.iter().filter(|i| i.media_type == "movie").take(20).cloned().collect(),
        trending_tv: items.iter().filter(|i| i.media_type == "tv").take(20).cloned().collect(),
        top_rated_movies: items.iter().filter(|i| i.media_type == "movie").take(20).cloned().collect(),
        top_rated_tv: items.iter().filter(|i| i.media_type == "tv").take(20).cloned().collect(),
        now_playing: items.iter().take(15).cloned().collect(),
        ..Default::default()
    };

    let input = RecoInput {
        profile_name: "SmokeProfile".to_string(),
        now_unix_secs: NOW,
        local_hour: 20,
        signals,
        hidden_keys: HashSet::new(),
        watched_keys: HashSet::new(),
        continue_watching_keys: HashSet::new(),
        features_by_key: features,
        seed_candidates,
        discover_candidates: items,
        base_feed,
    };

    let t0 = Instant::now();
    let personalized = build_personalized_home(&input);
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let total_rows = personalized.rows.len();
    anyhow::ensure!(total_rows > 0, "smoke reco produced zero personalized rows");
    Ok((elapsed_ms, total_rows))
}

async fn run_smoke_suite(client: &reqwest::Client, json_path: Option<PathBuf>) -> Result<()> {
    let payload = Bytes::from(vec![0xABu8; SMOKE_PAYLOAD_BYTES]);
    let app = Router::new()
        .route("/stream.mkv", get(serve_smoke_stream))
        .with_state(payload);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .context("Failed to bind local smoke HTTP server")?;
    let addr = listener.local_addr()?;
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let server_task = tokio::spawn(async move {
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = shutdown_rx.await;
            })
            .await;
    });

    let stream_url = format!("http://{addr}/stream.mkv");
    println!("Running velvet_bench --smoke (offline local HTTP range + reco budget)");
    let trial = run_http_url_trial(client, &stream_url, 1, 1, 512 * 1024).await;
    let _ = shutdown_tx.send(());
    let _ = server_task.await;

    let (reco_ms, reco_rows) = run_smoke_reco_budget()?;
    let ttff_pass = trial.ttff_ms.is_some_and(|v| v < BUDGET_DEBRID_TTFF_P50_MS);
    let seek_pass = trial.seek_ms.is_some_and(|v| v < BUDGET_SEEK_P50_MS);
    let rebuffer_pass = trial
        .rebuffer_ratio_pct
        .is_some_and(|v| v < BUDGET_REBUFFER_PCT);
    let reco_pass = reco_ms < BUDGET_SMOKE_RECO_MS;
    let http_ok = trial.error.is_none() && ttff_pass && seek_pass && rebuffer_pass;
    let overall_passed = http_ok && reco_pass;

    println!(
        "  smoke HTTP: ttff={} seek={} rebuffer={} err={}",
        fmt_opt_ms(trial.ttff_ms),
        fmt_opt_ms(trial.seek_ms),
        fmt_opt_pct(trial.rebuffer_ratio_pct),
        trial.error.as_deref().unwrap_or("none"),
    );
    println!(
        "  smoke Reco: {reco_ms:.2} ms ({reco_rows} rows, budget < {BUDGET_SMOKE_RECO_MS:.0} ms) -> {}",
        if reco_pass { "PASS" } else { "FAIL" }
    );

    let debrid = DebridReport {
        source: stream_url,
        provider: Some("LocalSmokeHTTP".to_string()),
        resolve_ms: Some(0.0),
        ttff_median_ms: trial.ttff_ms,
        ttff_p95_ms: trial.ttff_ms,
        seek_median_ms: trial.seek_ms,
        rebuffer_median_pct: trial.rebuffer_ratio_pct,
        ttff_pass,
        seek_pass,
        rebuffer_pass,
        passed: http_ok,
        trials: vec![trial],
    };

    if let Some(path) = json_path {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let report = BenchReport {
            quick: false,
            prewarm: false,
            smoke: true,
            trials_per_test: 1,
            rebuffer_secs: 1,
            budgets: Budgets {
                ttff_p50_ms: BUDGET_TTFF_P50_MS,
                ttff_p95_ms: BUDGET_TTFF_P95_MS,
                debrid_ttff_p50_ms: BUDGET_DEBRID_TTFF_P50_MS,
                seek_p50_ms: BUDGET_SEEK_P50_MS,
                rebuffer_ratio_pct: BUDGET_REBUFFER_PCT,
            },
            results: Vec::new(),
            debrid: Some(debrid),
            smoke_reco_ms: Some(reco_ms),
            overall_passed,
        };
        std::fs::write(&path, serde_json::to_string_pretty(&report)?)?;
        println!("Wrote JSON report to {}", path.display());
    }

    anyhow::ensure!(overall_passed, "velvet_bench --smoke failed budget gate");
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let Some(cli) = parse_args()? else {
        return Ok(());
    };

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .build()?;

    if cli.smoke {
        return run_smoke_suite(&client, cli.json_path).await;
    }

    let trials_per_test = if cli.quick { QUICK_TRIALS } else { FULL_TRIALS };
    let rebuffer_secs = if cli.quick {
        QUICK_REBUFFER_SECS
    } else {
        FULL_REBUFFER_SECS
    };
    let titles: &[BenchTitle] = if cli.debrid_only {
        &[]
    } else if cli.quick {
        &TITLES[..1]
    } else {
        TITLES
    };

    println!(
        "Running velvet_bench (quick={}, prewarm={}, trials={}, rebuffer={}s, titles={})",
        cli.quick,
        cli.prewarm,
        trials_per_test,
        rebuffer_secs,
        titles.len()
    );

    let mut results = Vec::with_capacity(titles.len());
    if !titles.is_empty() {
        let cache_root = cli.cache_dir.clone().unwrap_or_else(std::env::temp_dir);
        let cache_dir = cache_root.join(format!("velvet_bench_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&cache_dir);
        let engine = StreamEngine::start(cache_dir.clone(), 0)
            .await
            .context("Failed to start StreamEngine for velvet_bench")?;

        for title in titles {
            println!("\n==> {} ({})", title.name, title.info_hash);
            let mut trials = Vec::with_capacity(trials_per_test);
            for t in 1..=trials_per_test {
                let res = run_trial(&client, &engine, title, t, rebuffer_secs, cli.prewarm).await;
                println!(
                    "  trial {t}/{trials_per_test}: ttff={} seek={} rebuffer={} peers={} err={}",
                    fmt_opt_ms(res.ttff_ms),
                    fmt_opt_ms(res.seek_ms),
                    fmt_opt_pct(res.rebuffer_ratio_pct),
                    res.peers_live,
                    res.error.as_deref().unwrap_or("none"),
                );
                trials.push(res);
            }

            let ttffs: Vec<f64> = trials.iter().filter_map(|r| r.ttff_ms).collect();
            let seeks: Vec<f64> = trials.iter().filter_map(|r| r.seek_ms).collect();
            let rebuffers: Vec<f64> = trials.iter().filter_map(|r| r.rebuffer_ratio_pct).collect();
            let peers: Vec<usize> = trials.iter().map(|r| r.peers_live).collect();

            let ttff_median_ms = median_f64(&ttffs);
            let ttff_p95_ms = percentile_f64(&ttffs, 0.95);
            let seek_median_ms = median_f64(&seeks);
            let rebuffer_median_pct = median_f64(&rebuffers);
            let peers_median = median_usize(&peers);

            let ttff_pass = ttff_median_ms.is_some_and(|v| v < BUDGET_TTFF_P50_MS);
            let ttff_p95_pass = ttff_p95_ms.is_some_and(|v| v < BUDGET_TTFF_P95_MS);
            let seek_pass = seek_median_ms.is_some_and(|v| v < BUDGET_SEEK_P50_MS);
            let rebuffer_pass = rebuffer_median_pct.is_some_and(|v| v < BUDGET_REBUFFER_PCT);
            let passed = ttff_pass && (!cli.prewarm || ttff_p95_pass) && seek_pass && rebuffer_pass;

            results.push(TitleReport {
                name: title.name.to_string(),
                info_hash: title.info_hash.to_string(),
                ttff_median_ms,
                ttff_p95_ms,
                seek_median_ms,
                rebuffer_median_pct,
                peers_median,
                ttff_pass,
                ttff_p95_pass,
                seek_pass,
                rebuffer_pass,
                passed,
                trials,
            });
        }

        engine.stop_all().await;
        drop(engine);
        let _ = std::fs::remove_dir_all(&cache_dir);
    }

    let debrid = run_debrid_suite(
        &client,
        cli.debrid_url.as_deref(),
        trials_per_test,
        rebuffer_secs,
    )
    .await?;
    if debrid.is_none() {
        println!(
            "\nDebrid suite: skipped (pass --debrid-url <url> or set VELVET_DEBRID_PROVIDER + VELVET_DEBRID_API_KEY)"
        );
    }

    let p2p_passed = results.iter().all(|r| r.passed);
    let debrid_passed = debrid.as_ref().is_none_or(|d| d.passed);
    let overall_passed = p2p_passed && debrid_passed && (!results.is_empty() || debrid.is_some());

    println!(
        "\n=== velvet_bench Summary (P2P TTFF p50 < {BUDGET_TTFF_P50_MS:.0}ms / p95 < {BUDGET_TTFF_P95_MS:.0}ms, Debrid p50 < {BUDGET_DEBRID_TTFF_P50_MS:.0}ms, Seek < {BUDGET_SEEK_P50_MS:.0}ms, Rebuffer < {BUDGET_REBUFFER_PCT:.1}%) ==="
    );
    println!(
        "{:<18} | {:>11} | {:>11} | {:>11} | {:>10} | {:>6} | {:>6}",
        "Title", "TTFF p50", "TTFF p95", "Seek p50", "Rebuffer", "Peers", "Gate"
    );
    println!("{}", "-".repeat(90));
    for r in &results {
        println!(
            "{:<18} | {:>11} | {:>11} | {:>11} | {:>10} | {:>6} | {:>6}",
            r.name,
            fmt_opt_ms(r.ttff_median_ms),
            fmt_opt_ms(r.ttff_p95_ms),
            fmt_opt_ms(r.seek_median_ms),
            fmt_opt_pct(r.rebuffer_median_pct),
            r.peers_median,
            if r.passed { "PASS" } else { "FAIL" }
        );
    }
    if let Some(d) = &debrid {
        println!(
            "{:<18} | {:>11} | {:>11} | {:>11} | {:>10} | {:>6} | {:>6}",
            d.provider.as_deref().unwrap_or("Debrid HTTPS"),
            fmt_opt_ms(d.ttff_median_ms),
            fmt_opt_ms(d.ttff_p95_ms),
            fmt_opt_ms(d.seek_median_ms),
            fmt_opt_pct(d.rebuffer_median_pct),
            "-",
            if d.passed { "PASS" } else { "FAIL" }
        );
    }

    let report = BenchReport {
        quick: cli.quick,
        prewarm: cli.prewarm,
        smoke: false,
        trials_per_test,
        rebuffer_secs,
        budgets: Budgets {
            ttff_p50_ms: BUDGET_TTFF_P50_MS,
            ttff_p95_ms: BUDGET_TTFF_P95_MS,
            debrid_ttff_p50_ms: BUDGET_DEBRID_TTFF_P50_MS,
            seek_p50_ms: BUDGET_SEEK_P50_MS,
            rebuffer_ratio_pct: BUDGET_REBUFFER_PCT,
        },
        results,
        debrid,
        smoke_reco_ms: None,
        overall_passed,
    };

    if let Some(json_path) = cli.json_path {
        if let Some(parent) = json_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&report)?;
        std::fs::write(&json_path, json)?;
        println!("\nWrote JSON report to {}", json_path.display());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_args_supports_prewarm_and_debrid_url() {
        let parsed = parse_args_from(
            ["--quick", "--prewarm", "--debrid-url", "https://cdn.example/video.mkv"]
                .into_iter()
                .map(String::from),
        )
        .unwrap()
        .unwrap();
        assert!(parsed.quick);
        assert!(parsed.prewarm);
        assert!(!parsed.smoke);
        assert_eq!(
            parsed.debrid_url.as_deref(),
            Some("https://cdn.example/video.mkv")
        );
    }

    #[test]
    fn parse_args_supports_smoke() {
        let parsed = parse_args_from(["--smoke"].into_iter().map(String::from))
            .unwrap()
            .unwrap();
        assert!(parsed.smoke);
        assert!(!parsed.quick);
        assert!(!parsed.prewarm);
    }

    #[test]
    fn percentile_computes_p50_and_p95_accurately() {
        let vals = [100.0, 200.0, 300.0, 400.0, 1000.0];
        assert_eq!(median_f64(&vals), Some(300.0));
        let p95 = percentile_f64(&vals, 0.95).unwrap();
        assert!((p95 - 880.0).abs() < 1e-6);
    }
}
