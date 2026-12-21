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
    AVATAR_BG_SWATCHES, AVATAR_CATALOG, AvatarCategory, AvatarEntry, PROFILE_COLORS,
    filter_avatars, find_avatar, random_avatar_id,
};
use crate::icons::{Icon, paint_icon};
use crate::motion::{
    EASE_DRAWER, Spring, animate_exp_bool, ease_in_out_cubic, ease_out_quint, is_reduced_motion,
    progress, stagger_progress,
};
use crate::storage::LocalStore;
use crate::theme::{
    GUTTER_X, HARBOR_HAIRLINE, HARBOR_ROW_DIVIDER, HARBOR_SURFACE, HARBOR_SURFACE_HOVER,
    HARBOR_WHITE_PILL, Palette, Radius, SURFACE_PURE_BLACK, font_bold, font_regular,
    harbor_dropdown, harbor_ghost_pill_button, harbor_toggle_switch, lerp_color, paint_badge,
    paint_elevation_shadow, paint_focus_ring, paint_rounded_image, surface_canvas_color,
    surface_card_color, surface_elevated_color, surface_scrim_color, truncate_chars, with_alpha,
};
use crate::ui::browse::surface_theme_from_canvas;
/// Parse a `#RRGGBB` / `RRGGBB` hex string via `theme::parse_hex_color`,
/// falling back to `Palette::ACCENT` when invalid (preserves compatibility with `ui::settings`).
pub fn parse_hex_color(hex: &str) -> Color32 {
    crate::theme::parse_hex_color(hex).unwrap_or(Palette::ACCENT)
}

// =============================================================================
// 1. CONSTANTS, SWATCH ADAPTER & AVATAR TEXTURE CACHE
// =============================================================================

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

const DEFAULT_AVATAR_BG_HEX: &str = "";
const MAX_CUSTOM_AVATAR_PX: u32 = 256;

// Profile Studio Design Tokens (matching Profile Studio — Edit Profile & 3D Avatars)
const STUDIO_CANVAS: Color32 = Color32::from_rgb(9, 9, 11); // #09090b
const STUDIO_SURFACE_2: Color32 = Color32::from_rgb(27, 27, 31); // #1b1b1f
const STUDIO_SURFACE_3: Color32 = Color32::from_rgb(35, 35, 41); // #232329
const STUDIO_INPUT_BG: Color32 = Color32::from_rgb(15, 15, 18); // #0f0f12
const STUDIO_INPUT_FOCUS_BG: Color32 = Color32::from_rgb(18, 18, 22); // #121216
const STUDIO_CARD_BG: Color32 = Color32::from_rgb(16, 16, 19); // #101013
const STUDIO_CARD_HOVER: Color32 = Color32::from_rgb(22, 22, 27); // #16161b
const STUDIO_CARD_SELECTED: Color32 = Color32::from_rgb(23, 23, 28); // #17171c
const STUDIO_SIDEBAR_BG: Color32 = Color32::from_rgb(17, 17, 19); // #111113
const STUDIO_POPOVER_BG: Color32 = Color32::from_rgb(26, 26, 31); // #1a1a1f
const STUDIO_TEXT_PRIMARY: Color32 = Color32::from_rgb(244, 244, 245); // #f4f4f5
const STUDIO_TEXT_SECONDARY: Color32 = Color32::from_rgb(161, 161, 170); // #a1a1aa
const STUDIO_TEXT_MUTED: Color32 = Color32::from_rgb(113, 113, 122); // #71717a
const STUDIO_DANGER: Color32 = Color32::from_rgb(239, 68, 68); // #ef4444
const STUDIO_SUCCESS: Color32 = Color32::from_rgb(34, 197, 94); // #22c55e
const STUDIO_SUCCESS_TEXT: Color32 = Color32::from_rgb(5, 46, 22); // #052e16

const STUDIO_MODAL_RADIUS: u8 = 20;
const STUDIO_CARD_RADIUS: u8 = 14;
const STUDIO_CONTROL_RADIUS: u8 = 10;
const STUDIO_TILE_RADIUS: u8 = 14;
const STUDIO_MODAL_W_COMPACT: f32 = 520.0;
const STUDIO_MODAL_W_AVATAR: f32 = 920.0;
const STUDIO_SIDEBAR_W: f32 = 188.0;

fn studio_subtle_border(alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, (20.4 * alpha.clamp(0.0, 1.0)) as u8)
}

fn studio_strong_border(alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, (40.8 * alpha.clamp(0.0, 1.0)) as u8)
}

fn studio_hover_fill(alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, (14.0 * alpha.clamp(0.0, 1.0)) as u8)
}

/// Reads the live application accent color published every frame in `app.rs`.
fn live_app_accent(ctx: &egui::Context) -> Color32 {
    ctx.data(|d| d.get_temp::<Color32>(egui::Id::new("velvet_live_accent")))
        .unwrap_or(Palette::ACCENT)
}

fn live_surface_theme(ctx: &egui::Context) -> &'static str {
    ctx.data(|d| d.get_temp::<&'static str>(egui::Id::new("velvet_live_surface_theme")))
        .unwrap_or("pure_black")
}

/// Returns a guaranteed-readable foreground color (dark ink on bright fills, pure white on dark fills).
fn contrast_on(bg: Color32) -> Color32 {
    let lum = 0.299 * (bg.r() as f32) + 0.587 * (bg.g() as f32) + 0.114 * (bg.b() as f32);
    if lum > 160.0 {
        Color32::from_rgb(13, 13, 16)
    } else {
        Color32::WHITE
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
pub(crate) fn resolve_avatar_bg(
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
    crate::storage::velvet_data_dir().join("avatars")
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

/// Why the PIN gate was opened: entering a locked profile or unlocking it for editing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinPurpose {
    EnterProfile,
    EditProfile,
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
    pub purpose: PinPurpose,
    /// When `true` and `purpose == PinPurpose::EditProfile`, opening the editor after PIN
    /// verification preserves `return_to_settings_on_close = true`.
    pub return_to_settings_on_close: bool,
    /// Timestamp of the last wrong PIN attempt for the 240ms horizontal shake animation.
    pub shake_at: Option<Instant>,
    /// Per-slot entry timestamps for the 110ms dot scale-in animation (`0.75 -> 1.0`).
    pub digit_entered_at: [Option<Instant>; 6],
    /// Quiet hint when 4 or 5 digits did not match yet (user may have a 5–6 digit PIN or press Enter).
    pub pending_mismatch_hint: bool,
}

/// Active view inside the unified 3-view Profile Studio modal shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileModalView {
    /// View 1 (`520px`): Edit / Create Profile (hero avatar, name, upload, 4-avatar stack bar,
    /// `YOUR COLOR` swatches, `Security & Preferences` navigation card).
    EditProfile,
    /// View 2 (`520px`): Security & Preferences (maturity rating, optional PIN, language dropdowns).
    Security,
    /// View 3 (`920px`): Choose an Avatar workspace (category sidebar, background toolbar,
    /// grouped 3D avatar grid, custom imports, footer preview).
    ChooseAvatar,
}

impl ProfileModalView {
    /// Target modal width in logical pixels for this view.
    pub fn target_width(self) -> f32 {
        match self {
            ProfileModalView::EditProfile | ProfileModalView::Security => STUDIO_MODAL_W_COMPACT,
            ProfileModalView::ChooseAvatar => STUDIO_MODAL_W_AVATAR,
        }
    }
}

/// Sidebar filter in View 3 (`Choose an avatar`): either a bundled catalog category or `Imported`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioCategoryFilter {
    Catalog(AvatarCategory),
    Imported,
}

#[derive(Debug, Clone)]
pub struct ProfileEditorState {
    pub editing_id: Option<i64>,
    pub name: String,
    pub avatar_id: u8,
    pub catalog_avatar_id: String,
    pub custom_avatar_path: Option<String>,
    /// Empty string `""` means "Default" (each avatar uses its own `default_bg_hex`);
    /// non-empty `#RRGGBB` overrides the avatar backdrop.
    pub avatar_bg_hex: String,
    pub accent_hex: String,
    pub custom_accent_input: String,
    pub custom_accent_open: bool,
    pub maturity_level: MaturityLevel,
    pub preferred_ui_lang: String,
    pub preferred_sub_lang: String,
    pub preferred_audio_lang: String,
    pub pin_input: String,
    pub pin_visible: bool,
    pub clear_pin: bool,
    pub has_existing_pin: bool,
    /// Kept synchronized with `active_view == ProfileModalView::Security` for compatibility.
    pub security_expanded: bool,
    pub active_view: ProfileModalView,
    pub view_switched_at: Instant,
    pub width_anim_from: f32,
    pub width_anim_target: f32,
    pub width_anim_started_at: Instant,
    pub pin_shake_at: Option<Instant>,
    pub shuffle_spin_at: Option<Instant>,
    pub saved_commit_at: Option<Instant>,
    pub pending_close_after_save: bool,
    pub info_popover_open: bool,
    pub randomize_counter: u64,
    pub error: Option<String>,
    pub opened_at: Instant,
}

#[derive(Debug, Clone)]
pub struct AvatarStudioState {
    pub category: AvatarCategory,
    pub filter: StudioCategoryFilter,
    pub search_query: String,
    pub selected_catalog_id: String,
    pub selected_custom_path: Option<String>,
    /// Empty string `""` means Default (use avatar's `default_bg_hex`), otherwise `#RRGGBB`.
    pub bg_hex: String,
    pub custom_bg_input: String,
    pub custom_bg_open: bool,
    pub status_message: Option<String>,
    #[allow(dead_code)]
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
    /// When `true`, the Profile Studio modal was opened from Settings' Profile card so
    /// closing or saving returns cleanly to Settings without leaving the Settings route.
    pub return_to_settings_on_close: bool,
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
            canvas_bg: SURFACE_PURE_BLACK,
            return_to_settings_on_close: false,
            import_rx: None,
            import_in_progress: false,
        }
    }
}

