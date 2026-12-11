//! M6 Harbor Profile Picker, Editor & Categorized Avatar Studio —
//! Full-screen "Who's watching?" picker, chosen-avatar handoff transition,
//! matte PIN verification modal, centered Create/Edit Profile modal with Security drill-down,
//! Categorized Avatar Studio modal, and Harbor-harmonized navbar profile dropdown popover.
//!
//! Strictly decoupled from `VelvetApp`: every public render entry point operates on
//! `(&mut LocalStore, &mut ProfileUiState)` and returns a `ProfileAction`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use velvet_core::profiles::{
    CreateProfileInput, DEFAULT_AUDIO_LANG, DEFAULT_UI_LANG, MAX_PROFILES, MaturityLevel,
    PinUpdate, Profile, UpdateProfileInput,
};

use crate::avatar_catalog::{
    AVATAR_BG_SWATCHES, AVATAR_CATALOG, AvatarCategory, AvatarEntry, filter_avatars, find_avatar,
    random_avatar_id,
};
use crate::icons::{Icon, paint_icon};
use crate::motion::{
    Spring, animate_exp_bool, ease_in_out_cubic, ease_out_quint, is_reduced_motion, progress,
    stagger_progress,
};
use crate::storage::LocalStore;
use crate::theme::{
    ACCENT_SWATCHES, GUTTER_X, HARBOR_CANVAS, HARBOR_GROUP_LABEL, HARBOR_HAIRLINE,
    HARBOR_ROW_DIVIDER, HARBOR_SURFACE, HARBOR_SURFACE_HOVER, HARBOR_WHITE_PILL, Palette,
    Radius, font_bold, font_regular, harbor_ghost_pill_button, harbor_toggle_switch,
    harbor_white_pill_button, lerp_color, paint_badge, paint_elevation_shadow, paint_focus_ring,
    paint_rounded_image, pill_button, transparent_back_button, truncate_chars, with_alpha,
};

/// Parse a `#RRGGBB` / `RRGGBB` hex string via `theme::parse_hex_color`,
/// falling back to `Palette::ACCENT` when invalid (preserves compatibility with `ui::settings`).
pub fn parse_hex_color(hex: &str) -> Color32 {
    crate::theme::parse_hex_color(hex).unwrap_or(Palette::ACCENT)
}

// =============================================================================
// 1. CONSTANTS, SWATCH ADAPTER & AVATAR TEXTURE CACHE
// =============================================================================

const UI_LANG_OPTIONS: [(&str, &str); 6] = [
    ("en", "English"),
    ("id", "Indonesian"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
];

const SUB_LANG_OPTIONS: [(&str, &str); 7] = [
    ("Off", "Off"),
    ("en", "EN"),
    ("id", "ID"),
    ("es", "ES"),
    ("fr", "FR"),
    ("ja", "JA"),
    ("ko", "KO"),
];

const AUDIO_LANG_OPTIONS: [&str; 6] = [
    "Original",
    "English",
    "Japanese",
    "Korean",
    "Spanish",
    "Indonesian",
];

const DEFAULT_AVATAR_BG_HEX: &str = "#1E1E26";
const MAX_CUSTOM_AVATAR_PX: u32 = 256;

/// Adapter so swatch arrays work seamlessly whether items are `&str` or `(&str, &str)`.
trait SwatchEntry {
    fn swatch_hex(&self) -> &str;
    fn swatch_label(&self) -> &str;
}

impl SwatchEntry for &str {
    fn swatch_hex(&self) -> &str {
        self
    }

    fn swatch_label(&self) -> &str {
        self
    }
}

impl SwatchEntry for (&str, &str) {
    fn swatch_hex(&self) -> &str {
        if self.0.trim_start().starts_with('#') {
            self.0
        } else {
            self.1
        }
    }

    fn swatch_label(&self) -> &str {
        if self.0.trim_start().starts_with('#') {
            self.1
        } else {
            self.0
        }
    }
}

/// Resolves a catalog entry from a numeric legacy `avatar_id`.
fn catalog_entry_by_index(avatar_id: u8) -> Option<&'static AvatarEntry> {
    if AVATAR_CATALOG.is_empty() {
        return None;
    }
    AVATAR_CATALOG.get((avatar_id as usize) % AVATAR_CATALOG.len())
}

/// Resolves the numeric `u8` index in `AVATAR_CATALOG` for a given catalog string ID.
fn catalog_index_by_id(catalog_id: &str) -> u8 {
    AVATAR_CATALOG
        .iter()
        .position(|e| e.id == catalog_id)
        .map(|i| (i % 256) as u8)
        .unwrap_or(0)
}

/// Resolves the catalog entry if `custom_avatar_path` references a catalog ID (either raw or
/// prefixed with `catalog:`), or falls back to `avatar_id` when `custom_avatar_path` is `None`.
fn resolve_catalog_entry(
    avatar_id: u8,
    custom_avatar_path: Option<&str>,
) -> Option<&'static AvatarEntry> {
    if let Some(raw) = custom_avatar_path.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(cid) = raw.strip_prefix("catalog:") {
            return find_avatar(cid);
        }
        if let Some(entry) = find_avatar(raw) {
            return Some(entry);
        }
        return None;
    }
    catalog_entry_by_index(avatar_id)
}

/// Resolves the effective avatar backdrop color from explicit `avatar_bg_hex`, falling back to
/// the active catalog entry's `default_bg_hex`, or matte `HARBOR_SURFACE`.
fn resolve_avatar_bg(
    avatar_id: u8,
    custom_avatar_path: Option<&str>,
    avatar_bg_hex: Option<&str>,
) -> Color32 {
    if let Some(hex) = avatar_bg_hex.map(str::trim).filter(|s| !s.is_empty()) {
        return parse_hex_color(hex);
    }
    if let Some(entry) = resolve_catalog_entry(avatar_id, custom_avatar_path) {
        return parse_hex_color(entry.default_bg_hex);
    }
    HARBOR_SURFACE
}

/// Returns the user's persistent custom avatars directory (`<data>/Velvet/avatars`).
fn avatars_storage_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Velvet")
        .join("avatars")
}

/// Decodes an image from disk, center-crops to square, resizes to `<= 256×256`, and saves as PNG.
fn process_and_save_avatar_image(
    src: &Path,
    dest_dir: &Path,
    file_stem: &str,
) -> Result<String, String> {
    std::fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Failed to create avatars directory: {e}"))?;

    let img = image::open(src).map_err(|e| format!("Failed to open image: {e}"))?;
    let (w, h) = (img.width(), img.height());
    let side = w.min(h);
    let cropped = if w != h {
        let x = (w - side) / 2;
        let y = (h - side) / 2;
        img.crop_imm(x, y, side, side)
    } else {
        img
    };

    let final_img = if side > MAX_CUSTOM_AVATAR_PX {
        cropped.resize_exact(
            MAX_CUSTOM_AVATAR_PX,
            MAX_CUSTOM_AVATAR_PX,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        cropped
    };

    let dest_path = dest_dir.join(format!("{file_stem}.png"));
    final_img
        .save_with_format(&dest_path, image::ImageFormat::Png)
        .map_err(|e| format!("Failed to save avatar PNG: {e}"))?;

    Ok(dest_path.to_string_lossy().into_owned())
}

fn unix_millis_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn format_hex_rgb(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

fn is_valid_hex_color(raw: &str) -> bool {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

fn normalize_hex_color(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(format!("#{}", hex.to_ascii_uppercase()))
    } else {
        None
    }
}

/// Lazy GPU texture cache for bundled `AVATAR_CATALOG` PNGs and custom on-disk PNGs.
/// Decodes each unique key once and reuses its `egui::TextureHandle` across frames.
#[derive(Default)]
pub struct AvatarTextures {
    textures: HashMap<String, egui::TextureHandle>,
    failed_keys: HashSet<String>,
}

impl AvatarTextures {
    /// Decodes the bundled catalog PNG for legacy numeric `avatar_id` once and returns its handle.
    pub fn get(&mut self, ctx: &egui::Context, avatar_id: u8) -> Option<&egui::TextureHandle> {
        let entry = catalog_entry_by_index(avatar_id)?;
        self.get_catalog(ctx, entry.id)
    }

    /// Decodes a bundled `AVATAR_CATALOG` entry by its string ID once and caches the texture.
    pub fn get_catalog(
        &mut self,
        ctx: &egui::Context,
        catalog_id: &str,
    ) -> Option<&egui::TextureHandle> {
        let key = format!("catalog:{catalog_id}");
        if !self.textures.contains_key(&key) && !self.failed_keys.contains(&key) {
            if let Some(entry) = find_avatar(catalog_id) {
                match image::load_from_memory(entry.png_bytes) {
                    Ok(img) => {
                        let rgba = img.to_rgba8();
                        let size = [rgba.width() as usize, rgba.height() as usize];
                        let color_image =
                            egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                        let handle = ctx.load_texture(
                            format!("velvet_avatar_{catalog_id}"),
                            color_image,
                            egui::TextureOptions::LINEAR,
                        );
                        self.textures.insert(key.clone(), handle);
                    }
                    Err(_) => {
                        self.failed_keys.insert(key.clone());
                    }
                }
            } else {
                self.failed_keys.insert(key.clone());
            }
        }
        self.textures.get(&key)
    }

    /// Decodes a custom image file from disk once and caches the texture.
    pub fn get_custom_path(
        &mut self,
        ctx: &egui::Context,
        path: &str,
    ) -> Option<&egui::TextureHandle> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return None;
        }
        let key = format!("file:{trimmed}");
        if !self.textures.contains_key(&key) && !self.failed_keys.contains(&key) {
            match std::fs::read(trimmed)
                .ok()
                .and_then(|b| image::load_from_memory(&b).ok())
            {
                Some(img) => {
                    let rgba = img.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let color_image =
                        egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                    let handle = ctx.load_texture(
                        format!("velvet_custom_avatar_{trimmed}"),
                        color_image,
                        egui::TextureOptions::LINEAR,
                    );
                    self.textures.insert(key.clone(), handle);
                }
                None => {
                    self.failed_keys.insert(key.clone());
                }
            }
        }
        self.textures.get(&key)
    }

    /// Resolves the best texture for a profile (custom photo path, catalog ID, or legacy `avatar_id`).
    pub fn get_for_profile(
        &mut self,
        ctx: &egui::Context,
        avatar_id: u8,
        custom_avatar_path: Option<&str>,
    ) -> Option<&egui::TextureHandle> {
        if let Some(raw) = custom_avatar_path.map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(cid) = raw.strip_prefix("catalog:") {
                return self.get_catalog(ctx, cid);
            }
            if find_avatar(raw).is_some() {
                return self.get_catalog(ctx, raw);
            }
            if self.get_custom_path(ctx, raw).is_some() {
                return self.get_custom_path(ctx, raw);
            }
        }
        self.get(ctx, avatar_id)
    }

    /// Clears a cached custom file texture so an overwritten PNG reloads cleanly.
    pub fn invalidate_path(&mut self, path: &str) {
        let key = format!("file:{}", path.trim());
        self.textures.remove(&key);
        self.failed_keys.remove(&key);
    }
}

// =============================================================================
// 2. STATE & ACTIONS
// =============================================================================

#[derive(Debug, Clone)]
pub struct ProfileHandoff {
    pub profile_id: i64,
    pub avatar_id: u8,
    pub custom_avatar_path: Option<String>,
    pub avatar_bg_hex: Option<String>,
    pub accent_hex: String,
    pub name: String,
    pub started_at: Instant,
    pub source_rect: Rect,
}

#[derive(Debug, Clone)]
pub struct PinModalState {
    pub profile_id: i64,
    pub profile_name: String,
    pub avatar_id: u8,
    pub custom_avatar_path: Option<String>,
    pub avatar_bg_hex: Option<String>,
    pub accent_hex: String,
    pub digits: String,
    pub error: Option<String>,
    pub opened_at: Instant,
    pub source_rect: Option<Rect>,
}

#[derive(Debug, Clone)]
pub struct ProfileEditorState {
    pub editing_id: Option<i64>,
    pub name: String,
    pub avatar_id: u8,
    pub catalog_avatar_id: String,
    pub custom_avatar_path: Option<String>,
    pub avatar_bg_hex: String,
    pub accent_hex: String,
    pub custom_accent_input: String,
    pub custom_accent_open: bool,
    pub maturity_level: MaturityLevel,
    pub preferred_ui_lang: String,
    pub preferred_sub_lang: String,
    pub preferred_audio_lang: String,
    pub pin_input: String,
    pub clear_pin: bool,
    pub has_existing_pin: bool,
    pub security_expanded: bool,
    pub randomize_counter: u64,
    pub error: Option<String>,
    pub opened_at: Instant,
}

#[derive(Debug, Clone)]
pub struct AvatarStudioState {
    pub category: AvatarCategory,
    pub search_query: String,
    pub selected_catalog_id: String,
    pub selected_custom_path: Option<String>,
    pub bg_hex: String,
    pub custom_bg_input: String,
    pub custom_bg_open: bool,
    pub status_message: Option<String>,
    pub opened_at: Instant,
}

enum AvatarImportResult {
    Single(Result<String, String>),
    Batch {
        imported: Vec<String>,
        error: Option<String>,
    },
}

pub struct ProfileUiState {
    pub avatars: AvatarTextures,
    pub picker_entered_at: Instant,
    pub manage_mode: bool,
    pub focused_tile_idx: usize,
    pub keyboard_focus_active: bool,
    pub handoff: Option<ProfileHandoff>,
    pub pin_modal: Option<PinModalState>,
    pub editor_modal: Option<ProfileEditorState>,
    pub avatar_studio: Option<AvatarStudioState>,
    pub nav_menu_open: bool,
    pub nav_menu_spring: Spring,
    pub nav_trigger_rect: Option<Rect>,
    pub imported_custom_avatars: Vec<String>,
    pub lang: String,
    pub canvas_bg: Color32,
    import_rx: Option<Receiver<AvatarImportResult>>,
    import_in_progress: bool,
}

impl Default for ProfileUiState {
    fn default() -> Self {
        Self {
            avatars: AvatarTextures::default(),
            picker_entered_at: Instant::now(),
            manage_mode: false,
            focused_tile_idx: 0,
            keyboard_focus_active: false,
            handoff: None,
            pin_modal: None,
            editor_modal: None,
            avatar_studio: None,
            nav_menu_open: false,
            nav_menu_spring: Spring::new(0.0, 420.0, 41.0),
            nav_trigger_rect: None,
            imported_custom_avatars: Vec::new(),
            lang: "en".to_owned(),
            canvas_bg: HARBOR_CANVAS,
            import_rx: None,
            import_in_progress: false,
        }
    }
}

impl ProfileUiState {
    /// Unified entry point for opening the Create (`None`) or Edit (`Some(&Profile)`) modal.
    #[allow(dead_code)]
    pub fn open_editor(&mut self, profile: Option<&Profile>) {
        match profile {
            Some(p) => self.open_edit_modal(p),
            None => self.open_create_modal(),
        }
    }

