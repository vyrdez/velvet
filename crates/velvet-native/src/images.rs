use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

use crate::motion::{ease_out_quint, progress};

struct DecodedImage {
    url: String,
    image: ColorImage,
}

struct CachedTexture {
    handle: TextureHandle,
    loaded_at: Instant,
}

/// Non-blocking async image loader with GPU texture cache and smooth 180ms fade-in.
pub struct ImageCache {
    textures: HashMap<String, CachedTexture>,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
    tx: Sender<DecodedImage>,
    rx: Receiver<DecodedImage>,
    http: reqwest::Client,
    runtime: tokio::runtime::Handle,
}

impl ImageCache {
    pub fn new(runtime: tokio::runtime::Handle) -> Self {
        let (tx, rx) = mpsc::channel();
        let http = reqwest::Client::builder()
            .user_agent("VelvetNative/0.1")
            .build()
            .expect("http client");
        Self {
            textures: HashMap::new(),
            in_flight: HashSet::new(),
            failed: HashSet::new(),
            tx,
            rx,
            http,
            runtime,
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        let mut uploaded = 0;
        while uploaded < 6 {
            match self.rx.try_recv() {
                Ok(decoded) => {
                    self.in_flight.remove(&decoded.url);
                    let handle = ctx.load_texture(
                        decoded.url.clone(),
                        decoded.image,
                        TextureOptions::LINEAR,
                    );
                    self.textures.insert(
                        decoded.url,
                        CachedTexture {
                            handle,
                            loaded_at: Instant::now(),
                        },
                    );
                    uploaded += 1;
                }
                Err(_) => break,
            }
        }
        if uploaded > 0 {
            ctx.request_repaint();
        }
    }

    pub fn get_or_load(&mut self, ctx: &egui::Context, url: &str) -> Option<(egui::TextureId, egui::Vec2, f32)> {
        if let Some(entry) = self.textures.get(url) {
            let p = progress(entry.loaded_at.elapsed().as_secs_f32(), 0.18);
            if p < 1.0 {
                ctx.request_repaint();
            }
            let alpha = ease_out_quint(p);
            let size = entry.handle.size_vec2();
            return Some((entry.handle.id(), size, alpha));
        }

        if !self.in_flight.contains(url) && !self.failed.contains(url) {
            self.in_flight.insert(url.to_owned());
            let url_owned = url.to_owned();
            let http = self.http.clone();
            let tx = self.tx.clone();
            let ctx_clone = ctx.clone();
            self.runtime.spawn(async move {
                if let Ok(resp) = http.get(&url_owned).send().await {
                    if let Ok(bytes) = resp.bytes().await {
                        let decoded = tokio::task::spawn_blocking(move || {
                            image::load_from_memory(&bytes).ok().map(|img| {
                                let rgba = img.to_rgba8();
                                let size = [rgba.width() as usize, rgba.height() as usize];
                                ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())
                            })
                        })
                        .await
                        .ok()
                        .flatten();

                        if let Some(color_img) = decoded {
                            let _ = tx.send(DecodedImage {
                                url: url_owned,
                                image: color_img,
                            });
                            ctx_clone.request_repaint();
                        }
                    }
                }
            });
        }

        None
    }
}

pub fn cover_uv(img_size: egui::Vec2, target_size: egui::Vec2) -> egui::Rect {
    if img_size.x <= 0.0 || img_size.y <= 0.0 || target_size.x <= 0.0 || target_size.y <= 0.0 {
        return egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0));
    }
    let img_aspect = img_size.x / img_size.y;
    let target_aspect = target_size.x / target_size.y;
    if img_aspect > target_aspect {
        let keep = target_aspect / img_aspect;
        let margin = (1.0 - keep) * 0.5;
        egui::Rect::from_min_max(egui::Pos2::new(margin, 0.0), egui::Pos2::new(1.0 - margin, 1.0))
    } else {
        let keep = img_aspect / target_aspect;
        let margin = (1.0 - keep) * 0.5;
        egui::Rect::from_min_max(egui::Pos2::new(0.0, margin), egui::Pos2::new(1.0, 1.0 - margin))
    }
}