fn next_default_profile_name(existing: &[Profile]) -> String {
    let mut n = (existing.len() + 1).max(2);
    loop {
        let candidate = format!("Profile {n}");
        let taken = existing
            .iter()
            .any(|p| p.name.trim().eq_ignore_ascii_case(&candidate));
        if !taken {
            return candidate;
        }
        n += 1;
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

    /// Opens View 1 (`Edit Profile`) from Settings' Profile card so `Save changes` / `Cancel` / `X`
    /// closes the modal and stays right on Settings.
    #[allow(dead_code)]
    pub fn open_editor_from_settings(&mut self, profile: &Profile) {
        self.open_edit_modal(profile);
        self.return_to_settings_on_close = true;
    }

    /// Requests editing a profile: if the profile is PIN-protected (`profile.has_pin`), opens the
    /// PIN gate with `PinPurpose::EditProfile`; otherwise opens the Profile Studio editor directly.
    pub fn request_edit_profile(&mut self, profile: &Profile) {
        if profile.has_pin {
            self.open_pin_modal_with_purpose(profile, None, PinPurpose::EditProfile, false);
        } else {
            self.open_edit_modal(profile);
        }
    }

    /// Requests editing a profile from Settings: gates locked profiles behind `PinPurpose::EditProfile`
    /// while preserving `return_to_settings_on_close` once unlocked.
    #[allow(dead_code)]
    pub fn request_edit_profile_from_settings(&mut self, profile: &Profile) {
        if profile.has_pin {
            self.open_pin_modal_with_purpose(profile, None, PinPurpose::EditProfile, true);
        } else {
            self.open_editor_from_settings(profile);
        }
    }

    /// Returns `true` when any profile modal (PIN entry, Edit/Security/Avatar Studio) is open.
    #[allow(dead_code)]
    pub fn is_modal_open(&self) -> bool {
        self.pin_modal.is_some() || self.editor_modal.is_some() || self.avatar_studio.is_some()
    }

    /// Closes the unified Profile Studio modal (and any active Avatar Studio draft), returning
    /// whether the modal had been opened from Settings (`return_to_settings_on_close`).
    #[allow(dead_code)]
    pub fn close_editor_modal(&mut self) -> bool {
        let was_from_settings = self.return_to_settings_on_close;
        self.editor_modal = None;
        self.avatar_studio = None;
        self.return_to_settings_on_close = false;
        was_from_settings
    }

    /// Switches the active view inside the unified 3-view Profile Studio modal with animated width
    /// (`520px` <-> `920px`) and crossfade transition.
    #[allow(dead_code)]
    pub fn switch_modal_view(&mut self, target: ProfileModalView) {
        let now = Instant::now();
        let seed_studio = if target == ProfileModalView::ChooseAvatar {
            self.editor_modal.as_ref().map(|ed| {
                (
                    ed.catalog_avatar_id.clone(),
                    ed.custom_avatar_path.clone(),
                    ed.avatar_bg_hex.clone(),
                )
            })
        } else {
            None
        };

        if let Some(editor) = self.editor_modal.as_mut() {
            if editor.active_view == target && (target != ProfileModalView::ChooseAvatar || self.avatar_studio.is_some()) {
                return;
            }
            let current_w = animated_modal_width(editor, false);
            let next_w = target.target_width();
            editor.width_anim_from = current_w;
            editor.width_anim_target = next_w;
            editor.width_anim_started_at = now;
            editor.active_view = target;
            editor.security_expanded = target == ProfileModalView::Security;
            editor.view_switched_at = now;
            editor.info_popover_open = false;
            editor.custom_accent_open = false;
            editor.error = None;
        }

        if let Some((selected_catalog_id, selected_custom_path, bg_hex)) = seed_studio {
            self.refresh_imported_custom_avatars();
            let custom_bg_input = if is_valid_hex_color(&bg_hex) {
                bg_hex.clone()
            } else {
                "#18181B".to_string()
            };
            self.avatar_studio = Some(AvatarStudioState {
                category: AvatarCategory::All,
                filter: StudioCategoryFilter::Catalog(AvatarCategory::All),
                search_query: String::new(),
                selected_catalog_id,
                selected_custom_path,
                bg_hex,
                custom_bg_input,
                custom_bg_open: false,
                status_message: None,
                opened_at: now,
            });
        } else if target != ProfileModalView::ChooseAvatar {
            self.avatar_studio = None;
        }
    }

    /// Switches an open profile editor directly to View 2 (`Security & Preferences`).
    #[allow(dead_code)]
    pub fn open_security_view(&mut self) {
        if self.editor_modal.is_some() {
            self.switch_modal_view(ProfileModalView::Security);
        }
    }

    pub fn open_create_modal(&mut self) {
        self.open_create_modal_with_profiles(&[]);
    }

    pub fn open_create_modal_with_profiles(&mut self, existing: &[Profile]) {
        self.pin_modal = None;
        self.avatar_studio = None;
        self.nav_menu_open = false;
        self.return_to_settings_on_close = false;
        let now = Instant::now();
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0)
            ^ (existing.len() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let default_catalog_id = random_avatar_id(seed).to_string();
        let default_avatar_id = catalog_index_by_id(&default_catalog_id);
        let default_name = next_default_profile_name(existing);
        let color_idx = ((seed >> 8) as usize) % PROFILE_COLORS.len().max(1);
        let default_accent = PROFILE_COLORS
            .get(color_idx)
            .or_else(|| PROFILE_COLORS.first())
            .copied()
            .unwrap_or("#60a5fa")
            .to_string();

        self.editor_modal = Some(ProfileEditorState {
            editing_id: None,
            name: default_name,
            avatar_id: default_avatar_id,
            catalog_avatar_id: default_catalog_id,
            custom_avatar_path: None,
            avatar_bg_hex: DEFAULT_AVATAR_BG_HEX.to_string(),
            accent_hex: default_accent.clone(),
            custom_accent_input: default_accent,
            custom_accent_open: false,
            maturity_level: MaturityLevel::Adults,
            preferred_ui_lang: DEFAULT_UI_LANG.to_string(),
            preferred_sub_lang: "Off".to_string(),
            preferred_audio_lang: DEFAULT_AUDIO_LANG.to_string(),
            pin_input: String::new(),
            pin_visible: false,
            clear_pin: false,
            has_existing_pin: false,
            security_expanded: false,
            active_view: ProfileModalView::EditProfile,
            view_switched_at: now,
            width_anim_from: STUDIO_MODAL_W_COMPACT,
            width_anim_target: STUDIO_MODAL_W_COMPACT,
            width_anim_started_at: now,
            pin_shake_at: None,
            shuffle_spin_at: None,
            saved_commit_at: None,
            pending_close_after_save: false,
            info_popover_open: false,
            randomize_counter: 0,
            error: None,
            opened_at: now,
        });
    }

    pub fn open_edit_modal(&mut self, profile: &Profile) {
        self.pin_modal = None;
        self.avatar_studio = None;
        self.nav_menu_open = false;
        self.return_to_settings_on_close = false;
        let now = Instant::now();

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
            .filter(|s| !s.is_empty() && is_valid_hex_color(s))
            .map(str::to_string)
            .unwrap_or_default();

        let accent_hex = if is_valid_hex_color(&profile.accent_hex) {
            profile.accent_hex.clone()
        } else {
            PROFILE_COLORS
                .get(1)
                .or_else(|| PROFILE_COLORS.first())
                .copied()
                .unwrap_or("#60a5fa")
                .to_string()
        };

        self.editor_modal = Some(ProfileEditorState {
            editing_id: Some(profile.id),
            name: profile.name.clone(),
            avatar_id: profile.avatar_id,
            catalog_avatar_id,
            custom_avatar_path: disk_custom_path,
            avatar_bg_hex,
            accent_hex: accent_hex.clone(),
            custom_accent_input: accent_hex,
            custom_accent_open: false,
            maturity_level: profile.maturity_level,
            preferred_ui_lang: profile.preferred_ui_lang.clone(),
            preferred_sub_lang: profile
                .preferred_sub_lang
                .clone()
                .unwrap_or_else(|| "Off".to_string()),
            preferred_audio_lang: profile.preferred_audio_lang.clone(),
            pin_input: String::new(),
            pin_visible: false,
            clear_pin: false,
            has_existing_pin: profile.has_pin,
            security_expanded: false,
            active_view: ProfileModalView::EditProfile,
            view_switched_at: now,
            width_anim_from: STUDIO_MODAL_W_COMPACT,
            width_anim_target: STUDIO_MODAL_W_COMPACT,
            width_anim_started_at: now,
            pin_shake_at: None,
            shuffle_spin_at: None,
            saved_commit_at: None,
            pending_close_after_save: false,
            info_popover_open: false,
            randomize_counter: 0,
            error: None,
            opened_at: now,
        });
    }

    pub fn open_pin_modal(&mut self, profile: &Profile, source_rect: Option<Rect>) {
        self.open_pin_modal_with_purpose(profile, source_rect, PinPurpose::EnterProfile, false);
    }

    pub fn open_pin_modal_with_purpose(
        &mut self,
        profile: &Profile,
        source_rect: Option<Rect>,
        purpose: PinPurpose,
        return_to_settings: bool,
    ) {
        self.editor_modal = None;
        self.avatar_studio = None;
        self.nav_menu_open = false;
        self.return_to_settings_on_close = false;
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
            purpose,
            return_to_settings_on_close: return_to_settings,
            shake_at: None,
            digit_entered_at: [None; 6],
            pending_mismatch_hint: false,
        });
    }

    /// Switches the unified Profile Studio modal to View 3 (`Choose an avatar`, `920px`).
    pub fn open_avatar_studio(&mut self) {
        if self.editor_modal.is_some() {
            self.switch_modal_view(ProfileModalView::ChooseAvatar);
        }
    }

    /// Randomizes the active editor's bundled avatar using `avatar_catalog::random_avatar_id`
    /// and triggers the Shuffle button spin animation.
    pub fn randomize_editor_avatar(&mut self) {
        let Some(editor) = self.editor_modal.as_mut() else {
            return;
        };
        editor.randomize_counter = editor.randomize_counter.wrapping_add(1);
        editor.shuffle_spin_at = Some(Instant::now());
        let seed = unix_millis_now()
            .wrapping_add(editor.randomize_counter.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut chosen = random_avatar_id(seed);
        if chosen == editor.catalog_avatar_id && AVATAR_CATALOG.len() > 1 {
            chosen = random_avatar_id(seed.wrapping_add(17));
        }
        editor.catalog_avatar_id = chosen.to_string();
        editor.avatar_id = catalog_index_by_id(chosen);
        editor.custom_avatar_path = None;
    }

    /// Toggles between View 1 (`EditProfile`) and View 2 (`Security`) inside the unified modal.
    pub fn toggle_security_drilldown(&mut self) {
        let next = match self.editor_modal.as_ref().map(|e| e.active_view) {
            Some(ProfileModalView::Security) => ProfileModalView::EditProfile,
            Some(_) => ProfileModalView::Security,
            None => return,
        };
        self.switch_modal_view(next);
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
            #[cfg(not(target_os = "android"))]
            let picked = rfd::FileDialog::new()
                .set_title("Choose profile photo")
                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                .pick_file();
            #[cfg(target_os = "android")]
            let picked: Option<PathBuf> = None;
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
            #[cfg(not(target_os = "android"))]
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
            #[cfg(target_os = "android")]
            let paths: Vec<PathBuf> = {
                let _ = folder_mode;
                Vec::new()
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

    /// Opens an OS `.json` file dialog off-thread and imports local avatar image entries
    /// defined in a pack manifest (`{ "avatars": [{ "path": "..." }] }` or array of paths).
    fn spawn_json_pack_import(&mut self, ctx: &egui::Context) {
        if self.import_in_progress {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.import_rx = Some(rx);
        self.import_in_progress = true;
        let ctx_clone = ctx.clone();

        std::thread::spawn(move || {
            #[cfg(not(target_os = "android"))]
            let picked_pack = rfd::FileDialog::new()
                .set_title("Import avatar pack (.json)")
                .add_filter("JSON Pack", &["json"])
                .pick_file();
            #[cfg(target_os = "android")]
            let picked_pack: Option<PathBuf> = None;
            let Some(pack_path) = picked_pack else {
                let _ = tx.send(AvatarImportResult::Batch {
                    imported: Vec::new(),
                    error: None,
                });
                ctx_clone.request_repaint();
                return;
            };

            let base_dir = pack_path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."));

            let raw = match std::fs::read_to_string(&pack_path) {
                Ok(s) => s,
                Err(e) => {
                    let _ = tx.send(AvatarImportResult::Batch {
                        imported: Vec::new(),
                        error: Some(format!("Failed to read pack JSON: {e}")),
                    });
                    ctx_clone.request_repaint();
                    return;
                }
            };

            let parsed: serde_json::Value = match serde_json::from_str(&raw) {
                Ok(v) => v,
                Err(e) => {
                    let _ = tx.send(AvatarImportResult::Batch {
                        imported: Vec::new(),
                        error: Some(format!("Invalid pack JSON: {e}")),
                    });
                    ctx_clone.request_repaint();
                    return;
                }
            };

            let items = parsed
                .get("avatars")
                .and_then(|v| v.as_array())
                .or_else(|| parsed.as_array());

            let Some(entries) = items else {
                let _ = tx.send(AvatarImportResult::Batch {
                    imported: Vec::new(),
                    error: Some("Pack JSON must contain an \"avatars\" array.".to_string()),
                });
                ctx_clone.request_repaint();
                return;
            };

            let dest_dir = avatars_storage_dir();
            let base_ts = unix_millis_now();
            let mut imported = Vec::new();
            let mut first_err = None;

            for (idx, item) in entries.iter().take(24).enumerate() {
                let candidate = item
                    .as_str()
                    .or_else(|| item.get("path").and_then(|v| v.as_str()))
                    .or_else(|| item.get("file").and_then(|v| v.as_str()))
                    .or_else(|| item.get("image").and_then(|v| v.as_str()));
                let Some(rel) = candidate.map(str::trim).filter(|s| !s.is_empty()) else {
                    continue;
                };
                let src = {
                    let p = PathBuf::from(rel);
                    if p.is_absolute() { p } else { base_dir.join(p) }
                };
                let stem = format!("pack_{base_ts}_{idx}");
                match process_and_save_avatar_image(&src, &dest_dir, &stem) {
                    Ok(saved) => imported.push(saved),
                    Err(err) => {
                        if first_err.is_none() {
                            first_err = Some(err);
                        }
                    }
                }
            }

            if imported.is_empty() && first_err.is_none() {
                first_err = Some("No local image paths found in pack JSON.".to_string());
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
                                studio.filter = StudioCategoryFilter::Imported;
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

/// Computes the smoothly animated width (`520px` <-> `920px`) of the unified modal shell.
fn animated_modal_width(editor: &ProfileEditorState, reduced: bool) -> f32 {
    if reduced {
        return editor.width_anim_target;
    }
    let t = progress(editor.width_anim_started_at.elapsed().as_secs_f32(), 0.28);
    let e = EASE_DRAWER.sample(t);
    editor.width_anim_from + (editor.width_anim_target - editor.width_anim_from) * e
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
    let surface_key = surface_theme_from_canvas(state.canvas_bg);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("velvet_live_surface_theme"), surface_key));
    let painter = ui.painter();
    painter.rect_filled(full_rect, 0.0, surface_canvas_color(surface_key));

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

    let portrait = crate::theme::is_android_portrait(&ctx);
    let safe_top = crate::theme::android_safe_top_inset(&ctx);
    let gutter_x = if portrait { 16.0 } else { GUTTER_X };

    // Top VELVET wordmark.
    let brand_pos = Pos2::new(full_rect.left() + gutter_x, full_rect.top() + safe_top + 18.0);
    painter.text(
        brand_pos,
        egui::Align2::LEFT_TOP,
        "VELVET",
        font_bold(22.0),
        with_alpha(Palette::ACCENT, bg_alpha),
    );

    // Entrance timing for title & tiles (200ms page entry settle + 55ms tile stagger; zero vertical shift under reduced motion).
    let picker_elapsed = state.picker_entered_at.elapsed().as_secs_f32();
    let picker_entry_key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        state.picker_entered_at.hash(&mut h);
        h.finish()
    };
    let (title_e, title_dy) = crate::theme::page_entry_progress(
        &ctx,
        egui::Id::new("page_entry_profiles"),
        picker_entry_key,
        0.20,
    );
    let title_alpha = title_e * bg_alpha;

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

    let tile_size = if portrait { 102.0_f32 } else { 128.0_f32 };
    let tile_gap = if portrait { 20.0_f32 } else { 28.0_f32 };
    let cols_per_row = if portrait { 2usize } else { tile_count.max(1) };
    let total_rows = tile_count.max(1).div_ceil(cols_per_row);
    let row_pitch = tile_size + 58.0;
    let grid_h = total_rows as f32 * row_pitch;
    let row_w = if tile_count > 0 {
        let first_row_n = tile_count.min(cols_per_row);
        first_row_n as f32 * tile_size + (first_row_n.saturating_sub(1)) as f32 * tile_gap
    } else {
        tile_size
    };

    let center_y = full_rect.center().y - 18.0;
    let title_y = if portrait {
        (full_rect.top() + safe_top + 64.0).max(center_y - grid_h * 0.5 - 78.0)
    } else {
        (center_y - 160.0).max(full_rect.top() + 88.0)
    };
    let title_text = if state.manage_mode {
        crate::i18n::tr(&lang, "profiles.manage")
    } else {
        crate::i18n::tr(&lang, "profiles.whos_watching")
    };

    painter.text(
        Pos2::new(full_rect.center().x, title_y + title_dy),
        egui::Align2::CENTER_TOP,
        title_text,
        font_bold(if portrait { 26.0 } else { 34.0 }),
        with_alpha(Palette::INK, title_alpha),
    );

    if state.manage_mode {
        painter.text(
            Pos2::new(full_rect.center().x, title_y + if portrait { 36.0 } else { 46.0 } + title_dy),
            egui::Align2::CENTER_TOP,
            "Select a profile to edit its avatar, color, maturity rating, or PIN.",
            font_regular(if portrait { 12.0 } else { 13.5 }),
            with_alpha(Palette::INK_SECONDARY, title_alpha),
        );
    }

    // Horizontal centered row (desktop/landscape) or 2-column centered grid (Android portrait).
    let row_top = title_y + if portrait { 64.0 } else { 84.0 };
    let tile_origin = |idx: usize| -> Pos2 {
        let r = idx / cols_per_row;
        let c = idx % cols_per_row;
        let items_in_row = (tile_count.saturating_sub(r * cols_per_row)).min(cols_per_row);
        let this_row_w = items_in_row as f32 * tile_size
            + items_in_row.saturating_sub(1) as f32 * tile_gap;
        let this_row_left = if portrait {
            (full_rect.center().x - this_row_w * 0.5).max(full_rect.left() + 16.0)
        } else {
            (full_rect.center().x - row_w * 0.5).max(full_rect.left() + 24.0)
        };
        Pos2::new(
            this_row_left + c as f32 * (tile_size + tile_gap),
            row_top + r as f32 * row_pitch,
        )
    };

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

        let origin = tile_origin(idx);
        let base_avatar_rect =
            Rect::from_min_size(Pos2::new(origin.x, origin.y + enter_dy), Vec2::splat(tile_size));
        let hit_rect = Rect::from_min_size(
            Pos2::new(origin.x, origin.y + enter_dy),
            Vec2::new(tile_size, tile_size + 52.0),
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
                let surface_key = live_surface_theme(&ctx);
                let scrim = surface_scrim_color(surface_key);
                let elevated = surface_elevated_color(surface_key);
                ui.painter().rect_filled(
                    draw_rect,
                    CornerRadius::same(Radius::MODAL),
                    Color32::from_rgba_unmultiplied(
                        scrim.r(),
                        scrim.g(),
                        scrim.b(),
                        (132.0 * effective_alpha) as u8,
                    ),
                );
                let badge_c = draw_rect.center();
                let circle_r = 21.0;
                ui.painter().circle_filled(
                    badge_c,
                    circle_r,
                    with_alpha(elevated, 0.94 * effective_alpha),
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
                    with_alpha(surface_elevated_color(live_surface_theme(&ctx)), 0.92 * effective_alpha),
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
                let kids_lbl = crate::i18n::tr(&lang, "profiles.kids");
                let (mat_fg, mat_bg, mat_border) = maturity_badge_colors(MaturityLevel::Kids);
                let mat_g = ui.painter().layout_no_wrap(
                    kids_lbl.to_owned(),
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
                    kids_lbl,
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
                state.request_edit_profile(profile);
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

        let origin = tile_origin(idx);
        let base_rect =
            Rect::from_min_size(Pos2::new(origin.x, origin.y + enter_dy), Vec2::splat(tile_size));
        let hit_rect = Rect::from_min_size(
            Pos2::new(origin.x, origin.y + enter_dy),
            Vec2::new(tile_size, tile_size + 52.0),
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
            let surface_key = live_surface_theme(&ctx);
            let fill = with_alpha(
                lerp_color(
                    surface_elevated_color(surface_key),
                    surface_card_color(surface_key),
                    hover_e,
                ),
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
            state.open_create_modal_with_profiles(&store.profiles);
        }
    }

    // Bottom controls: "Stay signed in" toggle (`harbor_toggle_switch`) + "Manage profiles" / "Done" ghost pill.
    let controls_top = if portrait {
        (row_top + grid_h + 18.0).min(full_rect.bottom() - 108.0 - crate::theme::android_safe_bottom_inset(&ctx))
    } else {
        row_top + tile_size + 92.0
    };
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
    let surface_key = surface_theme_from_canvas(state.canvas_bg);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("velvet_live_surface_theme"), surface_key));
    state.poll_photo_import();

    if state.pin_modal.is_some() {
        return render_pin_modal(store, state, ctx);
    }
    if state.editor_modal.is_some() {
        return render_unified_profile_studio_modal(store, state, ctx);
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
    let dur = if reduced { 0.14_f32 } else { 0.18_f32 };
    let raw_t = progress(modal.opened_at.elapsed().as_secs_f32(), dur);
    if raw_t < 1.0 {
        ctx.request_repaint();
    }
    let e = ease_out_quint(raw_t);

    // Keyboard capture: 0-9 (up to 6 digits), Backspace, Enter (4-6 digits), Escape.
    let mut digit_added = false;
    let mut enter_pressed = false;
    let mut cancel_now = false;
    let now = Instant::now();
    ctx.input(|i| {
        if i.key_pressed(egui::Key::Escape) {
            cancel_now = true;
        }
        if i.key_pressed(egui::Key::Backspace) && !modal.digits.is_empty() {
            modal.digits.pop();
            let popped_idx = modal.digits.len();
            if popped_idx < modal.digit_entered_at.len() {
                modal.digit_entered_at[popped_idx] = None;
            }
            modal.error = None;
            modal.pending_mismatch_hint = false;
        }
        if i.key_pressed(egui::Key::Enter) && modal.digits.len() >= 4 {
            enter_pressed = true;
        }
        for ev in &i.events {
            if let egui::Event::Text(txt) = ev {
                for ch in txt.chars() {
                    if ch.is_ascii_digit() && modal.digits.len() < 6 {
                        let slot_idx = modal.digits.len();
                        modal.digits.push(ch);
                        modal.digit_entered_at[slot_idx] = Some(now);
                        modal.error = None;
                        modal.pending_mismatch_hint = false;
                        digit_added = true;
                    }
                }
            }
        }
    });

    if cancel_now {
        state.pin_modal = None;
        return ProfileAction::None;
    }

    // Auto-verify immediately when a digit brings length to 4..=6, or when Enter is pressed at 4..=6.
    let mut verified_unlock = false;
    let mut trigger_error: Option<String> = None;
    if digit_added && modal.digits.len() >= 4 {
        match store.verify_profile_pin(modal.profile_id, &modal.digits) {
            Ok(true) => {
                verified_unlock = true;
            }
            Ok(false) => {
                if modal.digits.len() >= 6 {
                    trigger_error = Some("Incorrect PIN. Try again.".to_string());
                } else {
                    modal.pending_mismatch_hint = true;
                }
            }
            Err(err) => {
                trigger_error = Some(err.to_string());
            }
        }
    } else if enter_pressed && modal.digits.len() >= 4 {
        if modal.pending_mismatch_hint {
            trigger_error = Some("Incorrect PIN. Try again.".to_string());
        } else {
            match store.verify_profile_pin(modal.profile_id, &modal.digits) {
                Ok(true) => {
                    verified_unlock = true;
                }
                Ok(false) => {
                    trigger_error = Some("Incorrect PIN. Try again.".to_string());
                }
                Err(err) => {
                    trigger_error = Some(err.to_string());
                }
            }
        }
    }

    if verified_unlock {
        let profile_id = modal.profile_id;
        let purpose = modal.purpose;
        let return_to_settings = modal.return_to_settings_on_close;
        let source_rect = modal.source_rect;
        state.pin_modal = None;
        match purpose {
            PinPurpose::EnterProfile => {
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
            PinPurpose::EditProfile => {
                if let Some(profile) = store.profiles.iter().find(|p| p.id == profile_id).cloned()
                {
                    state.open_edit_modal(&profile);
                    state.return_to_settings_on_close = return_to_settings;
                }
                ctx.request_repaint();
                return ProfileAction::None;
            }
        }
    }

    if let Some(err_msg) = trigger_error {
        modal.digits.clear();
        modal.digit_entered_at = [None; 6];
        modal.pending_mismatch_hint = false;
        modal.error = Some(err_msg);
        modal.shake_at = Some(Instant::now());
        ctx.request_repaint();
    }

    let screen = ctx.screen_rect();

    // Full-viewport transparent cinema scrim (dimmed profiles canvas shows gently behind).
    egui::Area::new(egui::Id::new("velvet_pin_modal_scrim"))
        .fixed_pos(screen.min)
        .order(egui::Order::Foreground)
        .fade_in(false)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            let scrim = surface_scrim_color(live_surface_theme(ctx));
            ui.painter().rect_filled(
                rect,
                0.0,
                Color32::from_rgba_unmultiplied(
                    scrim.r(),
                    scrim.g(),
                    scrim.b(),
                    (226.0 * e) as u8,
                ),
            );
            if resp.clicked() {
                cancel_now = true;
            }
        });

    // Minimal top-right ghost close button (×).
    egui::Area::new(egui::Id::new("velvet_pin_modal_close"))
        .fixed_pos(Pos2::new(screen.right() - 60.0, screen.top() + 24.0))
        .order(egui::Order::Foreground)
        .fade_in(false)
        .show(ctx, |ui| {
            ui.set_opacity(e);
            let close_id = ui.make_persistent_id("pin_modal_ghost_close_btn");
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::click());
            let hover_e = animate_exp_bool(ctx, close_id.with("h"), resp.hovered(), 20.0, 14.0, dt);
            if hover_e > 0.01 {
                ui.painter().circle_filled(
                    rect.center(),
                    rect.width() * 0.5,
                    Color32::from_rgba_unmultiplied(255, 255, 255, (20.0 * hover_e) as u8),
                );
            }
            paint_icon(
                ui.painter(),
                Rect::from_center_size(rect.center(), Vec2::splat(16.0)),
                Icon::Close,
                lerp_color(
                    Color32::from_rgba_unmultiplied(255, 255, 255, 165),
                    Color32::WHITE,
                    hover_e,
                ),
            );
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                cancel_now = true;
            }
        });

    let accent = parse_hex_color(&modal.accent_hex);
    let avatar_bg = resolve_avatar_bg(
        modal.avatar_id,
        modal.custom_avatar_path.as_deref(),
        modal.avatar_bg_hex.as_deref(),
    );

    // 240ms horizontal shake on wrong PIN.
    let shake_dx = if let Some(shake_at) = modal.shake_at {
        if reduced {
            0.0
        } else {
            let t = progress(shake_at.elapsed().as_secs_f32(), 0.24);
            if t < 1.0 {
                ctx.request_repaint();
                if t < 0.25 {
                    -7.0 * (t / 0.25)
                } else if t < 0.50 {
                    -7.0 + 14.0 * ((t - 0.25) / 0.25)
                } else if t < 0.75 {
                    7.0 - 11.0 * ((t - 0.50) / 0.25)
                } else {
                    -4.0 * (1.0 - (t - 0.75) / 0.25)
                }
            } else {
                0.0
            }
        }
    } else {
        0.0
    };

    let content_size = Vec2::new(460.0_f32.min(screen.width() - 32.0), 312.0);
    let enter_dy = if reduced { 0.0 } else { (1.0 - e) * 10.0 };
    let content_rect = Rect::from_center_size(
        Pos2::new(screen.center().x, screen.center().y + enter_dy),
        content_size,
    );

    // Floating centered PIN UI — no card box, no outer border (Stroke::NONE).
    egui::Area::new(egui::Id::new("velvet_pin_modal_card"))
        .fixed_pos(content_rect.min)
        .order(egui::Order::Foreground)
        .fade_in(false)
        .show(ctx, |ui| {
            ui.set_opacity(e);
            ui.set_min_size(content_rect.size());
            ui.set_max_size(content_rect.size());

            ui.vertical_centered(|ui| {
                // Centered 56x56 rounded avatar.
                let (av_rect, _) =
                    ui.allocate_exact_size(Vec2::splat(56.0), egui::Sense::hover());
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
                    0.5,
                );

                ui.add_space(14.0);

                // Profile name (18px semibold/bold white).
                ui.label(
                    egui::RichText::new(truncate_chars(&modal.profile_name, 22))
                        .font(font_bold(18.0))
                        .color(Color32::WHITE),
                );

                ui.add_space(6.0);

                // Calm Netflix-style subtitle based on PinPurpose.
                let pin_lang = state.lang.clone();
                let subtitle = match modal.purpose {
                    PinPurpose::EnterProfile | PinPurpose::EditProfile => {
                        crate::i18n::tr(&pin_lang, "profiles.enter_pin")
                    }
                };
                ui.label(
                    egui::RichText::new(subtitle)
                        .font(font_regular(14.0))
                        .color(Color32::from_rgba_unmultiplied(255, 255, 255, 165)),
                );

                ui.add_space(28.0);

                // Minimal translucent PIN digit boxes (4 by default, dynamically expanding to 5 or 6).
                let slot_count = modal.digits.len().clamp(4, 6);
                let slot_w = 54.0_f32;
                let slot_h = 60.0_f32;
                let slot_gap = 12.0_f32;
                let slots_total_w =
                    slot_w * slot_count as f32 + slot_gap * (slot_count.saturating_sub(1)) as f32;
                let (slots_area, _) = ui.allocate_exact_size(
                    Vec2::new(content_rect.width(), slot_h),
                    egui::Sense::hover(),
                );
                let start_x = slots_area.center().x - slots_total_w * 0.5 + shake_dx;
                let in_error_flash = modal
                    .shake_at
                    .is_some_and(|t| t.elapsed().as_secs_f32() < 0.45);
                let coral_err = Color32::from_rgb(248, 113, 113);

                for idx in 0..slot_count {
                    let slot_rect = Rect::from_min_size(
                        Pos2::new(start_x + idx as f32 * (slot_w + slot_gap), slots_area.top()),
                        Vec2::new(slot_w, slot_h),
                    );
                    let filled = idx < modal.digits.len();
                    let is_active = idx == modal.digits.len() && modal.digits.len() < 6;

                    let (stroke_w, border_color) = if in_error_flash {
                        (1.5_f32, coral_err)
                    } else if is_active {
                        (1.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 235))
                    } else {
                        (1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 26))
                    };

                    ui.painter().rect_filled(
                        slot_rect,
                        CornerRadius::same(8),
                        Color32::from_rgba_premultiplied(18, 18, 18, 18),
                    );
                    ui.painter().rect_stroke(
                        slot_rect,
                        CornerRadius::same(8),
                        Stroke::new(stroke_w, border_color),
                        egui::StrokeKind::Inside,
                    );

                    if filled {
                        let dot_scale = if reduced {
                            1.0
                        } else if let Some(entered_at) = modal.digit_entered_at[idx] {
                            let dp = progress(entered_at.elapsed().as_secs_f32(), 0.11);
                            if dp < 1.0 {
                                ctx.request_repaint();
                            }
                            0.75 + 0.25 * ease_out_quint(dp)
                        } else {
                            1.0
                        };
                        ui.painter().circle_filled(
                            slot_rect.center(),
                            6.5 * dot_scale,
                            Color32::WHITE,
                        );
                    }
                }

                ui.add_space(16.0);

                // Fixed-height feedback line (error or subtle 5–6 digit hint) so Cancel never jumps.
                let (feedback_rect, _) = ui.allocate_exact_size(
                    Vec2::new(content_rect.width(), 20.0),
                    egui::Sense::hover(),
                );
                if let Some(err) = &modal.error {
                    ui.painter().text(
                        feedback_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        err,
                        font_regular(13.0),
                        coral_err,
                    );
                } else if modal.pending_mismatch_hint {
                    ui.painter().text(
                        feedback_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "Press Enter to retry, or continue typing if 5–6 digits",
                        font_regular(12.5),
                        Color32::from_rgba_unmultiplied(255, 255, 255, 130),
                    );
                }

                ui.add_space(18.0);

                // Understated Cancel ghost link/button below (no Unlock button!).
                let cancel_id = ui.make_persistent_id("pin_modal_cancel_ghost");
                let (cancel_rect, cancel_resp) =
                    ui.allocate_exact_size(Vec2::new(84.0, 32.0), egui::Sense::click());
                let cancel_hover = animate_exp_bool(
                    ctx,
                    cancel_id.with("h"),
                    cancel_resp.hovered(),
                    20.0,
                    14.0,
                    dt,
                );
                if cancel_hover > 0.01 {
                    ui.painter().rect_filled(
                        cancel_rect,
                        CornerRadius::same(16),
                        Color32::from_rgba_unmultiplied(255, 255, 255, (14.0 * cancel_hover) as u8),
                    );
                }
                ui.painter().text(
                    cancel_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    crate::i18n::tr(&pin_lang, "profiles.cancel"),
                    font_regular(13.5),
                    lerp_color(
                        Color32::from_rgba_unmultiplied(255, 255, 255, 150),
                        Color32::WHITE,
                        cancel_hover,
                    ),
                );
                if cancel_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if cancel_resp.clicked() {
                    cancel_now = true;
                }
            });
        });

    if cancel_now {
        state.pin_modal = None;
        return ProfileAction::None;
    }

    state.pin_modal = Some(modal);
    ProfileAction::None
}

// =============================================================================
// 4B. UNIFIED 3-VIEW PROFILE STUDIO MODAL (Edit Profile / Security / Choose Avatar)
// =============================================================================

#[derive(Default)]
struct UnifiedModalActions {
    close_modal: bool,
    switch_view: Option<ProfileModalView>,
    save_now: bool,
    delete_now: bool,
    randomize_now: bool,
    upload_photo_now: bool,
    import_images_now: bool,
    import_folder_now: bool,
    import_pack_now: bool,
    commit_avatar_studio: bool,
    cancel_avatar_studio: bool,
}

fn render_unified_profile_studio_modal(
    store: &mut LocalStore,
    state: &mut ProfileUiState,
    ctx: &egui::Context,
) -> ProfileAction {
    let Some(mut editor) = state.editor_modal.clone() else {
        return ProfileAction::None;
    };

    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let reduced = is_reduced_motion(ctx);

    // If a save commit just completed and its brief emerald "✓ Saved" morph finished, close now.
    if editor.pending_close_after_save {
        let elapsed = editor
            .saved_commit_at
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(1.0);
        if reduced || elapsed >= 0.42 {
            state.close_editor_modal();
            return ProfileAction::ProfileMutated;
        }
        ctx.request_repaint();
    }

    // Entrance fade + scale.
    let enter_dur = if reduced { 0.01_f32 } else { 0.18_f32 };
    let enter_t = progress(editor.opened_at.elapsed().as_secs_f32(), enter_dur);
    if enter_t < 1.0 {
        ctx.request_repaint();
    }
    let enter_e = if reduced { 1.0 } else { ease_out_quint(enter_t) };

    // Width transition (`520px` <-> `920px`, 280ms `EASE_DRAWER`, instant under reduced motion).
    let width_raw_t = if reduced {
        1.0
    } else {
        progress(editor.width_anim_started_at.elapsed().as_secs_f32(), 0.28)
    };
    if width_raw_t < 1.0 {
        ctx.request_repaint();
    }
    let anim_w = animated_modal_width(&editor, reduced);

    // View crossfade + subtle scale (`0.975 -> 1.0`, 220ms, instant under reduced motion).
    let view_raw_t = if reduced {
        1.0
    } else {
        progress(editor.view_switched_at.elapsed().as_secs_f32(), 0.22)
    };
    if view_raw_t < 1.0 {
        ctx.request_repaint();
    }
    let view_e = if reduced { 1.0 } else { ease_out_quint(view_raw_t) };

    let mut actions = UnifiedModalActions::default();
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        match editor.active_view {
            ProfileModalView::ChooseAvatar => {
                if editor.info_popover_open {
                    editor.info_popover_open = false;
                } else {
                    actions.cancel_avatar_studio = true;
                }
            }
            ProfileModalView::Security => {
                actions.switch_view = Some(ProfileModalView::EditProfile);
            }
            ProfileModalView::EditProfile => {
                if editor.custom_accent_open {
                    editor.custom_accent_open = false;
                } else {
                    actions.close_modal = true;
                }
            }
        }
    }

    let screen = ctx.screen_rect();

    // Backdrop scrim (`.fade_in(false)`).
    egui::Area::new(egui::Id::new("velvet_editor_modal_scrim"))
        .fixed_pos(screen.min)
        .order(egui::Order::Foreground)
        .fade_in(false)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(
                rect,
                0.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, (192.0 * enter_e) as u8),
            );
            if resp.clicked() {
                if editor.active_view == ProfileModalView::ChooseAvatar {
                    actions.cancel_avatar_studio = true;
                } else {
                    actions.close_modal = true;
                }
            }
        });

    let target_h = match editor.active_view {
        ProfileModalView::EditProfile => {
            556.0_f32
                + if editor.custom_accent_open { 66.0 } else { 0.0 }
                + if editor.error.is_some() { 26.0 } else { 0.0 }
        }
        ProfileModalView::Security => 576.0_f32,
        ProfileModalView::ChooseAvatar => 644.0_f32,
    };
    let is_android = cfg!(target_os = "android");
    let portrait = crate::theme::is_android_portrait(ctx);
    let safe_top = crate::theme::android_safe_top_inset(ctx);
    let safe_bottom = crate::theme::android_safe_bottom_inset(ctx);
    let (modal_w, modal_h, modal_center) = if is_android {
        let h_pad = if portrait { 10.0 } else { 18.0 };
        let v_pad = if portrait { 10.0 } else { 12.0 };
        let w = (screen.width() - h_pad * 2.0).max(280.0);
        let h = (screen.height() - safe_top - safe_bottom - v_pad * 2.0).max(320.0);
        let top_y = screen.top() + safe_top + v_pad;
        let cy = top_y + h * 0.5;
        (w, h, Pos2::new(screen.center().x, cy))
    } else {
        let w = anim_w.min(screen.width() - 32.0).max(380.0);
        let h = target_h.min(screen.height() - 32.0).max(430.0);
        (w, h, screen.center())
    };
    let modal_size = Vec2::new(modal_w, modal_h);
    let fixed_rect = Rect::from_center_size(modal_center, modal_size);
    let shell_scale = if reduced {
        1.0
    } else {
        (0.96 + 0.04 * enter_e) * (0.975 + 0.025 * view_e)
    };
    let visual_rect = Rect::from_center_size(modal_center, modal_size * shell_scale);

    let is_edit = editor.editing_id.is_some();
    let can_delete = is_edit && store.profiles.len() > 1;
    let content_alpha = (enter_e * view_e).clamp(0.0, 1.0);

    // Ensure studio draft exists when in View 3.
    if editor.active_view == ProfileModalView::ChooseAvatar && state.avatar_studio.is_none() {
        state.refresh_imported_custom_avatars();
        let custom_bg_input = if is_valid_hex_color(&editor.avatar_bg_hex) {
            editor.avatar_bg_hex.clone()
        } else {
            "#18181B".to_string()
        };
        state.avatar_studio = Some(AvatarStudioState {
            category: AvatarCategory::All,
            filter: StudioCategoryFilter::Catalog(AvatarCategory::All),
            search_query: String::new(),
            selected_catalog_id: editor.catalog_avatar_id.clone(),
            selected_custom_path: editor.custom_avatar_path.clone(),
            bg_hex: editor.avatar_bg_hex.clone(),
            custom_bg_input,
            custom_bg_open: false,
            status_message: None,
            opened_at: Instant::now(),
        });
    }

    let mut studio_opt = state.avatar_studio.clone();

    egui::Area::new(egui::Id::new("velvet_editor_modal_card"))
        .fixed_pos(fixed_rect.min)
        .order(egui::Order::Foreground)
        .fade_in(false)
        .show(ctx, |ui| {
            paint_harbor_modal_chrome(ui.painter(), visual_rect, enter_e);

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(fixed_rect), |ui| {
                ui.set_opacity(content_alpha);
                ui.set_min_size(fixed_rect.size());
                ui.set_max_size(fixed_rect.size());

                let modal_lang = state.lang.clone();
                match editor.active_view {
                    ProfileModalView::EditProfile => {
                        render_view_edit_profile(
                            ui,
                            ctx,
                            &mut editor,
                            &mut state.avatars,
                            state.import_in_progress,
                            is_edit,
                            can_delete,
                            &modal_lang,
                            content_alpha,
                            dt,
                            reduced,
                            &mut actions,
                        );
                    }
                    ProfileModalView::Security => {
                        render_view_security(
                            ui,
                            ctx,
                            &mut editor,
                            is_edit,
                            &modal_lang,
                            content_alpha,
                            dt,
                            reduced,
                            &mut actions,
                        );
                    }
                    ProfileModalView::ChooseAvatar => {
                        if let Some(studio) = studio_opt.as_mut() {
                            render_view_choose_avatar(
                                ui,
                                ctx,
                                &mut editor,
                                studio,
                                &mut state.avatars,
                                &state.imported_custom_avatars,
                                state.import_in_progress,
                                &modal_lang,
                                content_alpha,
                                dt,
                                reduced,
                                &mut actions,
                            );
                        }
                    }
                }
            });
        });

    // Apply deferred actions cleanly.
    state.avatar_studio = studio_opt;

    if actions.close_modal {
        state.close_editor_modal();
        return ProfileAction::None;
    }

    if actions.cancel_avatar_studio {
        state.editor_modal = Some(editor);
        state.switch_modal_view(ProfileModalView::EditProfile);
        return ProfileAction::None;
    }

    if actions.commit_avatar_studio {
        if let Some(studio) = state.avatar_studio.take() {
            editor.catalog_avatar_id = studio.selected_catalog_id.clone();
            editor.avatar_id = catalog_index_by_id(&studio.selected_catalog_id);
            editor.custom_avatar_path = studio.selected_custom_path.clone();
            editor.avatar_bg_hex = studio.bg_hex.clone();
        }
        state.editor_modal = Some(editor);
        state.switch_modal_view(ProfileModalView::EditProfile);
        return ProfileAction::None;
    }

    if actions.delete_now && let Some(id) = editor.editing_id {
        match store.delete_profile(id) {
            Ok(()) => {
                state.close_editor_modal();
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

    if actions.save_now && !editor.pending_close_after_save {
        let trimmed_name = editor.name.trim().to_string();
        if trimmed_name.is_empty() {
            editor.error = Some("Display name cannot be empty.".to_string());
            if editor.active_view != ProfileModalView::EditProfile {
                actions.switch_view = Some(ProfileModalView::EditProfile);
            }
        } else if !editor.clear_pin
            && !editor.pin_input.is_empty()
            && (editor.pin_input.len() < 4 || editor.pin_input.len() > 6)
        {
            editor.pin_shake_at = Some(Instant::now());
            let rem = 4_usize.saturating_sub(editor.pin_input.len());
            editor.error = Some(format!(
                "Enter {rem} more {} (4–6 digits required).",
                if rem == 1 { "digit" } else { "digits" }
            ));
            if editor.active_view != ProfileModalView::Security {
                actions.switch_view = Some(ProfileModalView::Security);
            }
            ctx.request_repaint();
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
                    let normalized_lang =
                        crate::i18n::AppLanguage::from_code(&editor.preferred_ui_lang)
                            .code()
                            .to_owned();
                    state.lang = normalized_lang.clone();
                    if let Ok(mut harbor) = store.load_harbor_settings()
                        && harbor.app_language != normalized_lang
                    {
                        harbor.app_language = normalized_lang.clone();
                        let _ = store.save_harbor_settings(&harbor);
                    }
                    ctx.data_mut(|d| {
                        d.insert_temp(
                            egui::Id::new("velvet_pending_app_language"),
                            normalized_lang,
                        );
                    });
                    if reduced {
                        state.close_editor_modal();
                        return ProfileAction::ProfileMutated;
                    }
                    editor.error = None;
                    editor.saved_commit_at = Some(Instant::now());
                    editor.pending_close_after_save = true;
                    ctx.request_repaint();
                }
                Err(err) => {
                    editor.error = Some(err.to_string());
                }
            }
        }
    }

    state.editor_modal = Some(editor);

    if let Some(target_view) = actions.switch_view {
        state.switch_modal_view(target_view);
    }
    if actions.randomize_now {
        state.randomize_editor_avatar();
    }
    if actions.upload_photo_now {
        let editing_id = state.editor_modal.as_ref().and_then(|ed| ed.editing_id);
        state.spawn_single_photo_upload(editing_id, ctx);
    }
    if actions.import_images_now {
        state.spawn_batch_photo_import(false, ctx);
    } else if actions.import_folder_now {
        state.spawn_batch_photo_import(true, ctx);
    } else if actions.import_pack_now {
        state.spawn_json_pack_import(ctx);
    }

    ProfileAction::None
}