    pub fn open_create_modal(&mut self) {
        self.pin_modal = None;
        self.avatar_studio = None;
        self.nav_menu_open = false;
        let first_entry = catalog_entry_by_index(0);
        let default_catalog_id = first_entry
            .map(|e| e.id.to_string())
            .unwrap_or_else(|| "avatar_0".to_string());
        let default_bg = first_entry
            .map(|e| e.default_bg_hex.to_string())
            .unwrap_or_else(|| DEFAULT_AVATAR_BG_HEX.to_string());
        let default_accent = ACCENT_SWATCHES
            .first()
            .map(|s| s.swatch_hex().to_string())
            .unwrap_or_else(|| "#E50914".to_string());

        self.editor_modal = Some(ProfileEditorState {
            editing_id: None,
            name: String::new(),
            avatar_id: 0,
            catalog_avatar_id: default_catalog_id,
            custom_avatar_path: None,
            avatar_bg_hex: default_bg,
            accent_hex: default_accent.clone(),
            custom_accent_input: default_accent,
            custom_accent_open: false,
            maturity_level: MaturityLevel::Adults,
            preferred_ui_lang: DEFAULT_UI_LANG.to_string(),
            preferred_sub_lang: "Off".to_string(),
            preferred_audio_lang: DEFAULT_AUDIO_LANG.to_string(),
            pin_input: String::new(),
            clear_pin: false,
            has_existing_pin: false,
            security_expanded: false,
            randomize_counter: 0,
            error: None,
            opened_at: Instant::now(),
        });
    }

    pub fn open_edit_modal(&mut self, profile: &Profile) {
        self.pin_modal = None;
        self.avatar_studio = None;
        self.nav_menu_open = false;

        let resolved_entry =
            resolve_catalog_entry(profile.avatar_id, profile.custom_avatar_path.as_deref());
        let catalog_avatar_id = resolved_entry
            .map(|e| e.id.to_string())
            .or_else(|| catalog_entry_by_index(profile.avatar_id).map(|e| e.id.to_string()))
            .unwrap_or_else(|| "avatar_0".to_string());

        // Only treat `custom_avatar_path` as a disk photo when it is not a catalog ID reference.
        let disk_custom_path = profile
            .custom_avatar_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with("catalog:") && find_avatar(s).is_none())
            .map(str::to_string);

