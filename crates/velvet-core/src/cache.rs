use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

/// Minimum free disk space required to accept a custom cache folder (256 MB).
pub const MIN_FREE_SPACE_BYTES: u64 = 256 * 1024 * 1024;
/// Upper bound for the image disk cache regardless of total cache limit (1 GB).
pub const MAX_IMAGES_CACHE_CAP_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheUsage {
    pub streams_bytes: u64,
    pub images_bytes: u64,
}

impl CacheUsage {
    pub fn total_bytes(self) -> u64 {
        self.streams_bytes.saturating_add(self.images_bytes)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheBreakdown {
    pub streams_bytes: u64,
    pub images_bytes: u64,
    pub total_bytes: u64,
}

/// Computes the image cache byte cap: `min(10% of max_total_bytes, 1 GB)`.
/// When `max_total_bytes` is `None` (Unlimited), returns `1 GB`.
pub fn images_cache_cap_bytes(max_total_bytes: Option<u64>) -> u64 {
    match max_total_bytes {
        Some(total) => (total / 10).clamp(32 * 1024 * 1024, MAX_IMAGES_CACHE_CAP_BYTES),
        None => MAX_IMAGES_CACHE_CAP_BYTES,
    }
}

/// Computes the streams cache byte cap: `max_total_bytes - images_cap`.
pub fn streams_cache_cap_bytes(max_total_bytes: Option<u64>) -> Option<u64> {
    max_total_bytes.map(|total| {
        let img_cap = images_cache_cap_bytes(Some(total));
        total.saturating_sub(img_cap)
    })
}

/// Returns available free space in bytes for the volume containing `path`.
#[cfg(windows)]
pub fn available_disk_space_bytes(path: &Path) -> Result<u64> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            lp_directory_name: *const u16,
            lp_free_bytes_available_to_caller: *mut u64,
            lp_total_number_of_bytes: *mut u64,
            lp_total_number_of_free_bytes: *mut u64,
        ) -> i32;
    }

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free_avail: u64 = 0;
    let mut total_bytes: u64 = 0;
    let mut total_free: u64 = 0;

    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free_avail,
            &mut total_bytes,
            &mut total_free,
        )
    };
    if ok == 0 {
        bail!(
            "Could not query free disk space for {}",
            path.display()
        );
    }
    Ok(free_avail)
}

#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn available_disk_space_bytes(path: &Path) -> Result<u64> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let mut probe = path;
    while !probe.exists() {
        match probe.parent() {
            Some(p) if !p.as_os_str().is_empty() => probe = p,
            _ => {
                probe = Path::new("/");
                break;
            }
        }
    }

    let c_path = CString::new(probe.as_os_str().as_bytes())
        .with_context(|| format!("Invalid path for statvfs: {}", probe.display()))?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) };
    if rc != 0 {
        return Err(std::io::Error::last_os_error())
            .with_context(|| format!("Could not query free disk space for {}", probe.display()));
    }
    let block_size = if stat.f_frsize > 0 {
        stat.f_frsize as u64
    } else {
        stat.f_bsize as u64
    };
    Ok((stat.f_bavail as u64).saturating_mul(block_size))
}

#[cfg(not(any(windows, target_os = "linux", target_os = "android")))]
pub fn available_disk_space_bytes(_path: &Path) -> Result<u64> {
    // Non-Windows fallback: allow validation to proceed on write probe.
    Ok(u64::MAX)
}

/// Validates that `root` can be created, written to, and has at least `MIN_FREE_SPACE_BYTES` free.
/// Returns the available free space in bytes on success.
pub fn validate_cache_dir(root: &Path) -> Result<u64> {
    fs::create_dir_all(root)
        .with_context(|| format!("Cannot create cache folder {}", root.display()))?;

    let probe = root.join(format!(".velvet_write_probe_{}", std::process::id()));
    fs::write(&probe, b"velvet-cache-probe")
        .with_context(|| format!("Cache folder is not writable: {}", root.display()))?;
    let _ = fs::remove_file(&probe);

    let free = available_disk_space_bytes(root)?;
    if free < MIN_FREE_SPACE_BYTES {
        bail!(
            "Not enough free space in {} ({:.0} MB available, at least 256 MB required)",
            root.display(),
            free as f64 / (1024.0 * 1024.0)
        );
    }
    Ok(free)
}

/// Computes total disk usage for `<root>/streams` and `<root>/images`.
pub fn compute_cache_usage(root: &Path) -> CacheUsage {
    CacheUsage {
        streams_bytes: dir_size_bytes(&root.join("streams")),
        images_bytes: dir_size_bytes(&root.join("images")),
    }
}

/// Returns a breakdown of disk usage for `<base_dir>/streams`, `<base_dir>/images`, and their total.
pub fn cache_size_breakdown(base_dir: &Path) -> CacheBreakdown {
    let usage = compute_cache_usage(base_dir);
    CacheBreakdown {
        streams_bytes: usage.streams_bytes,
        images_bytes: usage.images_bytes,
        total_bytes: usage.total_bytes(),
    }
}

