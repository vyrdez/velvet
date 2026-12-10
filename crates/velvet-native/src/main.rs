#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod icons;
mod images;
mod motion;
mod mpv_gl;
mod storage;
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
    for path in candidates {
        if path.exists() {
            let _ = dotenvy::from_path(&path);
            break;
        }
    }
}

fn load_app_icon() -> Option<egui::IconData> {
    let mut candidates = vec![
        PathBuf::from(r"D:\AI\velvet\apps\desktop\src-tauri\icons\icon.png"),
        PathBuf::from("apps/desktop/src-tauri/icons/icon.png"),
    ];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.insert(0, dir.join("icon.png"));
        }
    }
    for p in candidates {
        if let Ok(bytes) = std::fs::read(&p) {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                return Some(egui::IconData {
                    rgba: rgba.into_raw(),
                    width: w,
                    height: h,
                });
            }
        }
    }
    None
}

fn main() -> eframe::Result<()> {
    load_env_files();

    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "velvet_native=info,velvet_core=info".into()),
        )
        .try_init();

    let tmdb_api_key = std::env::var("TMDB_API_KEY").unwrap_or_default();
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