        let avatar_bg_hex = profile
            .avatar_bg_hex
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| resolved_entry.map(|e| e.default_bg_hex.to_string()))
            .unwrap_or_else(|| DEFAULT_AVATAR_BG_HEX.to_string());

        self.editor_modal = Some(ProfileEditorState {
            editing_id: Some(profile.id),
            name: profile.name.clone(),
            avatar_id: profile.avatar_id,
            catalog_avatar_id,
            custom_avatar_path: disk_custom_path,
            avatar_bg_hex,
            accent_hex: profile.accent_hex.clone(),
            custom_accent_input: profile.accent_hex.clone(),
            custom_accent_open: false,
            maturity_level: profile.maturity_level,
            preferred_ui_lang: profile.preferred_ui_lang.clone(),
            preferred_sub_lang: profile
                .preferred_sub_lang
                .clone()
                .unwrap_or_else(|| "Off".to_string()),
            preferred_audio_lang: profile.preferred_audio_lang.clone(),
            pin_input: String::new(),
            clear_pin: false,
            has_existing_pin: profile.has_pin,
            security_expanded: false,
            randomize_counter: 0,
            error: None,
            opened_at: Instant::now(),
        });
    }

    pub fn open_pin_modal(&mut self, profile: &Profile, source_rect: Option<Rect>) {
        self.editor_modal = None;
        self.avatar_studio = None;
        self.nav_menu_open = false;
        self.pin_modal = Some(PinModalState {
            profile_id: profile.id,
            profile_name: profile.name.clone(),
            avatar_id: profile.avatar_id,
            custom_avatar_path: profile.custom_avatar_path.clone(),
            avatar_bg_hex: profile.avatar_bg_hex.clone(),
            accent_hex: profile.accent_hex.clone(),
            digits: String::new(),
            error: None,
            opened_at: Instant::now(),
            source_rect,
        });
    }

    /// Opens the Categorized Avatar Studio modal seeded from the active `editor_modal`.
    pub fn open_avatar_studio(&mut self) {
        let Some((selected_catalog_id, selected_custom_path, bg_hex)) =
            self.editor_modal.as_ref().map(|editor| {
                (
                    editor.catalog_avatar_id.clone(),
                    editor.custom_avatar_path.clone(),
                    editor.avatar_bg_hex.clone(),
                )
            })
        else {
            return;
        };
        self.refresh_imported_custom_avatars();
        self.avatar_studio = Some(AvatarStudioState {
            category: AvatarCategory::All,
            search_query: String::new(),
            selected_catalog_id,
            selected_custom_path,
            custom_bg_input: bg_hex.clone(),
            bg_hex,
            custom_bg_open: false,
            status_message: None,
            opened_at: Instant::now(),
        });
    }

    /// Randomizes the active editor's bundled avatar using `avatar_catalog::random_avatar_id`.
    pub fn randomize_editor_avatar(&mut self) {
        let Some(editor) = self.editor_modal.as_mut() else {
            return;
        };
        editor.randomize_counter = editor.randomize_counter.wrapping_add(1);
        let seed = unix_millis_now()
            .wrapping_add(editor.randomize_counter.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut chosen = random_avatar_id(seed);
        if chosen == editor.catalog_avatar_id && AVATAR_CATALOG.len() > 1 {
            chosen = random_avatar_id(seed.wrapping_add(17));
        }
        editor.catalog_avatar_id = chosen.to_string();
        editor.avatar_id = catalog_index_by_id(chosen);
        editor.custom_avatar_path = None;
        if let Some(entry) = find_avatar(chosen) {
            editor.avatar_bg_hex = entry.default_bg_hex.to_string();
        }
    }

    /// Toggles the Security drill-down card inside the active profile editor.
    pub fn toggle_security_drilldown(&mut self) {
        if let Some(editor) = self.editor_modal.as_mut() {
            editor.security_expanded = !editor.security_expanded;
        }
    }

    /// Scans `<data>/Velvet/avatars` for previously imported custom PNGs.
    fn refresh_imported_custom_avatars(&mut self) {
        let dir = avatars_storage_dir();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return;
        };
        let mut found: Vec<String> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| {
                            matches!(
                                ext.to_ascii_lowercase().as_str(),
                                "png" | "jpg" | "jpeg" | "webp"
                            )
                        })
            })
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        found.sort();
        self.imported_custom_avatars = found;
    }

    /// Opens an OS file dialog off-thread, center-crops & resizes to `<= 256×256` PNG into `<data>/Velvet/avatars/`.
    fn spawn_single_photo_upload(&mut self, editing_id: Option<i64>, ctx: &egui::Context) {
        if self.import_in_progress {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.import_rx = Some(rx);
        self.import_in_progress = true;
        let ctx_clone = ctx.clone();

        std::thread::spawn(move || {
            let picked = rfd::FileDialog::new()
                .set_title("Choose profile photo")
                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                .pick_file();
            if let Some(src) = picked {
                let dest_dir = avatars_storage_dir();
                let stem = match editing_id {
                    Some(id) => format!("profile_{id}_{}", unix_millis_now()),
                    None => format!("profile_new_{}", unix_millis_now()),
                };
                let res = process_and_save_avatar_image(&src, &dest_dir, &stem);
                let _ = tx.send(AvatarImportResult::Single(res));
            } else {
                let _ = tx.send(AvatarImportResult::Batch {
                    imported: Vec::new(),
                    error: None,
                });
            }
            ctx_clone.request_repaint();
        });
    }

    /// Opens an OS multi-file or folder dialog off-thread and imports up to 24 images into `<data>/Velvet/avatars/`.
    fn spawn_batch_photo_import(&mut self, folder_mode: bool, ctx: &egui::Context) {
        if self.import_in_progress {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.import_rx = Some(rx);
        self.import_in_progress = true;
        let ctx_clone = ctx.clone();

        std::thread::spawn(move || {
            let paths: Vec<PathBuf> = if folder_mode {
                rfd::FileDialog::new()
                    .set_title("Import avatar folder")
                    .pick_folder()
                    .map(|folder| {
                        std::fs::read_dir(folder)
                            .ok()
                            .into_iter()
                            .flatten()
                            .filter_map(|e| e.ok().map(|de| de.path()))
                            .filter(|p| {
                                p.is_file()
                                    && p.extension().and_then(|s| s.to_str()).is_some_and(|ext| {
                                        matches!(
                                            ext.to_ascii_lowercase().as_str(),
                                            "png" | "jpg" | "jpeg" | "webp"
                                        )
                                    })
                            })
                            .take(24)
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                rfd::FileDialog::new()
                    .set_title("Import avatar images")
                    .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                    .pick_files()
                    .unwrap_or_default()
                    .into_iter()
                    .take(24)
                    .collect()
            };

            let dest_dir = avatars_storage_dir();
            let base_ts = unix_millis_now();
            let mut imported = Vec::new();
            let mut first_err = None;

            for (idx, src) in paths.iter().enumerate() {
                let stem = format!("import_{base_ts}_{idx}");
                match process_and_save_avatar_image(src, &dest_dir, &stem) {
                    Ok(saved) => imported.push(saved),
                    Err(err) => {
                        if first_err.is_none() {
                            first_err = Some(err);
                        }
                    }
                }
            }

            let _ = tx.send(AvatarImportResult::Batch {
                imported,
                error: first_err,
            });
            ctx_clone.request_repaint();
        });
    }

    /// Polls any pending background photo import and updates editor/studio state.
    fn poll_photo_import(&mut self) {
        let Some(rx) = self.import_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(result) => {
                self.import_rx = None;
                self.import_in_progress = false;
                match result {
                    AvatarImportResult::Single(Ok(saved_path)) => {
                        self.avatars.invalidate_path(&saved_path);
                        if !self.imported_custom_avatars.contains(&saved_path) {
                            self.imported_custom_avatars.push(saved_path.clone());
                        }
                        if let Some(editor) = self.editor_modal.as_mut() {
                            editor.custom_avatar_path = Some(saved_path.clone());
                            editor.error = None;
                        }
                        if let Some(studio) = self.avatar_studio.as_mut() {
                            studio.selected_custom_path = Some(saved_path);
                            studio.status_message = Some("Photo uploaded".to_string());
                        }
                    }
                    AvatarImportResult::Single(Err(err)) => {
                        if let Some(editor) = self.editor_modal.as_mut() {
                            editor.error = Some(err);
                        }
                    }
                    AvatarImportResult::Batch { imported, error } => {
                        let count = imported.len();
                        for path in &imported {
                            self.avatars.invalidate_path(path);
                            if !self.imported_custom_avatars.contains(path) {
                                self.imported_custom_avatars.push(path.clone());
                            }
                        }
                        if let Some(studio) = self.avatar_studio.as_mut() {
                            if let Some(first) = imported.first() {
                                studio.selected_custom_path = Some(first.clone());
                                studio.status_message = Some(if count == 1 {
                                    "Imported 1 custom avatar".to_string()
                                } else {
                                    format!("Imported {count} custom avatars")
                                });
                            } else if let Some(err) = error {
                                studio.status_message = Some(err);
                            }
                        }
                    }
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.import_rx = None;
                self.import_in_progress = false;
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileAction {
    None,
    Activated(i64),
    SignedOut,
    ProfileMutated,
}

// =============================================================================
// 3. PROFILE PICKER ("Who's watching?") — HARBOR NEUTRAL MATTE CRAFT
// =============================================================================

pub fn render_profile_picker(
    store: &mut LocalStore,
    state: &mut ProfileUiState,
    ui: &mut egui::Ui,
) -> ProfileAction {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let reduced = is_reduced_motion(&ctx);
    let full_rect = ui.available_rect_before_wrap();

    // Reserve the full viewport so the picker owns the canvas cleanly.
    let _ = ui.allocate_rect(full_rect, egui::Sense::hover());

    // Themed full-bleed background.
    let lang = state.lang.clone();
    let painter = ui.painter();
    painter.rect_filled(full_rect, 0.0, state.canvas_bg);

    // Check active selection handoff (400ms chosen-avatar zoom-to-center + crossfade,
    // or <= 150ms pure opacity fade under reduced motion).
    let mut bg_alpha = 1.0_f32;
    let mut handoff_active = false;
    if let Some(handoff) = state.handoff.clone() {
        let dur = if reduced { 0.14_f32 } else { 0.40_f32 };
        let elapsed = handoff.started_at.elapsed().as_secs_f32();
        let raw_t = progress(elapsed, dur);
        if raw_t >= 1.0 {
            let activated_id = handoff.profile_id;
            state.handoff = None;
            state.manage_mode = false;
            let _ = store.select_profile(activated_id);
            return ProfileAction::Activated(activated_id);
        }
        ctx.request_repaint();
        handoff_active = true;
        bg_alpha = if reduced {
            (1.0 - ease_out_quint(raw_t)).clamp(0.0, 1.0)
        } else {
            (1.0 - ease_out_quint((raw_t * 2.2).clamp(0.0, 1.0))).clamp(0.0, 1.0)
        };
    }

    // Top VELVET wordmark.
    let brand_pos = Pos2::new(full_rect.left() + GUTTER_X, full_rect.top() + 26.0);
    painter.text(
        brand_pos,
        egui::Align2::LEFT_TOP,
        "VELVET",
        font_bold(22.0),
        with_alpha(Palette::ACCENT, bg_alpha),
    );

    // Entrance timing for title & tiles (55ms stagger, 280ms each; <= 140ms fade under reduced motion).
    let picker_elapsed = state.picker_entered_at.elapsed().as_secs_f32();
    let title_raw = if reduced {
        progress(picker_elapsed, 0.14)
    } else {
        progress(picker_elapsed, 0.28)
    };
    if title_raw < 1.0 {
        ctx.request_repaint();
    }
    let title_e = ease_out_quint(title_raw);
    let title_alpha = title_e * bg_alpha;
    let title_dy = if reduced { 0.0 } else { (1.0 - title_e) * 10.0 };

    let profiles = store.profiles.clone();
    let can_add = profiles.len() < MAX_PROFILES;
    let tile_count = profiles.len() + usize::from(can_add);
    if tile_count > 0 {
        state.focused_tile_idx = state.focused_tile_idx.min(tile_count - 1);
    } else {
        state.focused_tile_idx = 0;
    }

    let modal_blocking =
        state.pin_modal.is_some() || state.editor_modal.is_some() || state.avatar_studio.is_some();
    let interactive = !handoff_active && !modal_blocking;

    // Keyboard navigation (`Tab`, `Left/Right`, `Enter`, `Esc`) with `:focus-visible` tracking.
    let mut kb_activate_idx: Option<usize> = None;
    if interactive {
        ctx.input(|i| {
            if i.pointer.any_down() || i.pointer.delta().length_sq() > 4.0 {
                state.keyboard_focus_active = false;
            }
            if i.key_pressed(egui::Key::Escape) && state.manage_mode {
                state.manage_mode = false;
            }
            if tile_count > 0 {
                let shift = i.modifiers.shift;
                if i.key_pressed(egui::Key::ArrowRight)
                    || (!shift && i.key_pressed(egui::Key::Tab))
                {
                    if state.keyboard_focus_active {
                        state.focused_tile_idx = (state.focused_tile_idx + 1) % tile_count;
                    }
                    state.keyboard_focus_active = true;
                } else if i.key_pressed(egui::Key::ArrowLeft)
                    || (shift && i.key_pressed(egui::Key::Tab))
                {
                    if state.keyboard_focus_active {
                        state.focused_tile_idx =
                            (state.focused_tile_idx + tile_count - 1) % tile_count;
                    }
                    state.keyboard_focus_active = true;
                } else if (i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space))
                    && state.keyboard_focus_active
                {
                    kb_activate_idx = Some(state.focused_tile_idx);
                }
            }
        });
    }

    let tile_size = 128.0_f32;
    let tile_gap = 28.0_f32;
    let row_w = if tile_count > 0 {
        tile_count as f32 * tile_size + (tile_count.saturating_sub(1)) as f32 * tile_gap
    } else {
        tile_size
    };

    let center_y = full_rect.center().y - 18.0;
    let title_y = (center_y - 160.0).max(full_rect.top() + 88.0);
    let title_text = if state.manage_mode {
        crate::i18n::tr(&lang, "profiles.manage")
    } else {
        crate::i18n::tr(&lang, "profiles.whos_watching")
    };

    painter.text(
        Pos2::new(full_rect.center().x, title_y + title_dy),
        egui::Align2::CENTER_TOP,
        title_text,
        font_bold(34.0),
        with_alpha(Palette::INK, title_alpha),
    );

    if state.manage_mode {
        painter.text(
            Pos2::new(full_rect.center().x, title_y + 46.0 + title_dy),
            egui::Align2::CENTER_TOP,
            "Select a profile to edit its avatar, color, maturity rating, or PIN.",
            font_regular(13.5),
            with_alpha(Palette::INK_SECONDARY, title_alpha),
        );
    }

    // Horizontal centered row of 128×128 profile avatars.
    let row_top = title_y + 84.0;
    let row_left = (full_rect.center().x - row_w * 0.5).max(full_rect.left() + 24.0);

    for (idx, profile) in profiles.iter().enumerate() {
        let raw_p = if reduced {
            progress(picker_elapsed, 0.14)
        } else {
            stagger_progress(picker_elapsed, idx, 0.055, 0.28)
        };
        if raw_p < 1.0 {
            ctx.request_repaint();
        }
        let enter_e = ease_out_quint(raw_p);
        let tile_alpha = enter_e * bg_alpha;
        let enter_dy = if reduced { 0.0 } else { (1.0 - enter_e) * 16.0 };

        let x = row_left + idx as f32 * (tile_size + tile_gap);
        let base_avatar_rect =
            Rect::from_min_size(Pos2::new(x, row_top + enter_dy), Vec2::splat(tile_size));
        let hit_rect = Rect::from_min_size(
            Pos2::new(x, row_top + enter_dy),
            Vec2::new(tile_size, tile_size + 56.0),
        );

        let tile_id = egui::Id::new(("velvet_profile_tile", profile.id));
        let resp = ui.interact(hit_rect, tile_id, egui::Sense::click());
        let hovered = interactive && resp.hovered();
        let kb_focused =
            interactive && state.keyboard_focus_active && state.focused_tile_idx == idx;
        let pressed = interactive && resp.is_pointer_button_down_on();

        let hover_e = animate_exp_bool(
            &ctx,
            tile_id.with("hover"),
            hovered || kb_focused,
            18.0,
            14.0,
            dt,
        );
        let press_e = animate_exp_bool(&ctx, tile_id.with("press"), pressed, 28.0, 22.0, dt);
        let scale = if reduced {
            1.0
        } else {
            (1.0 + 0.025 * hover_e) * (1.0 - 0.03 * press_e)
        };
        let draw_rect =
            Rect::from_center_size(base_avatar_rect.center(), base_avatar_rect.size() * scale);

        let accent = parse_hex_color(&profile.accent_hex);
        let avatar_bg = resolve_avatar_bg(
            profile.avatar_id,
            profile.custom_avatar_path.as_deref(),
            profile.avatar_bg_hex.as_deref(),
        );

        // Hide the chosen tile in place during non-reduced handoff because it is painted zoomed on top.
        let is_handoff_target = state
            .handoff
            .as_ref()
            .is_some_and(|h| h.profile_id == profile.id);
        let effective_alpha = if is_handoff_target && !reduced {
            0.0
        } else {
            tile_alpha
        };

        if effective_alpha > 0.005 {
            paint_avatar_card(
                ui,
                &mut state.avatars,
                &ctx,
                draw_rect,
                profile.avatar_id,
                profile.custom_avatar_path.as_deref(),
                avatar_bg,
                accent,
                Radius::MODAL,
                effective_alpha,
                hover_e,
            );

            // Crisp YOUR COLOR ring on hover/focus.
            if hover_e > 0.02 {
                ui.painter().rect_stroke(
                    draw_rect.expand(2.5),
                    CornerRadius::same(Radius::MODAL + 2),
                    Stroke::new(2.2_f32, with_alpha(accent, hover_e * effective_alpha)),
                    egui::StrokeKind::Outside,
                );
            }

            // `:focus-visible` keyboard focus ring.
            if kb_focused {
                paint_focus_ring(
                    ui.painter(),
                    draw_rect.expand(4.0),
                    (Radius::MODAL + 4) as f32,
                    accent,
                );
            }

            // Clean edit pencil overlay in "Manage profiles" mode.
            if state.manage_mode {
                ui.painter().rect_filled(
                    draw_rect,
                    CornerRadius::same(Radius::MODAL),
                    Color32::from_rgba_unmultiplied(13, 13, 16, (132.0 * effective_alpha) as u8),
                );
                let badge_c = draw_rect.center();
                let circle_r = 21.0;
                ui.painter().circle_filled(
                    badge_c,
                    circle_r,
                    with_alpha(HARBOR_SURFACE, 0.94 * effective_alpha),
                );
                ui.painter().circle_stroke(
                    badge_c,
                    circle_r,
                    Stroke::new(1.2_f32, with_alpha(HARBOR_HAIRLINE, effective_alpha)),
                );
                paint_icon(
                    ui.painter(),
                    Rect::from_center_size(badge_c, Vec2::splat(16.0)),
                    Icon::Edit,
                    with_alpha(Palette::INK, effective_alpha),
                );
            }

            // Lock icon badge in top-right if PIN-protected.
            if profile.has_pin {
                let lock_center = Pos2::new(draw_rect.right() - 16.0, draw_rect.top() + 16.0);
                ui.painter().circle_filled(
                    lock_center,
                    11.5,
                    with_alpha(HARBOR_SURFACE, 0.92 * effective_alpha),
                );
                ui.painter().circle_stroke(
                    lock_center,
                    11.5,
                    Stroke::new(1.0_f32, with_alpha(HARBOR_HAIRLINE, effective_alpha)),
                );
                paint_icon(
                    ui.painter(),
                    Rect::from_center_size(lock_center, Vec2::splat(11.5)),
                    Icon::Lock,
                    with_alpha(Palette::INK, effective_alpha),
                );
            }

            // Profile name below avatar.
            let name_color = with_alpha(
                lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e),
                effective_alpha,
            );
            let display_name = truncate_chars(&profile.name, 14);
            ui.painter().text(
                Pos2::new(base_avatar_rect.center().x, base_avatar_rect.bottom() + 13.0),
                egui::Align2::CENTER_TOP,
                display_name,
                font_bold(14.5),
                name_color,
            );

            // `Kids` pill badge when maturity-restricted.
            if profile.maturity_level == MaturityLevel::Kids {
                let (mat_fg, mat_bg, mat_border) = maturity_badge_colors(MaturityLevel::Kids);
                let mat_g = ui.painter().layout_no_wrap(
                    "Kids".to_owned(),
                    font_bold(10.5),
                    with_alpha(mat_fg, effective_alpha),
                );
                let badge_w = mat_g.size().x + 16.0;
                let badge_pos = Pos2::new(
                    base_avatar_rect.center().x - badge_w * 0.5,
                    base_avatar_rect.bottom() + 36.0,
                );
                paint_badge(
                    ui.painter(),
                    badge_pos,
                    "Kids",
                    with_alpha(mat_fg, effective_alpha),
                    with_alpha(mat_bg, effective_alpha),
                    Some(with_alpha(mat_border, effective_alpha)),
                );
            }
        }

        if hovered {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        let activated = (interactive && resp.clicked()) || kb_activate_idx == Some(idx);
        if activated {
            state.focused_tile_idx = idx;
            if state.manage_mode {
                state.open_edit_modal(profile);
            } else if profile.has_pin {
                state.open_pin_modal(profile, Some(draw_rect));
            } else {
                state.handoff = Some(ProfileHandoff {
                    profile_id: profile.id,
                    avatar_id: profile.avatar_id,
                    custom_avatar_path: profile.custom_avatar_path.clone(),
                    avatar_bg_hex: profile.avatar_bg_hex.clone(),
                    accent_hex: profile.accent_hex.clone(),
                    name: profile.name.clone(),
                    started_at: Instant::now(),
                    source_rect: draw_rect,
                });
                ctx.request_repaint();
            }
        }
    }

    // "+ Add Profile" dashed matte card (capped at MAX_PROFILES = 5).
    if can_add {
        let idx = profiles.len();
        let raw_p = if reduced {
            progress(picker_elapsed, 0.14)
        } else {
            stagger_progress(picker_elapsed, idx, 0.055, 0.28)
        };
        if raw_p < 1.0 {
            ctx.request_repaint();
        }
        let enter_e = ease_out_quint(raw_p);
        let tile_alpha = enter_e * bg_alpha;
        let enter_dy = if reduced { 0.0 } else { (1.0 - enter_e) * 16.0 };

        let x = row_left + idx as f32 * (tile_size + tile_gap);
        let base_rect =
            Rect::from_min_size(Pos2::new(x, row_top + enter_dy), Vec2::splat(tile_size));
        let hit_rect = Rect::from_min_size(
            Pos2::new(x, row_top + enter_dy),
            Vec2::new(tile_size, tile_size + 56.0),
        );

        let add_id = egui::Id::new("velvet_add_profile_tile");
        let resp = ui.interact(hit_rect, add_id, egui::Sense::click());
        let hovered = interactive && resp.hovered();
        let kb_focused =
            interactive && state.keyboard_focus_active && state.focused_tile_idx == idx;
        let pressed = interactive && resp.is_pointer_button_down_on();

        let hover_e = animate_exp_bool(
            &ctx,
            add_id.with("hover"),
            hovered || kb_focused,
            18.0,
            14.0,
            dt,
        );
        let press_e = animate_exp_bool(&ctx, add_id.with("press"), pressed, 28.0, 22.0, dt);
        let scale = if reduced {
            1.0
        } else {
            (1.0 + 0.025 * hover_e) * (1.0 - 0.03 * press_e)
        };
        let draw_rect = Rect::from_center_size(base_rect.center(), base_rect.size() * scale);

        if tile_alpha > 0.005 {
            let fill = with_alpha(
                lerp_color(HARBOR_SURFACE, HARBOR_SURFACE_HOVER, hover_e),
                tile_alpha,
            );
            let border = with_alpha(
                lerp_color(HARBOR_HAIRLINE, Palette::INK_SECONDARY, hover_e),
                tile_alpha,
            );
            ui.painter()
                .rect_filled(draw_rect, CornerRadius::same(Radius::MODAL), fill);
            paint_dashed_rounded_border(ui.painter(), draw_rect, Radius::MODAL as f32, border, 1.4);

            if kb_focused {
                paint_focus_ring(
                    ui.painter(),
                    draw_rect.expand(4.0),
                    (Radius::MODAL + 4) as f32,
                    HARBOR_WHITE_PILL,
                );
            }

            let plus_color = with_alpha(
                lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e),
                tile_alpha,
            );
            paint_icon(
                ui.painter(),
                Rect::from_center_size(draw_rect.center(), Vec2::splat(30.0)),
                Icon::Plus,
                plus_color,
            );

            ui.painter().text(
                Pos2::new(base_rect.center().x, base_rect.bottom() + 13.0),
                egui::Align2::CENTER_TOP,
                crate::i18n::tr(&lang, "profiles.add"),
                font_bold(14.5),
                plus_color,
            );
        }

        if hovered {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        if (interactive && resp.clicked()) || kb_activate_idx == Some(idx) {
            state.focused_tile_idx = idx;
            state.open_create_modal();
        }
    }

    // Bottom controls: "Stay signed in" toggle (`harbor_toggle_switch`) + "Manage profiles" / "Done" ghost pill.
    let controls_top = row_top + tile_size + 92.0;
    let controls_rect = Rect::from_min_size(
        Pos2::new(full_rect.left() + 24.0, controls_top),
        Vec2::new((full_rect.width() - 48.0).max(220.0), 96.0),
    );
    if bg_alpha > 0.01 {
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(controls_rect), |ui| {
            ui.set_opacity(title_alpha);
            ui.vertical_centered(|ui| {
                // Stay signed in toggle row centered cleanly.
                let mut stay = store.stay_signed_in;
                let row_w = 248.0_f32;
                let (row_r, _) =
                    ui.allocate_exact_size(Vec2::new(row_w, 34.0), egui::Sense::hover());
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(row_r), |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.label(
                            egui::RichText::new(crate::i18n::tr(&lang, "profiles.stay_signed_in"))
                                .font(font_regular(13.5))
                                .color(Palette::INK_SECONDARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let toggle_resp = harbor_toggle_switch(ui, &mut stay);
                            if toggle_resp.changed() && interactive {
                                store.set_stay_signed_in(stay);
                            }
                        });
                    });
                });

                ui.add_space(16.0);

                let manage_label = if state.manage_mode {
                    crate::i18n::tr(&lang, "profiles.done")
                } else {
                    crate::i18n::tr(&lang, "profiles.manage")
                };
                if harbor_ghost_pill_button(ui, manage_label).clicked() && interactive {
                    state.manage_mode = !state.manage_mode;
                }
            });
        });
    }

    // Foreground chosen-avatar zoom-to-center + crossfade during handoff.
    if let Some(handoff) = state.handoff.clone() {
        let dur = if reduced { 0.14_f32 } else { 0.40_f32 };
        let raw_t = progress(handoff.started_at.elapsed().as_secs_f32(), dur);
        let accent = parse_hex_color(&handoff.accent_hex);
        let avatar_bg = resolve_avatar_bg(
            handoff.avatar_id,
            handoff.custom_avatar_path.as_deref(),
            handoff.avatar_bg_hex.as_deref(),
        );

        if !reduced {
            let move_t = ease_in_out_cubic(raw_t);
            let target_rect = Rect::from_center_size(
                Pos2::new(full_rect.center().x, full_rect.center().y - 16.0),
                Vec2::splat(176.0),
            );
            let cur_rect = lerp_rect(handoff.source_rect, target_rect, move_t);

            let card_alpha = if raw_t < 0.65 {
                1.0
            } else {
                (1.0 - ease_out_quint((raw_t - 0.65) / 0.35)).clamp(0.0, 1.0)
            };

            paint_avatar_card(
                ui,
                &mut state.avatars,
                &ctx,
                cur_rect,
                handoff.avatar_id,
                handoff.custom_avatar_path.as_deref(),
                avatar_bg,
                accent,
                Radius::MODAL + 2,
                card_alpha,
                1.0,
            );

            ui.painter().rect_stroke(
                cur_rect.expand(3.0),
                CornerRadius::same(Radius::MODAL + 4),
                Stroke::new(2.4_f32, with_alpha(accent, card_alpha)),
                egui::StrokeKind::Outside,
            );

            ui.painter().text(
                Pos2::new(cur_rect.center().x, cur_rect.bottom() + 18.0),
                egui::Align2::CENTER_TOP,
                &handoff.name,
                font_bold(20.0),
                with_alpha(Palette::INK, card_alpha),
            );
        }
    }

    ProfileAction::None
}

// =============================================================================
// 4. PROFILE MODALS (PIN ENTRY + CREATE/EDIT PROFILE + AVATAR STUDIO)
// =============================================================================

pub fn render_profile_modals(
    store: &mut LocalStore,
    state: &mut ProfileUiState,
    ctx: &egui::Context,
) -> ProfileAction {
    state.poll_photo_import();

    if state.pin_modal.is_some() {
        return render_pin_modal(store, state, ctx);
    }
    if state.avatar_studio.is_some() {
        return render_avatar_studio_modal(state, ctx);
    }
    if state.editor_modal.is_some() {
        return render_editor_modal(store, state, ctx);
    }
    ProfileAction::None
}

fn render_pin_modal(
    store: &mut LocalStore,
    state: &mut ProfileUiState,
    ctx: &egui::Context,
) -> ProfileAction {
    let Some(mut modal) = state.pin_modal.clone() else {
        return ProfileAction::None;
    };

    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let reduced = is_reduced_motion(ctx);
    let dur = if reduced { 0.14_f32 } else { 0.16_f32 };
    let raw_t = progress(modal.opened_at.elapsed().as_secs_f32(), dur);
    if raw_t < 1.0 {
        ctx.request_repaint();
    }
    let e = ease_out_quint(raw_t);

    // Keyboard capture: 0-9 (up to 6 digits), Backspace, Enter (4-6 digits), Escape.
    let mut submit_now = false;
    let mut cancel_now = false;
    ctx.input(|i| {
        if i.key_pressed(egui::Key::Escape) {
            cancel_now = true;
        }
        if i.key_pressed(egui::Key::Backspace) && !modal.digits.is_empty() {
            modal.digits.pop();
            modal.error = None;
        }
        if i.key_pressed(egui::Key::Enter) && modal.digits.len() >= 4 {
            submit_now = true;
        }
        for ev in &i.events {
            if let egui::Event::Text(txt) = ev {
                for ch in txt.chars() {
                    if ch.is_ascii_digit() && modal.digits.len() < 6 {
                        modal.digits.push(ch);
                        modal.error = None;
                    }
                }
            }
        }
    });

    let screen = ctx.screen_rect();

    // Backdrop scrim.
    egui::Area::new(egui::Id::new("velvet_pin_modal_scrim"))
        .fixed_pos(screen.min)
        .order(egui::Order::Foreground)
        .fade_in(false)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(
                rect,
                0.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, (190.0 * e) as u8),
            );
            if resp.clicked() {
                cancel_now = true;
            }
        });

    let modal_size = Vec2::new(400.0_f32.min(screen.width() - 32.0), 336.0);
    let fixed_rect = Rect::from_center_size(screen.center(), modal_size);
    let scale = if reduced { 1.0 } else { 0.96 + 0.04 * e };
    let visual_rect = Rect::from_center_size(screen.center(), modal_size * scale);
    let accent = parse_hex_color(&modal.accent_hex);
    let avatar_bg = resolve_avatar_bg(
        modal.avatar_id,
        modal.custom_avatar_path.as_deref(),
        modal.avatar_bg_hex.as_deref(),
    );

    egui::Area::new(egui::Id::new("velvet_pin_modal_card"))
        .fixed_pos(fixed_rect.min)
        .order(egui::Order::Tooltip)
        .fade_in(false)
        .show(ctx, |ui| {
            paint_harbor_modal_chrome(ui.painter(), visual_rect, e);

            let inner_rect = fixed_rect.shrink(26.0);
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                ui.set_opacity(e);
                ui.set_min_size(inner_rect.size());
                ui.set_max_size(inner_rect.size());

                // Header with avatar, name, and close button.
                ui.horizontal(|ui| {
                    let (av_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(46.0), egui::Sense::hover());
                    paint_avatar_card(
                        ui,
                        &mut state.avatars,
                        ctx,
                        av_rect,
                        modal.avatar_id,
                        modal.custom_avatar_path.as_deref(),
                        avatar_bg,
                        accent,
                        Radius::CARD,
                        e,
                        0.6,
                    );
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(truncate_chars(&modal.profile_name, 18))
                                .font(font_bold(18.0))
                                .color(Palette::INK),
                        );
                        ui.label(
                            egui::RichText::new("Enter your PIN (4–6 digits)")
                                .font(font_regular(12.5))
                                .color(Palette::INK_SECONDARY),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                        if close_icon_button(ui, "pin_modal_close_btn", dt).clicked() {
                            cancel_now = true;
                        }
                    });
                });

                ui.add_space(26.0);

                // Visual masked PIN dot slots (4 slots by default, expands up to 6 when typing >4).
                let slot_count = modal.digits.len().clamp(4, 6);
                let slot_w = if slot_count > 4 { 44.0_f32 } else { 54.0_f32 };
                let slot_h = 58.0_f32;
                let slot_gap = if slot_count > 4 { 10.0_f32 } else { 14.0_f32 };
                let slots_total_w =
                    slot_w * slot_count as f32 + slot_gap * (slot_count.saturating_sub(1)) as f32;
                let (slots_area, _) = ui.allocate_exact_size(
                    Vec2::new(inner_rect.width(), slot_h),
                    egui::Sense::hover(),
                );
                let start_x = slots_area.center().x - slots_total_w * 0.5;
                let active_idx = modal.digits.len().min(slot_count - 1);

                for idx in 0..slot_count {
                    let slot_rect = Rect::from_min_size(
                        Pos2::new(start_x + idx as f32 * (slot_w + slot_gap), slots_area.top()),
                        Vec2::new(slot_w, slot_h),
                    );
                    let filled = idx < modal.digits.len();
                    let is_current = idx == active_idx && modal.digits.len() < 6;
                    let border_color = if modal.error.is_some() {
                        Palette::ACCENT
                    } else if is_current || filled {
                        accent
                    } else {
                        HARBOR_HAIRLINE
                    };
                    let stroke_w = if is_current { 1.8_f32 } else { 1.0_f32 };

                    ui.painter().rect_filled(
                        slot_rect,
                        CornerRadius::same(Radius::CARD),
                        HARBOR_CANVAS,
                    );
                    ui.painter().rect_stroke(
                        slot_rect,
                        CornerRadius::same(Radius::CARD),
                        Stroke::new(stroke_w, border_color),
                        egui::StrokeKind::Inside,
                    );

                    if filled {
                        ui.painter()
                            .circle_filled(slot_rect.center(), 6.5, Palette::INK);
                    }
                }

                ui.add_space(16.0);

                ui.vertical_centered(|ui| {
                    if let Some(err) = &modal.error {
                        ui.label(
                            egui::RichText::new(err)
                                .font(font_bold(12.5))
                                .color(Palette::ACCENT),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new("Type digits 0–9 • Backspace to clear")
                                .font(font_regular(12.0))
                                .color(Palette::INK_MUTED),
                        );
                    }
                });

                ui.add_space(24.0);

                // Action buttons: Cancel ghost pill + crisp white Unlock pill.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if harbor_white_pill_button(ui, "Unlock").clicked() {
                        submit_now = true;
                    }
                    ui.add_space(8.0);
                    if harbor_ghost_pill_button(ui, "Cancel").clicked() {
                        cancel_now = true;
                    }
                });
            });
        });

    if cancel_now {
        state.pin_modal = None;
        return ProfileAction::None;
    }

    if submit_now {
        if modal.digits.len() < 4 || modal.digits.len() > 6 {
            modal.error = Some("Enter 4–6 digits".to_string());
        } else {
            match store.verify_profile_pin(modal.profile_id, &modal.digits) {
                Ok(true) => {
                    let profile_id = modal.profile_id;
                    let source_rect = modal.source_rect;
                    state.pin_modal = None;
                    if let Some(rect) = source_rect {
                        state.handoff = Some(ProfileHandoff {
                            profile_id,
                            avatar_id: modal.avatar_id,
                            custom_avatar_path: modal.custom_avatar_path,
                            avatar_bg_hex: modal.avatar_bg_hex,
                            accent_hex: modal.accent_hex,
                            name: modal.profile_name,
                            started_at: Instant::now(),
                            source_rect: rect,
                        });
                        ctx.request_repaint();
                        return ProfileAction::None;
                    } else {
                        let _ = store.select_profile(profile_id);
                        return ProfileAction::Activated(profile_id);
                    }
                }
                Ok(false) => {
                    modal.digits.clear();
                    modal.error = Some("Incorrect PIN. Try again.".to_string());
                }
                Err(err) => {
                    modal.digits.clear();
                    modal.error = Some(err.to_string());
                }
            }
        }
    }

    state.pin_modal = Some(modal);
    ProfileAction::None
}

