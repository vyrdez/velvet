use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tracing_subscriber::fmt::MakeWriter;

const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Clone)]
struct DualLogWriter {
    files: Arc<Mutex<Vec<File>>>,
}

struct DualLogGuard {
    files: Arc<Mutex<Vec<File>>>,
}

impl Write for DualLogGuard {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let _ = io::stderr().write_all(buf);
        if let Ok(mut guard) = self.files.lock() {
            for f in guard.iter_mut() {
                let _ = f.write_all(buf);
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let _ = io::stderr().flush();
        if let Ok(mut guard) = self.files.lock() {
            for f in guard.iter_mut() {
                let _ = f.flush();
            }
        }
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for DualLogWriter {
    type Writer = DualLogGuard;

    fn make_writer(&'a self) -> Self::Writer {
        DualLogGuard {
            files: Arc::clone(&self.files),
        }
    }
}

fn open_rotated_log(path: &Path) -> Option<File> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(meta) = std::fs::metadata(path)
        && meta.len() > MAX_LOG_BYTES
    {
        let rotated = path.with_extension("log.old");
        let _ = std::fs::remove_file(&rotated);
        if std::fs::rename(path, &rotated).is_err() {
            let _ = OpenOptions::new().write(true).truncate(true).open(path);
        }
    }
    OpenOptions::new().create(true).append(true).open(path).ok()
}

fn collect_log_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let appdata_log = dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Velvet")
        .join("velvet.log");
    paths.push(appdata_log);

    let dev_root = Path::new(r"D:\AI\velvet");
    let running_from_dev = std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().to_lowercase().starts_with(r"d:\ai\velvet"))
        .unwrap_or(false)
        || std::env::current_dir()
            .ok()
            .map(|p| p.to_string_lossy().to_lowercase().starts_with(r"d:\ai\velvet"))
            .unwrap_or(false);

    if running_from_dev && dev_root.is_dir() {
        let dev_log = dev_root.join("velvet.log");
        if !paths.iter().any(|p| p == &dev_log) {
            paths.push(dev_log);
        }
    }
    paths
}

