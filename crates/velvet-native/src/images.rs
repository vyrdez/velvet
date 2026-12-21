use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, RwLock};
use std::time::Instant;

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use image::imageops::FilterType;

use crate::motion::{DurationToken, ease_out_quint, is_reduced_motion, progress};

/// Max width for off-thread pre-blurred ambient backdrop textures (`M1-motion-layout-engine.md`).
const PREBLUR_MAX_WIDTH: u32 = 320;
const PREBLUR_RADIUS: usize = 8;

/// Max decoded width caps before GPU upload (sharp 4K backdrops on 4K HiDPI, 1080p cap otherwise, native w500 posters).
pub const MAX_POSTER_DECODE_W: u32 = 500;
pub const MAX_BACKDROP_DECODE_W: u32 = 3840;
pub const MAX_BACKDROP_DECODE_W_1080P: u32 = 1920;
pub const BACKDROP_4K_VIEWPORT_MIN_W: f32 = 2400.0;
/// Bounded GPU-resident texture count with current/previous frame protection.
pub const MAX_RESIDENT_TEXTURES: usize = 768;

struct DecodedImage {
    key: String,
    image: Option<ColorImage>,
    dominant_color: Option<egui::Color32>,
    from_disk_cache: bool,
}

struct CachedTexture {
    handle: TextureHandle,
    dominant_color: Option<egui::Color32>,
    loaded_at: Instant,
    /// When `true`, texture is already warm in memory and renders at full alpha (`0ms`).
    settled: bool,
    last_used_frame: u64,
    last_used_seq: u64,
}

/// Non-blocking async image loader with disk cache (`<cache_root>/images/`), LRU cap,
/// off-thread pre-blurred backdrop generation (`<= 320px` wide), and `180ms` (`100ms` reduced)
/// first-decode fade-in.
pub struct ImageCache {
    textures: HashMap<String, CachedTexture>,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
    frame_seq: u64,
    access_seq: u64,
    tx: Sender<DecodedImage>,
    rx: Receiver<DecodedImage>,
    http: reqwest::Client,
    runtime: tokio::runtime::Handle,
    disk_dir: Arc<RwLock<PathBuf>>,
    max_disk_bytes: Arc<AtomicU64>,
    writes_since_prune: Arc<AtomicU64>,
}

impl ImageCache {
    pub fn new(runtime: tokio::runtime::Handle, images_dir: PathBuf, max_disk_bytes: u64) -> Self {
        let _ = std::fs::create_dir_all(&images_dir);
        let (tx, rx) = mpsc::channel();
        let http = reqwest::Client::builder()
            .user_agent("VelvetNative/0.1")
            .build()
            .expect("http client");
        Self {
            textures: HashMap::new(),
            in_flight: HashSet::new(),
            failed: HashSet::new(),
            frame_seq: 1,
            access_seq: 0,
            tx,
            rx,
            http,
            runtime,
            disk_dir: Arc::new(RwLock::new(images_dir)),
            max_disk_bytes: Arc::new(AtomicU64::new(max_disk_bytes)),
            writes_since_prune: Arc::new(AtomicU64::new(0)),
        }
    }

    fn next_access_seq(&mut self) -> u64 {
        self.access_seq = self.access_seq.saturating_add(1);
        self.access_seq
    }

    #[allow(dead_code)]
    pub fn resident_texture_count(&self) -> usize {
        self.textures.len()
    }