fn render_editor_modal(
    store: &mut LocalStore,
    state: &mut ProfileUiState,
    ctx: &egui::Context,
) -> ProfileAction {
    let Some(mut editor) = state.editor_modal.clone() else {
        return ProfileAction::None;
    };

    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let reduced = is_reduced_motion(ctx);
    let dur = if reduced { 0.14_f32 } else { 0.16_f32 };
    let raw_t = progress(editor.opened_at.elapsed().as_secs_f32(), dur);
    if raw_t < 1.0 {
        ctx.request_repaint();
    }
    let e = ease_out_quint(raw_t);

    let mut close_now = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let mut save_now = false;
    let mut delete_now = false;
    let mut open_studio_now = false;
    let mut randomize_now = false;
    let mut upload_photo_now = false;

    let screen = ctx.screen_rect();

    // Backdrop scrim.
    egui::Area::new(egui::Id::new("velvet_editor_modal_scrim"))
        .fixed_pos(screen.min)
        .order(egui::Order::Foreground)
        .fade_in(false)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(
                rect,
                0.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, (190.0 * e) as u8),
            );
            if resp.clicked() {
                close_now = true;
            }
        });

    let modal_w = 540.0_f32.min(screen.width() - 32.0).max(380.0);
    let modal_h = 628.0_f32.min(screen.height() - 28.0).max(440.0);
    let modal_size = Vec2::new(modal_w, modal_h);
    let fixed_rect = Rect::from_center_size(screen.center(), modal_size);
    let scale = if reduced { 1.0 } else { 0.96 + 0.04 * e };
    let visual_rect = Rect::from_center_size(screen.center(), modal_size * scale);

    let is_edit = editor.editing_id.is_some();
    let can_delete = is_edit && store.profiles.len() > 1;
    let selected_accent = parse_hex_color(&editor.accent_hex);
    let preview_bg = parse_hex_color(&editor.avatar_bg_hex);

    egui::Area::new(egui::Id::new("velvet_editor_modal_card"))
        .fixed_pos(fixed_rect.min)
        .order(egui::Order::Tooltip)
        .fade_in(false)
        .show(ctx, |ui| {
            paint_harbor_modal_chrome(ui.painter(), visual_rect, e);

            let inner_rect = fixed_rect.shrink2(Vec2::new(28.0, 20.0));
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                ui.set_opacity(e);
                ui.set_min_size(inner_rect.size());
                ui.set_max_size(inner_rect.size());

                // Header (switches cleanly between Identity page and Security & Preferences sub-page).
                ui.allocate_ui_with_layout(
                    Vec2::new(inner_rect.width(), 36.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        if editor.security_expanded {
                            if transparent_back_button(ui, "editor_sec_back_btn").clicked() {
                                editor.security_expanded = false;
                            }
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new("Security & Preferences")
                                    .font(font_bold(19.0))
                                    .color(Palette::INK),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new(if is_edit {
                                    "Edit profile"
                                } else {
                                    "Create profile"
                                })
                                .font(font_bold(21.0))
                                .color(Palette::INK),
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if close_icon_button(ui, "editor_modal_close_btn", dt).clicked() {
                                close_now = true;
                            }
                        });
                    },
                );

                ui.add_space(10.0);
                paint_divider(ui, e);
                ui.add_space(12.0);

                // Body (clean ScrollArea only activates on very short viewports).
                let scroll_h = (inner_rect.height() - 106.0).max(200.0);
                egui::ScrollArea::vertical()
                    .id_salt("velvet_profile_editor_scroll")
                    .max_height(scroll_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if !editor.security_expanded {
                            // --- PAGE 1: IDENTITY, AVATAR, COLOR, SECURITY DRILL-DOWN ---
                            ui.horizontal(|ui| {
                                let (av_rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(68.0), egui::Sense::hover());
                                let active_path_ref = editor
                                    .custom_avatar_path
                                    .as_deref()
                                    .or(Some(editor.catalog_avatar_id.as_str()));
                                paint_avatar_card(
                                    ui,
                                    &mut state.avatars,
                                    ctx,
                                    av_rect,
                                    editor.avatar_id,
                                    active_path_ref,
                                    preview_bg,
                                    selected_accent,
                                    Radius::MODAL,
                                    e,
                                    0.9,
                                );

                                ui.add_space(16.0);

                                ui.vertical(|ui| {
                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new("Profile avatar")
                                            .font(font_bold(14.5))
                                            .color(Palette::INK),
                                    );
                                    ui.add_space(2.0);
                                    ui.label(
                                        egui::RichText::new("PNG, JPG, or WebP • auto-cropped")
                                            .font(font_regular(12.0))
                                            .color(Palette::INK_MUTED),
                                    );
                                    ui.add_space(10.0);
                                    ui.horizontal(|ui| {
                                        let upload_label = if state.import_in_progress {
                                            "Importing..."
                                        } else {
                                            "Upload photo"
                                        };
                                        if harbor_ghost_pill_button(ui, upload_label).clicked()
                                            && !state.import_in_progress
                                        {
                                            upload_photo_now = true;
                                        }
                                        if editor.custom_avatar_path.is_some() {
                                            ui.add_space(6.0);
                                            if harbor_ghost_pill_button(ui, "Remove").clicked() {
                                                editor.custom_avatar_path = None;
                                            }
                                        }
                                    });
                                });
                            });

                            ui.add_space(14.0);

                            // DISPLAY NAME input (Harbor matte styled, zero raw egui frame).
                            field_label(ui, "DISPLAY NAME");
                            ui.add_space(6.0);
                            harbor_modal_text_input(
                                ui,
                                "editor_display_name_input",
                                &mut editor.name,
                                "Enter display name",
                                ui.available_width(),
                                false,
                                24,
                            );

                            ui.add_space(14.0);

                            // Inline quick-pick strip (6 avatars) + Shuffle + Browse all button.
                            ui.horizontal(|ui| {
                                field_label(ui, "QUICK AVATARS");
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if compact_icon_pill(
                                            ui,
                                            "editor_choose_avatar_studio",
                                            None,
                                            "Browse all  ›",
                                            dt,
                                        )
                                        .clicked()
                                        {
                                            open_studio_now = true;
                                        }
                                        ui.add_space(6.0);
                                        if compact_icon_pill(
                                            ui,
                                            "editor_shuffle_avatar_btn",
                                            Some(Icon::Refresh),
                                            "Shuffle",
                                            dt,
                                        )
                                        .clicked()
                                        {
                                            randomize_now = true;
                                        }
                                    },
                                );
                            });
                            ui.add_space(8.0);

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 12.0;
                                for (idx, entry) in AVATAR_CATALOG.iter().take(6).enumerate() {
                                    let selected = editor.custom_avatar_path.is_none()
                                        && editor.catalog_avatar_id == entry.id;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::splat(56.0),
                                        egui::Sense::click(),
                                    );
                                    let av_id = egui::Id::new(("editor_quick_avatar", entry.id));
                                    let hover_e = animate_exp_bool(
                                        ctx,
                                        av_id,
                                        resp.hovered(),
                                        18.0,
                                        14.0,
                                        dt,
                                    );
                                    let tile_bg = if selected {
                                        preview_bg
                                    } else {
                                        parse_hex_color(entry.default_bg_hex)
                                    };
                                    paint_avatar_card(
                                        ui,
                                        &mut state.avatars,
                                        ctx,
                                        rect,
                                        idx as u8,
                                        Some(entry.id),
                                        tile_bg,
                                        selected_accent,
                                        Radius::CARD,
                                        e,
                                        if selected { 0.0 } else { hover_e * 0.55 },
                                    );
                                    if selected {
                                        ui.painter().rect_stroke(
                                            rect.expand(2.0),
                                            CornerRadius::same(Radius::CARD + 2),
                                            Stroke::new(2.0_f32, selected_accent),
                                            egui::StrokeKind::Outside,
                                        );
                                    }
                                    if resp.hovered() {
                                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if resp.clicked() {
                                        editor.catalog_avatar_id = entry.id.to_string();
                                        editor.avatar_id = (idx % 256) as u8;
                                        editor.custom_avatar_path = None;
                                        editor.avatar_bg_hex = entry.default_bg_hex.to_string();
                                    }
                                }
                            });

                            ui.add_space(14.0);

                            // YOUR COLOR swatch row + Custom toggle.
                            field_label(ui, "YOUR COLOR");
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
                                for swatch in ACCENT_SWATCHES.iter() {
                                    let hex = swatch.swatch_hex();
                                    let sw_color = parse_hex_color(hex);
                                    let selected = editor.accent_hex.eq_ignore_ascii_case(hex);
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::splat(28.0),
                                        egui::Sense::click(),
                                    );
                                    let c = rect.center();
                                    if selected {
                                        ui.painter().circle_stroke(
                                            c,
                                            13.5,
                                            Stroke::new(1.8_f32, Palette::INK),
                                        );
                                    }
                                    ui.painter().circle_filled(c, 10.5, sw_color);
                                    if selected {
                                        paint_icon(
                                            ui.painter(),
                                            Rect::from_center_size(c, Vec2::splat(10.0)),
                                            Icon::Check,
                                            Color32::WHITE,
                                        );
                                    }
                                    if resp.hovered() {
                                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if resp.clicked() {
                                        editor.accent_hex = hex.to_string();
                                        editor.custom_accent_input = hex.to_string();
                                    }
                                }

                                let custom_active = editor.custom_accent_open
                                    || !ACCENT_SWATCHES
                                        .iter()
                                        .any(|s| editor.accent_hex.eq_ignore_ascii_case(s.swatch_hex()));
                                if pill_button(
                                    ui,
                                    "editor_custom_accent_btn",
                                    None,
                                    "Custom",
                                    custom_active,
                                    false,
                                )
                                .clicked()
                                {
                                    editor.custom_accent_open = !editor.custom_accent_open;
                                }
                            });

                            if editor.custom_accent_open {
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    let mut color = parse_hex_color(&editor.accent_hex);
                                    if ui.color_edit_button_srgba(&mut color).changed() {
                                        let formatted = format_hex_rgb(color);
                                        editor.accent_hex = formatted.clone();
                                        editor.custom_accent_input = formatted;
                                    }
                                    ui.add_space(6.0);
                                    let hex_resp = harbor_modal_text_input(
                                        ui,
                                        "editor_custom_hex_input",
                                        &mut editor.custom_accent_input,
                                        "#RRGGBB",
                                        110.0,
                                        false,
                                        7,
                                    );
                                    if hex_resp.changed()
                                        && let Some(norm) =
                                            normalize_hex_color(&editor.custom_accent_input)
                                    {
                                        editor.accent_hex = norm;
                                    }
                                });
                            }

                            ui.add_space(14.0);

                            // Security & Preferences drill-down card (opens clean Page 2 instead of cramped accordion).
                            let pin_summary = if editor.clear_pin {
                                "PIN will be removed"
                            } else if !editor.pin_input.is_empty() {
                                "New PIN entered"
                            } else if editor.has_existing_pin {
                                "PIN protected"
                            } else {
                                "No PIN"
                            };
                            let security_subtitle = format!(
                                "{} • {} • {} / {}",
                                editor.maturity_level.as_str(),
                                pin_summary,
                                editor.preferred_ui_lang.to_uppercase(),
                                editor.preferred_audio_lang
                            );

                            if drilldown_row(
                                ui,
                                "editor_security_drilldown",
                                Some(Icon::Lock),
                                "Security & Preferences",
                                &security_subtitle,
                                false,
                                dt,
                            )
                            .clicked()
                            {
                                editor.security_expanded = true;
                            }
                        } else {
                            // --- PAGE 2: MATURITY, PIN & LANGUAGE DEFAULTS ---
                            field_label(ui, "MATURITY RATING");
                            ui.add_space(8.0);
                            let card_gap = 10.0_f32;
                            let card_w = ((ui.available_width() - card_gap) * 0.5).max(140.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = card_gap;
                                for level in MaturityLevel::ALL_VARIANTS {
                                    let active = editor.maturity_level == level;
                                    let desc = match level {
                                        MaturityLevel::Kids => "PG-13 / TV-14 & under",
                                        MaturityLevel::Adults => "Unrestricted catalog",
                                    };
                                    if selectable_option_card(
                                        ui,
                                        &format!("ed_mat_{:?}", level),
                                        card_w,
                                        level.as_str(),
                                        desc,
                                        active,
                                        selected_accent,
                                        dt,
                                    )
                                    .clicked()
                                    {
                                        editor.maturity_level = level;
                                    }
                                }
                            });

                            ui.add_space(18.0);

                            field_label(ui, "PROFILE PIN (OPTIONAL)");
                            ui.add_space(6.0);
                            ui.add_enabled_ui(!editor.clear_pin, |ui| {
                                let hint = if editor.has_existing_pin {
                                    "Leave blank to keep current PIN"
                                } else {
                                    "4–6 digit PIN (optional)"
                                };
                                harbor_modal_text_input(
                                    ui,
                                    "editor_pin_input",
                                    &mut editor.pin_input,
                                    hint,
                                    ui.available_width(),
                                    true,
                                    6,
                                );
                            });
                            editor.pin_input.retain(|c| c.is_ascii_digit());
                            if editor.pin_input.len() > 6 {
                                editor.pin_input.truncate(6);
                            }

                            if editor.has_existing_pin {
                                ui.add_space(10.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Remove existing PIN")
                                            .font(font_regular(13.0))
                                            .color(Palette::INK_SECONDARY),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if harbor_toggle_switch(ui, &mut editor.clear_pin)
                                                .changed()
                                                && editor.clear_pin
                                            {
                                                editor.pin_input.clear();
                                            }
                                        },
                                    );
                                });
                            }

                            ui.add_space(18.0);
                            paint_divider(ui, e);
                            ui.add_space(14.0);

                            field_label(ui, "UI LANGUAGE");
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                for (code, label) in UI_LANG_OPTIONS {
                                    let active = editor.preferred_ui_lang.eq_ignore_ascii_case(code);
                                    if pill_button(
                                        ui,
                                        &format!("ed_ui_lang_{code}"),
                                        None,
                                        label,
                                        active,
                                        false,
                                    )
                                    .clicked()
                                    {
                                        editor.preferred_ui_lang = code.to_string();
                                    }
                                }
                            });

                            ui.add_space(12.0);
                            field_label(ui, "SUBTITLE LANGUAGE");
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                for (code, label) in SUB_LANG_OPTIONS {
                                    let active =
                                        editor.preferred_sub_lang.eq_ignore_ascii_case(code);
                                    if pill_button(
                                        ui,
                                        &format!("ed_sub_lang_{code}"),
                                        None,
                                        label,
                                        active,
                                        false,
                                    )
                                    .clicked()
                                    {
                                        editor.preferred_sub_lang = code.to_string();
                                    }
                                }
                            });

                            ui.add_space(12.0);
                            field_label(ui, "AUDIO LANGUAGE");
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                for lang in AUDIO_LANG_OPTIONS {
                                    let active =
                                        editor.preferred_audio_lang.eq_ignore_ascii_case(lang);
                                    if pill_button(
                                        ui,
                                        &format!("ed_audio_lang_{lang}"),
                                        None,
                                        lang,
                                        active,
                                        false,
                                    )
                                    .clicked()
                                    {
                                        editor.preferred_audio_lang = lang.to_string();
                                    }
                                }
                            });
                        }

                        if let Some(err) = &editor.error {
                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new(err)
                                    .font(font_bold(12.5))
                                    .color(Palette::ACCENT),
                            );
                        }

                        ui.add_space(6.0);
                    });

                ui.add_space(8.0);
                paint_divider(ui, e);
                ui.add_space(12.0);

                // Footer: Delete (left) | Cancel / Back + Save/Create (right).
                ui.horizontal(|ui| {
                    if !editor.security_expanded
                        && can_delete
                        && subtle_delete_button(
                            ui,
                            "editor_delete_profile_btn",
                            "Delete profile",
                            dt,
                        )
                        .clicked()
                    {
                        delete_now = true;
                    } else if editor.security_expanded
                        && harbor_ghost_pill_button(ui, "Back to profile").clicked()
                    {
                        editor.security_expanded = false;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let save_label = if is_edit {
                            "Save changes"
                        } else {
                            "Create profile"
                        };
                        if harbor_white_pill_button(ui, save_label).clicked() {
                            save_now = true;
                        }
                        ui.add_space(8.0);
                        if harbor_ghost_pill_button(ui, "Cancel").clicked() {
                            close_now = true;
                        }
                    });
                });
            });
        });

    if close_now {
        state.editor_modal = None;
        return ProfileAction::None;
    }

    if delete_now && let Some(id) = editor.editing_id {
        match store.delete_profile(id) {
            Ok(()) => {
                state.editor_modal = None;
                if store.active_profile().is_none() {
                    return ProfileAction::SignedOut;
                }
                return ProfileAction::ProfileMutated;
            }
            Err(err) => {
                editor.error = Some(err.to_string());
            }
        }
    }

    if save_now {
        let trimmed_name = editor.name.trim().to_string();
        if trimmed_name.is_empty() {
            editor.error = Some("Display name cannot be empty.".to_string());
        } else if !editor.clear_pin
            && !editor.pin_input.is_empty()
            && (editor.pin_input.len() < 4 || editor.pin_input.len() > 6)
        {
            editor.error = Some("PIN must be 4–6 digits.".to_string());
        } else {
            let sub_lang = if editor.preferred_sub_lang.eq_ignore_ascii_case("Off")
                || editor.preferred_sub_lang.trim().is_empty()
            {
                None
            } else {
                Some(editor.preferred_sub_lang.clone())
            };

            let persisted_custom_path = editor
                .custom_avatar_path
                .clone()
                .or_else(|| Some(format!("catalog:{}", editor.catalog_avatar_id)));
            let persisted_bg_hex = if is_valid_hex_color(&editor.avatar_bg_hex) {
                Some(editor.avatar_bg_hex.clone())
            } else {
                None
            };

            let res = if let Some(id) = editor.editing_id {
                let pin_update = if editor.clear_pin {
                    PinUpdate::Clear
                } else if !editor.pin_input.is_empty() {
                    PinUpdate::Set(editor.pin_input.clone())
                } else {
                    PinUpdate::Keep
                };
                store.update_profile(
                    id,
                    UpdateProfileInput {
                        name: trimmed_name,
                        avatar_id: editor.avatar_id,
                        accent_hex: editor.accent_hex.clone(),
                        pin_update,
                        maturity_level: editor.maturity_level,
                        preferred_ui_lang: editor.preferred_ui_lang.clone(),
                        preferred_sub_lang: sub_lang,
                        preferred_audio_lang: editor.preferred_audio_lang.clone(),
                    },
                )
            } else {
                let pin = if editor.pin_input.is_empty() {
                    None
                } else {
                    Some(editor.pin_input.clone())
                };
                store.create_profile(CreateProfileInput {
                    name: trimmed_name,
                    avatar_id: editor.avatar_id,
                    accent_hex: editor.accent_hex.clone(),
                    pin,
                    maturity_level: editor.maturity_level,
                    preferred_ui_lang: editor.preferred_ui_lang.clone(),
                    preferred_sub_lang: sub_lang,
                    preferred_audio_lang: editor.preferred_audio_lang.clone(),
                })
            };

            match res {
                Ok(saved_profile) => {
                    let _ = store.update_profile_avatar(
                        saved_profile.id,
                        editor.avatar_id,
                        persisted_custom_path.as_deref(),
                        persisted_bg_hex.as_deref(),
                    );
                    state.editor_modal = None;
                    return ProfileAction::ProfileMutated;
                }
                Err(err) => {
                    editor.error = Some(err.to_string());
                }
            }
        }
    }

    state.editor_modal = Some(editor);

    if randomize_now {
        state.randomize_editor_avatar();
    }
    if upload_photo_now {
        let editing_id = state.editor_modal.as_ref().and_then(|ed| ed.editing_id);
        state.spawn_single_photo_upload(editing_id, ctx);
    }
    if open_studio_now {
        state.open_avatar_studio();
    }

    ProfileAction::None
}