// =============================================================================
// VIEW 1: EDIT PROFILE (520px Harbor Studio Design)
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn render_view_edit_profile(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    editor: &mut ProfileEditorState,
    avatars: &mut AvatarTextures,
    import_in_progress: bool,
    is_edit: bool,
    can_delete: bool,
    lang: &str,
    alpha: f32,
    dt: f32,
    reduced: bool,
    actions: &mut UnifiedModalActions,
) {
    let full = ui.max_rect();
    let selected_accent = parse_hex_color(&editor.accent_hex);
    let preview_bg = resolve_avatar_bg(
        editor.avatar_id,
        editor
            .custom_avatar_path
            .as_deref()
            .or(Some(editor.catalog_avatar_id.as_str())),
        if is_valid_hex_color(&editor.avatar_bg_hex) {
            Some(editor.avatar_bg_hex.as_str())
        } else {
            None
        },
    );

    // Header: centered `Edit <Name>` (live-updates!) + top-right `X`.
    let header_rect = Rect::from_min_size(full.min, Vec2::new(full.width(), 58.0));
    let title_text = if is_edit {
        let trimmed = editor.name.trim();
        if trimmed.is_empty() {
            crate::i18n::tr(lang, "profiles.edit").to_string()
        } else {
            format!("{} {}", crate::i18n::tr(lang, "profiles.edit"), truncate_chars(trimmed, 20))
        }
    } else {
        crate::i18n::tr(lang, "profiles.add").to_string()
    };
    ui.painter().text(
        Pos2::new(header_rect.center().x, header_rect.center().y + 2.0),
        egui::Align2::CENTER_CENTER,
        title_text,
        font_bold(18.0),
        with_alpha(STUDIO_TEXT_PRIMARY, alpha),
    );
    let close_rect = Rect::from_center_size(
        Pos2::new(header_rect.right() - 34.0, header_rect.center().y + 2.0),
        Vec2::splat(32.0),
    );
    if paint_studio_icon_button(ui, close_rect, "studio_v1_close", Icon::Close, alpha, dt).clicked()
    {
        actions.close_modal = true;
    }

    // Header bottom hairline matching View 3's framing.
    ui.painter().line_segment(
        [
            Pos2::new(full.left(), header_rect.bottom()),
            Pos2::new(full.right(), header_rect.bottom()),
        ],
        Stroke::new(1.0_f32, studio_subtle_border(alpha)),
    );

    // Body area (adaptive horizontal padding, ScrollArea when needed).
    let footer_h = 68.0_f32;
    let body_pad_x = if cfg!(target_os = "android") && crate::theme::is_android_portrait(ctx) {
        16.0
    } else {
        24.0
    };
    let body_rect = Rect::from_min_max(
        Pos2::new(full.left() + body_pad_x, header_rect.bottom() + 18.0),
        Pos2::new(full.right() - body_pad_x, full.bottom() - footer_h - 14.0),
    );

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(body_rect), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("velvet_studio_v1_scroll")
            .max_height(body_rect.height())
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // --- HERO ROW: 88x88 circular avatar + Display Name / Photo actions / 4-avatar stack ---
                let hero_w = ui.available_width();
                let right_w = (hero_w - 88.0 - 20.0).max(200.0);

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;

                    // Left: 88x88 circular avatar with 3px YOUR COLOR ring + hover scale (1.03) + sparkle/edit overlay.
                    let (av_outer, av_resp) =
                        ui.allocate_exact_size(Vec2::splat(88.0), egui::Sense::click());
                    let av_hover = animate_exp_bool(
                        ctx,
                        egui::Id::new("studio_v1_hero_av_h"),
                        av_resp.hovered(),
                        20.0,
                        14.0,
                        dt,
                    );
                    let av_press = animate_exp_bool(
                        ctx,
                        egui::Id::new("studio_v1_hero_av_p"),
                        av_resp.is_pointer_button_down_on(),
                        28.0,
                        22.0,
                        dt,
                    );
                    let av_scale = if reduced {
                        1.0
                    } else {
                        (1.0 + 0.03 * av_hover) * (1.0 - 0.03 * av_press)
                    };
                    let av_draw = Rect::from_center_size(av_outer.center(), av_outer.size() * av_scale);

                    // Soft accent glow behind ring.
                    ui.painter().circle_filled(
                        av_draw.center(),
                        av_draw.width() * 0.5 + 3.0,
                        with_alpha(selected_accent, (0.14 + 0.12 * av_hover) * alpha),
                    );
                    // 3px YOUR COLOR ring.
                    ui.painter().circle_filled(
                        av_draw.center(),
                        av_draw.width() * 0.5,
                        with_alpha(selected_accent, alpha),
                    );
                    let inner_av_rect = av_draw.shrink(3.0);
                    let active_path_ref = editor
                        .custom_avatar_path
                        .as_deref()
                        .or(Some(editor.catalog_avatar_id.as_str()));
                    paint_circular_avatar(
                        ui,
                        avatars,
                        ctx,
                        inner_av_rect,
                        editor.avatar_id,
                        active_path_ref,
                        preview_bg,
                        alpha,
                    );
                    // Hover sparkle/edit overlay.
                    if av_hover > 0.02 {
                        ui.painter().circle_filled(
                            inner_av_rect.center(),
                            inner_av_rect.width() * 0.5,
                            Color32::from_rgba_unmultiplied(9, 9, 11, (118.0 * av_hover * alpha) as u8),
                        );
                        paint_sparkle_icon(
                            ui.painter(),
                            Rect::from_center_size(inner_av_rect.center(), Vec2::splat(22.0)),
                            with_alpha(Color32::WHITE, av_hover * alpha),
                        );
                    }
                    if av_resp.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if av_resp.clicked() {
                        actions.switch_view = Some(ProfileModalView::ChooseAvatar);
                    }

                    ui.add_space(20.0);

                    // Right column: Display name + Photo actions + 4-avatar stack bar.
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, 156.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.label(
                                egui::RichText::new("Display name")
                                    .font(font_regular(12.0))
                                    .color(with_alpha(STUDIO_TEXT_SECONDARY, alpha)),
                            );
                            ui.add_space(6.0);
                            studio_text_input(
                                ui,
                                "studio_v1_display_name",
                                &mut editor.name,
                                "Enter display name",
                                right_w,
                                40.0,
                                false,
                                24,
                                selected_accent,
                                alpha,
                            );

                            ui.add_space(10.0);

                            // Photo actions row: Upload photo pill + Remove subtle button on a shared 30px centered baseline.
                            ui.allocate_ui_with_layout(
                                Vec2::new(right_w, 30.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    let upload_lbl = if import_in_progress {
                                        "Importing..."
                                    } else {
                                        "Upload photo"
                                    };
                                    if studio_photo_pill_button(
                                        ui,
                                        "studio_v1_upload_btn",
                                        upload_lbl,
                                        true,
                                        !import_in_progress,
                                        alpha,
                                        dt,
                                    )
                                    .clicked()
                                        && !import_in_progress
                                    {
                                        actions.upload_photo_now = true;
                                    }

                                    let has_custom_photo = editor.custom_avatar_path.is_some();
                                    if studio_photo_pill_button(
                                        ui,
                                        "studio_v1_remove_photo_btn",
                                        "Remove",
                                        false,
                                        has_custom_photo,
                                        alpha,
                                        dt,
                                    )
                                    .clicked()
                                        && has_custom_photo
                                    {
                                        editor.custom_avatar_path = None;
                                    }
                                },
                            );

                            ui.add_space(10.0);

                            // "Choose an avatar" overlapping 4-avatar stack bar + inline Shuffle button.
                            render_avatar_stack_bar(
                                ui,
                                ctx,
                                right_w,
                                editor,
                                avatars,
                                alpha,
                                dt,
                                reduced,
                                actions,
                            );
                        },
                    );
                });

                ui.add_space(18.0);

                // --- YOUR COLOR SECTION (10 PROFILE_COLORS swatches evenly distributed + Custom trigger) ---
                studio_section_label(ui, "YOUR COLOR", alpha);
                ui.add_space(10.0);

                let sw_count = PROFILE_COLORS.len().max(1);
                let sw_size = if ui.available_width() < 360.0 {
                    26.0_f32
                } else {
                    30.0_f32
                };
                let sw_gap = if sw_count > 1 {
                    ((ui.available_width() - sw_size * sw_count as f32) / (sw_count - 1) as f32)
                        .max(6.0)
                } else {
                    0.0
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(sw_gap, 0.0);
                    for &hex in PROFILE_COLORS {
                        let sw_col = parse_hex_color(hex);
                        let selected = editor.accent_hex.eq_ignore_ascii_case(hex);
                        let (r, resp) =
                            ui.allocate_exact_size(Vec2::splat(sw_size), egui::Sense::click());
                        let h_e = animate_exp_bool(
                            ctx,
                            egui::Id::new(("studio_accent_sw", hex)),
                            resp.hovered(),
                            22.0,
                            16.0,
                            dt,
                        );
                        let sw_scale = if reduced { 1.0 } else { 1.0 + 0.12 * h_e };
                        let c = r.center();
                        let base_radius = 12.5 * sw_scale;
                        if selected {
                            ui.painter().circle_stroke(
                                c,
                                base_radius + 3.0,
                                Stroke::new(2.0_f32, with_alpha(Color32::WHITE, alpha)),
                            );
                        }
                        ui.painter().circle_filled(c, base_radius, with_alpha(sw_col, alpha));
                        if resp.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            editor.accent_hex = hex.to_string();
                            editor.custom_accent_input = hex.to_string();
                        }
                    }
                });

                ui.add_space(10.0);

                let custom_active = editor.custom_accent_open
                    || !PROFILE_COLORS
                        .iter()
                        .any(|h| editor.accent_hex.eq_ignore_ascii_case(h));
                if studio_custom_color_trigger(
                    ui,
                    "studio_v1_custom_color_btn",
                    custom_active,
                    alpha,
                    dt,
                )
                .clicked()
                {
                    editor.custom_accent_open = !editor.custom_accent_open;
                }

                if editor.custom_accent_open {
                    ui.add_space(10.0);
                    egui::Frame::new()
                        .fill(with_alpha(STUDIO_CARD_BG, alpha))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(egui::Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), 34.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 10.0;
                                    let mut color = parse_hex_color(&editor.accent_hex);
                                    let swatch_resp = ui
                                        .scope(|ui| {
                                            ui.spacing_mut().interact_size = Vec2::splat(34.0);
                                            let cr = CornerRadius::same(8);
                                            ui.visuals_mut().widgets.inactive.corner_radius = cr;
                                            ui.visuals_mut().widgets.hovered.corner_radius = cr;
                                            ui.visuals_mut().widgets.active.corner_radius = cr;
                                            ui.color_edit_button_srgba(&mut color)
                                        })
                                        .inner;
                                    if swatch_resp.changed() {
                                        let formatted = format_hex_rgb(color);
                                        editor.accent_hex = formatted.clone();
                                        editor.custom_accent_input = formatted;
                                    }
                                    let hex_resp = studio_text_input(
                                        ui,
                                        "studio_v1_custom_hex",
                                        &mut editor.custom_accent_input,
                                        "#RRGGBB",
                                        124.0,
                                        34.0,
                                        false,
                                        7,
                                        selected_accent,
                                        alpha,
                                    );
                                    if hex_resp.changed()
                                        && let Some(norm) =
                                            normalize_hex_color(&editor.custom_accent_input)
                                    {
                                        editor.accent_hex = norm;
                                    }
                                },
                            );
                        });
                }

                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(
                        "Used for your profile ring, active focus highlights, and name badge.",
                    )
                    .font(font_regular(12.0))
                    .color(with_alpha(STUDIO_TEXT_MUTED, alpha)),
                );

                ui.add_space(18.0);

                // --- SECURITY & PREFERENCES NAVIGATION CARD ---
                let pin_summary = if editor.clear_pin {
                    "PIN will be removed".to_string()
                } else if editor.pin_input.len() >= 4 {
                    format!("PIN set ({} digits)", editor.pin_input.len())
                } else if !editor.pin_input.is_empty() {
                    "Incomplete PIN".to_string()
                } else if editor.has_existing_pin {
                    "PIN active".to_string()
                } else {
                    "No PIN".to_string()
                };
                let maturity_lbl = match editor.maturity_level {
                    MaturityLevel::Kids => crate::i18n::tr(lang, "profiles.kids"),
                    MaturityLevel::Adults => crate::i18n::tr(lang, "profiles.adults"),
                };
                let security_summary = format!(
                    "{} • {} • {} / {}",
                    maturity_lbl,
                    pin_summary,
                    crate::i18n::AppLanguage::from_code(&editor.preferred_ui_lang).display_name(),
                    editor.preferred_audio_lang
                );
                if render_security_nav_card(ui, ctx, lang, &security_summary, alpha, dt, reduced)
                    .clicked()
                {
                    actions.switch_view = Some(ProfileModalView::Security);
                }

                if let Some(err) = &editor.error {
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(err)
                            .font(font_bold(12.0))
                            .color(with_alpha(STUDIO_DANGER, alpha)),
                    );
                }
            });
    });

    // Footer bar (`border-top: 1px solid subtle`, Cancel ghost pill | crisp white Save changes pill).
    render_studio_modal_footer(
        ui,
        ctx,
        Rect::from_min_max(
            Pos2::new(full.left(), full.bottom() - footer_h),
            full.max,
        ),
        editor,
        is_edit,
        can_delete,
        false,
        lang,
        alpha,
        dt,
        reduced,
        actions,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_avatar_stack_bar(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    width: f32,
    editor: &ProfileEditorState,
    avatars: &mut AvatarTextures,
    alpha: f32,
    dt: f32,
    reduced: bool,
    actions: &mut UnifiedModalActions,
) {
    let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(width, 44.0), egui::Sense::hover());
    let shuffle_rect = Rect::from_center_size(
        Pos2::new(bar_rect.right() - 21.0, bar_rect.center().y),
        Vec2::splat(30.0),
    );
    let bar_click_rect = Rect::from_min_max(
        bar_rect.min,
        Pos2::new(shuffle_rect.left() - 6.0, bar_rect.bottom()),
    );

    let bar_resp = ui.interact(
        bar_click_rect,
        egui::Id::new("studio_v1_avatar_stack_bar"),
        egui::Sense::click(),
    );
    let shuffle_resp = ui.interact(
        shuffle_rect,
        egui::Id::new("studio_v1_shuffle_btn"),
        egui::Sense::click(),
    );

    let bar_hover = animate_exp_bool(
        ctx,
        egui::Id::new("studio_v1_stack_bar_h"),
        bar_resp.hovered() || shuffle_resp.hovered(),
        20.0,
        14.0,
        dt,
    );
    let shuffle_hover = animate_exp_bool(
        ctx,
        egui::Id::new("studio_v1_shuffle_h"),
        shuffle_resp.hovered(),
        22.0,
        16.0,
        dt,
    );

    let fill = lerp_color(STUDIO_CARD_BG, STUDIO_CARD_HOVER, bar_hover);
    ui.painter()
        .rect_filled(bar_rect, CornerRadius::same(12), with_alpha(fill, alpha));

    // 4 overlapping 26px circular mini-avatars (fan slightly on hover).
    let sample_indices: [usize; 4] = [0, 6, 18, 30];
    let fan_dx = if reduced { 0.0 } else { 1.5 * bar_hover };
    let stack_start_x = bar_rect.left() + 10.0;
    let cy = bar_rect.center().y;
    let mut last_right = stack_start_x + 26.0;

    for (slot, &cat_idx) in sample_indices.iter().enumerate() {
        let entry = AVATAR_CATALOG
            .get(cat_idx % AVATAR_CATALOG.len().max(1))
            .or_else(|| AVATAR_CATALOG.first());
        let x = stack_start_x + (slot as f32) * (18.5 + fan_dx);
        let item_rect = Rect::from_min_size(Pos2::new(x, cy - 13.0), Vec2::splat(26.0));
        last_right = item_rect.right();

        // 1.5px cutout ring matching card bg.
        ui.painter()
            .circle_filled(item_rect.center(), 14.5, with_alpha(fill, alpha));
        if let Some(entry) = entry {
            paint_circular_avatar(
                ui,
                avatars,
                ctx,
                item_rect,
                (cat_idx % 256) as u8,
                Some(entry.id),
                parse_hex_color(entry.default_bg_hex),
                alpha,
            );
        } else {
            ui.painter()
                .circle_filled(item_rect.center(), 12.5, with_alpha(STUDIO_SURFACE_2, alpha));
        }
    }

    // Crisp count badge pill vertically centered neatly right next to the 4th avatar.
    let count_str = format!("{}", AVATAR_CATALOG.len());
    let badge_galley =
        ui.painter()
            .layout_no_wrap(count_str, font_bold(10.0), with_alpha(STUDIO_CANVAS, alpha));
    let badge_w = (badge_galley.size().x + 10.0).max(22.0);
    let badge_rect = Rect::from_center_size(
        Pos2::new(last_right + 6.0 + badge_w * 0.5, cy),
        Vec2::new(badge_w, 18.0),
    );
    ui.painter().rect_filled(
        badge_rect,
        CornerRadius::same(9),
        with_alpha(STUDIO_TEXT_PRIMARY, alpha),
    );
    ui.painter().galley(
        Pos2::new(
            badge_rect.center().x - badge_galley.size().x * 0.5,
            badge_rect.center().y - badge_galley.size().y * 0.5,
        ),
        badge_galley,
        with_alpha(STUDIO_CANVAS, alpha),
    );

    // Centered "Choose an avatar" label between count badge and right-aligned Shuffle button.
    let label_cx = (badge_rect.right() + shuffle_rect.left()) * 0.5;
    ui.painter().text(
        Pos2::new(label_cx, cy),
        egui::Align2::CENTER_CENTER,
        "Choose an avatar",
        font_regular(13.0),
        with_alpha(STUDIO_TEXT_PRIMARY, alpha),
    );

    // Inline Shuffle button with 320ms spin animation on click.
    let spin_angle = if let Some(spin_at) = editor.shuffle_spin_at {
        if reduced {
            0.0
        } else {
            let t = progress(spin_at.elapsed().as_secs_f32(), 0.32);
            if t < 1.0 {
                ctx.request_repaint();
            }
            std::f32::consts::PI * ease_out_quint(t)
        }
    } else {
        0.0
    };
    if shuffle_hover > 0.01 {
        ui.painter().rect_filled(
            shuffle_rect,
            CornerRadius::same(8),
            with_alpha(STUDIO_SURFACE_3, shuffle_hover * alpha),
        );
    }
    paint_shuffle_icon(
        ui.painter(),
        Rect::from_center_size(shuffle_rect.center(), Vec2::splat(15.0)),
        spin_angle,
        with_alpha(
            lerp_color(STUDIO_TEXT_SECONDARY, STUDIO_TEXT_PRIMARY, shuffle_hover),
            alpha,
        ),
    );

    if bar_resp.hovered() || shuffle_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if shuffle_resp.on_hover_text("Shuffle avatar").clicked() {
        actions.randomize_now = true;
    } else if bar_resp.clicked() {
        actions.switch_view = Some(ProfileModalView::ChooseAvatar);
    }
}