    /// Evicts oldest unused GPU `TextureHandle` entries down to `max_resident`,
    /// never evicting textures touched in the current or immediately preceding frame.
    pub fn evict_lru_to(&mut self, max_resident: usize) -> usize {
        if self.textures.len() <= max_resident {
            return 0;
        }
        let protect_from_frame = self.frame_seq.saturating_sub(1);
        let mut evictable: Vec<(String, u64)> = self
            .textures
            .iter()
            .filter(|(_, entry)| entry.last_used_frame < protect_from_frame)
            .map(|(key, entry)| (key.clone(), entry.last_used_seq))
            .collect();
        evictable.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));

        let to_evict = self
            .textures
            .len()
            .saturating_sub(max_resident)
            .min(evictable.len());
        for (key, _) in evictable.into_iter().take(to_evict) {
            self.textures.remove(&key);
        }
        to_evict
    }

    /// Updates the disk cache folder and byte cap (`min(10%, 1 GB)`).
    pub fn set_cache_config(&mut self, images_dir: PathBuf, max_disk_bytes: u64) {
        let _ = std::fs::create_dir_all(&images_dir);
        if let Ok(mut guard) = self.disk_dir.write() {
            *guard = images_dir.clone();
        }
        self.max_disk_bytes.store(max_disk_bytes, Ordering::Relaxed);
        self.runtime.spawn_blocking(move || {
            let _ = velvet_core::cache::evict_lru_entries(&images_dir, max_disk_bytes, &[]);
        });
    }

    /// Resets transient failed-URL markers after cache clear or network recovery.
    pub fn clear_failures(&mut self) {
        self.failed.clear();
    }

    pub fn is_failed(&self, url: &str) -> bool {
        self.failed.contains(url)
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        self.frame_seq = self.frame_seq.saturating_add(1);
        let mut uploaded = 0;
        let mut settled_failed = false;
        while uploaded < 6 {
            match self.rx.try_recv() {
                Ok(decoded) => {
                    self.in_flight.remove(&decoded.key);
                    let Some(image) = decoded.image else {
                        self.failed.insert(decoded.key);
                        settled_failed = true;
                        continue;
                    };
                    let handle = ctx.load_texture(
                        decoded.key.clone(),
                        image,
                        TextureOptions::LINEAR,
                    );
                    let seq = self.next_access_seq();
                    self.textures.insert(
                        decoded.key,
                        CachedTexture {
                            handle,
                            dominant_color: decoded.dominant_color,
                            loaded_at: Instant::now(),
                            settled: decoded.from_disk_cache,
                            last_used_frame: self.frame_seq,
                            last_used_seq: seq,
                        },
                    );
                    uploaded += 1;
                }
                Err(_) => break,
            }
        }
        self.evict_lru_to(MAX_RESIDENT_TEXTURES);
        if uploaded > 0 || settled_failed {
            ctx.request_repaint();
        }
    }

    /// Returns the precomputed ambient dominant color for an already-loaded image URL.
    #[allow(dead_code)]
    pub fn dominant_color(&self, url: &str) -> Option<egui::Color32> {
        self.textures.get(url).and_then(|t| t.dominant_color)
    }

    /// Fetches/decodes an image off-thread and returns `(TextureId, size, alpha)`.
    /// First decode fades in over `180ms` (`100ms` reduced motion); once settled, returns `1.0` with `0` repaints.
    pub fn get_or_load(
        &mut self,
        ctx: &egui::Context,
        url: &str,
    ) -> Option<(egui::TextureId, egui::Vec2, f32)> {
        self.get_or_load_internal(ctx, url, false)
    }

    /// Fetches/decodes and pre-blurs a downsampled (`<= 320px` wide) ambient backdrop off the UI thread.
    #[allow(dead_code)]
    pub fn get_or_load_blurred(
        &mut self,
        ctx: &egui::Context,
        url: &str,
    ) -> Option<(egui::TextureId, egui::Vec2, f32)> {
        self.get_or_load_internal(ctx, url, true)
    }

    fn get_or_load_internal(
        &mut self,
        ctx: &egui::Context,
        url: &str,
        blurred: bool,
    ) -> Option<(egui::TextureId, egui::Vec2, f32)> {
        let key = if blurred {
            format!("blur::{url}")
        } else {
            url.to_owned()
        };

        if self.textures.contains_key(&key) {
            let seq = self.next_access_seq();
            let frame = self.frame_seq;
            let entry = self.textures.get_mut(&key).expect("checked contains_key");
            entry.last_used_frame = frame;
            entry.last_used_seq = seq;
            let size = entry.handle.size_vec2();
            if entry.settled {
                return Some((entry.handle.id(), size, 1.0));
            }
            let fade_secs = if is_reduced_motion(ctx) {
                DurationToken::IMAGE_FADE_REDUCED
            } else {
                DurationToken::IMAGE_FADE
            };
            let p = progress(entry.loaded_at.elapsed().as_secs_f32(), fade_secs);
            if p >= 1.0 {
                entry.settled = true;
                return Some((entry.handle.id(), size, 1.0));
            }
            ctx.request_repaint();
            let alpha = ease_out_quint(p);
            return Some((entry.handle.id(), size, alpha));
        }

        if !self.in_flight.contains(&key) && !self.failed.contains(&key) {
            self.in_flight.insert(key.clone());
            let url_owned = url.to_owned();
            let key_owned = key;
            let http = self.http.clone();
            let tx = self.tx.clone();
            let ctx_clone = ctx.clone();
            let viewport_w = ctx.screen_rect().width();
            let disk_dir_lock = Arc::clone(&self.disk_dir);
            let max_bytes_atomic = Arc::clone(&self.max_disk_bytes);
            let writes_counter = Arc::clone(&self.writes_since_prune);

            self.runtime.spawn(async move {
                let cache_dir = disk_dir_lock
                    .read()
                    .map(|g| g.clone())
                    .unwrap_or_else(|_| PathBuf::from("."));
                let disk_path = cache_file_path(&cache_dir, &url_owned);

                // 1. Direct local file path (used for offline downloaded artwork) or disk cache
                let is_remote =
                    url_owned.starts_with("http://") || url_owned.starts_with("https://");
                let (bytes_opt, from_disk) = if !is_remote {
                    match tokio::fs::read(&url_owned).await {
                        Ok(bytes) if !bytes.is_empty() => (Some(bytes), true),
                        _ => (None, false),
                    }
                } else {
                    match tokio::fs::read(&disk_path).await {
                        Ok(bytes) if !bytes.is_empty() => (Some(bytes), true),
                        _ => match http.get(&url_owned).send().await {
                            Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                                Ok(b) => {
                                    let vec_bytes = b.to_vec();
                                    let write_path = disk_path.clone();
                                    let write_dir = cache_dir.clone();
                                    let write_bytes = vec_bytes.clone();
                                    let max_bytes = max_bytes_atomic.load(Ordering::Relaxed);
                                    let prune_now =
                                        writes_counter.fetch_add(1, Ordering::Relaxed) % 16 == 15;
                                    tokio::task::spawn_blocking(move || {
                                        let _ = std::fs::create_dir_all(&write_dir);
                                        let _ = std::fs::write(&write_path, &write_bytes);
                                        if prune_now && max_bytes > 0 {
                                            let _ = velvet_core::cache::evict_lru_entries(
                                                &write_dir,
                                                max_bytes,
                                                &[],
                                            );
                                        }
                                    });
                                    (Some(vec_bytes), false)
                                }
                                Err(_) => (None, false),
                            },
                            _ => (None, false),
                        },
                    }
                };

                let Some(bytes) = bytes_opt else {
                    let _ = tx.send(DecodedImage {
                        key: key_owned,
                        image: None,
                        dominant_color: None,
                        from_disk_cache: false,
                    });
                    ctx_clone.request_repaint();
                    return;
                };

                // 2. Decode (and optionally downsample + pre-blur) strictly off the UI thread
                let url_for_cap = url_owned;
                let decoded = tokio::task::spawn_blocking(move || {
                    image::load_from_memory(&bytes).ok().map(|img| {
                        let color_img = if blurred {
                            downsample_and_blur_to_color_image(img, PREBLUR_MAX_WIDTH, PREBLUR_RADIUS)
                        } else {
                            let max_w = max_decode_width_for_url(&url_for_cap, img.width(), img.height(), viewport_w);
                            downsample_to_color_image(img, max_w)
                        };
                        let dom = if blurred {
                            None
                        } else {
                            Some(extract_dominant_ambient_color(&color_img))
                        };
                        (color_img, dom)
                    })
                })
                .await
                .ok()
                .flatten();

                let (img_opt, dom_opt) = match decoded {
                    Some((img, dom)) => (Some(img), dom),
                    None => (None, None),
                };

                let _ = tx.send(DecodedImage {
                    key: key_owned,
                    image: img_opt,
                    dominant_color: dom_opt,
                    from_disk_cache: from_disk,
                });
                ctx_clone.request_repaint();
            });
        }

        None
    }
}