// =============================================================================
// 5. CATEGORIZED AVATAR STUDIO MODAL
// =============================================================================

fn render_avatar_studio_modal(state: &mut ProfileUiState, ctx: &egui::Context) -> ProfileAction {
    let Some(mut studio) = state.avatar_studio.clone() else {
        return ProfileAction::None;
    };

    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let reduced = is_reduced_motion(ctx);
    let dur = if reduced { 0.14_f32 } else { 0.16_f32 };
    let raw_t = progress(studio.opened_at.elapsed().as_secs_f32(), dur);
    if raw_t < 1.0 {
        ctx.request_repaint();
    }
    let e = ease_out_quint(raw_t);

    let mut cancel_now = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let mut commit_now = false;
    let mut import_images_now = false;
    let mut import_folder_now = false;

    let screen = ctx.screen_rect();

    // Backdrop scrim.
    egui::Area::new(egui::Id::new("velvet_avatar_studio_scrim"))
        .fixed_pos(screen.min)
        .order(egui::Order::Foreground)
        .fade_in(false)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(
                rect,
                0.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, (196.0 * e) as u8),
            );
            if resp.clicked() {
                cancel_now = true;
            }
        });

    let modal_w = 740.0_f32.min(screen.width() - 32.0).max(460.0);
    let modal_h = 560.0_f32.min(screen.height() - 40.0).max(420.0);
    let modal_size = Vec2::new(modal_w, modal_h);
    let fixed_rect = Rect::from_center_size(screen.center(), modal_size);
    let scale = if reduced { 1.0 } else { 0.96 + 0.04 * e };
    let visual_rect = Rect::from_center_size(screen.center(), modal_size * scale);

    let selected_accent = state
        .editor_modal
        .as_ref()
        .map(|ed| parse_hex_color(&ed.accent_hex))
        .unwrap_or(Palette::ACCENT);
    let active_bg = parse_hex_color(&studio.bg_hex);

    egui::Area::new(egui::Id::new("velvet_avatar_studio_card"))
        .fixed_pos(fixed_rect.min)
        .order(egui::Order::Tooltip)
        .fade_in(false)
        .show(ctx, |ui| {
            paint_harbor_modal_chrome(ui.painter(), visual_rect, e);

            let inner_rect = fixed_rect.shrink2(Vec2::new(24.0, 20.0));
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                ui.set_opacity(e);
                ui.set_min_size(inner_rect.size());
                ui.set_max_size(inner_rect.size());

                // Top Header: Back + Title + count on left | Search + Close on right.
                ui.allocate_ui_with_layout(
                    Vec2::new(inner_rect.width(), 38.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        if transparent_back_button(ui, "avatar_studio_back_btn").clicked() {
                            cancel_now = true;
                        }
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("Choose an avatar")
                                .font(font_bold(19.0))
                                .color(Palette::INK),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(format!("{}", AVATAR_CATALOG.len()))
                                .font(font_regular(13.0))
                                .color(Palette::INK_MUTED),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if close_icon_button(ui, "avatar_studio_close_btn", dt).clicked() {
                                cancel_now = true;
                            }
                            ui.add_space(10.0);
                            harbor_modal_text_input(
                                ui,
                                "avatar_studio_search_input",
                                &mut studio.search_query,
                                "Search avatars...",
                                210.0,
                                false,
                                40,
                            );
                        });
                    },
                );

                ui.add_space(12.0);
                paint_divider(ui, e);

                // Two-column Harbor body: Left Category Sidebar + Right Grid.
                let body_h = (inner_rect.height() - 108.0).max(200.0);
                let (body_rect, _) = ui.allocate_exact_size(
                    Vec2::new(inner_rect.width(), body_h),
                    egui::Sense::hover(),
                );
                let sidebar_w = 166.0_f32;
                let left_rect = Rect::from_min_size(body_rect.min, Vec2::new(sidebar_w, body_h));
                let right_rect = Rect::from_min_max(
                    Pos2::new(left_rect.right() + 18.0, body_rect.top() + 12.0),
                    Pos2::new(body_rect.right(), body_rect.bottom()),
                );

                ui.painter().line_segment(
                    [
                        Pos2::new(left_rect.right() + 0.5, body_rect.top()),
                        Pos2::new(left_rect.right() + 0.5, body_rect.bottom()),
                    ],
                    Stroke::new(1.0_f32, with_alpha(HARBOR_ROW_DIVIDER, e)),
                );

                // Left Category Sidebar + Bottom Import buttons.
                let left_inner = Rect::from_min_max(
                    Pos2::new(left_rect.left(), left_rect.top() + 12.0),
                    Pos2::new(left_rect.right() - 12.0, left_rect.bottom() - 8.0),
                );
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left_inner), |ui| {
                    ui.set_min_size(left_inner.size());
                    ui.set_max_size(left_inner.size());

                    for &cat in AvatarCategory::ALL_TABS {
                        let is_active = studio.category == cat;
                        let count = filter_avatars(cat, "").len();
                        let row_w = left_inner.width();
                        let (r, resp) =
                            ui.allocate_exact_size(Vec2::new(row_w, 32.0), egui::Sense::click());
                        let h_e = animate_exp_bool(
                            ctx,
                            egui::Id::new(("studio_cat_nav", cat.label())),
                            resp.hovered(),
                            20.0,
                            14.0,
                            dt,
                        );
                        if is_active {
                            ui.painter().rect_filled(
                                r,
                                CornerRadius::same(7),
                                HARBOR_SURFACE_HOVER,
                            );
                        } else if h_e > 0.01 {
                            ui.painter().rect_filled(
                                r,
                                CornerRadius::same(7),
                                with_alpha(HARBOR_SURFACE_HOVER, h_e * 0.55),
                            );
                        }
                        let fg = if is_active {
                            HARBOR_WHITE_PILL
                        } else {
                            lerp_color(Palette::INK_SECONDARY, Palette::INK, h_e)
                        };
                        ui.painter().text(
                            Pos2::new(r.left() + 10.0, r.center().y),
                            egui::Align2::LEFT_CENTER,
                            cat.label(),
                            if is_active {
                                font_bold(13.0)
                            } else {
                                font_regular(13.0)
                            },
                            fg,
                        );
                        ui.painter().text(
                            Pos2::new(r.right() - 10.0, r.center().y),
                            egui::Align2::RIGHT_CENTER,
                            format!("{count}"),
                            font_regular(11.5),
                            Palette::INK_MUTED,
                        );
                        if resp.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            studio.category = cat;
                        }
                        ui.add_space(2.0);
                    }

                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        if let Some(msg) = &studio.status_message {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(msg)
                                        .font(font_regular(11.0))
                                        .color(Palette::INK_SECONDARY),
                                )
                                .wrap(),
                            );
                            ui.add_space(4.0);
                        }
                        if compact_icon_pill(
                            ui,
                            "studio_import_folder_btn",
                            Some(Icon::Plus),
                            "Import folder",
                            dt,
                        )
                        .clicked()
                            && !state.import_in_progress
                        {
                            import_folder_now = true;
                        }
                        ui.add_space(6.0);
                        if compact_icon_pill(
                            ui,
                            "studio_import_images_btn",
                            Some(Icon::Plus),
                            if state.import_in_progress {
                                "Importing..."
                            } else {
                                "Import images"
                            },
                            dt,
                        )
                        .clicked()
                            && !state.import_in_progress
                        {
                            import_images_now = true;
                        }
                    });
                });

                // Right Content: BACKGROUND swatches bar + 5-column scrollable grid.
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(right_rect), |ui| {
                    ui.set_min_size(right_rect.size());
                    ui.set_max_size(right_rect.size());

                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                        field_label(ui, "BACKGROUND");
                        ui.add_space(4.0);
                        for swatch in AVATAR_BG_SWATCHES.iter() {
                            let hex = swatch.swatch_hex();
                            let sw_color = parse_hex_color(hex);
                            let selected = studio.bg_hex.eq_ignore_ascii_case(hex);
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::click());
                            let c = rect.center();
                            if selected {
                                ui.painter().circle_stroke(
                                    c,
                                    11.5,
                                    Stroke::new(1.8_f32, Palette::INK),
                                );
                            }
                            ui.painter().circle_filled(c, 9.0, sw_color);
                            if selected {
                                paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(c, Vec2::splat(8.5)),
                                    Icon::Check,
                                    Color32::WHITE,
                                );
                            }
                            if resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let resp = resp.on_hover_text(swatch.swatch_label());
                            if resp.clicked() {
                                studio.bg_hex = hex.to_string();
                                studio.custom_bg_input = hex.to_string();
                            }
                        }
                        if pill_button(
                            ui,
                            "studio_custom_bg_btn",
                            None,
                            "Custom",
                            studio.custom_bg_open,
                            false,
                        )
                        .clicked()
                        {
                            studio.custom_bg_open = !studio.custom_bg_open;
                        }
                        if studio.custom_bg_open {
                            let mut color = parse_hex_color(&studio.bg_hex);
                            if ui.color_edit_button_srgba(&mut color).changed() {
                                let formatted = format_hex_rgb(color);
                                studio.bg_hex = formatted.clone();
                                studio.custom_bg_input = formatted;
                            }
                        }
                    });

                    ui.add_space(12.0);

                    let filtered = filter_avatars(studio.category, &studio.search_query);
                    let show_custom = studio.category == AvatarCategory::All
                        && studio.search_query.trim().is_empty();
                    let custom_paths = if show_custom {
                        state.imported_custom_avatars.clone()
                    } else {
                        Vec::new()
                    };

                    let grid_h = (right_rect.height() - 50.0).max(160.0);
                    let cols = 5_usize;
                    let cell_gap = 12.0_f32;
                    let cell_size = ((right_rect.width() - 16.0 - cell_gap * (cols - 1) as f32)
                        / cols as f32)
                        .clamp(68.0, 92.0);

                    egui::ScrollArea::vertical()
                        .id_salt("velvet_avatar_studio_grid_scroll")
                        .max_height(grid_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if filtered.is_empty() && custom_paths.is_empty() {
                                ui.add_space(48.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        egui::RichText::new("No avatars match your search")
                                            .font(font_bold(14.5))
                                            .color(Palette::INK_SECONDARY),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new(
                                            "Try another keyword or switch category.",
                                        )
                                        .font(font_regular(12.5))
                                        .color(Palette::INK_MUTED),
                                    );
                                });
                                return;
                            }

                            enum StudioTile<'a> {
                                Custom(&'a str),
                                Catalog(&'static AvatarEntry),
                            }
                            let mut tiles: Vec<StudioTile<'_>> =
                                Vec::with_capacity(custom_paths.len() + filtered.len());
                            for p in &custom_paths {
                                tiles.push(StudioTile::Custom(p.as_str()));
                            }
                            for entry in &filtered {
                                tiles.push(StudioTile::Catalog(entry));
                            }

                            for row_chunk in tiles.chunks(cols) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = cell_gap;
                                    for tile in row_chunk {
                                        match tile {
                                            StudioTile::Custom(path) => {
                                                let selected = studio.selected_custom_path.as_deref()
                                                    == Some(*path);
                                                let (rect, resp) = ui.allocate_exact_size(
                                                    Vec2::splat(cell_size),
                                                    egui::Sense::click(),
                                                );
                                                let tid = egui::Id::new(("studio_custom", *path));
                                                let hover_e = animate_exp_bool(
                                                    ctx,
                                                    tid,
                                                    resp.hovered(),
                                                    18.0,
                                                    14.0,
                                                    dt,
                                                );
                                                paint_avatar_card(
                                                    ui,
                                                    &mut state.avatars,
                                                    ctx,
                                                    rect,
                                                    0,
                                                    Some(*path),
                                                    active_bg,
                                                    selected_accent,
                                                    Radius::CARD,
                                                    e,
                                                    if selected { 0.0 } else { hover_e * 0.6 },
                                                );
                                                if selected {
                                                    paint_selected_tile_ring(
                                                        ui.painter(),
                                                        rect,
                                                        selected_accent,
                                                    );
                                                }
                                                if resp.hovered() {
                                                    ctx.set_cursor_icon(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                }
                                                if resp.clicked() {
                                                    studio.selected_custom_path =
                                                        Some((*path).to_string());
                                                }
                                            }
                                            StudioTile::Catalog(entry) => {
                                                let selected = studio.selected_custom_path.is_none()
                                                    && studio.selected_catalog_id == entry.id;
                                                let (col_r, resp) = ui.allocate_exact_size(
                                                    Vec2::new(cell_size, cell_size + 20.0),
                                                    egui::Sense::click(),
                                                );
                                                let rect = Rect::from_min_size(
                                                    col_r.min,
                                                    Vec2::splat(cell_size),
                                                );
                                                let tid = egui::Id::new(("studio_cat", entry.id));
                                                let hover_e = animate_exp_bool(
                                                    ctx,
                                                    tid,
                                                    resp.hovered(),
                                                    18.0,
                                                    14.0,
                                                    dt,
                                                );
                                                let tile_bg = if selected {
                                                    active_bg
                                                } else {
                                                    parse_hex_color(entry.default_bg_hex)
                                                };
                                                paint_avatar_card(
                                                    ui,
                                                    &mut state.avatars,
                                                    ctx,
                                                    rect,
                                                    catalog_index_by_id(entry.id),
                                                    Some(entry.id),
                                                    tile_bg,
                                                    selected_accent,
                                                    Radius::CARD,
                                                    e,
                                                    if selected { 0.0 } else { hover_e * 0.6 },
                                                );
                                                if selected {
                                                    paint_selected_tile_ring(
                                                        ui.painter(),
                                                        rect,
                                                        selected_accent,
                                                    );
                                                }
                                                ui.painter().text(
                                                    Pos2::new(rect.center().x, rect.bottom() + 6.0),
                                                    egui::Align2::CENTER_TOP,
                                                    truncate_chars(entry.label, 12),
                                                    font_regular(11.0),
                                                    if selected {
                                                        Palette::INK
                                                    } else {
                                                        Palette::INK_MUTED
                                                    },
                                                );
                                                if resp.hovered() {
                                                    ctx.set_cursor_icon(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                }
                                                if resp.clicked() {
                                                    studio.selected_catalog_id =
                                                        entry.id.to_string();
                                                    studio.selected_custom_path = None;
                                                    studio.bg_hex =
                                                        entry.default_bg_hex.to_string();
                                                    studio.custom_bg_input =
                                                        entry.default_bg_hex.to_string();
                                                }
                                            }
                                        }
                                    }
                                });
                                ui.add_space(10.0);
                            }
                        });
                });

                ui.add_space(8.0);
                paint_divider(ui, e);
                ui.add_space(12.0);

                // Footer: Done crisp white pill.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if harbor_white_pill_button(ui, "Done").clicked() {
                        commit_now = true;
                    }
                    ui.add_space(8.0);
                    if harbor_ghost_pill_button(ui, "Cancel").clicked() {
                        cancel_now = true;
                    }
                });
            });
        });

    if cancel_now {
        state.avatar_studio = None;
        return ProfileAction::None;
    }

    if commit_now {
        if let Some(editor) = state.editor_modal.as_mut() {
            editor.catalog_avatar_id = studio.selected_catalog_id.clone();
            editor.avatar_id = catalog_index_by_id(&studio.selected_catalog_id);
            editor.custom_avatar_path = studio.selected_custom_path.clone();
            editor.avatar_bg_hex = studio.bg_hex.clone();
        }
        state.avatar_studio = None;
        return ProfileAction::None;
    }

    state.avatar_studio = Some(studio);

    if import_images_now {
        state.spawn_batch_photo_import(false, ctx);
    } else if import_folder_now {
        state.spawn_batch_photo_import(true, ctx);
    }

    ProfileAction::None
}