fn render_security_nav_card(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    lang: &str,
    summary: &str,
    alpha: f32,
    dt: f32,
    reduced: bool,
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 60.0), egui::Sense::click());
    let hover_e = animate_exp_bool(
        ctx,
        egui::Id::new("studio_v1_security_card_h"),
        resp.hovered(),
        20.0,
        14.0,
        dt,
    );
    let bg = lerp_color(STUDIO_CARD_BG, STUDIO_CARD_HOVER, hover_e);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(STUDIO_CARD_RADIUS), with_alpha(bg, alpha));

    // 34x34 lock icon tile.
    let tile_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 31.0, rect.center().y),
        Vec2::splat(34.0),
    );
    ui.painter().rect_filled(
        tile_rect,
        CornerRadius::same(9),
        with_alpha(STUDIO_SURFACE_2, alpha),
    );
    paint_icon(
        ui.painter(),
        Rect::from_center_size(tile_rect.center(), Vec2::splat(15.0)),
        Icon::Lock,
        with_alpha(STUDIO_TEXT_SECONDARY, alpha),
    );

    let text_x = tile_rect.right() + 12.0;
    ui.painter().text(
        Pos2::new(text_x, rect.center().y - 9.0),
        egui::Align2::LEFT_CENTER,
        crate::i18n::tr(lang, "profiles.security_preferences"),
        font_bold(13.5),
        with_alpha(STUDIO_TEXT_PRIMARY, alpha),
    );
    ui.painter().text(
        Pos2::new(text_x, rect.center().y + 10.0),
        egui::Align2::LEFT_CENTER,
        truncate_chars(summary, 44),
        font_regular(12.0),
        with_alpha(STUDIO_TEXT_MUTED, alpha),
    );

    // Right chevron slides +2px on hover.
    let chev_dx = if reduced { 0.0 } else { 2.0 * hover_e };
    paint_icon(
        ui.painter(),
        Rect::from_center_size(
            Pos2::new(rect.right() - 20.0 + chev_dx, rect.center().y),
            Vec2::splat(14.0),
        ),
        Icon::ChevronRight,
        with_alpha(
            lerp_color(STUDIO_TEXT_MUTED, STUDIO_TEXT_PRIMARY, hover_e),
            alpha,
        ),
    );

    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

// =============================================================================
// VIEW 2: SECURITY & PREFERENCES (520px)
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn render_view_security(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    editor: &mut ProfileEditorState,
    is_edit: bool,
    lang: &str,
    alpha: f32,
    dt: f32,
    reduced: bool,
    actions: &mut UnifiedModalActions,
) {
    let full = ui.max_rect();
    let selected_accent = parse_hex_color(&editor.accent_hex);
    let live_accent = live_app_accent(ctx);

    // Header: `←` Back + "Security & Preferences" + `X`.
    let header_rect = Rect::from_min_size(full.min, Vec2::new(full.width(), 58.0));
    let back_rect = Rect::from_center_size(
        Pos2::new(header_rect.left() + 34.0, header_rect.center().y + 2.0),
        Vec2::splat(32.0),
    );
    if paint_studio_icon_button(ui, back_rect, "studio_v2_back", Icon::ArrowLeft, alpha, dt)
        .clicked()
    {
        actions.switch_view = Some(ProfileModalView::EditProfile);
    }
    ui.painter().text(
        Pos2::new(back_rect.right() + 10.0, header_rect.center().y + 2.0),
        egui::Align2::LEFT_CENTER,
        crate::i18n::tr(lang, "profiles.security_preferences"),
        font_bold(18.0),
        with_alpha(STUDIO_TEXT_PRIMARY, alpha),
    );
    let close_rect = Rect::from_center_size(
        Pos2::new(header_rect.right() - 34.0, header_rect.center().y + 2.0),
        Vec2::splat(32.0),
    );
    if paint_studio_icon_button(ui, close_rect, "studio_v2_close", Icon::Close, alpha, dt).clicked()
    {
        actions.close_modal = true;
    }

    // Header bottom hairline matching View 1 and View 3.
    ui.painter().line_segment(
        [
            Pos2::new(full.left(), header_rect.bottom()),
            Pos2::new(full.right(), header_rect.bottom()),
        ],
        Stroke::new(1.0_f32, studio_subtle_border(alpha)),
    );

    let footer_h = 68.0_f32;
    let body_rect = Rect::from_min_max(
        Pos2::new(full.left() + 24.0, header_rect.bottom() + 16.0),
        Pos2::new(full.right() - 24.0, full.bottom() - footer_h - 12.0),
    );

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(body_rect), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("velvet_studio_v2_scroll")
            .max_height(body_rect.height())
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // --- MATURITY RATING (2-column radio card grid) ---
                let mat_hdr = crate::i18n::tr(lang, "profiles.maturity_rating").to_uppercase();
                studio_section_label(ui, &mat_hdr, alpha);
                ui.add_space(10.0);

                let gap = 10.0_f32;
                let card_w = ((ui.available_width() - gap) * 0.5).max(150.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for level in MaturityLevel::ALL_VARIANTS {
                        let active = editor.maturity_level == level;
                        let title = match level {
                            MaturityLevel::Kids => crate::i18n::tr(lang, "profiles.kids"),
                            MaturityLevel::Adults => crate::i18n::tr(lang, "profiles.adults"),
                        };
                        let subtitle = match level {
                            MaturityLevel::Kids => "PG-13 / TV-14 & under",
                            MaturityLevel::Adults => "Unrestricted catalog",
                        };
                        if render_maturity_radio_card(
                            ui,
                            ctx,
                            &format!("studio_v2_mat_{level:?}"),
                            card_w,
                            title,
                            subtitle,
                            active,
                            alpha,
                            dt,
                            reduced,
                        )
                        .clicked()
                        {
                            editor.maturity_level = level;
                        }
                    }
                });

                ui.add_space(20.0);

                // --- PROFILE PIN (OPTIONAL) ---
                let pin_hdr = crate::i18n::tr(lang, "profiles.pin_optional").to_uppercase();
                studio_section_label(ui, &pin_hdr, alpha);
                ui.add_space(8.0);

                // Compute 280ms horizontal shake offset if invalid PIN was submitted.
                let shake_dx = if let Some(shake_at) = editor.pin_shake_at {
                    if reduced {
                        0.0
                    } else {
                        let t = progress(shake_at.elapsed().as_secs_f32(), 0.28);
                        if t < 1.0 {
                            ctx.request_repaint();
                            if t < 0.25 {
                                -5.0 * (t / 0.25)
                            } else if t < 0.50 {
                                -5.0 + 10.0 * ((t - 0.25) / 0.25)
                            } else if t < 0.75 {
                                5.0 - 8.0 * ((t - 0.50) / 0.25)
                            } else {
                                -3.0 * (1.0 - (t - 0.75) / 0.25)
                            }
                        } else {
                            0.0
                        }
                    }
                } else {
                    0.0
                };

                let pin_w = ui.available_width();
                let (pin_slot, _) =
                    ui.allocate_exact_size(Vec2::new(pin_w, 40.0), egui::Sense::hover());
                let pin_rect = pin_slot.translate(Vec2::new(shake_dx, 0.0));

                let hint = if editor.clear_pin {
                    "PIN will be removed"
                } else if editor.has_existing_pin {
                    "Enter new 4–6 digit PIN (leave blank to keep)"
                } else {
                    "4–6 digit PIN (optional)"
                };

                let pin_id = egui::Id::new("studio_v2_pin_input");
                let pin_focused = ctx.memory(|m| m.has_focus(pin_id));
                let pin_border = if editor.pin_shake_at.is_some_and(|t| t.elapsed().as_secs_f32() < 0.6)
                    && !editor.pin_input.is_empty()
                    && editor.pin_input.len() < 4
                {
                    with_alpha(STUDIO_DANGER, alpha)
                } else if pin_focused {
                    with_alpha(selected_accent, 0.85 * alpha)
                } else {
                    studio_subtle_border(alpha)
                };

                let pin_has_err = !editor.pin_input.is_empty() && editor.pin_input.len() < 4;
                if pin_focused {
                    ui.painter().rect_stroke(
                        pin_rect.expand(1.5),
                        CornerRadius::same(STUDIO_CONTROL_RADIUS + 2),
                        Stroke::new(3.0_f32, with_alpha(selected_accent, 0.16 * alpha)),
                        egui::StrokeKind::Outside,
                    );
                }
                ui.painter().rect_filled(
                    pin_rect,
                    CornerRadius::same(STUDIO_CONTROL_RADIUS),
                    with_alpha(
                        if pin_focused {
                            STUDIO_INPUT_FOCUS_BG
                        } else {
                            STUDIO_INPUT_BG
                        },
                        alpha,
                    ),
                );
                if pin_focused || pin_has_err {
                    ui.painter().rect_stroke(
                        pin_rect,
                        CornerRadius::same(STUDIO_CONTROL_RADIUS),
                        Stroke::new(1.0_f32, pin_border),
                        egui::StrokeKind::Inside,
                    );
                }

                // Inner TextEdit leaving room on right for show/hide eye + clear `×`.
                let edit_rect = Rect::from_min_max(
                    Pos2::new(pin_rect.left() + 13.0, pin_rect.top() + 8.0),
                    Pos2::new(pin_rect.right() - 72.0, pin_rect.bottom() - 8.0),
                );
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(edit_rect), |ui| {
                    ui.add_enabled_ui(!editor.clear_pin, |ui| {
                        ui.add_sized(
                            edit_rect.size(),
                            egui::TextEdit::singleline(&mut editor.pin_input)
                                .id(pin_id)
                                .password(!editor.pin_visible)
                                .char_limit(6)
                                .frame(false)
                                .font(font_regular(14.0))
                                .text_color(with_alpha(STUDIO_TEXT_PRIMARY, alpha))
                                .hint_text(
                                    egui::RichText::new(hint)
                                        .font(font_regular(13.0))
                                        .color(with_alpha(STUDIO_TEXT_MUTED, alpha)),
                                ),
                        );
                    });
                });
                editor.pin_input.retain(|c| c.is_ascii_digit());
                if editor.pin_input.len() > 6 {
                    editor.pin_input.truncate(6);
                }

                // Clear `×` button (visible when typed digits exist).
                if !editor.pin_input.is_empty() {
                    let clear_r = Rect::from_center_size(
                        Pos2::new(pin_rect.right() - 48.0, pin_rect.center().y),
                        Vec2::splat(26.0),
                    );
                    if paint_studio_icon_button(
                        ui,
                        clear_r,
                        "studio_v2_pin_clear",
                        Icon::Close,
                        alpha,
                        dt,
                    )
                    .on_hover_text("Clear PIN")
                    .clicked()
                    {
                        editor.pin_input.clear();
                        editor.error = None;
                    }
                }

                // Show/hide eye toggle button.
                let eye_r = Rect::from_center_size(
                    Pos2::new(pin_rect.right() - 20.0, pin_rect.center().y),
                    Vec2::splat(26.0),
                );
                let eye_resp = ui.interact(
                    eye_r,
                    egui::Id::new("studio_v2_pin_eye"),
                    egui::Sense::click(),
                );
                let eye_h = animate_exp_bool(
                    ctx,
                    egui::Id::new("studio_v2_pin_eye_h"),
                    eye_resp.hovered(),
                    20.0,
                    14.0,
                    dt,
                );
                if eye_h > 0.01 {
                    ui.painter()
                        .circle_filled(eye_r.center(), 13.0, studio_hover_fill(eye_h * alpha));
                }
                paint_eye_icon(
                    ui.painter(),
                    Rect::from_center_size(eye_r.center(), Vec2::splat(15.0)),
                    editor.pin_visible,
                    with_alpha(
                        lerp_color(STUDIO_TEXT_SECONDARY, STUDIO_TEXT_PRIMARY, eye_h),
                        alpha,
                    ),
                );
                if eye_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if eye_resp
                    .on_hover_text(if editor.pin_visible {
                        "Hide PIN"
                    } else {
                        "Show PIN"
                    })
                    .clicked()
                {
                    editor.pin_visible = !editor.pin_visible;
                }

                // Live PIN status copy.
                ui.add_space(6.0);
                let (status_text, status_color) = if editor.clear_pin {
                    ("PIN will be removed when saved.".to_string(), live_accent)
                } else if editor.pin_input.is_empty() {
                    if editor.has_existing_pin {
                        (
                            "Current PIN stays active. Leave blank to keep.".to_string(),
                            STUDIO_TEXT_MUTED,
                        )
                    } else {
                        (
                            "Leave blank for no profile lock.".to_string(),
                            STUDIO_TEXT_MUTED,
                        )
                    }
                } else if editor.pin_input.len() < 4 {
                    let rem = 4 - editor.pin_input.len();
                    (
                        format!(
                            "Enter {rem} more {} (4–6 digits required).",
                            if rem == 1 { "digit" } else { "digits" }
                        ),
                        STUDIO_DANGER,
                    )
                } else {
                    (
                        format!("PIN active ({} digits).", editor.pin_input.len()),
                        STUDIO_SUCCESS,
                    )
                };
                ui.label(
                    egui::RichText::new(status_text)
                        .font(font_regular(11.5))
                        .color(with_alpha(status_color, alpha)),
                );

                if editor.has_existing_pin {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Remove existing PIN")
                                .font(font_regular(13.0))
                                .color(with_alpha(STUDIO_TEXT_SECONDARY, alpha)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if harbor_toggle_switch(ui, &mut editor.clear_pin).changed()
                                && editor.clear_pin
                            {
                                editor.pin_input.clear();
                                editor.error = None;
                            }
                        });
                    });
                }

                ui.add_space(20.0);

                // --- LANGUAGES (compact grouped card with harbor_dropdown) ---
                studio_section_label(ui, "LANGUAGES", alpha);
                ui.add_space(10.0);

                egui::Frame::new()
                    .fill(with_alpha(STUDIO_CARD_BG, alpha))
                    .corner_radius(CornerRadius::same(STUDIO_CARD_RADIUS))
                    .inner_margin(egui::Margin::symmetric(15, 6))
                    .show(ui, |ui| {
                        let dropdown_w = 156.0_f32;

                        // Row 1: Interface language (exact 7 AppLanguage::ALL)
                        let current_app_lang =
                            crate::i18n::AppLanguage::from_code(&editor.preferred_ui_lang);
                        let mut ui_idx = crate::i18n::AppLanguage::ALL
                            .iter()
                            .position(|l| *l == current_app_lang)
                            .unwrap_or(0);
                        let ui_opts: Vec<(usize, &str)> = crate::i18n::AppLanguage::ALL
                            .iter()
                            .enumerate()
                            .map(|(i, l)| (i, l.display_name()))
                            .collect();
                        ui.allocate_ui_with_layout(
                            Vec2::new(ui.available_width(), 40.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label(
                                    egui::RichText::new(crate::i18n::tr(
                                        lang,
                                        "profiles.interface_language",
                                    ))
                                    .font(font_regular(13.5))
                                    .color(with_alpha(STUDIO_TEXT_PRIMARY, alpha)),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if harbor_dropdown(
                                            ui,
                                            "studio_v2_dd_ui_lang",
                                            &mut ui_idx,
                                            &ui_opts,
                                            dropdown_w,
                                        ) {
                                            let chosen =
                                                crate::i18n::AppLanguage::ALL[ui_idx].code();
                                            editor.preferred_ui_lang = chosen.to_string();
                                            ctx.data_mut(|d| {
                                                d.insert_temp(
                                                    egui::Id::new("velvet_pending_app_language"),
                                                    chosen.to_string(),
                                                );
                                            });
                                        }
                                    },
                                );
                            },
                        );

                        paint_divider(ui, alpha);

                        // Row 2: Subtitles
                        let mut sub_idx = SUB_LANG_OPTIONS
                            .iter()
                            .position(|(code, _)| {
                                editor.preferred_sub_lang.eq_ignore_ascii_case(code)
                            })
                            .unwrap_or(0);
                        let sub_opts: Vec<(usize, &str)> = SUB_LANG_OPTIONS
                            .iter()
                            .enumerate()
                            .map(|(i, (_, lbl))| (i, *lbl))
                            .collect();
                        ui.allocate_ui_with_layout(
                            Vec2::new(ui.available_width(), 40.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label(
                                    egui::RichText::new(crate::i18n::tr(
                                        lang,
                                        "profiles.subtitles",
                                    ))
                                    .font(font_regular(13.5))
                                    .color(with_alpha(STUDIO_TEXT_PRIMARY, alpha)),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if harbor_dropdown(
                                            ui,
                                            "studio_v2_dd_sub_lang",
                                            &mut sub_idx,
                                            &sub_opts,
                                            dropdown_w,
                                        ) {
                                            editor.preferred_sub_lang =
                                                SUB_LANG_OPTIONS[sub_idx].0.to_string();
                                        }
                                    },
                                );
                            },
                        );

                        paint_divider(ui, alpha);

                        // Row 3: Audio track
                        let mut audio_idx = AUDIO_LANG_OPTIONS
                            .iter()
                            .position(|lang| editor.preferred_audio_lang.eq_ignore_ascii_case(lang))
                            .unwrap_or(0);
                        let audio_opts: Vec<(usize, &str)> = AUDIO_LANG_OPTIONS
                            .iter()
                            .enumerate()
                            .map(|(i, lbl)| (i, *lbl))
                            .collect();
                        ui.allocate_ui_with_layout(
                            Vec2::new(ui.available_width(), 40.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label(
                                    egui::RichText::new(crate::i18n::tr(
                                        lang,
                                        "profiles.audio_track",
                                    ))
                                    .font(font_regular(13.5))
                                    .color(with_alpha(STUDIO_TEXT_PRIMARY, alpha)),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if harbor_dropdown(
                                            ui,
                                            "studio_v2_dd_audio_lang",
                                            &mut audio_idx,
                                            &audio_opts,
                                            dropdown_w,
                                        ) {
                                            editor.preferred_audio_lang =
                                                AUDIO_LANG_OPTIONS[audio_idx].to_string();
                                        }
                                    },
                                );
                            },
                        );
                    });

                if let Some(err) = &editor.error {
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(err)
                            .font(font_bold(12.0))
                            .color(with_alpha(STUDIO_DANGER, alpha)),
                    );
                }
            });
    });

    // Footer: `Back to profile` secondary pill | `Cancel` + `Save changes`.
    render_studio_modal_footer(
        ui,
        ctx,
        Rect::from_min_max(
            Pos2::new(full.left(), full.bottom() - footer_h),
            full.max,
        ),
        editor,
        is_edit,
        false,
        true,
        lang,
        alpha,
        dt,
        reduced,
        actions,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_maturity_radio_card(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    id_salt: &str,
    width: f32,
    title: &str,
    subtitle: &str,
    selected: bool,
    alpha: f32,
    dt: f32,
    reduced: bool,
) -> egui::Response {
    let id = ui.make_persistent_id(id_salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 66.0), egui::Sense::click());
    let hover_e = animate_exp_bool(ctx, id.with("h"), resp.hovered(), 20.0, 14.0, dt);
    let sel_e = if reduced {
        if selected { 1.0 } else { 0.0 }
    } else {
        animate_exp_bool(ctx, id.with("s"), selected, 22.0, 18.0, dt)
    };

    let bg = if selected {
        STUDIO_CARD_SELECTED
    } else {
        lerp_color(STUDIO_CARD_BG, Color32::from_rgb(21, 21, 25), hover_e)
    };
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(STUDIO_CARD_RADIUS),
        with_alpha(bg, alpha),
    );
    if selected {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(STUDIO_CARD_RADIUS),
            Stroke::new(
                1.3_f32,
                Color32::from_rgba_unmultiplied(255, 255, 255, (217.0 * alpha) as u8),
            ),
            egui::StrokeKind::Inside,
        );
    }

    ui.painter().text(
        Pos2::new(rect.left() + 15.0, rect.top() + 15.0),
        egui::Align2::LEFT_TOP,
        title,
        font_bold(14.0),
        with_alpha(STUDIO_TEXT_PRIMARY, alpha),
    );
    ui.painter().text(
        Pos2::new(rect.left() + 15.0, rect.top() + 36.0),
        egui::Align2::LEFT_TOP,
        subtitle,
        font_regular(12.0),
        with_alpha(STUDIO_TEXT_MUTED, alpha),
    );

    // Top-right 16px animated radio dot.
    let radio_c = Pos2::new(rect.right() - 21.0, rect.top() + 21.0);
    if sel_e > 0.02 {
        ui.painter().circle_filled(
            radio_c,
            8.0,
            with_alpha(Color32::WHITE, sel_e * alpha),
        );
    }
    ui.painter().circle_stroke(
        radio_c,
        8.0,
        Stroke::new(
            1.5_f32,
            lerp_color(studio_strong_border(alpha), with_alpha(Color32::WHITE, alpha), sel_e),
        ),
    );
    if sel_e > 0.02 {
        let dot_r = 4.0 * (0.4 + 0.6 * sel_e);
        ui.painter()
            .circle_filled(radio_c, dot_r, with_alpha(STUDIO_CANVAS, sel_e * alpha));
    }

    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