/// Deterministic FNV-1a 64-bit hex cache filename for an image URL.
pub fn cache_file_path(dir: &Path, url: &str) -> PathBuf {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in url.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    dir.join(format!("{hash:016x}.img"))
}

/// Returns the backdrop decode width cap for the given logical viewport width.
pub fn backdrop_decode_cap(viewport_w: f32) -> u32 {
    if viewport_w >= BACKDROP_4K_VIEWPORT_MIN_W {
        MAX_BACKDROP_DECODE_W
    } else {
        MAX_BACKDROP_DECODE_W_1080P
    }
}

/// Picks decode width cap so posters/stills cap at `500px` and landscape backdrops cap at `1920px` (or `3840px` on 4K HiDPI viewports).
pub fn max_decode_width_for_url(url: &str, width: u32, height: u32, viewport_w: f32) -> u32 {
    let backdrop_cap = backdrop_decode_cap(viewport_w);
    if url.contains("/t/p/original") || url.contains("/t/p/w1280") || url.contains("/t/p/w780") {
        backdrop_cap
    } else if url.contains("/t/p/w500") || url.contains("/t/p/w342") || url.contains("/t/p/w185") {
        if width > height && width >= 640 {
            backdrop_cap
        } else {
            MAX_POSTER_DECODE_W
        }
    } else if width > height && width >= 640 {
        backdrop_cap
    } else {
        MAX_POSTER_DECODE_W
    }
}