// =============================================================================
// 6. HARMONIZED NAVBAR PROFILE PILL & DROPDOWN POPOVER
// =============================================================================

pub fn render_nav_profile_menu(
    store: &mut LocalStore,
    state: &mut ProfileUiState,
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    open_settings: &mut bool,
) -> ProfileAction {
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let reduced = is_reduced_motion(ctx);

    let active_profile = store.active_profile().cloned();
    let display_name = active_profile
        .as_ref()
        .map(|p| truncate_chars(&p.name, 14))
        .unwrap_or_else(|| "Profile".to_string());
    let avatar_id = active_profile.as_ref().map(|p| p.avatar_id).unwrap_or(0);
    let custom_path = active_profile
        .as_ref()
        .and_then(|p| p.custom_avatar_path.as_deref());
    let avatar_bg = resolve_avatar_bg(
        avatar_id,
        custom_path,
        active_profile
            .as_ref()
            .and_then(|p| p.avatar_bg_hex.as_deref()),
    );
    let accent = active_profile
        .as_ref()
        .map(|p| parse_hex_color(&p.accent_hex))
        .unwrap_or(Palette::ACCENT);

    // Compact 34px-tall avatar + name matte pill button in the navbar.
    let name_galley = ui
        .painter()
        .layout_no_wrap(display_name.clone(), font_bold(12.5), Palette::INK);
    let pill_w = (24.0 + 8.0 + name_galley.size().x + 22.0 + 12.0).clamp(88.0, 196.0);
    let (pill_rect, pill_resp) =
        ui.allocate_exact_size(Vec2::new(pill_w, 34.0), egui::Sense::click());
    state.nav_trigger_rect = Some(pill_rect);

    let pill_id = egui::Id::new("velvet_nav_profile_pill");
    let hovered = pill_resp.hovered();
    let pressed = pill_resp.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(
        ctx,
        pill_id.with("h"),
        hovered || state.nav_menu_open,
        18.0,
        14.0,
        dt,
    );
    let press_e = animate_exp_bool(ctx, pill_id.with("p"), pressed, 28.0, 22.0, dt);
    let pill_scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_pill = Rect::from_center_size(pill_rect.center(), pill_rect.size() * pill_scale);

    let bg = lerp_color(HARBOR_SURFACE, HARBOR_SURFACE_HOVER, hover_e);
    let border = lerp_color(HARBOR_HAIRLINE, accent, hover_e * 0.75);
    ui.painter()
        .rect_filled(draw_pill, CornerRadius::same(Radius::PILL), bg);
    ui.painter().rect_stroke(
        draw_pill,
        CornerRadius::same(Radius::PILL),
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );

    let av_rect = Rect::from_center_size(
        Pos2::new(draw_pill.left() + 17.0, draw_pill.center().y),
        Vec2::splat(24.0),
    );
    paint_avatar_card(
        ui,
        &mut state.avatars,
        ctx,
        av_rect,
        avatar_id,
        custom_path,
        avatar_bg,
        accent,
        12,
        1.0,
        if state.nav_menu_open {
            0.85
        } else {
            hover_e * 0.5
        },
    );

    let text_pos = Pos2::new(
        av_rect.right() + 8.0,
        draw_pill.center().y - name_galley.size().y * 0.5,
    );
    ui.painter().galley(text_pos, name_galley, Palette::INK);

    paint_chevron_down(
        ui.painter(),
        Pos2::new(draw_pill.right() - 13.0, draw_pill.center().y),
        lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e),
        state.nav_menu_open,
    );

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if pill_resp.clicked() {
        state.nav_menu_open = !state.nav_menu_open;
    }

    // Popover animation: 160ms in / 120ms out spring (<= 150ms opacity fade under reduced motion).
    let pop_e = if reduced {
        animate_exp_bool(
            ctx,
            egui::Id::new("velvet_nav_profile_menu_reduced"),
            state.nav_menu_open,
            46.0,
            46.0,
            dt,
        )
    } else {
        if state.nav_menu_open {
            state.nav_menu_spring.stiffness = 420.0;
            state.nav_menu_spring.damping = 41.0;
            state.nav_menu_spring.target = 1.0;
        } else {
            state.nav_menu_spring.stiffness = 560.0;
            state.nav_menu_spring.damping = 47.3;
            state.nav_menu_spring.target = 0.0;
        }
        if state.nav_menu_spring.step(dt) {
            ctx.request_repaint();
        }
        state.nav_menu_spring.value.clamp(0.0, 1.0)
    };

    if !state.nav_menu_open && pop_e <= 0.01 {
        return ProfileAction::None;
    }

    if state.nav_menu_open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.nav_menu_open = false;
    }

    let trigger = state.nav_trigger_rect.unwrap_or(pill_rect);
    let screen = ctx.screen_rect();
    let other_profiles: Vec<Profile> = store
        .profiles
        .iter()
        .filter(|p| active_profile.as_ref().is_none_or(|a| a.id != p.id))
        .cloned()
        .collect();

    let pop_w = 276.0_f32;
    let others_h = if other_profiles.is_empty() {
        0.0
    } else {
        other_profiles.len() as f32 * 40.0 + 14.0
    };
    let pop_h = 84.0 + others_h + 174.0;

    let anchor_right = trigger.right().min(screen.right() - 12.0);
    let pop_left = (anchor_right - pop_w).max(screen.left() + 12.0);
    let pop_top = (trigger.bottom() + 8.0).min(screen.bottom() - pop_h - 12.0);
    let fixed_pop = Rect::from_min_size(Pos2::new(pop_left, pop_top), Vec2::new(pop_w, pop_h));

    // Scale from top-right trigger anchor (0.96 -> 1.0), zero scale under reduced motion.
    let pop_scale = if reduced { 1.0 } else { 0.96 + 0.04 * pop_e };
    let anchor = Pos2::new(fixed_pop.right(), fixed_pop.top());
    let visual_pop = Rect::from_min_max(
        Pos2::new(anchor.x - fixed_pop.width() * pop_scale, anchor.y),
        Pos2::new(anchor.x, anchor.y + fixed_pop.height() * pop_scale),
    );

    // Click outside trigger + popover closes the menu.
    if state.nav_menu_open {
        let clicked_outside = ctx.input(|i| {
            i.pointer.primary_clicked()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !fixed_pop.contains(p) && !trigger.contains(p))
        });
        if clicked_outside {
            state.nav_menu_open = false;
        }
    }

    let mut action = ProfileAction::None;

    egui::Area::new(egui::Id::new("velvet_nav_profile_popover"))
        .fixed_pos(fixed_pop.min)
        .order(egui::Order::Tooltip)
        .fade_in(false)
        .show(ctx, |ui| {
            // Harbor Neutral Matte popover (`#151519`, 1px `HARBOR_HAIRLINE`).
            let p = ui.painter();
            paint_elevation_shadow(p, visual_pop, Radius::POPOVER, pop_e);
            p.rect_filled(
                visual_pop,
                CornerRadius::same(Radius::POPOVER),
                with_alpha(HARBOR_SURFACE, pop_e),
            );
            p.rect_stroke(
                visual_pop,
                CornerRadius::same(Radius::POPOVER),
                Stroke::new(1.0_f32, with_alpha(HARBOR_HAIRLINE, pop_e)),
                egui::StrokeKind::Inside,
            );

            let inner = fixed_pop.shrink(14.0);
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.set_opacity(pop_e);
                ui.set_min_size(inner.size());
                ui.set_max_size(inner.size());

                // Active profile header.
                if let Some(active) = &active_profile {
                    let active_bg = resolve_avatar_bg(
                        active.avatar_id,
                        active.custom_avatar_path.as_deref(),
                        active.avatar_bg_hex.as_deref(),
                    );
                    ui.horizontal(|ui| {
                        let (av_r, _) =
                            ui.allocate_exact_size(Vec2::splat(38.0), egui::Sense::hover());
                        paint_avatar_card(
                            ui,
                            &mut state.avatars,
                            ctx,
                            av_r,
                            active.avatar_id,
                            active.custom_avatar_path.as_deref(),
                            active_bg,
                            accent,
                            Radius::CONTROL,
                            pop_e,
                            0.85,
                        );
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(truncate_chars(&active.name, 18))
                                    .font(font_bold(14.5))
                                    .color(Palette::INK),
                            );
                            ui.horizontal(|ui| {
                                if active.maturity_level == MaturityLevel::Kids {
                                    let (fg, bg, border) =
                                        maturity_badge_colors(MaturityLevel::Kids);
                                    let badge_pos = ui.cursor().min;
                                    let w = paint_badge(
                                        ui.painter(),
                                        badge_pos,
                                        "Kids",
                                        with_alpha(fg, pop_e),
                                        with_alpha(bg, pop_e),
                                        Some(with_alpha(border, pop_e)),
                                    );
                                    ui.allocate_exact_size(
                                        Vec2::new(w, 18.0),
                                        egui::Sense::hover(),
                                    );
                                } else {
                                    ui.label(
                                        egui::RichText::new("Active profile")
                                            .font(font_regular(11.5))
                                            .color(Palette::INK_MUTED),
                                    );
                                }
                                if active.has_pin {
                                    ui.add_space(4.0);
                                    let (lr, _) = ui.allocate_exact_size(
                                        Vec2::splat(13.0),
                                        egui::Sense::hover(),
                                    );
                                    paint_icon(
                                        ui.painter(),
                                        lr,
                                        Icon::Lock,
                                        with_alpha(Palette::INK_SECONDARY, pop_e),
                                    );
                                }
                            });
                        });
                    });
                }

                ui.add_space(10.0);
                paint_divider(ui, pop_e);
                ui.add_space(8.0);

                // Other profiles list.
                if !other_profiles.is_empty() {
                    for other in &other_profiles {
                        let row_w = ui.available_width();
                        let (row_rect, row_resp) = ui.allocate_exact_size(
                            Vec2::new(row_w, 36.0),
                            egui::Sense::click(),
                        );
                        let row_id = egui::Id::new(("nav_switch_profile", other.id));
                        let rh = animate_exp_bool(ctx, row_id, row_resp.hovered(), 20.0, 14.0, dt);
                        if rh > 0.01 {
                            ui.painter().rect_filled(
                                row_rect,
                                CornerRadius::same(Radius::CONTROL),
                                with_alpha(HARBOR_SURFACE_HOVER, rh * pop_e),
                            );
                        }
                        let other_accent = parse_hex_color(&other.accent_hex);
                        let other_bg = resolve_avatar_bg(
                            other.avatar_id,
                            other.custom_avatar_path.as_deref(),
                            other.avatar_bg_hex.as_deref(),
                        );
                        let o_av = Rect::from_center_size(
                            Pos2::new(row_rect.left() + 20.0, row_rect.center().y),
                            Vec2::splat(26.0),
                        );
                        paint_avatar_card(
                            ui,
                            &mut state.avatars,
                            ctx,
                            o_av,
                            other.avatar_id,
                            other.custom_avatar_path.as_deref(),
                            other_bg,
                            other_accent,
                            6,
                            pop_e,
                            rh * 0.7,
                        );
                        ui.painter().text(
                            Pos2::new(o_av.right() + 10.0, row_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            truncate_chars(&other.name, 16),
                            font_regular(13.5),
                            with_alpha(
                                lerp_color(Palette::INK_SECONDARY, Palette::INK, rh),
                                pop_e,
                            ),
                        );
                        if other.has_pin {
                            let lr = Rect::from_center_size(
                                Pos2::new(row_rect.right() - 14.0, row_rect.center().y),
                                Vec2::splat(12.0),
                            );
                            paint_icon(
                                ui.painter(),
                                lr,
                                Icon::Lock,
                                with_alpha(Palette::INK_MUTED, pop_e),
                            );
                        }
                        if row_resp.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if row_resp.clicked() && state.nav_menu_open {
                            state.nav_menu_open = false;
                            if other.has_pin {
                                state.open_pin_modal(other, None);
                            } else {
                                let _ = store.select_profile(other.id);
                                action = ProfileAction::Activated(other.id);
                            }
                        }
                        ui.add_space(4.0);
                    }

                    ui.add_space(4.0);
                    paint_divider(ui, pop_e);
                    ui.add_space(8.0);
                }

                // "Stay signed in" toggle (`harbor_toggle_switch`).
                let menu_lang = state.lang.clone();
                let mut stay = store.stay_signed_in;
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(crate::i18n::tr(&menu_lang, "profiles.stay_signed_in"))
                            .font(font_regular(13.0))
                            .color(Palette::INK_SECONDARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if harbor_toggle_switch(ui, &mut stay).changed() && state.nav_menu_open {
                            store.set_stay_signed_in(stay);
                        }
                    });
                });

                ui.add_space(8.0);

                // "Settings" row.
                if popover_action_row(
                    ui,
                    "nav_menu_settings",
                    Some(Icon::Settings),
                    crate::i18n::tr(&menu_lang, "profiles.settings"),
                    Palette::INK,
                    pop_e,
                    dt,
                )
                .clicked()
                    && state.nav_menu_open
                {
                    state.nav_menu_open = false;
                    *open_settings = true;
                }

                ui.add_space(2.0);

                // "Manage Profiles" row.
                if popover_action_row(
                    ui,
                    "nav_menu_manage",
                    Some(Icon::Edit),
                    crate::i18n::tr(&menu_lang, "profiles.manage"),
                    Palette::INK,
                    pop_e,
                    dt,
                )
                .clicked()
                    && state.nav_menu_open
                {
                    state.nav_menu_open = false;
                    state.manage_mode = true;
                    state.picker_entered_at = Instant::now();
                    action = ProfileAction::SignedOut;
                }

                ui.add_space(2.0);

                // "Switch profile / Sign out" row.
                if popover_action_row(
                    ui,
                    "nav_menu_sign_out",
                    Some(Icon::LogOut),
                    crate::i18n::tr(&menu_lang, "profiles.sign_out"),
                    Palette::INK_SECONDARY,
                    pop_e,
                    dt,
                )
                .clicked()
                    && state.nav_menu_open
                {
                    state.nav_menu_open = false;
                    state.manage_mode = false;
                    state.picker_entered_at = Instant::now();
                    store.sign_out();
                    action = ProfileAction::SignedOut;
                }
            });
        });

    action
}