// =============================================================================
// VIEW 3: CHOOSE AN AVATAR (920px Workspace)
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn render_view_choose_avatar(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    editor: &mut ProfileEditorState,
    studio: &mut AvatarStudioState,
    avatars: &mut AvatarTextures,
    imported_custom_avatars: &[String],
    import_in_progress: bool,
    lang: &str,
    alpha: f32,
    dt: f32,
    reduced: bool,
    actions: &mut UnifiedModalActions,
) {
    if crate::theme::is_android_portrait(ctx) {
        render_view_choose_avatar_portrait(
            ui,
            ctx,
            studio,
            avatars,
            imported_custom_avatars,
            lang,
            alpha,
            dt,
            reduced,
            actions,
        );
        return;
    }

    let full = ui.max_rect();
    let live_accent = live_app_accent(ctx);
    let total_count = AVATAR_CATALOG.len() + imported_custom_avatars.len();

    // --- HEADER: ← Back + "Choose an avatar" + count badge + `i` info | Search + X ---
    let header_h = 62.0_f32;
    let header_rect = Rect::from_min_size(full.min, Vec2::new(full.width(), header_h));

    let back_rect = Rect::from_center_size(
        Pos2::new(header_rect.left() + 34.0, header_rect.center().y),
        Vec2::splat(32.0),
    );
    if paint_studio_icon_button(ui, back_rect, "studio_v3_back", Icon::ArrowLeft, alpha, dt)
        .clicked()
    {
        actions.cancel_avatar_studio = true;
    }

    let title_galley = ui.painter().layout_no_wrap(
        "Choose an avatar".to_string(),
        font_bold(18.0),
        with_alpha(STUDIO_TEXT_PRIMARY, alpha),
    );
    let title_x = back_rect.right() + 10.0;
    ui.painter().galley(
        Pos2::new(title_x, header_rect.center().y - title_galley.size().y * 0.5),
        title_galley.clone(),
        with_alpha(STUDIO_TEXT_PRIMARY, alpha),
    );

    let count_x = title_x + title_galley.size().x + 10.0;
    let count_galley = ui.painter().layout_no_wrap(
        format!("{total_count}"),
        font_regular(12.5),
        with_alpha(STUDIO_TEXT_MUTED, alpha),
    );
    ui.painter().galley(
        Pos2::new(count_x, header_rect.center().y - count_galley.size().y * 0.5 + 1.0),
        count_galley.clone(),
        with_alpha(STUDIO_TEXT_MUTED, alpha),
    );

    // `i` info popover trigger button.
    let info_rect = Rect::from_center_size(
        Pos2::new(count_x + count_galley.size().x + 20.0, header_rect.center().y),
        Vec2::splat(28.0),
    );
    if paint_studio_icon_button(ui, info_rect, "studio_v3_info_btn", Icon::Info, alpha, dt)
        .on_hover_text("About avatar packs")
        .clicked()
    {
        editor.info_popover_open = !editor.info_popover_open;
    }

    // Right side: Search box with clear `×` + Close `X`.
    let close_rect = Rect::from_center_size(
        Pos2::new(header_rect.right() - 34.0, header_rect.center().y),
        Vec2::splat(32.0),
    );
    if paint_studio_icon_button(ui, close_rect, "studio_v3_close", Icon::Close, alpha, dt).clicked()
    {
        actions.close_modal = true;
    }

    let search_w = 240.0_f32.min((header_rect.width() - 340.0).max(140.0));
    let search_rect = Rect::from_center_size(
        Pos2::new(close_rect.left() - 12.0 - search_w * 0.5, header_rect.center().y),
        Vec2::new(search_w, 34.0),
    );
    render_studio_search_box(ui, ctx, search_rect, &mut studio.search_query, alpha, dt);

    // Header bottom hairline.
    ui.painter().line_segment(
        [
            Pos2::new(full.left(), header_rect.bottom()),
            Pos2::new(full.right(), header_rect.bottom()),
        ],
        Stroke::new(1.0_f32, studio_subtle_border(alpha)),
    );

    // --- 2-COLUMN WORKSPACE: Left 188px sidebar (`#111113`) + Right scrollable main area ---
    let footer_h = 68.0_f32;
    let body_rect = Rect::from_min_max(
        Pos2::new(full.left(), header_rect.bottom()),
        Pos2::new(full.right(), full.bottom() - footer_h),
    );
    let sidebar_w = if body_rect.width() < 520.0 {
        108.0_f32.min(body_rect.width() * 0.32)
    } else {
        STUDIO_SIDEBAR_W.min(body_rect.width() * 0.34)
    };
    let sidebar_rect = Rect::from_min_size(body_rect.min, Vec2::new(sidebar_w, body_rect.height()));
    let main_rect = Rect::from_min_max(
        Pos2::new(sidebar_rect.right(), body_rect.top()),
        body_rect.max,
    );

    // Sidebar matte fill + right hairline.
    ui.painter()
        .rect_filled(sidebar_rect, 0.0, with_alpha(STUDIO_SIDEBAR_BG, alpha));
    ui.painter().line_segment(
        [
            Pos2::new(sidebar_rect.right(), body_rect.top()),
            Pos2::new(sidebar_rect.right(), body_rect.bottom()),
        ],
        Stroke::new(1.0_f32, studio_subtle_border(alpha)),
    );

    // Left Sidebar content: Categories (top scrollable) + Import actions (bottom).
    let sidebar_inner = sidebar_rect.shrink2(Vec2::new(10.0, 12.0));
    let import_section_h = if studio.status_message.is_some() {
        138.0
    } else {
        112.0
    };
    let cat_scroll_rect = Rect::from_min_max(
        sidebar_inner.min,
        Pos2::new(
            sidebar_inner.right(),
            (sidebar_inner.bottom() - import_section_h).max(sidebar_inner.top() + 80.0),
        ),
    );
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(cat_scroll_rect), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("studio_v3_sidebar_cats")
            .max_height(cat_scroll_rect.height())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for &cat in AvatarCategory::ALL_TABS {
                    let is_active = studio.filter == StudioCategoryFilter::Catalog(cat);
                    let count = if cat == AvatarCategory::All {
                        AVATAR_CATALOG.len() + imported_custom_avatars.len()
                    } else {
                        filter_avatars(cat, "").len()
                    };
                    if render_sidebar_category_row(
                        ui,
                        ctx,
                        &format!("studio_cat_{}", cat.label()),
                        cat.label(),
                        count,
                        is_active,
                        alpha,
                        dt,
                    )
                    .clicked()
                    {
                        studio.category = cat;
                        studio.filter = StudioCategoryFilter::Catalog(cat);
                    }
                }

                // Imported category row.
                let imp_active = studio.filter == StudioCategoryFilter::Imported;
                if render_sidebar_category_row(
                    ui,
                    ctx,
                    "studio_cat_imported",
                    "Imported",
                    imported_custom_avatars.len(),
                    imp_active,
                    alpha,
                    dt,
                )
                .clicked()
                {
                    studio.filter = StudioCategoryFilter::Imported;
                }
            });
    });

    // Bottom Import Actions (`Import images`, `Import folder`, `Import pack (.json)`).
    let import_rect = Rect::from_min_max(
        Pos2::new(sidebar_inner.left(), cat_scroll_rect.bottom() + 8.0),
        sidebar_inner.max,
    );
    ui.painter().line_segment(
        [
            Pos2::new(import_rect.left(), import_rect.top()),
            Pos2::new(import_rect.right(), import_rect.top()),
        ],
        Stroke::new(1.0_f32, studio_subtle_border(alpha)),
    );
    let import_inner = Rect::from_min_max(
        Pos2::new(import_rect.left(), import_rect.top() + 8.0),
        import_rect.max,
    );
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(import_inner), |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        if render_sidebar_import_row(
            ui,
            ctx,
            "studio_imp_images",
            if import_in_progress {
                "Importing..."
            } else {
                "Import images"
            },
            false,
            alpha,
            dt,
        )
        .clicked()
            && !import_in_progress
        {
            actions.import_images_now = true;
        }
        if render_sidebar_import_row(
            ui,
            ctx,
            "studio_imp_folder",
            "Import folder",
            false,
            alpha,
            dt,
        )
        .clicked()
            && !import_in_progress
        {
            actions.import_folder_now = true;
        }
        if render_sidebar_import_row(
            ui,
            ctx,
            "studio_imp_pack",
            "Import pack (.json)",
            true,
            alpha,
            dt,
        )
        .clicked()
            && !import_in_progress
        {
            actions.import_pack_now = true;
        }
        if let Some(msg) = &studio.status_message {
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(msg)
                        .font(font_regular(11.0))
                        .color(with_alpha(STUDIO_TEXT_SECONDARY, alpha)),
                )
                .wrap(),
            );
        }
    });

    // --- RIGHT SCROLLABLE MAIN AREA (14px right scrollbar clearance) ---
    let main_inner = Rect::from_min_max(
        Pos2::new(main_rect.left() + 20.0, main_rect.top() + 14.0),
        Pos2::new(main_rect.right() - 10.0, main_rect.bottom() - 8.0),
    );
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(main_inner), |ui| {
        // Top BACKGROUND toolbar (9 swatches from AVATAR_BG_SWATCHES + Custom color trigger).
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(7.0, 6.0);
            studio_section_label(ui, "BACKGROUND", alpha);
            ui.add_space(6.0);

            for &(name, hex_opt) in AVATAR_BG_SWATCHES {
                let is_default = hex_opt.is_none();
                let selected = match hex_opt {
                    None => studio.bg_hex.is_empty(),
                    Some(h) => studio.bg_hex.eq_ignore_ascii_case(h),
                };
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::click());
                let h_e = animate_exp_bool(
                    ctx,
                    egui::Id::new(("studio_bg_sw", name)),
                    resp.hovered(),
                    22.0,
                    16.0,
                    dt,
                );
                let sw_scale = if reduced { 1.0 } else { 1.0 + 0.14 * h_e };
                let c = r.center();
                let rad = 9.5 * sw_scale;
                if selected {
                    ui.painter().circle_stroke(
                        c,
                        rad + 2.5,
                        Stroke::new(2.0_f32, with_alpha(live_accent, alpha)),
                    );
                }
                if let Some(hex) = hex_opt {
                    ui.painter()
                        .circle_filled(c, rad, with_alpha(parse_hex_color(hex), alpha));
                } else {
                    // Default swatch: dark neutral split with diagonal auto accent.
                    ui.painter()
                        .circle_filled(c, rad, with_alpha(Color32::from_rgb(30, 30, 38), alpha));
                    ui.painter().line_segment(
                        [
                            Pos2::new(c.x - rad * 0.55, c.y + rad * 0.55),
                            Pos2::new(c.x + rad * 0.55, c.y - rad * 0.55),
                        ],
                        Stroke::new(1.4_f32, with_alpha(STUDIO_TEXT_SECONDARY, alpha)),
                    );
                }
                if selected {
                    ui.painter().circle_stroke(
                        c,
                        rad,
                        Stroke::new(1.5_f32, with_alpha(Color32::WHITE, alpha)),
                    );
                }
                if resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.on_hover_text(name).clicked() {
                    if is_default {
                        studio.bg_hex.clear();
                    } else if let Some(h) = hex_opt {
                        studio.bg_hex = h.to_string();
                        studio.custom_bg_input = h.to_string();
                    }
                }
            }

            let custom_bg_active = studio.custom_bg_open
                || (!studio.bg_hex.is_empty()
                    && !AVATAR_BG_SWATCHES
                        .iter()
                        .filter_map(|(_, h)| *h)
                        .any(|h| studio.bg_hex.eq_ignore_ascii_case(h)));
            if studio_custom_color_trigger(
                ui,
                "studio_v3_custom_bg_btn",
                custom_bg_active,
                alpha,
                dt,
            )
            .clicked()
            {
                studio.custom_bg_open = !studio.custom_bg_open;
            }
            if studio.custom_bg_open {
                let mut color = if is_valid_hex_color(&studio.bg_hex) {
                    parse_hex_color(&studio.bg_hex)
                } else {
                    STUDIO_SURFACE_2
                };
                if ui.color_edit_button_srgba(&mut color).changed() {
                    let formatted = format_hex_rgb(color);
                    studio.bg_hex = formatted.clone();
                    studio.custom_bg_input = formatted;
                }
            }
        });

        ui.add_space(12.0);

        let grid_h = (main_inner.height() - 42.0).max(160.0);
        // Reserve 14px right scrollbar clearance so tiles never collide with the scrollbar.
        let content_w = (main_inner.width() - 14.0).max(200.0);
        let cell_gap = 12.0_f32;
        let cols = ((content_w + cell_gap) / (92.0 + cell_gap)).floor().clamp(3.0, 6.0) as usize;
        let cell_size =
            ((content_w - cell_gap * (cols.saturating_sub(1)) as f32) / cols as f32).clamp(74.0, 106.0);

        let query_lower = studio.search_query.trim().to_ascii_lowercase();
        let matching_imported: Vec<String> = imported_custom_avatars
            .iter()
            .filter(|p| {
                query_lower.is_empty()
                    || Path::new(p)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|stem| stem.to_ascii_lowercase().contains(&query_lower))
            })
            .cloned()
            .collect();

        egui::ScrollArea::vertical()
            .id_salt("velvet_studio_v3_grid_scroll")
            .max_height(grid_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(content_w);
                let mut rendered_any = false;

                // Imported section (when Imported selected, or All + has matching imported).
                let show_imported_section = match studio.filter {
                    StudioCategoryFilter::Imported => true,
                    StudioCategoryFilter::Catalog(AvatarCategory::All) => {
                        !matching_imported.is_empty()
                    }
                    StudioCategoryFilter::Catalog(_) => false,
                };
                if show_imported_section && !matching_imported.is_empty() {
                    rendered_any = true;
                    render_avatar_section_header(ui, "IMPORTED", matching_imported.len(), alpha);
                    ui.add_space(8.0);
                    for row in matching_imported.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = cell_gap;
                            for path in row {
                                render_imported_avatar_tile(
                                    ui,
                                    ctx,
                                    studio,
                                    avatars,
                                    path,
                                    cell_size,
                                    alpha,
                                    dt,
                                    reduced,
                                );
                            }
                        });
                        ui.add_space(10.0);
                    }
                    ui.add_space(10.0);
                }

                // Grouped catalog sections (`AvatarCategory::GROUPS`).
                match studio.filter {
                    StudioCategoryFilter::Imported => {}
                    StudioCategoryFilter::Catalog(AvatarCategory::All) => {
                        for &group_cat in AvatarCategory::GROUPS {
                            let entries = filter_avatars(group_cat, &studio.search_query);
                            if entries.is_empty() {
                                continue;
                            }
                            rendered_any = true;
                            render_avatar_section_header(
                                ui,
                                &group_cat.label().to_ascii_uppercase(),
                                entries.len(),
                                alpha,
                            );
                            ui.add_space(8.0);
                            for row in entries.chunks(cols) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = cell_gap;
                                    for entry in row {
                                        render_catalog_avatar_tile(
                                            ui, ctx, studio, avatars, entry, cell_size, alpha, dt,
                                            reduced,
                                        );
                                    }
                                });
                                ui.add_space(10.0);
                            }
                            ui.add_space(10.0);
                        }
                    }
                    StudioCategoryFilter::Catalog(cat) => {
                        let entries = filter_avatars(cat, &studio.search_query);
                        if !entries.is_empty() {
                            rendered_any = true;
                            render_avatar_section_header(
                                ui,
                                &cat.label().to_ascii_uppercase(),
                                entries.len(),
                                alpha,
                            );
                            ui.add_space(8.0);
                            for row in entries.chunks(cols) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = cell_gap;
                                    for entry in row {
                                        render_catalog_avatar_tile(
                                            ui, ctx, studio, avatars, entry, cell_size, alpha, dt,
                                            reduced,
                                        );
                                    }
                                });
                                ui.add_space(10.0);
                            }
                        }
                    }
                }

                if !rendered_any {
                    ui.add_space(54.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new(
                                if studio.filter == StudioCategoryFilter::Imported
                                    && imported_custom_avatars.is_empty()
                                {
                                    "No imported avatars yet"
                                } else {
                                    "No avatars match your search"
                                },
                            )
                            .font(font_bold(14.5))
                            .color(with_alpha(STUDIO_TEXT_SECONDARY, alpha)),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                if studio.filter == StudioCategoryFilter::Imported
                                    && imported_custom_avatars.is_empty()
                                {
                                    "Use Import images, Import folder, or Import pack (.json) on the left."
                                } else {
                                    "Try another keyword or switch category."
                                },
                            )
                            .font(font_regular(12.5))
                            .color(with_alpha(STUDIO_TEXT_MUTED, alpha)),
                        );
                    });
                }

                ui.add_space(8.0);
            });
    });

    // Optional `i` info popover overlay inside the modal (no extra Area needed, drawn over header).
    if editor.info_popover_open {
        let pop_rect = Rect::from_min_size(
            Pos2::new((info_rect.left() - 12.0).max(full.left() + 16.0), header_rect.bottom() + 6.0),
            Vec2::new(288.0, 128.0),
        );
        ui.painter().rect_filled(
            pop_rect,
            CornerRadius::same(14),
            with_alpha(STUDIO_POPOVER_BG, alpha),
        );
        ui.painter().rect_stroke(
            pop_rect,
            CornerRadius::same(14),
            Stroke::new(1.0_f32, studio_strong_border(alpha)),
            egui::StrokeKind::Inside,
        );
        let pop_inner = pop_rect.shrink(14.0);
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(pop_inner), |ui| {
            ui.label(
                egui::RichText::new("Avatar Studio & Custom Packs")
                    .font(font_bold(12.5))
                    .color(with_alpha(STUDIO_TEXT_PRIMARY, alpha)),
            );
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!(
                        "Pick from {} curated 3D avatars across {} categories, override the backdrop, or import PNG/JPG/WebP images, folders, or a .json pack with {{\"avatars\": [{{\"path\": \"...\"}}]}}.",
                        AVATAR_CATALOG.len(),
                        AvatarCategory::GROUPS.len()
                    ))
                    .font(font_regular(11.5))
                    .color(with_alpha(STUDIO_TEXT_SECONDARY, alpha)),
                )
                .wrap(),
            );
        });
    }

    // --- FOOTER: Selected 34x34 thumbnail + name + category | Cancel + crisp white Done pill ---
    let footer_rect = Rect::from_min_max(
        Pos2::new(full.left(), full.bottom() - footer_h),
        full.max,
    );
    ui.painter().line_segment(
        [
            Pos2::new(footer_rect.left(), footer_rect.top()),
            Pos2::new(footer_rect.right(), footer_rect.top()),
        ],
        Stroke::new(1.0_f32, studio_subtle_border(alpha)),
    );

    let footer_inner = footer_rect.shrink2(Vec2::new(20.0, 14.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(footer_inner), |ui| {
        ui.horizontal_centered(|ui| {
            // Left: 34x34 preview thumbnail + name + category subtitle.
            let (thumb_r, _) = ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
            let (sel_name, sel_sub, sel_bg) = if let Some(custom_p) = &studio.selected_custom_path {
                let fname = Path::new(custom_p)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Custom photo")
                    .to_string();
                let bg = if is_valid_hex_color(&studio.bg_hex) {
                    parse_hex_color(&studio.bg_hex)
                } else {
                    STUDIO_SURFACE_2
                };
                (fname, "Imported photo".to_string(), bg)
            } else if let Some(entry) = find_avatar(&studio.selected_catalog_id) {
                let bg = if is_valid_hex_color(&studio.bg_hex) {
                    parse_hex_color(&studio.bg_hex)
                } else {
                    parse_hex_color(entry.default_bg_hex)
                };
                (
                    entry.label.to_string(),
                    entry.category.label().to_string(),
                    bg,
                )
            } else {
                ("Avatar".to_string(), "Catalog".to_string(), STUDIO_SURFACE_2)
            };

            let thumb_path = studio
                .selected_custom_path
                .as_deref()
                .or(Some(studio.selected_catalog_id.as_str()));
            paint_avatar_card(
                ui,
                avatars,
                ctx,
                thumb_r,
                catalog_index_by_id(&studio.selected_catalog_id),
                thumb_path,
                sel_bg,
                live_accent,
                9,
                alpha,
                0.0,
            );
            ui.painter().rect_stroke(
                thumb_r,
                CornerRadius::same(9),
                Stroke::new(1.0_f32, studio_strong_border(alpha)),
                egui::StrokeKind::Inside,
            );

            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(
                    egui::RichText::new(truncate_chars(&sel_name, 26))
                        .font(font_bold(13.0))
                        .color(with_alpha(STUDIO_TEXT_PRIMARY, alpha)),
                );
                ui.label(
                    egui::RichText::new(sel_sub)
                        .font(font_regular(11.5))
                        .color(with_alpha(STUDIO_TEXT_MUTED, alpha)),
                );
            });

            // Right: Cancel ghost pill + crisp white Done pill.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if paint_studio_primary_button(
                    ui,
                    ctx,
                    "studio_v3_done_btn",
                    crate::i18n::tr(lang, "profiles.done"),
                    false,
                    alpha,
                    dt,
                    reduced,
                )
                .clicked()
                {
                    actions.commit_avatar_studio = true;
                }
                ui.add_space(10.0);
                if paint_studio_ghost_button(
                    ui,
                    ctx,
                    "studio_v3_cancel_btn",
                    crate::i18n::tr(lang, "profiles.cancel"),
                    alpha,
                    dt,
                )
                .clicked()
                {
                    actions.cancel_avatar_studio = true;
                }
            });
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn render_view_choose_avatar_portrait(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    studio: &mut AvatarStudioState,
    avatars: &mut AvatarTextures,
    imported_custom_avatars: &[String],
    lang: &str,
    alpha: f32,
    dt: f32,
    reduced: bool,
    actions: &mut UnifiedModalActions,
) {
    let full = ui.max_rect();
    let live_accent = live_app_accent(ctx);
    let total_count = AVATAR_CATALOG.len() + imported_custom_avatars.len();
    let pad_x = 14.0_f32;

    // --- HEADER (54px): ← Back + "Choose an avatar" + subtle count | × Close ---
    let header_h = 54.0_f32;
    let header_rect = Rect::from_min_size(full.min, Vec2::new(full.width(), header_h));

    let back_rect = Rect::from_center_size(
        Pos2::new(header_rect.left() + pad_x + 16.0, header_rect.center().y),
        Vec2::splat(32.0),
    );
    if paint_studio_icon_button(ui, back_rect, "studio_v3_back", Icon::ArrowLeft, alpha, dt)
        .clicked()
    {
        actions.cancel_avatar_studio = true;
    }

    let title_galley = ui.painter().layout_no_wrap(
        "Choose an avatar".to_string(),
        font_bold(16.5),
        with_alpha(STUDIO_TEXT_PRIMARY, alpha),
    );
    let title_x = back_rect.right() + 8.0;
    ui.painter().galley(
        Pos2::new(title_x, header_rect.center().y - title_galley.size().y * 0.5),
        title_galley.clone(),
        with_alpha(STUDIO_TEXT_PRIMARY, alpha),
    );

    let count_x = title_x + title_galley.size().x + 8.0;
    let count_galley = ui.painter().layout_no_wrap(
        format!("{total_count}"),
        font_regular(12.0),
        with_alpha(STUDIO_TEXT_MUTED, alpha),
    );
    ui.painter().galley(
        Pos2::new(
            count_x,
            header_rect.center().y - count_galley.size().y * 0.5 + 1.0,
        ),
        count_galley,
        with_alpha(STUDIO_TEXT_MUTED, alpha),
    );

    let close_rect = Rect::from_center_size(
        Pos2::new(header_rect.right() - pad_x - 16.0, header_rect.center().y),
        Vec2::splat(32.0),
    );
    if paint_studio_icon_button(ui, close_rect, "studio_v3_close", Icon::Close, alpha, dt).clicked()
    {
        actions.close_modal = true;
    }

    ui.painter().line_segment(
        [
            Pos2::new(full.left(), header_rect.bottom()),
            Pos2::new(full.right(), header_rect.bottom()),
        ],
        Stroke::new(1.0_f32, studio_subtle_border(alpha)),
    );

    // --- SEARCH BAR (full width) ---
    let mut y = header_rect.bottom() + 10.0;
    let search_rect = Rect::from_min_size(
        Pos2::new(full.left() + pad_x, y),
        Vec2::new((full.width() - pad_x * 2.0).max(160.0), 36.0),
    );
    render_studio_search_box(ui, ctx, search_rect, &mut studio.search_query, alpha, dt);
    y = search_rect.bottom() + 10.0;

    // --- HORIZONTAL CATEGORY CHIP STRIP ---
    let cats_h = 32.0_f32;
    let cats_rect = Rect::from_min_size(
        Pos2::new(full.left() + pad_x, y),
        Vec2::new((full.width() - pad_x * 2.0).max(160.0), cats_h),
    );
    let mut cats_ui = ui.new_child(egui::UiBuilder::new().max_rect(cats_rect));
    egui::ScrollArea::horizontal()
        .id_salt("studio_v3_portrait_cats")
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(&mut cats_ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for &cat in AvatarCategory::ALL_TABS {
                    let is_active = studio.filter == StudioCategoryFilter::Catalog(cat);
                    let lbl = cat.label();
                    let g = ui.painter().layout_no_wrap(
                        lbl.to_string(),
                        if is_active {
                            font_bold(12.0)
                        } else {
                            font_regular(12.0)
                        },
                        STUDIO_TEXT_PRIMARY,
                    );
                    let w = (g.size().x + 22.0).max(46.0);
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), egui::Sense::click());
                    let fill = if is_active {
                        with_alpha(Color32::from_rgb(245, 245, 247), alpha)
                    } else {
                        with_alpha(STUDIO_SURFACE_2, 0.9 * alpha)
                    };
                    let stroke = if is_active {
                        Stroke::NONE
                    } else {
                        Stroke::new(1.0_f32, studio_subtle_border(alpha))
                    };
                    let text_col = if is_active {
                        with_alpha(Color32::from_rgb(12, 12, 14), alpha)
                    } else {
                        with_alpha(STUDIO_TEXT_SECONDARY, alpha)
                    };
                    ui.painter().rect_filled(r, CornerRadius::same(14), fill);
                    if stroke != Stroke::NONE {
                        ui.painter().rect_stroke(
                            r,
                            CornerRadius::same(14),
                            stroke,
                            egui::StrokeKind::Inside,
                        );
                    }
                    ui.painter().text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        lbl,
                        if is_active {
                            font_bold(12.0)
                        } else {
                            font_regular(12.0)
                        },
                        text_col,
                    );
                    if resp.clicked() {
                        studio.category = cat;
                        studio.filter = StudioCategoryFilter::Catalog(cat);
                    }
                }
                if !imported_custom_avatars.is_empty() {
                    let is_active = studio.filter == StudioCategoryFilter::Imported;
                    let lbl = "Imported";
                    let g = ui.painter().layout_no_wrap(
                        lbl.to_string(),
                        if is_active {
                            font_bold(12.0)
                        } else {
                            font_regular(12.0)
                        },
                        STUDIO_TEXT_PRIMARY,
                    );
                    let w = (g.size().x + 22.0).max(60.0);
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), egui::Sense::click());
                    let fill = if is_active {
                        with_alpha(Color32::from_rgb(245, 245, 247), alpha)
                    } else {
                        with_alpha(STUDIO_SURFACE_2, 0.9 * alpha)
                    };
                    let text_col = if is_active {
                        with_alpha(Color32::from_rgb(12, 12, 14), alpha)
                    } else {
                        with_alpha(STUDIO_TEXT_SECONDARY, alpha)
                    };
                    ui.painter().rect_filled(r, CornerRadius::same(14), fill);
                    if !is_active {
                        ui.painter().rect_stroke(
                            r,
                            CornerRadius::same(14),
                            Stroke::new(1.0_f32, studio_subtle_border(alpha)),
                            egui::StrokeKind::Inside,
                        );
                    }
                    ui.painter().text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        lbl,
                        if is_active {
                            font_bold(12.0)
                        } else {
                            font_regular(12.0)
                        },
                        text_col,
                    );
                    if resp.clicked() {
                        studio.filter = StudioCategoryFilter::Imported;
                    }
                }
            });
        });
    y = cats_rect.bottom() + 8.0;

    // --- HORIZONTAL BACKGROUND SWATCH STRIP ---
    let bg_h = 30.0_f32;
    let bg_rect = Rect::from_min_size(
        Pos2::new(full.left() + pad_x, y),
        Vec2::new((full.width() - pad_x * 2.0).max(160.0), bg_h),
    );
    let mut bg_ui = ui.new_child(egui::UiBuilder::new().max_rect(bg_rect));
    egui::ScrollArea::horizontal()
        .id_salt("studio_v3_portrait_bg")
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(&mut bg_ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                studio_section_label(ui, "BG", alpha);
                ui.add_space(2.0);
                for &(name, hex_opt) in AVATAR_BG_SWATCHES {
                    let is_default = hex_opt.is_none();
                    let selected = match hex_opt {
                        None => studio.bg_hex.is_empty(),
                        Some(h) => studio.bg_hex.eq_ignore_ascii_case(h),
                    };
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::click());
                    let c = r.center();
                    let rad = 9.0_f32;
                    if selected {
                        ui.painter().circle_stroke(
                            c,
                            rad + 2.5,
                            Stroke::new(2.0_f32, with_alpha(live_accent, alpha)),
                        );
                    }
                    if let Some(hex) = hex_opt {
                        ui.painter()
                            .circle_filled(c, rad, with_alpha(parse_hex_color(hex), alpha));
                    } else {
                        ui.painter().circle_filled(
                            c,
                            rad,
                            with_alpha(Color32::from_rgb(30, 30, 38), alpha),
                        );
                        ui.painter().line_segment(
                            [
                                Pos2::new(c.x - rad * 0.55, c.y + rad * 0.55),
                                Pos2::new(c.x + rad * 0.55, c.y - rad * 0.55),
                            ],
                            Stroke::new(1.4_f32, with_alpha(STUDIO_TEXT_SECONDARY, alpha)),
                        );
                    }
                    if selected {
                        ui.painter().circle_stroke(
                            c,
                            rad,
                            Stroke::new(1.5_f32, with_alpha(Color32::WHITE, alpha)),
                        );
                    }
                    if resp.on_hover_text(name).clicked() {
                        if is_default {
                            studio.bg_hex.clear();
                        } else if let Some(h) = hex_opt {
                            studio.bg_hex = h.to_string();
                            studio.custom_bg_input = h.to_string();
                        }
                    }
                }

                let custom_bg_active = studio.custom_bg_open
                    || (!studio.bg_hex.is_empty()
                        && !AVATAR_BG_SWATCHES
                            .iter()
                            .filter_map(|(_, h)| *h)
                            .any(|h| studio.bg_hex.eq_ignore_ascii_case(h)));
                if studio_custom_color_trigger(
                    ui,
                    "studio_v3_custom_bg_btn",
                    custom_bg_active,
                    alpha,
                    dt,
                )
                .clicked()
                {
                    studio.custom_bg_open = !studio.custom_bg_open;
                }
                if studio.custom_bg_open {
                    let mut color = if is_valid_hex_color(&studio.bg_hex) {
                        parse_hex_color(&studio.bg_hex)
                    } else {
                        STUDIO_SURFACE_2
                    };
                    if ui.color_edit_button_srgba(&mut color).changed() {
                        let formatted = format_hex_rgb(color);
                        studio.bg_hex = formatted.clone();
                        studio.custom_bg_input = formatted;
                    }
                }
            });
        });
    y = bg_rect.bottom() + 8.0;

    ui.painter().line_segment(
        [Pos2::new(full.left(), y), Pos2::new(full.right(), y)],
        Stroke::new(1.0_f32, studio_subtle_border(alpha)),
    );

    // --- FULL-WIDTH SINGLE-COLUMN AVATAR GRID ---
    let footer_h = 64.0_f32;
    let grid_rect = Rect::from_min_max(
        Pos2::new(full.left() + pad_x, y + 10.0),
        Pos2::new(full.right() - pad_x, full.bottom() - footer_h - 6.0),
    );
    let content_w = grid_rect.width().max(200.0);
    let cell_gap = 12.0_f32;
    let cols: usize = if content_w >= 390.0 { 4 } else { 3 };
    let cell_size =
        ((content_w - cell_gap * (cols.saturating_sub(1)) as f32) / cols as f32).clamp(72.0, 108.0);

    let query_lower = studio.search_query.trim().to_ascii_lowercase();
    let matching_imported: Vec<String> = imported_custom_avatars
        .iter()
        .filter(|p| {
            query_lower.is_empty()
                || Path::new(p)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|stem| stem.to_ascii_lowercase().contains(&query_lower))
        })
        .cloned()
        .collect();

    let mut grid_ui = ui.new_child(egui::UiBuilder::new().max_rect(grid_rect));
    egui::ScrollArea::vertical()
        .id_salt("velvet_studio_v3_portrait_grid")
        .max_height(grid_rect.height().max(120.0))
        .auto_shrink([false, false])
        .show(&mut grid_ui, |ui| {
            ui.set_max_width(content_w);
            let mut rendered_any = false;

            let show_imported_section = match studio.filter {
                StudioCategoryFilter::Imported => true,
                StudioCategoryFilter::Catalog(AvatarCategory::All) => !matching_imported.is_empty(),
                StudioCategoryFilter::Catalog(_) => false,
            };
            if show_imported_section && !matching_imported.is_empty() {
                rendered_any = true;
                render_avatar_section_header(ui, "IMPORTED", matching_imported.len(), alpha);
                ui.add_space(8.0);
                for row in matching_imported.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = cell_gap;
                        for path in row {
                            render_imported_avatar_tile(
                                ui, ctx, studio, avatars, path, cell_size, alpha, dt, reduced,
                            );
                        }
                    });
                    ui.add_space(10.0);
                }
                ui.add_space(8.0);
            }

            match studio.filter {
                StudioCategoryFilter::Imported => {}
                StudioCategoryFilter::Catalog(AvatarCategory::All) => {
                    for &group_cat in AvatarCategory::GROUPS {
                        let entries = filter_avatars(group_cat, &studio.search_query);
                        if entries.is_empty() {
                            continue;
                        }
                        rendered_any = true;
                        render_avatar_section_header(
                            ui,
                            &group_cat.label().to_ascii_uppercase(),
                            entries.len(),
                            alpha,
                        );
                        ui.add_space(8.0);
                        for row in entries.chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = cell_gap;
                                for entry in row {
                                    render_catalog_avatar_tile(
                                        ui, ctx, studio, avatars, entry, cell_size, alpha, dt,
                                        reduced,
                                    );
                                }
                            });
                            ui.add_space(10.0);
                        }
                        ui.add_space(8.0);
                    }
                }
                StudioCategoryFilter::Catalog(cat) => {
                    let entries = filter_avatars(cat, &studio.search_query);
                    if !entries.is_empty() {
                        rendered_any = true;
                        render_avatar_section_header(
                            ui,
                            &cat.label().to_ascii_uppercase(),
                            entries.len(),
                            alpha,
                        );
                        ui.add_space(8.0);
                        for row in entries.chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = cell_gap;
                                for entry in row {
                                    render_catalog_avatar_tile(
                                        ui, ctx, studio, avatars, entry, cell_size, alpha, dt,
                                        reduced,
                                    );
                                }
                            });
                            ui.add_space(10.0);
                        }
                    }
                }
            }

            if !rendered_any {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("No avatars match your search")
                            .font(font_bold(14.0))
                            .color(with_alpha(STUDIO_TEXT_SECONDARY, alpha)),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("Try another keyword or switch category.")
                            .font(font_regular(12.0))
                            .color(with_alpha(STUDIO_TEXT_MUTED, alpha)),
                    );
                });
            }

            ui.add_space(6.0);
        });

    // --- COMPACT FOOTER (64px): Preview + Name | Cancel + Done ---
    let footer_rect = Rect::from_min_max(
        Pos2::new(full.left(), full.bottom() - footer_h),
        full.max,
    );
    ui.painter().line_segment(
        [
            Pos2::new(footer_rect.left(), footer_rect.top()),
            Pos2::new(footer_rect.right(), footer_rect.top()),
        ],
        Stroke::new(1.0_f32, studio_subtle_border(alpha)),
    );

    let footer_inner = footer_rect.shrink2(Vec2::new(pad_x, 12.0));
    let mut footer_ui = ui.new_child(egui::UiBuilder::new().max_rect(footer_inner));
    footer_ui.horizontal_centered(|ui| {
        let (thumb_r, _) = ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
        let (sel_name, sel_sub, sel_bg) = if let Some(custom_p) = &studio.selected_custom_path {
            let fname = Path::new(custom_p)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Custom photo")
                .to_string();
            let bg = if is_valid_hex_color(&studio.bg_hex) {
                parse_hex_color(&studio.bg_hex)
            } else {
                STUDIO_SURFACE_2
            };
            (fname, "Imported".to_string(), bg)
        } else if let Some(entry) = find_avatar(&studio.selected_catalog_id) {
            let bg = if is_valid_hex_color(&studio.bg_hex) {
                parse_hex_color(&studio.bg_hex)
            } else {
                parse_hex_color(entry.default_bg_hex)
            };
            (
                entry.label.to_string(),
                entry.category.label().to_string(),
                bg,
            )
        } else {
            ("Avatar".to_string(), "Catalog".to_string(), STUDIO_SURFACE_2)
        };

        let thumb_path = studio
            .selected_custom_path
            .as_deref()
            .or(Some(studio.selected_catalog_id.as_str()));
        paint_avatar_card(
            ui,
            avatars,
            ctx,
            thumb_r,
            catalog_index_by_id(&studio.selected_catalog_id),
            thumb_path,
            sel_bg,
            live_accent,
            9,
            alpha,
            0.0,
        );
        ui.painter().rect_stroke(
            thumb_r,
            CornerRadius::same(9),
            Stroke::new(1.0_f32, studio_strong_border(alpha)),
            egui::StrokeKind::Inside,
        );

        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(
                egui::RichText::new(truncate_chars(&sel_name, 14))
                    .font(font_bold(12.5))
                    .color(with_alpha(STUDIO_TEXT_PRIMARY, alpha)),
            );
            ui.label(
                egui::RichText::new(sel_sub)
                    .font(font_regular(11.0))
                    .color(with_alpha(STUDIO_TEXT_MUTED, alpha)),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if paint_studio_primary_button(
                ui,
                ctx,
                "studio_v3_done_btn",
                crate::i18n::tr(lang, "profiles.done"),
                false,
                alpha,
                dt,
                reduced,
            )
            .clicked()
            {
                actions.commit_avatar_studio = true;
            }
            ui.add_space(8.0);
            if paint_studio_ghost_button(
                ui,
                ctx,
                "studio_v3_cancel_btn",
                crate::i18n::tr(lang, "profiles.cancel"),
                alpha,
                dt,
            )
            .clicked()
            {
                actions.cancel_avatar_studio = true;
            }
        });
    });
}

