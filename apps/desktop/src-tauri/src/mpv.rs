use std::env;
use std::path::PathBuf;
use std::process::Command;

use serde::{Deserialize, Serialize};
use tracing::info;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MpvStatus {
    pub available: bool,
    pub path: Option<String>,
}

/// Auto-detect `mpv.exe` across PATH, project tools dir, Program Files, %LOCALAPPDATA%, and Scoop.
pub fn find_mpv_path() -> Option<PathBuf> {
    // 1. Explicit override via environment variable
    if let Ok(explicit) = env::var("VELVET_MPV_PATH") {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }

    // 2. PATH entries
    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join("mpv.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
            #[cfg(not(windows))]
            {
                let unix_candidate = dir.join("mpv");
                if unix_candidate.is_file() {
                    return Some(unix_candidate);
                }
            }
        }
    }

    let mut candidates: Vec<PathBuf> = Vec::new();

    // 3. Project tools directory (explicit + relative to executable)
    candidates.push(PathBuf::from(r"D:\AI\velvet\tools\mpv\mpv.exe"));
    if let Ok(exe) = env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            candidates.push(exe_dir.join("tools").join("mpv").join("mpv.exe"));
            candidates.push(exe_dir.join("mpv.exe"));
        }
    }

    // 4. Program Files
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(pf) = env::var(var) {
            let base = PathBuf::from(pf);
            candidates.push(base.join("mpv").join("mpv.exe"));
            candidates.push(base.join("mpv.net").join("mpv.exe"));
        }
    }
    candidates.push(PathBuf::from(r"C:\Program Files\mpv\mpv.exe"));
    candidates.push(PathBuf::from(r"C:\Program Files (x86)\mpv\mpv.exe"));

    // 5. %LOCALAPPDATA%
    if let Ok(local_app_data) = env::var("LOCALAPPDATA") {
        let base = PathBuf::from(local_app_data);
        candidates.push(base.join("mpv").join("mpv.exe"));
        candidates.push(base.join("Programs").join("mpv").join("mpv.exe"));
        candidates.push(
            base.join("Microsoft")
                .join("WinGet")
                .join("Links")
                .join("mpv.exe"),
        );
    }

    // 6. Scoop
    if let Ok(scoop_dir) = env::var("SCOOP") {
        let base = PathBuf::from(scoop_dir);
        candidates.push(base.join("shims").join("mpv.exe"));
        candidates.push(base.join("apps").join("mpv").join("current").join("mpv.exe"));
    }
    if let Ok(user_profile) = env::var("USERPROFILE") {
        let scoop = PathBuf::from(user_profile).join("scoop");
        candidates.push(scoop.join("shims").join("mpv.exe"));
        candidates.push(scoop.join("apps").join("mpv").join("current").join("mpv.exe"));
    }

    candidates.into_iter().find(|p| p.is_file())
}

pub fn get_status() -> MpvStatus {
    let found = find_mpv_path();
    MpvStatus {
        available: found.is_some(),
        path: found.map(|p| p.to_string_lossy().into_owned()),
    }
}

pub fn launch(stream_url: &str, title: &str) -> Result<(), String> {
    let mpv_path = find_mpv_path().ok_or_else(|| {
        "mpv.exe not found. Install mpv (e.g. via Scoop or place it at D:\\AI\\velvet\\tools\\mpv\\mpv.exe)."
            .to_string()
    })?;

    info!(path = %mpv_path.display(), title = %title, "Launching MPV player");

    let title_arg = format!("--title={title}");
    Command::new(&mpv_path)
        .args([
            "--hwdec=auto-safe",
            "--force-window=immediate",
            "--keep-open=yes",
            title_arg.as_str(),
            stream_url,
        ])
        .spawn()
        .map_err(|e| format!("Failed to spawn mpv at {}: {e}", mpv_path.display()))?;

    Ok(())
}