// =============================================================================
// 7. SHARED HARBOR PAINT & WIDGET HELPERS
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn paint_avatar_card(
    ui: &egui::Ui,
    avatars: &mut AvatarTextures,
    ctx: &egui::Context,
    rect: Rect,
    avatar_id: u8,
    custom_avatar_path: Option<&str>,
    avatar_bg: Color32,
    accent: Color32,
    radius: u8,
    alpha: f32,
    border_highlight: f32,
) {
    let cr = CornerRadius::same(radius);
    ui.painter()
        .rect_filled(rect, cr, with_alpha(avatar_bg, alpha));

    if let Some(tex) = avatars.get_for_profile(ctx, avatar_id, custom_avatar_path) {
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        paint_rounded_image(
            ui,
            rect,
            tex.id(),
            uv,
            cr,
            Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8),
        );
    } else {
        paint_icon(
            ui.painter(),
            Rect::from_center_size(rect.center(), rect.size() * 0.44),
            Icon::User,
            with_alpha(Palette::INK_SECONDARY, alpha),
        );
    }

    let border_col = lerp_color(HARBOR_HAIRLINE, accent, border_highlight.clamp(0.0, 1.0));
    let stroke_w = 1.0 + 1.0 * border_highlight.clamp(0.0, 1.0);
    ui.painter().rect_stroke(
        rect,
        cr,
        Stroke::new(stroke_w, with_alpha(border_col, alpha)),
        egui::StrokeKind::Inside,
    );
}

fn paint_selected_tile_ring(painter: &egui::Painter, rect: Rect, accent: Color32) {
    painter.rect_stroke(
        rect.expand(2.0),
        CornerRadius::same(Radius::CARD + 2),
        Stroke::new(2.2_f32, accent),
        egui::StrokeKind::Outside,
    );
    let badge_c = Pos2::new(rect.right() - 10.0, rect.top() + 10.0);
    painter.circle_filled(badge_c, 8.5, accent);
    paint_icon(
        painter,
        Rect::from_center_size(badge_c, Vec2::splat(9.0)),
        Icon::Check,
        Color32::WHITE,
    );
}

/// Matte Harbor modal card (`#151519`, 1px `HARBOR_HAIRLINE`, subtle elevation shadow).
fn paint_harbor_modal_chrome(painter: &egui::Painter, rect: Rect, alpha: f32) {
    paint_elevation_shadow(painter, rect, Radius::MODAL, alpha);
    painter.rect_filled(
        rect,
        CornerRadius::same(Radius::MODAL),
        with_alpha(HARBOR_SURFACE, alpha),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(Radius::MODAL),
        Stroke::new(1.0_f32, with_alpha(HARBOR_HAIRLINE, alpha)),
        egui::StrokeKind::Inside,
    );
}

/// Dashed matte border for the "+ Add profile" card.
fn paint_dashed_rounded_border(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    color: Color32,
    stroke_w: f32,
) {
    let inset = rect.shrink(1.0);
    let stroke = Stroke::new(stroke_w, color);
    let dash = 7.0_f32;
    let gap = 5.0_f32;
    let step = dash + gap;

    let mut x = inset.left() + radius;
    let x_end = inset.right() - radius;
    while x < x_end {
        let seg_end = (x + dash).min(x_end);
        painter.line_segment(
            [Pos2::new(x, inset.top()), Pos2::new(seg_end, inset.top())],
            stroke,
        );
        painter.line_segment(
            [
                Pos2::new(x, inset.bottom()),
                Pos2::new(seg_end, inset.bottom()),
            ],
            stroke,
        );
        x += step;
    }

    let mut y = inset.top() + radius;
    let y_end = inset.bottom() - radius;
    while y < y_end {
        let seg_end = (y + dash).min(y_end);
        painter.line_segment(
            [Pos2::new(inset.left(), y), Pos2::new(inset.left(), seg_end)],
            stroke,
        );
        painter.line_segment(
            [
                Pos2::new(inset.right(), y),
                Pos2::new(inset.right(), seg_end),
            ],
            stroke,
        );
        y += step;
    }

    let corners = [
        (
            Pos2::new(inset.left() + radius, inset.top() + radius),
            std::f32::consts::PI,
            1.5 * std::f32::consts::PI,
        ),
        (
            Pos2::new(inset.right() - radius, inset.top() + radius),
            1.5 * std::f32::consts::PI,
            2.0 * std::f32::consts::PI,
        ),
        (
            Pos2::new(inset.right() - radius, inset.bottom() - radius),
            0.0,
            0.5 * std::f32::consts::PI,
        ),
        (
            Pos2::new(inset.left() + radius, inset.bottom() - radius),
            0.5 * std::f32::consts::PI,
            std::f32::consts::PI,
        ),
    ];
    for (center, a0, a1) in corners {
        let pts: Vec<Pos2> = (0..=5)
            .map(|i| {
                let t = i as f32 / 5.0;
                let a = a0 + (a1 - a0) * t;
                Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin())
            })
            .collect();
        painter.add(egui::Shape::line(pts, stroke));
    }
}

fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(font_bold(11.0))
            .color(HARBOR_GROUP_LABEL),
    );
}