fn resize_to_max_width(img: image::DynamicImage, max_width: u32) -> image::DynamicImage {
    if max_width > 0 && img.width() > max_width {
        let new_h = ((img.height() as f32 * (max_width as f32 / img.width() as f32)).round() as u32)
            .max(1);
        img.resize_exact(max_width, new_h, FilterType::CatmullRom)
    } else {
        img
    }
}

/// Extracts a refined, dark-mode-safe ambient accent color from a decoded image
/// by sampling pixels across the artwork, weighting saturated mid-tones, and
/// normalizing luminance so white header text always remains legible.
fn extract_dominant_ambient_color(img: &ColorImage) -> egui::Color32 {
    let [w, h] = img.size;
    if w == 0 || h == 0 || img.pixels.is_empty() {
        return egui::Color32::from_rgb(56, 62, 78);
    }
    let step_x = (w / 24).max(1);
    let step_y = (h / 32).max(1);
    let mut sum_r = 0.0_f32;
    let mut sum_g = 0.0_f32;
    let mut sum_b = 0.0_f32;
    let mut weight_total = 0.0_f32;

    let mut fallback_r = 0.0_f32;
    let mut fallback_g = 0.0_f32;
    let mut fallback_b = 0.0_f32;
    let mut fallback_n = 0.0_f32;

    let mut y = 0;
    while y < h {
        let mut x = 0;
        while x < w {
            let p = img.pixels[y * w + x];
            let r = p.r() as f32;
            let g = p.g() as f32;
            let b = p.b() as f32;
            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let sat = if max_c > 1.0 {
                (max_c - min_c) / max_c
            } else {
                0.0
            };
            let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            fallback_r += r;
            fallback_g += g;
            fallback_b += b;
            fallback_n += 1.0;

            if (24.0..=236.0).contains(&lum) {
                // Favor richer, non-grey hues while keeping balanced mid-tone weight
                let w_px = 0.18 + sat * sat * 2.4;
                sum_r += r * w_px;
                sum_g += g * w_px;
                sum_b += b * w_px;
                weight_total += w_px;
            }
            x += step_x;
        }
        y += step_y;
    }

    let (mut r, mut g, mut b) = if weight_total > 0.01 {
        (sum_r / weight_total, sum_g / weight_total, sum_b / weight_total)
    } else if fallback_n > 0.0 {
        (
            fallback_r / fallback_n,
            fallback_g / fallback_n,
            fallback_b / fallback_n,
        )
    } else {
        (56.0, 62.0, 78.0)
    };

    // Normalize into a rich, atmospheric dark-mode glow range (~54..116 lum)
    // so white navbar labels & icons always preserve strong contrast.
    let lum = (0.2126 * r + 0.7152 * g + 0.0722 * b).max(1.0);
    let target_lum = lum.clamp(56.0, 112.0);
    let scale = target_lum / lum;
    r = (r * scale).clamp(24.0, 150.0);
    g = (g * scale).clamp(24.0, 150.0);
    b = (b * scale).clamp(24.0, 150.0);

    egui::Color32::from_rgb(r.round() as u8, g.round() as u8, b.round() as u8)
}

/// Downsamples oversized decoded images off the UI thread before GPU upload.
pub fn downsample_to_color_image(img: image::DynamicImage, max_width: u32) -> ColorImage {
    let resized = resize_to_max_width(img, max_width);
    let rgba = resized.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())
}