fn render_avatar_section_header(ui: &mut egui::Ui, label: &str, count: usize, alpha: f32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        ui.label(
            egui::RichText::new(label)
                .font(font_bold(11.0))
                .color(with_alpha(STUDIO_TEXT_MUTED, alpha)),
        );
        ui.label(
            egui::RichText::new(format!("{count}"))
                .font(font_regular(11.0))
                .color(with_alpha(STUDIO_TEXT_MUTED, 0.72 * alpha)),
        );
    });
}

#[allow(clippy::too_many_arguments)]
fn render_catalog_avatar_tile(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    studio: &mut AvatarStudioState,
    avatars: &mut AvatarTextures,
    entry: &'static AvatarEntry,
    cell_size: f32,
    alpha: f32,
    dt: f32,
    reduced: bool,
) {
    let live_accent = live_app_accent(ctx);
    let selected =
        studio.selected_custom_path.is_none() && studio.selected_catalog_id == entry.id;
    let (slot_r, resp) =
        ui.allocate_exact_size(Vec2::new(cell_size, cell_size + 24.0), egui::Sense::click());
    let tid = egui::Id::new(("studio_v3_tile", entry.id));
    let hover_e = animate_exp_bool(ctx, tid.with("h"), resp.hovered(), 22.0, 16.0, dt);
    let press_e = animate_exp_bool(
        ctx,
        tid.with("p"),
        resp.is_pointer_button_down_on(),
        28.0,
        22.0,
        dt,
    );

    let lift_y = if reduced { 0.0 } else { -2.0 * hover_e };
    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let base_box = Rect::from_min_size(slot_r.min, Vec2::splat(cell_size));
    let draw_box = Rect::from_center_size(
        Pos2::new(base_box.center().x, base_box.center().y + lift_y),
        base_box.size() * scale,
    );

    let tile_bg = if is_valid_hex_color(&studio.bg_hex) {
        parse_hex_color(&studio.bg_hex)
    } else {
        parse_hex_color(entry.default_bg_hex)
    };

    paint_avatar_card(
        ui,
        avatars,
        ctx,
        draw_box,
        catalog_index_by_id(entry.id),
        Some(entry.id),
        tile_bg,
        live_accent,
        STUDIO_TILE_RADIUS,
        alpha,
        0.0,
    );

    if selected {
        paint_accent_selected_tile(ui.painter(), draw_box, live_accent, alpha);
    } else if hover_e > 0.02 {
        ui.painter().rect_stroke(
            draw_box,
            CornerRadius::same(STUDIO_TILE_RADIUS),
            Stroke::new(
                1.5_f32,
                Color32::from_rgba_unmultiplied(255, 255, 255, (56.0 * hover_e * alpha) as u8),
            ),
            egui::StrokeKind::Inside,
        );
    }

    ui.painter().text(
        Pos2::new(base_box.center().x, base_box.bottom() + 8.0),
        egui::Align2::CENTER_TOP,
        truncate_chars(entry.label, 12),
        if selected {
            font_bold(11.0)
        } else {
            font_regular(11.0)
        },
        with_alpha(
            if selected {
                STUDIO_TEXT_PRIMARY
            } else {
                STUDIO_TEXT_SECONDARY
            },
            alpha,
        ),
    );

    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        studio.selected_catalog_id = entry.id.to_string();
        studio.selected_custom_path = None;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_imported_avatar_tile(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    studio: &mut AvatarStudioState,
    avatars: &mut AvatarTextures,
    path: &str,
    cell_size: f32,
    alpha: f32,
    dt: f32,
    reduced: bool,
) {
    let live_accent = live_app_accent(ctx);
    let selected = studio.selected_custom_path.as_deref() == Some(path);
    let (slot_r, resp) =
        ui.allocate_exact_size(Vec2::new(cell_size, cell_size + 24.0), egui::Sense::click());
    let tid = egui::Id::new(("studio_v3_imp_tile", path));
    let hover_e = animate_exp_bool(ctx, tid.with("h"), resp.hovered(), 22.0, 16.0, dt);
    let press_e = animate_exp_bool(
        ctx,
        tid.with("p"),
        resp.is_pointer_button_down_on(),
        28.0,
        22.0,
        dt,
    );

    let lift_y = if reduced { 0.0 } else { -2.0 * hover_e };
    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let base_box = Rect::from_min_size(slot_r.min, Vec2::splat(cell_size));
    let draw_box = Rect::from_center_size(
        Pos2::new(base_box.center().x, base_box.center().y + lift_y),
        base_box.size() * scale,
    );

    let tile_bg = if is_valid_hex_color(&studio.bg_hex) {
        parse_hex_color(&studio.bg_hex)
    } else {
        STUDIO_SURFACE_2
    };

    paint_avatar_card(
        ui,
        avatars,
        ctx,
        draw_box,
        0,
        Some(path),
        tile_bg,
        live_accent,
        STUDIO_TILE_RADIUS,
        alpha,
        0.0,
    );

    if selected {
        paint_accent_selected_tile(ui.painter(), draw_box, live_accent, alpha);
    } else if hover_e > 0.02 {
        ui.painter().rect_stroke(
            draw_box,
            CornerRadius::same(STUDIO_TILE_RADIUS),
            Stroke::new(
                1.5_f32,
                Color32::from_rgba_unmultiplied(255, 255, 255, (56.0 * hover_e * alpha) as u8),
            ),
            egui::StrokeKind::Inside,
        );
    }

    let label = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported");
    ui.painter().text(
        Pos2::new(base_box.center().x, base_box.bottom() + 8.0),
        egui::Align2::CENTER_TOP,
        truncate_chars(label, 12),
        if selected {
            font_bold(11.0)
        } else {
            font_regular(11.0)
        },
        with_alpha(
            if selected {
                STUDIO_TEXT_PRIMARY
            } else {
                STUDIO_TEXT_SECONDARY
            },
            alpha,
        ),
    );

    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        studio.selected_custom_path = Some(path.to_string());
    }
}

