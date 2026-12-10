use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use reqwest::header::RANGE;
use serde::Serialize;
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
const BUDGET_SEEK_P50_MS: f64 = 1000.0;
const BUDGET_REBUFFER_PCT: f64 = 0.5;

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
    seek_median_ms: Option<f64>,
    rebuffer_median_pct: Option<f64>,
    peers_median: usize,
    ttff_pass: bool,
    seek_pass: bool,
    rebuffer_pass: bool,
    passed: bool,
    trials: Vec<TrialResult>,
}

#[derive(Debug, Serialize)]
struct Budgets {
    ttff_p50_ms: f64,
    seek_p50_ms: f64,
    rebuffer_ratio_pct: f64,
}

#[derive(Debug, Serialize)]
struct BenchReport {
    quick: bool,
    trials_per_test: usize,
    rebuffer_secs: u64,
    budgets: Budgets,
    results: Vec<TitleReport>,
    overall_passed: bool,
}

struct CliArgs {
    quick: bool,
    json_path: Option<PathBuf>,
    cache_dir: Option<PathBuf>,
}

fn parse_args() -> Result<Option<CliArgs>> {
    let mut args = std::env::args().skip(1);
    let mut quick = false;
    let mut json_path = None;
    let mut cache_dir = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--quick" => quick = true,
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
                     --json <path>        Write JSON report with QUALITY_GATES pass/fail\n    \
                     --cache-dir <dir>    Directory for temporary torrent cache (default: temp dir)\n    \
                     -h, --help           Show this help"
                );
                return Ok(None);
            }
            other => anyhow::bail!("Unknown argument: {other}"),
        }
    }

    Ok(Some(CliArgs {
        quick,
        json_path,
        cache_dir,
    }))
}

fn median_f64(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        Some(sorted[mid])
    } else {
        Some((sorted[mid - 1] + sorted[mid]) / 2.0)
    }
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
    title: &BenchTitle,
    trial: usize,
    rebuffer_secs: u64,
    cache_root: &std::path::Path,
) -> TrialResult {
    let cache_dir = cache_root.join(format!(
        "velvet_bench_{}_{}_{}",
        std::process::id(),
        title.info_hash,
        trial
    ));
    let _ = std::fs::remove_dir_all(&cache_dir);

    let engine = match StreamEngine::start(cache_dir.clone(), 0).await {
        Ok(e) => e,
        Err(e) => {
            return TrialResult {
                trial,
                ttff_ms: None,
                seek_ms: None,
                rebuffer_ratio_pct: None,
                stall_count: 0,
                stall_ms: 0.0,
                watch_ms: 0.0,
                peers_live: 0,
                error: Some(format!("StreamEngine::start failed: {e}")),
            };
        }
    };

    let outcome = run_trial_inner(client, &engine, title, trial, rebuffer_secs).await;
    engine.stop_all().await;
    drop(engine);
    let _ = std::fs::remove_dir_all(&cache_dir);
    outcome
}

async fn run_trial_inner(
    client: &reqwest::Client,
    engine: &StreamEngine,
    title: &BenchTitle,
    trial: usize,
    rebuffer_secs: u64,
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

    // 1. TTFF: time from prepare_stream until first TTFF_READ_BYTES are readable over HTTP base_url.
    let ttff_start = Instant::now();
    let info = match tokio::time::timeout(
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

#[tokio::main]
async fn main() -> Result<()> {
    let Some(cli) = parse_args()? else {
        return Ok(());
    };

    let trials_per_test = if cli.quick { QUICK_TRIALS } else { FULL_TRIALS };
    let rebuffer_secs = if cli.quick {
        QUICK_REBUFFER_SECS
    } else {
        FULL_REBUFFER_SECS
    };
    let titles: &[BenchTitle] = if cli.quick { &TITLES[..1] } else { TITLES };

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .build()?;

    println!(
        "Running velvet_bench (quick={}, trials={}, rebuffer={}s, titles={})",
        cli.quick,
        trials_per_test,
        rebuffer_secs,
        titles.len()
    );

    let cache_root = cli.cache_dir.unwrap_or_else(std::env::temp_dir);
    let mut results = Vec::with_capacity(titles.len());
    for title in titles {
        println!("\n==> {} ({})", title.name, title.info_hash);
        let mut trials = Vec::with_capacity(trials_per_test);
        for t in 1..=trials_per_test {
            let res = run_trial(&client, title, t, rebuffer_secs, &cache_root).await;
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
        let seek_median_ms = median_f64(&seeks);
        let rebuffer_median_pct = median_f64(&rebuffers);
        let peers_median = median_usize(&peers);

        let ttff_pass = ttff_median_ms.is_some_and(|v| v < BUDGET_TTFF_P50_MS);
        let seek_pass = seek_median_ms.is_some_and(|v| v < BUDGET_SEEK_P50_MS);
        let rebuffer_pass = rebuffer_median_pct.is_some_and(|v| v < BUDGET_REBUFFER_PCT);
        let passed = ttff_pass && seek_pass && rebuffer_pass;

        results.push(TitleReport {
            name: title.name.to_string(),
            info_hash: title.info_hash.to_string(),
            ttff_median_ms,
            seek_median_ms,
            rebuffer_median_pct,
            peers_median,
            ttff_pass,
            seek_pass,
            rebuffer_pass,
            passed,
            trials,
        });
    }

    let overall_passed = results.iter().all(|r| r.passed);

    println!("\n=== velvet_bench Summary (Budgets: TTFF < {BUDGET_TTFF_P50_MS:.0}ms, Seek < {BUDGET_SEEK_P50_MS:.0}ms, Rebuffer < {BUDGET_REBUFFER_PCT:.1}%) ===");
    println!(
        "{:<18} | {:>11} | {:>11} | {:>10} | {:>6} | {:>6}",
        "Title", "TTFF p50", "Seek p50", "Rebuffer", "Peers", "Gate"
    );
    println!("{}", "-".repeat(76));
    for r in &results {
        println!(
            "{:<18} | {:>11} | {:>11} | {:>10} | {:>6} | {:>6}",
            r.name,
            fmt_opt_ms(r.ttff_median_ms),
            fmt_opt_ms(r.seek_median_ms),
            fmt_opt_pct(r.rebuffer_median_pct),
            r.peers_median,
            if r.passed { "PASS" } else { "FAIL" }
        );
    }

    let report = BenchReport {
        quick: cli.quick,
        trials_per_test,
        rebuffer_secs,
        budgets: Budgets {
            ttff_p50_ms: BUDGET_TTFF_P50_MS,
            seek_p50_ms: BUDGET_SEEK_P50_MS,
            rebuffer_ratio_pct: BUDGET_REBUFFER_PCT,
        },
        results,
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