fn paint_divider(ui: &mut egui::Ui, alpha: f32) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), rect.center().y),
            Pos2::new(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0_f32, with_alpha(HARBOR_ROW_DIVIDER, alpha)),
    );
}

fn harbor_modal_text_input(
    ui: &mut egui::Ui,
    id_salt: &str,
    buf: &mut String,
    hint: &str,
    width: f32,
    password: bool,
    max_chars: usize,
) -> egui::Response {
    let frame_resp = egui::Frame::new()
        .fill(HARBOR_CANVAS)
        .stroke(Stroke::new(1.0_f32, HARBOR_HAIRLINE))
        .corner_radius(CornerRadius::same(Radius::CONTROL))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.add_sized(
                Vec2::new((width - 26.0).max(80.0), 22.0),
                egui::TextEdit::singleline(buf)
                    .id_salt(id_salt)
                    .password(password)
                    .char_limit(max_chars)
                    .frame(false)
                    .font(font_regular(13.5))
                    .text_color(Palette::INK)
                    .hint_text(
                        egui::RichText::new(hint)
                            .font(font_regular(13.5))
                            .color(Palette::INK_MUTED),
                    ),
            )
        });
    if frame_resp.inner.has_focus() {
        paint_focus_ring(
            ui.painter(),
            frame_resp.response.rect,
            Radius::CONTROL as f32,
            HARBOR_WHITE_PILL,
        );
    }
    frame_resp.inner
}

#[allow(clippy::too_many_arguments)]
fn selectable_option_card(
    ui: &mut egui::Ui,
    id_salt: &str,
    width: f32,
    title: &str,
    subtitle: &str,
    active: bool,
    accent: Color32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(id_salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 58.0), egui::Sense::click());
    let hover_e = animate_exp_bool(&ctx, id.with("h"), resp.hovered(), 20.0, 14.0, dt);
    let bg = if active {
        HARBOR_SURFACE_HOVER
    } else {
        lerp_color(HARBOR_CANVAS, HARBOR_SURFACE_HOVER, hover_e * 0.5)
    };
    let border_col = if active {
        accent
    } else {
        HARBOR_HAIRLINE
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(Radius::CARD), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(Radius::CARD),
        Stroke::new(if active { 1.6_f32 } else { 1.0_f32 }, border_col),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 14.0, rect.top() + 14.0),
        egui::Align2::LEFT_TOP,
        title,
        font_bold(13.5),
        Palette::INK,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 14.0, rect.top() + 34.0),
        egui::Align2::LEFT_TOP,
        subtitle,
        font_regular(11.5),
        Palette::INK_MUTED,
    );
    if active {
        let chk_c = Pos2::new(rect.right() - 18.0, rect.top() + 18.0);
        ui.painter().circle_filled(chk_c, 8.0, accent);
        paint_icon(
            ui.painter(),
            Rect::from_center_size(chk_c, Vec2::splat(9.0)),
            Icon::Check,
            Color32::WHITE,
        );
    }
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn maturity_badge_colors(level: MaturityLevel) -> (Color32, Color32, Color32) {
    match level {
        MaturityLevel::Kids => (
            Palette::EMERALD,
            Color32::from_rgba_unmultiplied(34, 197, 94, 24),
            Color32::from_rgba_unmultiplied(34, 197, 94, 88),
        ),
        MaturityLevel::Adults => (
            Palette::INK_SECONDARY,
            Color32::from_rgba_unmultiplied(168, 168, 179, 20),
            Color32::from_rgba_unmultiplied(168, 168, 179, 64),
        ),
    }
}

/// Harbor hairline drill-down card row (used for "Choose an avatar >" and "Security").
fn drilldown_row(
    ui: &mut egui::Ui,
    id_salt: &str,
    icon: Option<Icon>,
    title: &str,
    subtitle: &str,
    expanded: bool,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(id_salt);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), egui::Sense::click());
    let hover_e = animate_exp_bool(&ctx, id.with("h"), resp.hovered(), 20.0, 14.0, dt);
    let bg = lerp_color(HARBOR_SURFACE, HARBOR_SURFACE_HOVER, hover_e);

    ui.painter()
        .rect_filled(rect, CornerRadius::same(Radius::CARD), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(Radius::CARD),
        Stroke::new(1.0_f32, HARBOR_HAIRLINE),
        egui::StrokeKind::Inside,
    );

    let text_x = if let Some(ic) = icon {
        let ic_r = Rect::from_center_size(
            Pos2::new(rect.left() + 22.0, rect.center().y),
            Vec2::splat(16.0),
        );
        paint_icon(ui.painter(), ic_r, ic, Palette::INK_SECONDARY);
        rect.left() + 42.0
    } else {
        rect.left() + 14.0
    };

    ui.painter().text(
        Pos2::new(text_x, rect.center().y - 8.0),
        egui::Align2::LEFT_CENTER,
        title,
        font_bold(13.5),
        Palette::INK,
    );
    ui.painter().text(
        Pos2::new(text_x, rect.center().y + 9.0),
        egui::Align2::LEFT_CENTER,
        subtitle,
        font_regular(11.5),
        Palette::INK_MUTED,
    );

    let chev_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 18.0, rect.center().y),
        Vec2::splat(14.0),
    );
    paint_icon(
        ui.painter(),
        chev_rect,
        if expanded {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        },
        lerp_color(Palette::INK_MUTED, Palette::INK, hover_e),
    );

    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn compact_icon_pill(
    ui: &mut egui::Ui,
    id_salt: &str,
    icon: Option<Icon>,
    label: &str,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(id_salt);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_regular(12.0), Palette::INK_SECONDARY);
    let icon_w = if icon.is_some() { 13.0 + 5.0 } else { 0.0 };
    let size = Vec2::new(galley.size().x + icon_w + 18.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover_e = animate_exp_bool(&ctx, id.with("h"), resp.hovered(), 20.0, 14.0, dt);
    let press_e = animate_exp_bool(
        &ctx,
        id.with("p"),
        resp.is_pointer_button_down_on(),
        28.0,
        22.0,
        dt,
    );
    let scale = if is_reduced_motion(&ctx) {
        1.0
    } else {
        1.0 - 0.03 * press_e
    };
    let draw_r = Rect::from_center_size(rect.center(), rect.size() * scale);

    ui.painter().rect_filled(
        draw_r,
        CornerRadius::same(Radius::PILL),
        lerp_color(HARBOR_CANVAS, HARBOR_SURFACE_HOVER, hover_e),
    );
    ui.painter().rect_stroke(
        draw_r,
        CornerRadius::same(Radius::PILL),
        Stroke::new(1.0_f32, HARBOR_HAIRLINE),
        egui::StrokeKind::Inside,
    );

    let fg = lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e);
    let mut cx = draw_r.left() + 9.0;
    if let Some(ic) = icon {
        let ic_r =
            Rect::from_center_size(Pos2::new(cx + 6.5, draw_r.center().y), Vec2::splat(12.5));
        paint_icon(ui.painter(), ic_r, ic, fg);
        cx += 18.0;
    }
    ui.painter().galley(
        Pos2::new(cx, draw_r.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn close_icon_button(ui: &mut egui::Ui, id_salt: &str, dt: f32) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(id_salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), egui::Sense::click());
    let hover_e = animate_exp_bool(&ctx, id.with("h"), resp.hovered(), 20.0, 14.0, dt);
    let press_e = animate_exp_bool(
        &ctx,
        id.with("p"),
        resp.is_pointer_button_down_on(),
        28.0,
        22.0,
        dt,
    );
    let scale = if is_reduced_motion(&ctx) {
        1.0
    } else {
        1.0 - 0.03 * press_e
    };
    let draw_r = Rect::from_center_size(rect.center(), rect.size() * scale);

    ui.painter().circle_filled(
        draw_r.center(),
        draw_r.width() * 0.5,
        lerp_color(HARBOR_CANVAS, HARBOR_SURFACE_HOVER, hover_e),
    );
    ui.painter().circle_stroke(
        draw_r.center(),
        draw_r.width() * 0.5,
        Stroke::new(1.0_f32, HARBOR_HAIRLINE),
    );
    paint_icon(
        ui.painter(),
        Rect::from_center_size(draw_r.center(), Vec2::splat(12.0)),
        Icon::Close,
        lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e),
    );
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn subtle_delete_button(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(id_salt);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_regular(13.0), Palette::INK_MUTED);
    let size = Vec2::new(galley.size().x + 36.0, 36.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover_e = animate_exp_bool(&ctx, id.with("h"), resp.hovered(), 18.0, 14.0, dt);
    let press_e = animate_exp_bool(
        &ctx,
        id.with("p"),
        resp.is_pointer_button_down_on(),
        28.0,
        22.0,
        dt,
    );
    let scale = if is_reduced_motion(&ctx) {
        1.0
    } else {
        1.0 - 0.03 * press_e
    };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    if hover_e > 0.01 {
        ui.painter().rect_filled(
            draw_rect,
            CornerRadius::same(Radius::PILL),
            Color32::from_rgba_unmultiplied(229, 9, 20, (28.0 * hover_e) as u8),
        );
    }

    let fg = lerp_color(Palette::INK_MUTED, Palette::ACCENT, hover_e);
    let ic_r = Rect::from_center_size(
        Pos2::new(draw_rect.left() + 14.0, draw_rect.center().y),
        Vec2::splat(13.5),
    );
    paint_icon(ui.painter(), ic_r, Icon::Trash, fg);
    ui.painter().galley(
        Pos2::new(
            draw_rect.left() + 26.0,
            draw_rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        fg,
    );
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn popover_action_row(
    ui: &mut egui::Ui,
    id_salt: &str,
    icon: Option<Icon>,
    label: &str,
    base_color: Color32,
    alpha: f32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(id_salt);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), egui::Sense::click());
    let hover_e = animate_exp_bool(&ctx, id.with("h"), resp.hovered(), 20.0, 14.0, dt);
    if hover_e > 0.01 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(Radius::CONTROL),
            with_alpha(HARBOR_SURFACE_HOVER, hover_e * alpha),
        );
    }
    let fg = with_alpha(lerp_color(base_color, Palette::INK, hover_e), alpha);
    let text_x = if let Some(ic) = icon {
        let ic_rect = Rect::from_center_size(
            Pos2::new(rect.left() + 18.0, rect.center().y),
            Vec2::splat(14.5),
        );
        paint_icon(ui.painter(), ic_rect, ic, fg);
        rect.left() + 34.0
    } else {
        rect.left() + 10.0
    };
    ui.painter().text(
        Pos2::new(text_x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font_regular(13.5),
        fg,
    );
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    let t = t.clamp(0.0, 1.0);
    Rect::from_min_max(
        Pos2::new(
            a.min.x + (b.min.x - a.min.x) * t,
            a.min.y + (b.min.y - a.min.y) * t,
        ),
        Pos2::new(
            a.max.x + (b.max.x - a.max.x) * t,
            a.max.y + (b.max.y - a.max.y) * t,
        ),
    )
}

/// Small downward/upward chevron for the navbar profile pill.
fn paint_chevron_down(painter: &egui::Painter, center: Pos2, color: Color32, open: bool) {
    let dx = 4.0_f32;
    let dy = if open { -2.2_f32 } else { 2.2_f32 };
    let pts = vec![
        Pos2::new(center.x - dx, center.y - dy),
        Pos2::new(center.x, center.y + dy),
        Pos2::new(center.x + dx, center.y - dy),
    ];
    painter.add(egui::Shape::line(pts, Stroke::new(1.5_f32, color)));
}

// =============================================================================
// 8. HEADLESS EGUI UNIT TESTS
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_local_store(tag: &str) -> LocalStore {
        let dir = std::env::temp_dir().join(format!(
            "velvet_profiles_ui_test_{}_{}_{}",
            tag,
            std::process::id(),
            unix_millis_now()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        LocalStore::load_from_dir(dir)
    }

    fn headless_raw_input() -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
            ..Default::default()
        }
    }

    #[test]
    fn profile_picker_renders_cleanly_in_headless_egui() {
        let mut store = temp_local_store("picker");
        let mut state = ProfileUiState::default();
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        let mut action = ProfileAction::None;

        let _ = ctx.run(headless_raw_input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                action = render_profile_picker(&mut store, &mut state, ui);
            });
        });

        assert_eq!(action, ProfileAction::None);
        assert!(!state.manage_mode);
        assert!(state.editor_modal.is_none());
        assert!(state.avatar_studio.is_none());
    }

    #[test]
    fn editor_modal_state_transitions() {
        let mut store = temp_local_store("editor");
        let mut state = ProfileUiState::default();

        // Open create editor.
        state.open_editor(None);
        assert!(state.editor_modal.is_some());
        assert!(state.editor_modal.as_ref().unwrap().editing_id.is_none());
        assert!(!state.editor_modal.as_ref().unwrap().security_expanded);

        // Toggle security drill-down and render Page 2 headlessly.
        state.toggle_security_drilldown();
        assert!(state.editor_modal.as_ref().unwrap().security_expanded);
        let ctx_p2 = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx_p2);
        let out_p2 = ctx_p2.run(headless_raw_input(), |ctx| {
            let _ = render_profile_modals(&mut store, &mut state, ctx);
        });
        assert!(
            out_p2
                .shapes
                .iter()
                .any(|_| true),
            "expected Page 2 modal shapes"
        );
        state.toggle_security_drilldown();
        assert!(!state.editor_modal.as_ref().unwrap().security_expanded);

        // Randomize avatar clears custom path and picks a valid catalog entry.
        if let Some(ed) = state.editor_modal.as_mut() {
            ed.custom_avatar_path = Some("dummy.png".to_string());
        }
        state.randomize_editor_avatar();
        let ed = state.editor_modal.as_ref().unwrap();
        assert!(ed.custom_avatar_path.is_none());
        assert!(find_avatar(&ed.catalog_avatar_id).is_some());

        // Open edit modal for existing profile and render headlessly.
        if let Some(existing) = store.profiles.first().cloned() {
            state.open_editor(Some(&existing));
            assert_eq!(
                state.editor_modal.as_ref().unwrap().editing_id,
                Some(existing.id)
            );
            assert_eq!(state.editor_modal.as_ref().unwrap().name, existing.name);
        }

        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        let mut modal_action = ProfileAction::None;
        let _ = ctx.run(headless_raw_input(), |ctx| {
            modal_action = render_profile_modals(&mut store, &mut state, ctx);
        });
        assert_eq!(modal_action, ProfileAction::None);
    }

    #[test]
    fn avatar_studio_filtering_by_category_and_query() {
        let mut store = temp_local_store("studio");
        let mut state = ProfileUiState::default();

        state.open_editor(None);
        state.open_avatar_studio();
        assert!(state.avatar_studio.is_some());

        // Filter by category.
        let all_entries = filter_avatars(AvatarCategory::All, "");
        assert!(!all_entries.is_empty());

        let cats_entries = filter_avatars(AvatarCategory::Cats, "");
        assert!(cats_entries.iter().all(|e| e.category == AvatarCategory::Cats));

        // Filter by search query matching the first catalog entry's label.
        if let Some(first) = AVATAR_CATALOG.first() {
            let query = first.label;
            let matched = filter_avatars(AvatarCategory::All, query);
            assert!(matched.iter().any(|e| e.id == first.id));

            if let Some(studio) = state.avatar_studio.as_mut() {
                studio.category = first.category;
                studio.search_query = query.to_string();
            }
        }

        // Render Avatar Studio headlessly in egui::Context::run.
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        let mut modal_action = ProfileAction::None;
        let _ = ctx.run(headless_raw_input(), |ctx| {
            modal_action = render_profile_modals(&mut store, &mut state, ctx);
        });
        assert_eq!(modal_action, ProfileAction::None);
        assert!(state.avatar_studio.is_some());
    }
}