fn paint_accent_selected_tile(
    painter: &egui::Painter,
    rect: Rect,
    accent: Color32,
    alpha: f32,
) {
    // Subtle outer live-accent halo + 2px live-accent border.
    painter.rect_stroke(
        rect.expand(1.5),
        CornerRadius::same(STUDIO_TILE_RADIUS + 2),
        Stroke::new(2.0_f32, with_alpha(accent, 0.28 * alpha)),
        egui::StrokeKind::Outside,
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(STUDIO_TILE_RADIUS),
        Stroke::new(2.0_f32, with_alpha(accent, alpha)),
        egui::StrokeKind::Inside,
    );
    // Top-right 19px live-accent checkmark badge with guaranteed-contrast check icon.
    let badge_c = Pos2::new(rect.right() - 15.0, rect.top() + 15.0);
    painter.circle_filled(badge_c, 9.5, with_alpha(accent, alpha));
    paint_icon(
        painter,
        Rect::from_center_size(badge_c, Vec2::splat(10.0)),
        Icon::Check,
        with_alpha(contrast_on(accent), alpha),
    );
}

#[allow(clippy::too_many_arguments)]
fn render_sidebar_category_row(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    id_salt: &str,
    label: &str,
    count: usize,
    active: bool,
    alpha: f32,
    dt: f32,
) -> egui::Response {
    let (r, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), egui::Sense::click());
    let h_e = animate_exp_bool(
        ctx,
        egui::Id::new((id_salt, "h")),
        resp.hovered(),
        20.0,
        14.0,
        dt,
    );
    let live_accent = live_app_accent(ctx);
    if active {
        ui.painter().rect_filled(
            r,
            CornerRadius::same(8),
            with_alpha(Color32::from_rgb(30, 30, 36), alpha),
        );
        // Live-accent 2.5px left active indicator bar.
        let bar_r = Rect::from_min_max(
            Pos2::new(r.left() + 1.0, r.top() + 6.0),
            Pos2::new(r.left() + 3.5, r.bottom() - 6.0),
        );
        ui.painter()
            .rect_filled(bar_r, CornerRadius::same(2), with_alpha(live_accent, alpha));
    } else if h_e > 0.01 {
        ui.painter().rect_filled(
            r,
            CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(255, 255, 255, (11.0 * h_e * alpha) as u8),
        );
    }

    let fg = if active {
        Color32::WHITE
    } else {
        lerp_color(STUDIO_TEXT_SECONDARY, STUDIO_TEXT_PRIMARY, h_e)
    };
    let count_col = if active {
        Color32::from_rgb(180, 180, 190) // #b4b4be
    } else {
        STUDIO_TEXT_MUTED
    };
    ui.painter().text(
        Pos2::new(r.left() + 12.0, r.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        if active {
            font_bold(13.0)
        } else {
            font_regular(13.0)
        },
        with_alpha(fg, alpha),
    );
    ui.painter().text(
        Pos2::new(r.right() - 10.0, r.center().y),
        egui::Align2::RIGHT_CENTER,
        format!("{count}"),
        font_regular(11.5),
        with_alpha(count_col, alpha),
    );
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn render_sidebar_import_row(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    id_salt: &str,
    label: &str,
    muted: bool,
    alpha: f32,
    dt: f32,
) -> egui::Response {
    let (r, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), egui::Sense::click());
    let h_e = animate_exp_bool(
        ctx,
        egui::Id::new((id_salt, "h")),
        resp.hovered(),
        20.0,
        14.0,
        dt,
    );
    if h_e > 0.01 {
        ui.painter().rect_filled(
            r,
            CornerRadius::same(crate::theme::BTN_RADIUS as u8),
            studio_hover_fill(h_e * alpha),
        );
    }
    let base_col = if muted {
        STUDIO_TEXT_MUTED
    } else {
        STUDIO_TEXT_SECONDARY
    };
    let fg = with_alpha(lerp_color(base_col, STUDIO_TEXT_PRIMARY, h_e), alpha);
    paint_icon(
        ui.painter(),
        Rect::from_center_size(Pos2::new(r.left() + 14.0, r.center().y), Vec2::splat(13.0)),
        Icon::Plus,
        fg,
    );
    ui.painter().text(
        Pos2::new(r.left() + 28.0, r.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font_regular(if muted { 12.0 } else { 12.5 }),
        fg,
    );
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn render_studio_search_box(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    rect: Rect,
    query: &mut String,
    alpha: f32,
    dt: f32,
) {
    let id = egui::Id::new("studio_v3_search_input");
    let focused = ctx.memory(|m| m.has_focus(id));
    let live_accent = live_app_accent(ctx);
    let box_resp = ui.interact(rect, id.with("box"), egui::Sense::click());
    if box_resp.clicked() {
        ctx.memory_mut(|m| m.request_focus(id));
    }
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(9),
        with_alpha(
            if focused {
                Color32::from_rgb(34, 34, 40)
            } else {
                STUDIO_SURFACE_2
            },
            alpha,
        ),
    );
    if focused {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.0_f32, with_alpha(live_accent, 0.85 * alpha)),
            egui::StrokeKind::Inside,
        );
        ui.painter().rect_stroke(
            rect.expand(1.5),
            CornerRadius::same(11),
            Stroke::new(2.5_f32, with_alpha(live_accent, 0.18 * alpha)),
            egui::StrokeKind::Outside,
        );
    }
    paint_icon(
        ui.painter(),
        Rect::from_center_size(Pos2::new(rect.left() + 17.0, rect.center().y), Vec2::splat(13.5)),
        Icon::Search,
        with_alpha(STUDIO_TEXT_MUTED, alpha),
    );

    let edit_r = Rect::from_min_max(
        Pos2::new(rect.left() + 31.0, rect.top()),
        Pos2::new(rect.right() - 28.0, rect.bottom()),
    );
    ui.allocate_new_ui(
        egui::UiBuilder::new()
            .max_rect(edit_r)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.add_sized(
                Vec2::new(edit_r.width(), 20.0),
                egui::TextEdit::singleline(query)
                    .id(id)
                    .char_limit(40)
                    .frame(false)
                    .vertical_align(egui::Align::Center)
                    .font(font_regular(13.0))
                    .text_color(with_alpha(STUDIO_TEXT_PRIMARY, alpha))
                    .hint_text(
                        egui::RichText::new("Search avatars...")
                            .font(font_regular(13.0))
                            .color(with_alpha(STUDIO_TEXT_MUTED, alpha)),
                    ),
            );
        },
    );

    if !query.is_empty() {
        let clear_r = Rect::from_center_size(
            Pos2::new(rect.right() - 15.0, rect.center().y),
            Vec2::splat(20.0),
        );
        if paint_studio_icon_button(ui, clear_r, "studio_v3_search_clear", Icon::Close, alpha, dt)
            .clicked()
        {
            query.clear();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_studio_modal_footer(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    footer_rect: Rect,
    editor: &ProfileEditorState,
    _is_edit: bool,
    can_delete: bool,
    show_back_to_profile: bool,
    lang: &str,
    alpha: f32,
    dt: f32,
    reduced: bool,
    actions: &mut UnifiedModalActions,
) {
    ui.painter().line_segment(
        [
            Pos2::new(footer_rect.left(), footer_rect.top()),
            Pos2::new(footer_rect.right(), footer_rect.top()),
        ],
        Stroke::new(1.0_f32, studio_subtle_border(alpha)),
    );

    let inner = footer_rect.shrink2(Vec2::new(24.0, 14.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.horizontal_centered(|ui| {
            if show_back_to_profile {
                if paint_studio_secondary_button(
                    ui,
                    ctx,
                    "studio_v2_back_profile_btn",
                    crate::i18n::tr(lang, "profiles.back_to_profile"),
                    alpha,
                    dt,
                )
                .clicked()
                {
                    actions.switch_view = Some(ProfileModalView::EditProfile);
                }
            } else if can_delete
                && subtle_delete_button(
                    ui,
                    "studio_v1_delete_btn",
                    crate::i18n::tr(lang, "profiles.delete"),
                    dt,
                )
                .clicked()
            {
                actions.delete_now = true;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let is_saved = editor.pending_close_after_save;
                let save_label = if is_saved {
                    "✓"
                } else {
                    crate::i18n::tr(lang, "profiles.save")
                };
                if paint_studio_primary_button(
                    ui,
                    ctx,
                    "studio_modal_save_btn",
                    save_label,
                    is_saved,
                    alpha,
                    dt,
                    reduced,
                )
                .clicked()
                    && !is_saved
                {
                    actions.save_now = true;
                }
                ui.add_space(10.0);
                if paint_studio_ghost_button(
                    ui,
                    ctx,
                    "studio_modal_cancel_btn",
                    crate::i18n::tr(lang, "profiles.cancel"),
                    alpha,
                    dt,
                )
                .clicked()
                {
                    actions.close_modal = true;
                }
            });
        });
    });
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

    let portrait = crate::theme::is_android_portrait(ctx);
    // Compact 34px-tall avatar + name matte pill button in the navbar (or clean 30x30 avatar square on Android portrait).
    let name_galley = ui
        .painter()
        .layout_no_wrap(display_name.clone(), font_bold(12.5), Palette::INK);
    let (pill_rect, pill_resp) = if portrait {
        ui.allocate_exact_size(Vec2::splat(30.0), egui::Sense::click())
    } else {
        let pill_w = (24.0 + 8.0 + name_galley.size().x + 22.0 + 12.0).clamp(88.0, 196.0);
        ui.allocate_exact_size(Vec2::new(pill_w, 34.0), egui::Sense::click())
    };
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

    if portrait {
        paint_avatar_card(
            ui,
            &mut state.avatars,
            ctx,
            draw_pill,
            avatar_id,
            custom_path,
            avatar_bg,
            accent,
            6,
            1.0,
            if state.nav_menu_open { 0.85 } else { 0.0 },
        );
    } else {
        let surface_key = live_surface_theme(ctx);
        let bg = lerp_color(
            surface_elevated_color(surface_key),
            surface_card_color(surface_key),
            hover_e,
        );
        let border = lerp_color(HARBOR_HAIRLINE, accent, hover_e * 0.75);
        let btn_cr = CornerRadius::same(crate::theme::BTN_RADIUS as u8);
        ui.painter().rect_filled(draw_pill, btn_cr, bg);
        ui.painter().rect_stroke(
            draw_pill,
            btn_cr,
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
    }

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
            let surface_key = live_surface_theme(ctx);
            let p = ui.painter();
            paint_elevation_shadow(p, visual_pop, Radius::POPOVER, pop_e);
            p.rect_filled(
                visual_pop,
                CornerRadius::same(Radius::POPOVER),
                with_alpha(surface_elevated_color(surface_key), pop_e),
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
                                        crate::i18n::tr(&state.lang, "profiles.kids"),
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
                                        egui::RichText::new(crate::i18n::tr(
                                            &state.lang,
                                            "settings.active_profile",
                                        ))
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

/// Matte Harbor Studio modal card (`20px` radius, `1px` `rgba(255,255,255,0.08)` hairline).
fn paint_harbor_modal_chrome(painter: &egui::Painter, rect: Rect, alpha: f32) {
    let surface_key = live_surface_theme(painter.ctx());
    paint_elevation_shadow(painter, rect, STUDIO_MODAL_RADIUS, alpha);
    painter.rect_filled(
        rect,
        CornerRadius::same(STUDIO_MODAL_RADIUS),
        with_alpha(surface_elevated_color(surface_key), alpha),
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_circular_avatar(
    ui: &egui::Ui,
    avatars: &mut AvatarTextures,
    ctx: &egui::Context,
    rect: Rect,
    avatar_id: u8,
    custom_avatar_path: Option<&str>,
    avatar_bg: Color32,
    alpha: f32,
) {
    let radius = ((rect.width().min(rect.height()) * 0.5).ceil() as u8).max(1);
    let cr = CornerRadius::same(radius);
    ui.painter()
        .circle_filled(rect.center(), rect.width() * 0.5, with_alpha(avatar_bg, alpha));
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
            with_alpha(STUDIO_TEXT_SECONDARY, alpha),
        );
    }
}

fn studio_section_label(ui: &mut egui::Ui, text: &str, alpha: f32) {
    ui.label(
        egui::RichText::new(text)
            .font(font_bold(11.0))
            .color(with_alpha(STUDIO_TEXT_MUTED, alpha)),
    );
}

#[allow(clippy::too_many_arguments)]
fn studio_text_input(
    ui: &mut egui::Ui,
    id_salt: &str,
    buf: &mut String,
    hint: &str,
    width: f32,
    height: f32,
    password: bool,
    max_chars: usize,
    accent: Color32,
    alpha: f32,
) -> egui::Response {
    let id = egui::Id::new(id_salt);
    let focused = ui.ctx().memory(|m| m.has_focus(id));
    let (rect, box_resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
    if box_resp.clicked() {
        ui.ctx().memory_mut(|m| m.request_focus(id));
    }
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(STUDIO_CONTROL_RADIUS),
        with_alpha(
            if focused {
                STUDIO_INPUT_FOCUS_BG
            } else {
                STUDIO_INPUT_BG
            },
            alpha,
        ),
    );
    if focused {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(STUDIO_CONTROL_RADIUS),
            Stroke::new(1.0_f32, with_alpha(accent, 0.8 * alpha)),
            egui::StrokeKind::Inside,
        );
    }
    let inner_r = Rect::from_min_max(
        Pos2::new(rect.left() + 12.0, rect.top()),
        Pos2::new((rect.right() - 12.0).max(rect.left() + 40.0), rect.bottom()),
    );
    let inner_resp = ui
        .allocate_new_ui(
            egui::UiBuilder::new()
                .max_rect(inner_r)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.add_sized(
                    Vec2::new(inner_r.width(), (rect.height() - 4.0).max(24.0)),
                    egui::TextEdit::singleline(buf)
                        .id(id)
                        .password(password)
                        .char_limit(max_chars)
                        .frame(false)
                        .vertical_align(egui::Align::Center)
                        .font(font_regular(14.0))
                        .text_color(with_alpha(STUDIO_TEXT_PRIMARY, alpha))
                        .hint_text(
                            egui::RichText::new(hint)
                                .font(font_regular(13.5))
                                .color(with_alpha(STUDIO_TEXT_MUTED, alpha)),
                        ),
                )
            },
        )
        .inner;
    if focused {
        ui.painter().rect_stroke(
            rect.expand(1.5),
            CornerRadius::same(STUDIO_CONTROL_RADIUS + 2),
            Stroke::new(3.0_f32, with_alpha(accent, 0.16 * alpha)),
            egui::StrokeKind::Outside,
        );
    }
    inner_resp
}

fn studio_photo_pill_button(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    with_upload_icon: bool,
    enabled: bool,
    alpha: f32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let eff_alpha = if enabled { alpha } else { alpha * 0.35 };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_regular(12.5), STUDIO_TEXT_PRIMARY);
    let icon_w = if with_upload_icon { 18.0 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(galley.size().x + icon_w + 22.0, 30.0),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    let h_e = if enabled {
        animate_exp_bool(&ctx, egui::Id::new((id_salt, "h")), resp.hovered(), 20.0, 14.0, dt)
    } else {
        0.0
    };
    let p_e = if enabled && !is_reduced_motion(&ctx) {
        animate_exp_bool(
            &ctx,
            egui::Id::new((id_salt, "p")),
            resp.is_pointer_button_down_on(),
            28.0,
            22.0,
            dt,
        )
    } else {
        0.0
    };
    let draw_r = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.03 * p_e));
    let btn_cr = CornerRadius::same(crate::theme::BTN_RADIUS as u8);

    if with_upload_icon {
        let fill = lerp_color(STUDIO_SURFACE_2, STUDIO_SURFACE_3, h_e);
        ui.painter()
            .rect_filled(draw_r, btn_cr, with_alpha(fill, eff_alpha));
    } else if h_e > 0.01 {
        ui.painter()
            .rect_filled(draw_r, btn_cr, studio_hover_fill(h_e * eff_alpha));
    }

    let fg = with_alpha(
        if with_upload_icon {
            STUDIO_TEXT_PRIMARY
        } else {
            lerp_color(STUDIO_TEXT_SECONDARY, STUDIO_TEXT_PRIMARY, h_e)
        },
        eff_alpha,
    );
    let mut cx = draw_r.left() + 11.0;
    if with_upload_icon {
        paint_upload_icon(
            ui.painter(),
            Rect::from_center_size(Pos2::new(cx + 6.0, draw_r.center().y), Vec2::splat(13.0)),
            fg,
        );
        cx += 18.0;
    }
    ui.painter().galley(
        Pos2::new(cx, draw_r.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    if enabled && resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn studio_custom_color_trigger(
    ui: &mut egui::Ui,
    id_salt: &str,
    selected: bool,
    alpha: f32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let galley = ui
        .painter()
        .layout_no_wrap("Custom".to_owned(), font_regular(12.0), STUDIO_TEXT_SECONDARY);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + 34.0, 28.0), egui::Sense::click());
    let h_e = animate_exp_bool(&ctx, egui::Id::new((id_salt, "h")), resp.hovered(), 20.0, 14.0, dt);
    let p_e = if is_reduced_motion(&ctx) {
        0.0
    } else {
        animate_exp_bool(
            &ctx,
            egui::Id::new((id_salt, "p")),
            resp.is_pointer_button_down_on(),
            28.0,
            22.0,
            dt,
        )
    };
    let draw_r = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.03 * p_e));
    let btn_cr = CornerRadius::same(crate::theme::BTN_RADIUS as u8);
    let fill = lerp_color(STUDIO_SURFACE_2, STUDIO_SURFACE_3, h_e);
    ui.painter()
        .rect_filled(draw_r, btn_cr, with_alpha(fill, alpha));
    if selected {
        ui.painter().rect_stroke(
            draw_r,
            btn_cr,
            Stroke::new(
                1.2_f32,
                Color32::from_rgba_unmultiplied(255, 255, 255, (140.0 * alpha) as u8),
            ),
            egui::StrokeKind::Inside,
        );
    }

    // Multi-hue dot indicating custom color picker.
    let dot_c = Pos2::new(draw_r.left() + 14.0, draw_r.center().y);
    ui.painter()
        .circle_filled(Pos2::new(dot_c.x - 1.5, dot_c.y - 1.5), 3.6, with_alpha(Color32::from_rgb(244, 63, 94), alpha));
    ui.painter()
        .circle_filled(Pos2::new(dot_c.x + 1.5, dot_c.y - 1.5), 3.6, with_alpha(Color32::from_rgb(250, 204, 21), alpha));
    ui.painter()
        .circle_filled(Pos2::new(dot_c.x - 1.5, dot_c.y + 1.5), 3.6, with_alpha(Color32::from_rgb(59, 130, 246), alpha));
    ui.painter()
        .circle_filled(Pos2::new(dot_c.x + 1.5, dot_c.y + 1.5), 3.6, with_alpha(Color32::from_rgb(34, 197, 94), alpha));

    let fg = with_alpha(
        if selected {
            STUDIO_TEXT_PRIMARY
        } else {
            lerp_color(STUDIO_TEXT_SECONDARY, STUDIO_TEXT_PRIMARY, h_e)
        },
        alpha,
    );
    ui.painter().galley(
        Pos2::new(rect.left() + 25.0, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn paint_studio_icon_button(
    ui: &mut egui::Ui,
    rect: Rect,
    id_salt: &str,
    icon: Icon,
    alpha: f32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let resp = ui.interact(rect, egui::Id::new(id_salt), egui::Sense::click());
    let h_e = animate_exp_bool(&ctx, egui::Id::new((id_salt, "h")), resp.hovered(), 20.0, 14.0, dt);
    if h_e > 0.01 {
        ui.painter().circle_filled(
            rect.center(),
            rect.width() * 0.5,
            studio_hover_fill(h_e * alpha),
        );
    }
    let fg = with_alpha(
        lerp_color(STUDIO_TEXT_SECONDARY, STUDIO_TEXT_PRIMARY, h_e),
        alpha,
    );
    paint_icon(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat((rect.width() * 0.48).min(16.0))),
        icon,
        fg,
    );
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

#[allow(clippy::too_many_arguments)]
fn paint_studio_primary_button(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    id_salt: &str,
    label: &str,
    is_saved: bool,
    alpha: f32,
    dt: f32,
    reduced: bool,
) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(13.5), STUDIO_CANVAS);
    let w = (galley.size().x + 36.0).max(118.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 38.0), egui::Sense::click());
    let h_e = animate_exp_bool(ctx, egui::Id::new((id_salt, "h")), resp.hovered(), 22.0, 16.0, dt);
    let p_e = animate_exp_bool(
        ctx,
        egui::Id::new((id_salt, "p")),
        resp.is_pointer_button_down_on(),
        28.0,
        22.0,
        dt,
    );
    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * p_e };
    let draw_r = Rect::from_center_size(rect.center(), rect.size() * scale);

    let (fill, fg) = if is_saved {
        (STUDIO_SUCCESS, STUDIO_SUCCESS_TEXT)
    } else {
        (lerp_color(STUDIO_TEXT_PRIMARY, Color32::WHITE, h_e), STUDIO_CANVAS)
    };
    ui.painter().rect_filled(
        draw_r,
        CornerRadius::same(crate::theme::BTN_RADIUS as u8),
        with_alpha(fill, alpha),
    );
    ui.painter().galley(
        Pos2::new(
            draw_r.center().x - galley.size().x * 0.5,
            draw_r.center().y - galley.size().y * 0.5,
        ),
        galley,
        with_alpha(fg, alpha),
    );
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn paint_studio_ghost_button(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    id_salt: &str,
    label: &str,
    alpha: f32,
    dt: f32,
) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_regular(13.5), STUDIO_TEXT_SECONDARY);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + 28.0, 38.0), egui::Sense::click());
    let h_e = animate_exp_bool(ctx, egui::Id::new((id_salt, "h")), resp.hovered(), 20.0, 14.0, dt);
    let p_e = if is_reduced_motion(ctx) {
        0.0
    } else {
        animate_exp_bool(
            ctx,
            egui::Id::new((id_salt, "p")),
            resp.is_pointer_button_down_on(),
            28.0,
            22.0,
            dt,
        )
    };
    let draw_r = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.03 * p_e));
    if h_e > 0.01 {
        ui.painter().rect_filled(
            draw_r,
            CornerRadius::same(crate::theme::BTN_RADIUS as u8),
            studio_hover_fill(h_e * alpha),
        );
    }
    let fg = with_alpha(
        lerp_color(STUDIO_TEXT_SECONDARY, STUDIO_TEXT_PRIMARY, h_e),
        alpha,
    );
    ui.painter().galley(
        Pos2::new(
            draw_r.center().x - galley.size().x * 0.5,
            draw_r.center().y - galley.size().y * 0.5,
        ),
        galley,
        fg,
    );
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn paint_studio_secondary_button(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    id_salt: &str,
    label: &str,
    alpha: f32,
    dt: f32,
) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_regular(13.5), STUDIO_TEXT_PRIMARY);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + 32.0, 38.0), egui::Sense::click());
    let h_e = animate_exp_bool(ctx, egui::Id::new((id_salt, "h")), resp.hovered(), 20.0, 14.0, dt);
    let p_e = if is_reduced_motion(ctx) {
        0.0
    } else {
        animate_exp_bool(
            ctx,
            egui::Id::new((id_salt, "p")),
            resp.is_pointer_button_down_on(),
            28.0,
            22.0,
            dt,
        )
    };
    let draw_r = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.03 * p_e));
    let btn_cr = CornerRadius::same(crate::theme::BTN_RADIUS as u8);
    let fill = lerp_color(STUDIO_SURFACE_2, STUDIO_SURFACE_3, h_e);
    ui.painter()
        .rect_filled(draw_r, btn_cr, with_alpha(fill, alpha));
    ui.painter().galley(
        Pos2::new(
            draw_r.center().x - galley.size().x * 0.5,
            draw_r.center().y - galley.size().y * 0.5,
        ),
        galley,
        with_alpha(STUDIO_TEXT_PRIMARY, alpha),
    );
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Crisp geometric crossed-arrows shuffle icon rotated by `angle_rad` around `rect.center()`.
fn paint_shuffle_icon(painter: &egui::Painter, rect: Rect, angle_rad: f32, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.42;
    let (sin_a, cos_a) = angle_rad.sin_cos();
    let rot = |dx: f32, dy: f32| {
        Pos2::new(
            c.x + dx * cos_a - dy * sin_a,
            c.y + dx * sin_a + dy * cos_a,
        )
    };
    let stroke = Stroke::new(1.6_f32, color);
    // Diagonal 1: bottom-left -> top-right + arrowhead.
    painter.line_segment([rot(-r, r * 0.65), rot(r, -r * 0.65)], stroke);
    painter.line_segment([rot(r * 0.45, -r * 0.85), rot(r, -r * 0.65)], stroke);
    painter.line_segment([rot(r * 0.85, -r * 0.12), rot(r, -r * 0.65)], stroke);
    // Diagonal 2: top-left -> bottom-right + arrowhead.
    painter.line_segment([rot(-r, -r * 0.65), rot(r, r * 0.65)], stroke);
    painter.line_segment([rot(r * 0.45, r * 0.85), rot(r, r * 0.65)], stroke);
    painter.line_segment([rot(r * 0.85, r * 0.12), rot(r, r * 0.65)], stroke);
}