/// Evicts files inside `dir` (recursively) whose modification time is older than `ttl_hours` hours.
/// When `ttl_hours == 0` ("Forever"), no files are deleted and `Ok(0)` is returned.
pub fn evict_expired_entries(dir: &Path, ttl_hours: u32) -> std::io::Result<usize> {
    if ttl_hours == 0 || !dir.exists() {
        return Ok(0);
    }
    let ttl = Duration::from_secs(u64::from(ttl_hours).saturating_mul(3600));
    let now = SystemTime::now();
    evict_expired_recursive(dir, now, ttl)
}

fn evict_expired_recursive(dir: &Path, now: SystemTime, ttl: Duration) -> std::io::Result<usize> {
    let mut removed = 0usize;
    for entry_res in fs::read_dir(dir)? {
        let Ok(entry) = entry_res else {
            continue;
        };
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            removed += evict_expired_recursive(&path, now, ttl)?;
            let is_empty = fs::read_dir(&path)
                .map(|mut it| it.next().is_none())
                .unwrap_or(false);
            if is_empty
                && meta
                    .modified()
                    .ok()
                    .and_then(|m| now.duration_since(m).ok())
                    .is_some_and(|age| age >= ttl)
            {
                let _ = fs::remove_dir(&path);
            }
        } else if meta.is_file() {
            let expired = meta
                .modified()
                .ok()
                .and_then(|m| now.duration_since(m).ok())
                .is_some_and(|age| age >= ttl);
            if expired && fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    Ok(removed)
}

pub fn dir_size_bytes(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0_u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(meta) = entry.metadata() {
            if meta.is_dir() {
                total = total.saturating_add(dir_size_bytes(&path));
            } else if meta.is_file() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

struct EntryInfo {
    path: PathBuf,
    is_dir: bool,
    size: u64,
    modified: SystemTime,
}

fn is_protected(path: &Path, protected_substrings: &[String]) -> bool {
    if protected_substrings.is_empty() {
        return false;
    }
    let lowered = path.to_string_lossy().to_lowercase();
    protected_substrings
        .iter()
        .filter(|s| !s.is_empty())
        .any(|needle| lowered.contains(&needle.to_lowercase()))
}

/// Evicts oldest-modified top-level entries in `dir` (files or subdirectories) until total size
/// is `<= max_bytes`. Never touches any entry whose path matches `protected_substrings`.
/// Returns total bytes freed.
pub fn evict_lru_entries(dir: &Path, max_bytes: u64, protected_substrings: &[String]) -> u64 {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return 0;
    };

    let mut entries: Vec<EntryInfo> = Vec::new();
    let mut total_bytes: u64 = 0;

    for entry in read_dir.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let is_dir = meta.is_dir();
        let size = if is_dir {
            dir_size_bytes(&path)
        } else {
            meta.len()
        };
        total_bytes = total_bytes.saturating_add(size);

        if is_protected(&path, protected_substrings) {
            continue;
        }

        let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        entries.push(EntryInfo {
            path,
            is_dir,
            size,
            modified,
        });
    }

    if total_bytes <= max_bytes {
        return 0;
    }

    // Oldest first (LRU by mtime)
    entries.sort_by_key(|e| e.modified);

    let mut freed = 0_u64;
    for entry in entries {
        if total_bytes.saturating_sub(freed) <= max_bytes {
            break;
        }
        let removed = if entry.is_dir {
            fs::remove_dir_all(&entry.path).is_ok()
        } else {
            fs::remove_file(&entry.path).is_ok()
        };
        if removed {
            freed = freed.saturating_add(entry.size);
        }
    }
    freed
}

/// Clears all non-protected entries in `<root>/streams` and `<root>/images`.
/// Returns total bytes freed.
pub fn clear_cache_root(root: &Path, protected_substrings: &[String]) -> u64 {
    let freed_streams = evict_lru_entries(&root.join("streams"), 0, protected_substrings);
    let freed_images = evict_lru_entries(&root.join("images"), 0, &[]);
    freed_streams.saturating_add(freed_images)
}

/// Moves `streams/` and `images/` from `old_root` into `new_root`, falling back to recursive
/// copy + delete across volumes when `fs::rename` fails.
pub fn move_cache_subdirs(old_root: &Path, new_root: &Path) -> Result<()> {
    if old_root == new_root {
        return Ok(());
    }
    fs::create_dir_all(new_root)
        .with_context(|| format!("Failed to create new cache folder {}", new_root.display()))?;

    for sub in ["streams", "images"] {
        let src = old_root.join(sub);
        let dst = new_root.join(sub);
        if !src.exists() {
            let _ = fs::create_dir_all(&dst);
            continue;
        }
        if dst.exists() || fs::rename(&src, &dst).is_err() {
            copy_dir_recursive(&src, &dst)?;
            let _ = fs::remove_dir_all(&src);
        }
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    let Ok(entries) = fs::read_dir(src) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if let Ok(meta) = entry.metadata() {
            if meta.is_dir() {
                copy_dir_recursive(&src_path, &dst_path)?;
            } else if meta.is_file() {
                let _ = fs::copy(&src_path, &dst_path);
            }
        }
    }
    Ok(())
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    use std::time::Duration;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("velvet_cache_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn images_cap_respects_10_percent_and_1gb_ceiling() {
        assert_eq!(images_cache_cap_bytes(Some(5 * 1024 * 1024 * 1024)), 512 * 1024 * 1024);
        assert_eq!(images_cache_cap_bytes(Some(50 * 1024 * 1024 * 1024)), MAX_IMAGES_CACHE_CAP_BYTES);
        assert_eq!(images_cache_cap_bytes(None), MAX_IMAGES_CACHE_CAP_BYTES);
    }

    #[test]
    fn lru_eviction_deletes_oldest_and_protects_active_stream() {
        let dir = temp_test_dir("lru");
        let oldest = dir.join("old_inactive.bin");
        let active = dir.join("active_stream_hash.bin");
        let newest = dir.join("recent_inactive.bin");

        fs::write(&oldest, vec![1u8; 4096]).unwrap();
        thread::sleep(Duration::from_millis(30));
        fs::write(&active, vec![2u8; 4096]).unwrap();
        thread::sleep(Duration::from_millis(30));
        fs::write(&newest, vec![3u8; 4096]).unwrap();

        let freed = evict_lru_entries(&dir, 8192, &["active_stream_hash".to_owned()]);
        assert_eq!(freed, 4096);
        assert!(!oldest.exists(), "oldest inactive file must be evicted first");
        assert!(active.exists(), "protected active stream must never be evicted");
        assert!(newest.exists(), "newest file within cap must be retained");

        // Evict down to 0 — active must still survive
        let freed2 = evict_lru_entries(&dir, 0, &["active_stream_hash".to_owned()]);
        assert_eq!(freed2, 4096);
        assert!(active.exists());
        assert!(!newest.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_size_breakdown_and_evict_expired_entries_work() {
        let base = temp_test_dir("ttl_breakdown");
        let streams = base.join("streams");
        let images = base.join("images");
        fs::create_dir_all(&streams).unwrap();
        fs::create_dir_all(&images).unwrap();

        let old_stream = streams.join("old_movie.mkv");
        let fresh_stream = streams.join("fresh_movie.mkv");
        let old_img = images.join("old_poster.jpg");

        fs::write(&old_stream, vec![1u8; 2048]).unwrap();
        fs::write(&fresh_stream, vec![2u8; 4096]).unwrap();
        fs::write(&old_img, vec![3u8; 1024]).unwrap();

        let breakdown = cache_size_breakdown(&base);
        assert_eq!(breakdown.streams_bytes, 6144);
        assert_eq!(breakdown.images_bytes, 1024);
        assert_eq!(breakdown.total_bytes, 7168);

        // Backdate old files by 48 hours
        let old_time = SystemTime::now() - Duration::from_secs(48 * 3600);
        fs::OpenOptions::new()
            .write(true)
            .open(&old_stream)
            .unwrap()
            .set_modified(old_time)
            .unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&old_img)
            .unwrap()
            .set_modified(old_time)
            .unwrap();

        // ttl_hours == 0 means Forever -> deletes nothing
        assert_eq!(evict_expired_entries(&base, 0).unwrap(), 0);
        assert!(old_stream.exists());
        assert!(old_img.exists());

        // ttl_hours == 24 deletes the two 48h-old files, keeps fresh file
        assert_eq!(evict_expired_entries(&base, 24).unwrap(), 2);
        assert!(!old_stream.exists());
        assert!(!old_img.exists());
        assert!(fresh_stream.exists());

        let after = cache_size_breakdown(&base);
        assert_eq!(after.streams_bytes, 4096);
        assert_eq!(after.images_bytes, 0);
        assert_eq!(after.total_bytes, 4096);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn validate_and_move_cache_subdirs_work() {
        let src = temp_test_dir("move_src");
        let dst = temp_test_dir("move_dst");
        fs::create_dir_all(src.join("streams")).unwrap();
        fs::create_dir_all(src.join("images")).unwrap();
        fs::write(src.join("streams").join("a.mkv"), vec![0u8; 1024]).unwrap();
        fs::write(src.join("images").join("b.img"), vec![0u8; 512]).unwrap();

        assert!(validate_cache_dir(&dst).is_ok());
        move_cache_subdirs(&src, &dst).unwrap();

        let usage = compute_cache_usage(&dst);
        assert_eq!(usage.streams_bytes, 1024);
        assert_eq!(usage.images_bytes, 512);
        assert_eq!(usage.total_bytes(), 1536);

        let _ = fs::remove_dir_all(&src);
        let _ = fs::remove_dir_all(&dst);
    }
}