pub fn init_logging() {
    let paths = collect_log_paths();
    let mut files = Vec::new();
    for p in &paths {
        if let Some(f) = open_rotated_log(p) {
            files.push(f);
        }
    }

    let writer = DualLogWriter {
        files: Arc::new(Mutex::new(files)),
    };

    let _ = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_target(true)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "velvet=info,velvet_native=info,velvet_core=info".into()),
        )
        .with_writer(writer)
        .try_init();

    tracing::info!(log_files = ?paths, "Velvet telemetry initialized");
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum MetricEvent {
    ColdStart {
        ts_ms: u64,
        duration_ms: u64,
    },
    Frame {
        ts_ms: u64,
        window_secs: f32,
        count: u32,
        p50_ms: f32,
        p95_ms: f32,
        p99_ms: f32,
    },
    Ttff {
        ts_ms: u64,
        title: String,
        quality: String,
        duration_ms: u64,
    },
    Rebuffer {
        ts_ms: u64,
        title: String,
        quality: String,
        duration_ms: u64,
    },
    RamRss {
        ts_ms: u64,
        rss_bytes: u64,
        rss_mb: f64,
    },
}

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(windows)]
mod win_mem {
    use std::mem::size_of;

    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
    }

    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(
            process: isize,
            ppsmemcounters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    pub fn process_rss_bytes() -> Option<u64> {
        // SAFETY: `ProcessMemoryCounters` matches Win32 `PROCESS_MEMORY_COUNTERS` and `cb` is set to its size.
        unsafe {
            let mut pmc = std::mem::zeroed::<ProcessMemoryCounters>();
            pmc.cb = size_of::<ProcessMemoryCounters>() as u32;
            let handle = GetCurrentProcess();
            if GetProcessMemoryInfo(handle, &mut pmc, pmc.cb) != 0 {
                Some(pmc.working_set_size as u64)
            } else {
                None
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod win_mem {
    pub fn process_rss_bytes() -> Option<u64> {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("VmRSS:") {
                let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
                return Some(kb.saturating_mul(1024));
            }
        }
        None
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod win_mem {
    pub fn process_rss_bytes() -> Option<u64> {
        None
    }
}

pub fn process_rss_bytes() -> Option<u64> {
    win_mem::process_rss_bytes()
}

pub fn process_rss_mb() -> Option<f64> {
    process_rss_bytes().map(|b| b as f64 / (1024.0 * 1024.0))
}

pub fn default_metrics_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Velvet")
        .join("metrics.jsonl")
}

pub struct MetricsSink {
    tx: SyncSender<String>,
}

impl MetricsSink {
    pub fn new(path: PathBuf) -> Self {
        let (tx, rx) = mpsc::sync_channel::<String>(1024);
        let _ = std::thread::Builder::new()
            .name("velvet-metrics".to_owned())
            .spawn(move || {
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) else {
                    return;
                };
                let mut writer = BufWriter::new(file);
                while let Ok(first) = rx.recv() {
                    let _ = writeln!(writer, "{first}");
                    while let Ok(next) = rx.try_recv() {
                        let _ = writeln!(writer, "{next}");
                    }
                    let _ = writer.flush();
                }
            });
        Self { tx }
    }

    /// Non-blocking enqueue onto the dedicated metrics writer thread.
    pub fn record(&self, event: &MetricEvent) {
        if let Ok(line) = serde_json::to_string(event) {
            let _ = self.tx.try_send(line);
        }
    }
}

static METRICS_SINK: OnceLock<MetricsSink> = OnceLock::new();

pub fn metrics_sink() -> &'static MetricsSink {
    METRICS_SINK.get_or_init(|| MetricsSink::new(default_metrics_path()))
}

pub fn record_metric(event: &MetricEvent) {
    metrics_sink().record(event);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_all_metric_events_as_jsonl() {
        let cases = [
            (
                MetricEvent::ColdStart {
                    ts_ms: 1_700_000_000_000,
                    duration_ms: 412,
                },
                "\"event\":\"cold_start\"",
            ),
            (
                MetricEvent::Frame {
                    ts_ms: 1_700_000_001_000,
                    window_secs: 5.0,
                    count: 300,
                    p50_ms: 4.2,
                    p95_ms: 8.1,
                    p99_ms: 12.4,
                },
                "\"event\":\"frame\"",
            ),
            (
                MetricEvent::Ttff {
                    ts_ms: 1_700_000_002_000,
                    title: "Big Buck Bunny".to_owned(),
                    quality: "1080p".to_owned(),
                    duration_ms: 890,
                },
                "\"event\":\"ttff\"",
            ),
            (
                MetricEvent::Rebuffer {
                    ts_ms: 1_700_000_003_000,
                    title: "Big Buck Bunny".to_owned(),
                    quality: "4K".to_owned(),
                    duration_ms: 1250,
                },
                "\"event\":\"rebuffer\"",
            ),
            (
                MetricEvent::RamRss {
                    ts_ms: 1_700_000_004_000,
                    rss_bytes: 256 * 1024 * 1024,
                    rss_mb: 256.0,
                },
                "\"event\":\"ram_rss\"",
            ),
        ];

        for (ev, expected_tag) in cases {
            let json = serde_json::to_string(&ev).expect("serialize MetricEvent");
            assert!(json.contains(expected_tag), "missing {expected_tag} in {json}");
            assert!(!json.contains('\n'), "JSONL line must be single-line: {json}");
            let roundtrip: MetricEvent =
                serde_json::from_str(&json).expect("deserialize MetricEvent");
            assert_eq!(roundtrip, ev);
        }
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn reads_nonzero_process_rss_on_windows() {
        let rss = process_rss_bytes().expect("process_rss_bytes should succeed");
        assert!(rss > 0);
    }

    #[test]
    fn metrics_sink_writes_jsonl_off_caller_thread() {
        let path = std::env::temp_dir().join(format!(
            "velvet_metrics_test_{}_{}.jsonl",
            std::process::id(),
            now_unix_ms()
        ));
        let _ = std::fs::remove_file(&path);
        {
            let sink = MetricsSink::new(path.clone());
            sink.record(&MetricEvent::ColdStart {
                ts_ms: 1234,
                duration_ms: 350,
            });
            drop(sink);
        }
        // Give the background thread a moment to flush and exit after channel close.
        for _ in 0..50 {
            if let Ok(content) = std::fs::read_to_string(&path)
                && content.contains("\"cold_start\"")
            {
                let _ = std::fs::remove_file(&path);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        let _ = std::fs::remove_file(&path);
        panic!("metrics sink did not write expected JSONL line: {content}");
    }
}