/// Crisp geometric eye / eye-off vector icon for the PIN show/hide toggle.
fn paint_eye_icon(painter: &egui::Painter, rect: Rect, visible: bool, color: Color32) {
    let c = rect.center();
    let rx = rect.width() * 0.44;
    let ry = rect.height() * 0.28;
    let stroke = Stroke::new(1.5_f32, color);
    let mut top_pts = Vec::with_capacity(9);
    let mut bot_pts = Vec::with_capacity(9);
    for i in 0..=8 {
        let t = (i as f32 / 8.0) * 2.0 - 1.0;
        let x = c.x + t * rx;
        let arch = (1.0 - t * t) * ry;
        top_pts.push(Pos2::new(x, c.y - arch));
        bot_pts.push(Pos2::new(x, c.y + arch));
    }
    painter.add(egui::Shape::line(top_pts, stroke));
    painter.add(egui::Shape::line(bot_pts, stroke));
    painter.circle_stroke(c, rect.width() * 0.16, stroke);
    if !visible {
        painter.line_segment(
            [
                Pos2::new(c.x - rx * 0.85, c.y - ry * 1.15),
                Pos2::new(c.x + rx * 0.85, c.y + ry * 1.15),
            ],
            stroke,
        );
    }
}

/// Crisp upward-arrow upload icon for the `Upload photo` button.
fn paint_upload_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let w = rect.width() * 0.4;
    let h = rect.height() * 0.42;
    let stroke = Stroke::new(1.5_f32, color);
    // Shaft + arrowhead.
    painter.line_segment([Pos2::new(c.x, c.y + h * 0.35), Pos2::new(c.x, c.y - h)], stroke);
    painter.line_segment(
        [
            Pos2::new(c.x - w * 0.65, c.y - h * 0.35),
            Pos2::new(c.x, c.y - h),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(c.x + w * 0.65, c.y - h * 0.35),
            Pos2::new(c.x, c.y - h),
        ],
        stroke,
    );
    // Bottom tray.
    painter.add(egui::Shape::line(
        vec![
            Pos2::new(c.x - w, c.y + h * 0.45),
            Pos2::new(c.x - w, c.y + h),
            Pos2::new(c.x + w, c.y + h),
            Pos2::new(c.x + w, c.y + h * 0.45),
        ],
        stroke,
    ));
}

/// Crisp 4-point sparkle icon for the 88x88 avatar preview hover overlay.
fn paint_sparkle_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.44;
    let inner = r * 0.26;
    let pts = vec![
        Pos2::new(c.x, c.y - r),
        Pos2::new(c.x + inner, c.y - inner),
        Pos2::new(c.x + r, c.y),
        Pos2::new(c.x + inner, c.y + inner),
        Pos2::new(c.x, c.y + r),
        Pos2::new(c.x - inner, c.y + inner),
        Pos2::new(c.x - r, c.y),
        Pos2::new(c.x - inner, c.y - inner),
    ];
    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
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

#[allow(dead_code)]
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

    let surface_key = live_surface_theme(&ctx);
    ui.painter().circle_filled(
        draw_r.center(),
        draw_r.width() * 0.5,
        lerp_color(
            surface_canvas_color(surface_key),
            surface_card_color(surface_key),
            hover_e,
        ),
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
            CornerRadius::same(crate::theme::BTN_RADIUS as u8),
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
        assert_eq!(
            state.editor_modal.as_ref().unwrap().active_view,
            ProfileModalView::ChooseAvatar
        );
        assert_eq!(
            state.editor_modal.as_ref().unwrap().width_anim_target,
            STUDIO_MODAL_W_AVATAR
        );
    }

    #[test]
    fn open_editor_from_settings_sets_and_resets_return_flag() {
        let store = temp_local_store("settings_flag");
        let mut state = ProfileUiState::default();
        assert!(!state.return_to_settings_on_close);
        assert!(!state.is_modal_open());

        if let Some(profile) = store.profiles.first() {
            state.open_editor_from_settings(profile);
            assert!(state.return_to_settings_on_close);
            assert!(state.is_modal_open());
            assert_eq!(
                state.editor_modal.as_ref().unwrap().active_view,
                ProfileModalView::EditProfile
            );
            assert_eq!(
                state.editor_modal.as_ref().unwrap().width_anim_target,
                STUDIO_MODAL_W_COMPACT
            );

            // Switch to Security and ChooseAvatar views.
            state.open_security_view();
            assert_eq!(
                state.editor_modal.as_ref().unwrap().active_view,
                ProfileModalView::Security
            );
            state.open_avatar_studio();
            assert_eq!(
                state.editor_modal.as_ref().unwrap().active_view,
                ProfileModalView::ChooseAvatar
            );

            // Closing returns true and clears the flag.
            assert!(state.close_editor_modal());
            assert!(!state.return_to_settings_on_close);
            assert!(!state.is_modal_open());
        }
    }

    #[test]
    fn request_edit_profile_gates_locked_profiles_behind_pin() {
        let mut store = temp_local_store("pin_edit_gate");
        let unlocked = store.profiles.first().cloned().unwrap();
        assert!(!unlocked.has_pin);

        let locked = store
            .create_profile(CreateProfileInput {
                name: "Locked".to_string(),
                pin: Some("4242".to_string()),
                ..Default::default()
            })
            .expect("create locked profile");
        assert!(locked.has_pin);

        let mut state = ProfileUiState::default();

        // Unlocked profile opens editor directly.
        state.request_edit_profile(&unlocked);
        assert!(state.pin_modal.is_none());
        assert_eq!(
            state.editor_modal.as_ref().and_then(|e| e.editing_id),
            Some(unlocked.id)
        );

        // Locked profile opens PIN modal with PinPurpose::EditProfile.
        state.request_edit_profile(&locked);
        assert!(state.editor_modal.is_none());
        let pm = state.pin_modal.as_ref().expect("pin modal should open");
        assert_eq!(pm.profile_id, locked.id);
        assert_eq!(pm.purpose, PinPurpose::EditProfile);
        assert!(!pm.return_to_settings_on_close);

        // Settings variant preserves return_to_settings_on_close on the PIN gate.
        state.request_edit_profile_from_settings(&locked);
        let pm = state.pin_modal.as_ref().expect("pin modal should open");
        assert_eq!(pm.purpose, PinPurpose::EditProfile);
        assert!(pm.return_to_settings_on_close);
    }

    #[test]
    fn pin_modal_auto_unlocks_for_enter_and_edit_without_button() {
        let mut store = temp_local_store("pin_auto_unlock");
        let locked = store
            .create_profile(CreateProfileInput {
                name: "AutoPIN".to_string(),
                pin: Some("1357".to_string()),
                ..Default::default()
            })
            .expect("create locked profile");

        // 1. Wrong 4-digit PIN shows pending hint, then Enter triggers shake + error + clear.
        let mut state = ProfileUiState::default();
        state.open_pin_modal(&locked, None);
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);

        let mut wrong_input = headless_raw_input();
        wrong_input.events.push(egui::Event::Text("9999".to_string()));
        let mut action = ProfileAction::None;
        let _ = ctx.run(wrong_input, |ctx| {
            action = render_profile_modals(&mut store, &mut state, ctx);
        });
        assert_eq!(action, ProfileAction::None);
        let pm = state.pin_modal.as_ref().expect("pin modal stays open");
        assert!(pm.pending_mismatch_hint);
        assert_eq!(pm.digits, "9999");

        let mut enter_input = headless_raw_input();
        enter_input.events.push(egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        let _ = ctx.run(enter_input, |ctx| {
            action = render_profile_modals(&mut store, &mut state, ctx);
        });
        let pm = state.pin_modal.as_ref().expect("pin modal stays open after error");
        assert!(pm.digits.is_empty());
        assert_eq!(pm.error.as_deref(), Some("Incorrect PIN. Try again."));
        assert!(pm.shake_at.is_some());

        // 2. Typing the correct 4 digits auto-activates EnterProfile with zero button press.
        let mut good_input = headless_raw_input();
        good_input.events.push(egui::Event::Text("1357".to_string()));
        let _ = ctx.run(good_input, |ctx| {
            action = render_profile_modals(&mut store, &mut state, ctx);
        });
        assert_eq!(action, ProfileAction::Activated(locked.id));
        assert!(state.pin_modal.is_none());

        // 3. EditProfile purpose auto-opens Profile Studio Edit modal on correct 4 digits.
        state.request_edit_profile_from_settings(&locked);
        let mut edit_input = headless_raw_input();
        edit_input.events.push(egui::Event::Text("1357".to_string()));
        let _ = ctx.run(edit_input, |ctx| {
            action = render_profile_modals(&mut store, &mut state, ctx);
        });
        assert_eq!(action, ProfileAction::None);
        assert!(state.pin_modal.is_none());
        assert_eq!(
            state.editor_modal.as_ref().and_then(|e| e.editing_id),
            Some(locked.id)
        );
        assert!(state.return_to_settings_on_close);
    }
}