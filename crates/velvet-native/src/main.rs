#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod avatar_catalog;
mod i18n;
mod icons;
mod images;
mod ladder;
mod motion;
mod mpv_gl;
mod storage;
mod subtitle_renderer;
mod telemetry;
mod theme;
mod ui;

use std::path::PathBuf;

use eframe::egui;

fn load_env_files() {
    let mut candidates = vec![PathBuf::from(".env")];
    if let Ok(exe) = std::env::current_exe() {
        for ancestor in exe.ancestors().take(6) {
            candidates.push(ancestor.join(".env"));
        }
    }
    candidates.push(PathBuf::from(r"D:\AI\velvet\.env"));
    #[cfg(target_os = "linux")]
    {
        if let Some(appdir) = std::env::var_os("APPDIR") {
            candidates.push(PathBuf::from(appdir).join("usr/share/velvet/.env"));
        }
        if let Some(cfg) = dirs::config_dir() {
            candidates.push(cfg.join("Velvet").join(".env"));
        }
    }
    for path in candidates {
        if path.exists() {
            let _ = dotenvy::from_path(&path);
            break;
        }
    }
}

const EMBEDDED_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

fn load_app_icon() -> Option<egui::IconData> {
    if let Ok(img) = image::load_from_memory(EMBEDDED_ICON_PNG) {
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        return Some(egui::IconData {
            rgba: rgba.into_raw(),
            width: w,
            height: h,
        });
    }
    None
}

fn resolve_tmdb_api_key() -> String {
    std::env::var("TMDB_API_KEY")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            option_env!("VELVET_BUNDLED_TMDB_KEY")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

fn main() -> eframe::Result<()> {
    load_env_files();
    telemetry::init_logging();

    let tmdb_api_key = resolve_tmdb_api_key();
    let cache_dir = dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Velvet")
        .join("streams");
    let _ = std::fs::create_dir_all(&cache_dir);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    let handle = rt.handle().clone();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Velvet")
        .with_inner_size([1440.0, 860.0])
        .with_min_inner_size([960.0, 620.0]);
    #[cfg(target_os = "linux")]
    {
        viewport = viewport.with_app_id("io.github.vyrdez.velvet");
    }
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        vsync: true,
        ..Default::default()
    };

    eframe::run_native(
        "Velvet",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::VelvetApp::new(
                cc,
                handle,
                tmdb_api_key,
                cache_dir,
            )))
        }),
    )
}