use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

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
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() > MAX_LOG_BYTES {
            let rotated = path.with_extension("log.old");
            let _ = std::fs::remove_file(&rotated);
            if std::fs::rename(path, &rotated).is_err() {
                let _ = OpenOptions::new().write(true).truncate(true).open(path);
            }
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