/// Downsamples `img` to `<= max_width` px wide and runs a fast 2-pass separable box blur
/// off the UI thread (`0ms` UI thread blocking).
pub fn downsample_and_blur_to_color_image(
    img: image::DynamicImage,
    max_width: u32,
    radius: usize,
) -> ColorImage {
    let resized = resize_to_max_width(img, max_width);
    let rgba = resized.to_rgba8();
    let (w, h) = (rgba.width() as usize, rgba.height() as usize);
    let mut buf = rgba.into_raw();
    box_blur_rgba(&mut buf, w, h, radius);
    box_blur_rgba(&mut buf, w, h, radius);
    ColorImage::from_rgba_unmultiplied([w, h], &buf)
}

/// Fast separable horizontal + vertical box blur on RGBA8 buffer.
fn box_blur_rgba(pixels: &mut [u8], w: usize, h: usize, radius: usize) {
    if w == 0 || h == 0 || radius == 0 || pixels.len() < w * h * 4 {
        return;
    }
    let mut tmp = vec![0u8; pixels.len()];
    let div = (radius * 2 + 1) as u32;

    // Horizontal pass
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let mut sum = [0u32; 4];
            for k in -(radius as isize)..=(radius as isize) {
                let sx = (x as isize + k).clamp(0, (w - 1) as isize) as usize;
                let idx = (row + sx) * 4;
                sum[0] += pixels[idx] as u32;
                sum[1] += pixels[idx + 1] as u32;
                sum[2] += pixels[idx + 2] as u32;
                sum[3] += pixels[idx + 3] as u32;
            }
            let out = (row + x) * 4;
            tmp[out] = (sum[0] / div) as u8;
            tmp[out + 1] = (sum[1] / div) as u8;
            tmp[out + 2] = (sum[2] / div) as u8;
            tmp[out + 3] = (sum[3] / div) as u8;
        }
    }

    // Vertical pass
    for x in 0..w {
        for y in 0..h {
            let mut sum = [0u32; 4];
            for k in -(radius as isize)..=(radius as isize) {
                let sy = (y as isize + k).clamp(0, (h - 1) as isize) as usize;
                let idx = (sy * w + x) * 4;
                sum[0] += tmp[idx] as u32;
                sum[1] += tmp[idx + 1] as u32;
                sum[2] += tmp[idx + 2] as u32;
                sum[3] += tmp[idx + 3] as u32;
            }
            let out = (y * w + x) * 4;
            pixels[out] = (sum[0] / div) as u8;
            pixels[out + 1] = (sum[1] / div) as u8;
            pixels[out + 2] = (sum[2] / div) as u8;
            pixels[out + 3] = (sum[3] / div) as u8;
        }
    }
}

/// Cover-fit UV with controllable vertical framing bias (`0.0` = top, `0.5` = center, `1.0` = bottom)
/// so hero artwork preserves headroom/faces cleanly instead of slicing off the top edge.
pub fn cover_uv_biased(img_size: egui::Vec2, target_size: egui::Vec2, y_bias: f32) -> egui::Rect {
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
        let top = (1.0 - keep) * y_bias.clamp(0.0, 1.0);
        egui::Rect::from_min_max(egui::Pos2::new(0.0, top), egui::Pos2::new(1.0, top + keep))
    }
}

pub fn cover_uv(img_size: egui::Vec2, target_size: egui::Vec2) -> egui::Rect {
    cover_uv_biased(img_size, target_size, 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preblur_downsamples_to_320px_cap() {
        let raw = image::RgbaImage::from_pixel(1280, 720, image::Rgba([200, 100, 50, 255]));
        let dyn_img = image::DynamicImage::ImageRgba8(raw);
        let blurred = downsample_and_blur_to_color_image(dyn_img, PREBLUR_MAX_WIDTH, PREBLUR_RADIUS);
        assert_eq!(blurred.size, [320, 180]);
    }

    #[test]
    fn cache_file_path_is_deterministic() {
        let dir = Path::new("C:/Velvet/images");
        let a = cache_file_path(dir, "https://image.tmdb.org/t/p/w500/abc.jpg");
        let b = cache_file_path(dir, "https://image.tmdb.org/t/p/w500/abc.jpg");
        let c = cache_file_path(dir, "https://image.tmdb.org/t/p/w500/def.jpg");
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn downsamples_oversized_posters_and_backdrops() {
        let poster_raw = image::RgbaImage::from_pixel(1000, 1500, image::Rgba([10, 20, 30, 255]));
        let poster_cap = max_decode_width_for_url(
            "https://image.tmdb.org/t/p/w500/poster.jpg",
            1000,
            1500,
            1920.0,
        );
        assert_eq!(poster_cap, MAX_POSTER_DECODE_W);
        let poster_img = downsample_to_color_image(
            image::DynamicImage::ImageRgba8(poster_raw),
            poster_cap,
        );
        assert_eq!(poster_img.size, [500, 750]);

        let backdrop_raw = image::RgbaImage::from_pixel(4096, 2304, image::Rgba([40, 50, 60, 255]));
        let backdrop_cap_4k = max_decode_width_for_url(
            "https://image.tmdb.org/t/p/original/hero.jpg",
            4096,
            2304,
            2560.0,
        );
        assert_eq!(backdrop_cap_4k, MAX_BACKDROP_DECODE_W);
        let backdrop_img_4k = downsample_to_color_image(
            image::DynamicImage::ImageRgba8(backdrop_raw.clone()),
            backdrop_cap_4k,
        );
        assert_eq!(backdrop_img_4k.size, [3840, 2160]);

        let backdrop_cap_1080p = max_decode_width_for_url(
            "https://image.tmdb.org/t/p/original/hero.jpg",
            4096,
            2304,
            1920.0,
        );
        assert_eq!(backdrop_cap_1080p, MAX_BACKDROP_DECODE_W_1080P);
        let backdrop_img_1080p = downsample_to_color_image(
            image::DynamicImage::ImageRgba8(backdrop_raw),
            backdrop_cap_1080p,
        );
        assert_eq!(backdrop_img_1080p.size, [1920, 1080]);
    }

    #[test]
    fn lru_eviction_respects_bounds_order_and_recent_frame_protection() {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        let ctx = egui::Context::default();
        let temp_dir = std::env::temp_dir().join("velvet_images_lru_test");
        let mut cache = ImageCache::new(rt.handle().clone(), temp_dir.clone(), 1024 * 1024);

        let total = MAX_RESIDENT_TEXTURES + 10;
        for i in 0..total {
            cache
                .tx
                .send(DecodedImage {
                    key: format!("tex_{i}"),
                    image: Some(ColorImage::new([2, 2], egui::Color32::WHITE)),
                    dominant_color: None,
                    from_disk_cache: false,
                })
                .expect("send test image");
            cache.poll(&ctx);
        }
        // Only tex_0..=tex_9 are strictly older than frame_seq - 1 when poll ran each step,
        // wait: at total=150, frame_seq=151, tex_149 has frame=151, tex_148 has frame=150,
        // so tex_0..=tex_147 were eligible and 10 oldest were evicted in poll().
        assert_eq!(cache.resident_texture_count(), MAX_RESIDENT_TEXTURES);
        for i in 0..10 {
            assert!(
                !cache.textures.contains_key(&format!("tex_{i}")),
                "expected oldest tex_{i} to be evicted"
            );
        }

        // Touch tex_10 so it moves to the most-recent end of LRU, then advance 3 frames and add 2 more.
        assert!(cache.get_or_load(&ctx, "tex_10").is_some());
        cache.poll(&ctx);
        cache.poll(&ctx);
        for i in total..(total + 2) {
            cache
                .tx
                .send(DecodedImage {
                    key: format!("tex_{i}"),
                    image: Some(ColorImage::new([2, 2], egui::Color32::WHITE)),
                    dominant_color: None,
                    from_disk_cache: false,
                })
                .expect("send extra image");
        }
        cache.poll(&ctx);
        assert_eq!(cache.resident_texture_count(), MAX_RESIDENT_TEXTURES);
        assert!(cache.textures.contains_key("tex_10"), "recently hit tex_10 must survive");
        assert!(!cache.textures.contains_key("tex_11"), "oldest untouched tex_11 must evict");
        assert!(!cache.textures.contains_key("tex_12"), "oldest untouched tex_12 must evict");

        // Never evict textures touched in current or last frame even if > cap in a single burst.
        let before_burst = cache.resident_texture_count();
        for key in cache.textures.keys().cloned().collect::<Vec<_>>() {
            let _ = cache.get_or_load(&ctx, &key);
        }
        for i in 0..4 {
            cache
                .tx
                .send(DecodedImage {
                    key: format!("burst_{i}"),
                    image: Some(ColorImage::new([2, 2], egui::Color32::WHITE)),
                    dominant_color: None,
                    from_disk_cache: false,
                })
                .expect("send burst");
        }
        cache.poll(&ctx);
        assert_eq!(cache.resident_texture_count(), before_burst + 4);
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}