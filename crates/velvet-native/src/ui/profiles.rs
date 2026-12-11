//! M2 User Profiles UI — Full-screen "Who's watching?" picker, chosen-avatar handoff transition,
//! PIN verification modal, Add/Edit Profile modal, and trigger-anchored navbar profile popover.
//!
//! Strictly decoupled from `VelvetApp`: every public render entry point operates on
//! `(&mut LocalStore, &mut ProfileUiState)` and returns a `ProfileAction`.

use std::time::Instant;

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use velvet_core::profiles::{
    ACCENT_SWATCHES, AVATAR_PRESETS, CreateProfileInput, DEFAULT_AUDIO_LANG, DEFAULT_UI_LANG,
    MAX_PROFILES, MaturityLevel, PinUpdate, Profile, UpdateProfileInput,
};

use crate::icons::{Icon, paint_icon};
use crate::motion::{
    Spring, animate_exp_bool, ease_in_out_cubic, ease_out_quint, is_reduced_motion, progress,
    stagger_progress,
};
use crate::storage::LocalStore;
use crate::theme::{
    GUTTER_X, Palette, Radius, cinema_button, font_bold, font_regular, lerp_color, paint_badge,
    paint_elevation_shadow, paint_rounded_image, paint_vertical_gradient, pill_button,
    truncate_chars, with_alpha,
};

// =============================================================================
// 1. BUNDLED AVATARS & COLOR HELPER
// =============================================================================

const AVATAR_BYTES: [&[u8]; 5] = [
    include_bytes!("../../assets/avatars/avatar_0.png"),
    include_bytes!("../../assets/avatars/avatar_1.png"),
    include_bytes!("../../assets/avatars/avatar_2.png"),
    include_bytes!("../../assets/avatars/avatar_3.png"),
    include_bytes!("../../assets/avatars/avatar_4.png"),
];

const PICKER_CANVAS_BG: Color32 = Color32::from_rgb(8, 8, 11); // #08080B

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

/// Lazy GPU texture cache for the 5 bundled profile avatar PNGs.
#[derive(Default)]
pub struct AvatarTextures {
    textures: [Option<egui::TextureHandle>; 5],
}

impl AvatarTextures {
    /// Decodes the bundled PNG for `avatar_id` once on first request and returns its texture handle.
    pub fn get(&mut self, ctx: &egui::Context, avatar_id: u8) -> Option<&egui::TextureHandle> {
        let idx = (avatar_id as usize) % AVATAR_BYTES.len();
        if self.textures[idx].is_none()
            && let Ok(img) = image::load_from_memory(AVATAR_BYTES[idx])
        {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            let handle = ctx.load_texture(
                format!("velvet_profile_avatar_{idx}"),
                color_image,
                egui::TextureOptions::LINEAR,
            );
            self.textures[idx] = Some(handle);
        }
        self.textures[idx].as_ref()
    }
}

/// Parses `#RRGGBB` (with or without leading `#`) into `Color32`, falling back to `Palette::ACCENT`.
pub fn parse_hex_color(hex: &str) -> Color32 {
    let trimmed = hex.trim();
    let raw = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if raw.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&raw[0..2], 16),
            u8::from_str_radix(&raw[2..4], 16),
            u8::from_str_radix(&raw[4..6], 16),
        )
    {
        return Color32::from_rgb(r, g, b);
    }
    Palette::ACCENT
}

// =============================================================================
// 2. STATE & ACTIONS
// =============================================================================

#[derive(Debug, Clone)]
pub struct ProfileHandoff {
    pub profile_id: i64,
    pub avatar_id: u8,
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
    pub accent_hex: String,
    pub maturity_level: MaturityLevel,
    pub preferred_ui_lang: String,
    pub preferred_sub_lang: String,
    pub preferred_audio_lang: String,
    pub pin_input: String,
    pub clear_pin: bool,
    pub has_existing_pin: bool,
    pub error: Option<String>,
    pub opened_at: Instant,
}

pub struct ProfileUiState {
    pub avatars: AvatarTextures,
    pub picker_entered_at: Instant,
    pub manage_mode: bool,
    pub handoff: Option<ProfileHandoff>,
    pub pin_modal: Option<PinModalState>,
    pub editor_modal: Option<ProfileEditorState>,
    pub nav_menu_open: bool,
    pub nav_menu_spring: Spring,
    pub nav_trigger_rect: Option<Rect>,
}

impl Default for ProfileUiState {
    fn default() -> Self {
        Self {
            avatars: AvatarTextures::default(),
            picker_entered_at: Instant::now(),
            manage_mode: false,
            handoff: None,
            pin_modal: None,
            editor_modal: None,
            nav_menu_open: false,
            nav_menu_spring: Spring::new(0.0, 420.0, 41.0),
            nav_trigger_rect: None,
        }
    }
}

impl ProfileUiState {
    pub fn open_create_modal(&mut self) {
        self.pin_modal = None;
        self.nav_menu_open = false;
        self.editor_modal = Some(ProfileEditorState {
            editing_id: None,
            name: String::new(),
            avatar_id: 0,
            accent_hex: AVATAR_PRESETS[0].default_accent_hex.to_string(),
            maturity_level: MaturityLevel::Adults,
            preferred_ui_lang: DEFAULT_UI_LANG.to_string(),
            preferred_sub_lang: "Off".to_string(),
            preferred_audio_lang: DEFAULT_AUDIO_LANG.to_string(),
            pin_input: String::new(),
            clear_pin: false,
            has_existing_pin: false,
            error: None,
            opened_at: Instant::now(),
        });
    }

    pub fn open_edit_modal(&mut self, profile: &Profile) {
        self.pin_modal = None;
        self.nav_menu_open = false;
        self.editor_modal = Some(ProfileEditorState {
            editing_id: Some(profile.id),
            name: profile.name.clone(),
            avatar_id: profile.avatar_id,
            accent_hex: profile.accent_hex.clone(),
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
            error: None,
            opened_at: Instant::now(),
        });
    }

    pub fn open_pin_modal(&mut self, profile: &Profile, source_rect: Option<Rect>) {
        self.editor_modal = None;
        self.nav_menu_open = false;
        self.pin_modal = Some(PinModalState {
            profile_id: profile.id,
            profile_name: profile.name.clone(),
            avatar_id: profile.avatar_id,
            accent_hex: profile.accent_hex.clone(),
            digits: String::new(),
            error: None,
            opened_at: Instant::now(),
            source_rect,
        });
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
// 3. PROFILE PICKER ("Who's watching?")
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

    // OLED-dark #08080B full-bleed background + whisper-subtle top cinema vignette.
    let painter = ui.painter();
    painter.rect_filled(full_rect, 0.0, PICKER_CANVAS_BG);
    let vignette_rect = Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), 200.0));
    paint_vertical_gradient(
        painter,
        vignette_rect,
        Color32::from_rgba_unmultiplied(229, 9, 20, 14),
        Color32::from_rgba_unmultiplied(8, 8, 11, 0),
        12,
    );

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

    // Top VELVET crimson wordmark.
    let brand_pos = Pos2::new(full_rect.left() + GUTTER_X, full_rect.top() + 26.0);
    painter.text(
        brand_pos,
        egui::Align2::LEFT_TOP,
        "VELVET",
        font_bold(24.0),
        with_alpha(Palette::ACCENT, bg_alpha),
    );

    // Entrance timing for title & tiles (60ms stagger, 300ms each; <= 150ms fade under reduced motion).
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

    let tile_size = 136.0_f32;
    let tile_gap = 28.0_f32;
    let row_w = if tile_count > 0 {
        tile_count as f32 * tile_size + (tile_count.saturating_sub(1)) as f32 * tile_gap
    } else {
        tile_size
    };

    let center_y = full_rect.center().y - 12.0;
    let title_y = (center_y - 166.0).max(full_rect.top() + 92.0);
    let title_text = if state.manage_mode {
        "Manage Profiles"
    } else {
        "Who's watching?"
    };

    painter.text(
        Pos2::new(full_rect.center().x, title_y + title_dy),
        egui::Align2::CENTER_TOP,
        title_text,
        font_bold(36.0),
        with_alpha(Palette::INK, title_alpha),
    );

    if state.manage_mode {
        painter.text(
            Pos2::new(full_rect.center().x, title_y + 48.0 + title_dy),
            egui::Align2::CENTER_TOP,
            "Select a profile to edit its avatar, maturity rating, language, or PIN.",
            font_regular(14.0),
            with_alpha(Palette::INK_SECONDARY, title_alpha),
        );
    }

    // Horizontal centered row of profile tiles.
    let row_top = title_y + 88.0;
    let row_left = (full_rect.center().x - row_w * 0.5).max(full_rect.left() + 24.0);
    let modal_blocking = state.pin_modal.is_some() || state.editor_modal.is_some();

    for (idx, profile) in profiles.iter().enumerate() {
        let raw_p = if reduced {
            progress(picker_elapsed, 0.14)
        } else {
            stagger_progress(picker_elapsed, idx, 0.06, 0.30)
        };
        if raw_p < 1.0 {
            ctx.request_repaint();
        }
        let enter_e = ease_out_quint(raw_p);
        let tile_alpha = enter_e * bg_alpha;
        let enter_dy = if reduced { 0.0 } else { (1.0 - enter_e) * 18.0 };

        let x = row_left + idx as f32 * (tile_size + tile_gap);
        let base_avatar_rect = Rect::from_min_size(
            Pos2::new(x, row_top + enter_dy),
            Vec2::splat(tile_size),
        );
        let hit_rect = Rect::from_min_size(
            Pos2::new(x, row_top + enter_dy),
            Vec2::new(tile_size, tile_size + 58.0),
        );

        let tile_id = egui::Id::new(("velvet_profile_tile", profile.id));
        let resp = ui.interact(hit_rect, tile_id, egui::Sense::click());
        let interactive = !handoff_active && !modal_blocking;
        let hovered = interactive && resp.hovered();
        let pressed = interactive && resp.is_pointer_button_down_on();

        // Hover: 160ms ease-out scale 1.0 -> 1.035 + accent border glow (0ms scale under reduced motion).
        let hover_e = animate_exp_bool(&ctx, tile_id.with("hover"), hovered, 18.0, 14.0, dt);
        let press_e = animate_exp_bool(&ctx, tile_id.with("press"), pressed, 28.0, 22.0, dt);
        let scale = if reduced {
            1.0
        } else {
            (1.0 + 0.035 * hover_e) * (1.0 - 0.03 * press_e)
        };
        let draw_rect =
            Rect::from_center_size(base_avatar_rect.center(), base_avatar_rect.size() * scale);

        let accent = parse_hex_color(&profile.accent_hex);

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
            // Soft outer accent glow on hover.
            if hover_e > 0.01 {
                let glow_rect = draw_rect.expand(4.0);
                ui.painter().rect_filled(
                    glow_rect,
                    CornerRadius::same(Radius::MODAL + 3),
                    with_alpha(accent, 0.22 * hover_e * effective_alpha),
                );
            }

            paint_avatar_card(
                ui,
                &mut state.avatars,
                &ctx,
                draw_rect,
                profile.avatar_id,
                accent,
                Radius::MODAL,
                effective_alpha,
                hover_e,
            );

            // Manage mode subtle edit badge overlay.
            if state.manage_mode {
                ui.painter().rect_filled(
                    draw_rect,
                    CornerRadius::same(Radius::MODAL),
                    Color32::from_rgba_unmultiplied(8, 8, 11, (118.0 * effective_alpha) as u8),
                );
                let badge_c = draw_rect.center();
                let circle_r = 22.0;
                ui.painter().circle_filled(
                    badge_c,
                    circle_r,
                    Color32::from_rgba_unmultiplied(24, 24, 30, (220.0 * effective_alpha) as u8),
                );
                ui.painter().circle_stroke(
                    badge_c,
                    circle_r,
                    Stroke::new(1.5_f32, with_alpha(Palette::INK, 0.85 * effective_alpha)),
                );
                paint_pencil_icon(
                    ui.painter(),
                    Rect::from_center_size(badge_c, Vec2::splat(18.0)),
                    with_alpha(Palette::INK, effective_alpha),
                );
            }

            // Lock icon badge in top-right if PIN-protected.
            if profile.has_pin {
                let lock_center = Pos2::new(draw_rect.right() - 18.0, draw_rect.top() + 18.0);
                ui.painter().circle_filled(
                    lock_center,
                    12.0,
                    Color32::from_rgba_unmultiplied(10, 10, 14, (215.0 * effective_alpha) as u8),
                );
                ui.painter().circle_stroke(
                    lock_center,
                    12.0,
                    Stroke::new(1.0_f32, with_alpha(Palette::BORDER_HOVER, effective_alpha)),
                );
                paint_lock_icon(
                    ui.painter(),
                    Rect::from_center_size(lock_center, Vec2::splat(12.0)),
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
                Pos2::new(base_avatar_rect.center().x, base_avatar_rect.bottom() + 14.0),
                egui::Align2::CENTER_TOP,
                display_name,
                font_bold(15.0),
                name_color,
            );

            // Maturity badge (`Kids` / `Adults`).
            let mat_label = profile.maturity_level.as_str();
            let (mat_fg, mat_bg, mat_border) = maturity_badge_colors(profile.maturity_level);
            let mat_g = ui.painter().layout_no_wrap(
                mat_label.to_owned(),
                font_bold(11.0),
                with_alpha(mat_fg, effective_alpha),
            );
            let badge_w = mat_g.size().x + 16.0;
            let badge_pos = Pos2::new(
                base_avatar_rect.center().x - badge_w * 0.5,
                base_avatar_rect.bottom() + 38.0,
            );
            paint_badge(
                ui.painter(),
                badge_pos,
                mat_label,
                with_alpha(mat_fg, effective_alpha),
                with_alpha(mat_bg, effective_alpha),
                Some(with_alpha(mat_border, effective_alpha)),
            );
        }

        if hovered {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        if interactive && resp.clicked() {
            if state.manage_mode {
                state.open_edit_modal(profile);
            } else if profile.has_pin {
                state.open_pin_modal(profile, Some(draw_rect));
            } else {
                state.handoff = Some(ProfileHandoff {
                    profile_id: profile.id,
                    avatar_id: profile.avatar_id,
                    accent_hex: profile.accent_hex.clone(),
                    name: profile.name.clone(),
                    started_at: Instant::now(),
                    source_rect: draw_rect,
                });
                ctx.request_repaint();
            }
        }
    }

    // "+ Add Profile" tile when store.profiles.len() < MAX_PROFILES.
    if can_add {
        let idx = profiles.len();
        let raw_p = if reduced {
            progress(picker_elapsed, 0.14)
        } else {
            stagger_progress(picker_elapsed, idx, 0.06, 0.30)
        };
        if raw_p < 1.0 {
            ctx.request_repaint();
        }
        let enter_e = ease_out_quint(raw_p);
        let tile_alpha = enter_e * bg_alpha;
        let enter_dy = if reduced { 0.0 } else { (1.0 - enter_e) * 18.0 };

        let x = row_left + idx as f32 * (tile_size + tile_gap);
        let base_rect = Rect::from_min_size(Pos2::new(x, row_top + enter_dy), Vec2::splat(tile_size));
        let hit_rect = Rect::from_min_size(
            Pos2::new(x, row_top + enter_dy),
            Vec2::new(tile_size, tile_size + 58.0),
        );

        let add_id = egui::Id::new("velvet_add_profile_tile");
        let resp = ui.interact(hit_rect, add_id, egui::Sense::click());
        let interactive = !handoff_active && !modal_blocking;
        let hovered = interactive && resp.hovered();
        let pressed = interactive && resp.is_pointer_button_down_on();

        let hover_e = animate_exp_bool(&ctx, add_id.with("hover"), hovered, 18.0, 14.0, dt);
        let press_e = animate_exp_bool(&ctx, add_id.with("press"), pressed, 28.0, 22.0, dt);
        let scale = if reduced {
            1.0
        } else {
            (1.0 + 0.035 * hover_e) * (1.0 - 0.03 * press_e)
        };
        let draw_rect = Rect::from_center_size(base_rect.center(), base_rect.size() * scale);

        if tile_alpha > 0.005 {
            let fill = with_alpha(
                lerp_color(Palette::SURFACE, Palette::ELEVATED, hover_e),
                tile_alpha,
            );
            let border = with_alpha(
                lerp_color(Palette::BORDER_HOVER, Palette::INK_SECONDARY, hover_e),
                tile_alpha,
            );
            ui.painter()
                .rect_filled(draw_rect, CornerRadius::same(Radius::MODAL), fill);
            ui.painter().rect_stroke(
                draw_rect,
                CornerRadius::same(Radius::MODAL),
                Stroke::new(1.5_f32, border),
                egui::StrokeKind::Inside,
            );

            let plus_color = with_alpha(
                lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e),
                tile_alpha,
            );
            paint_icon(
                ui.painter(),
                Rect::from_center_size(draw_rect.center(), Vec2::splat(36.0)),
                Icon::Plus,
                plus_color,
            );

            ui.painter().text(
                Pos2::new(base_rect.center().x, base_rect.bottom() + 14.0),
                egui::Align2::CENTER_TOP,
                "Add Profile",
                font_bold(15.0),
                plus_color,
            );
        }

        if hovered {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        if interactive && resp.clicked() {
            state.open_create_modal();
        }
    }

    // Bottom controls: "Stay signed in" toggle checkbox + "Manage Profiles" / "Done" button.
    let controls_top = row_top + tile_size + 96.0;
    let controls_rect = Rect::from_min_size(
        Pos2::new(full_rect.left() + 24.0, controls_top),
        Vec2::new((full_rect.width() - 48.0).max(200.0), 84.0),
    );
    if bg_alpha > 0.01 {
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(controls_rect), |ui| {
            ui.set_opacity(title_alpha);
            ui.vertical_centered(|ui| {
                // Stay signed in checkbox toggle
                let mut stay = store.stay_signed_in;
                if custom_checkbox(
                    ui,
                    "picker_stay_signed_in",
                    "Stay signed in on this device",
                    &mut stay,
                    dt,
                ) && !handoff_active
                    && !modal_blocking
                {
                    store.set_stay_signed_in(stay);
                }

                ui.add_space(18.0);

                let manage_label = if state.manage_mode {
                    "Done"
                } else {
                    "Manage Profiles"
                };
                if cinema_button(
                    ui,
                    "picker_manage_profiles_btn",
                    None,
                    manage_label,
                    state.manage_mode,
                    Vec2::new(168.0, 40.0),
                )
                .clicked()
                    && !handoff_active
                    && !modal_blocking
                {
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

        if !reduced {
            let move_t = ease_in_out_cubic(raw_t);
            let target_rect = Rect::from_center_size(
                Pos2::new(full_rect.center().x, full_rect.center().y - 16.0),
                Vec2::splat(184.0),
            );
            let cur_rect = lerp_rect(handoff.source_rect, target_rect, move_t);

            // Fade out cleanly in the final 35% to crossfade into Home.
            let card_alpha = if raw_t < 0.65 {
                1.0
            } else {
                (1.0 - ease_out_quint((raw_t - 0.65) / 0.35)).clamp(0.0, 1.0)
            };

            let glow_rect = cur_rect.expand(8.0);
            ui.painter().rect_filled(
                glow_rect,
                CornerRadius::same(Radius::MODAL + 6),
                with_alpha(accent, 0.28 * card_alpha),
            );

            paint_avatar_card(
                ui,
                &mut state.avatars,
                &ctx,
                cur_rect,
                handoff.avatar_id,
                accent,
                Radius::MODAL + 2,
                card_alpha,
                1.0,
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
// 4. PROFILE MODALS (PIN ENTRY + ADD/EDIT PROFILE)
// =============================================================================

pub fn render_profile_modals(
    store: &mut LocalStore,
    state: &mut ProfileUiState,
    ctx: &egui::Context,
) -> ProfileAction {
    if state.pin_modal.is_some() {
        return render_pin_modal(store, state, ctx);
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

    // Keyboard capture: 0-9, Backspace, Enter, Escape.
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
        if i.key_pressed(egui::Key::Enter) && modal.digits.len() == 4 {
            submit_now = true;
        }
        for ev in &i.events {
            if let egui::Event::Text(txt) = ev {
                for ch in txt.chars() {
                    if ch.is_ascii_digit() && modal.digits.len() < 4 {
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
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(
                rect,
                0.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, (182.0 * e) as u8),
            );
            if resp.clicked() {
                cancel_now = true;
            }
        });

    let modal_size = Vec2::new(380.0_f32.min(screen.width() - 32.0), 336.0);
    let fixed_rect = Rect::from_center_size(screen.center(), modal_size);
    let scale = if reduced { 1.0 } else { 0.95 + 0.05 * e };
    let visual_rect = Rect::from_center_size(screen.center(), modal_size * scale);
    let accent = parse_hex_color(&modal.accent_hex);

    egui::Area::new(egui::Id::new("velvet_pin_modal_card"))
        .fixed_pos(fixed_rect.min)
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            paint_glass_modal_chrome(ui.painter(), visual_rect, e);

            let inner_rect = fixed_rect.shrink(26.0);
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                ui.set_opacity(e);
                ui.set_min_size(inner_rect.size());
                ui.set_max_size(inner_rect.size());

                // Top close button aligned right.
                ui.horizontal(|ui| {
                    let (av_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(46.0), egui::Sense::hover());
                    paint_avatar_card(
                        ui,
                        &mut state.avatars,
                        ctx,
                        av_rect,
                        modal.avatar_id,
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
                            egui::RichText::new("Enter your 4-digit PIN")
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

                // 4 visual PIN dot slots centered.
                let slot_w = 54.0_f32;
                let slot_h = 60.0_f32;
                let slot_gap = 14.0_f32;
                let slots_total_w = slot_w * 4.0 + slot_gap * 3.0;
                let (slots_area, _) = ui.allocate_exact_size(
                    Vec2::new(inner_rect.width(), slot_h),
                    egui::Sense::hover(),
                );
                let start_x = slots_area.center().x - slots_total_w * 0.5;
                let active_idx = modal.digits.len().min(3);

                for idx in 0..4 {
                    let slot_rect = Rect::from_min_size(
                        Pos2::new(start_x + idx as f32 * (slot_w + slot_gap), slots_area.top()),
                        Vec2::new(slot_w, slot_h),
                    );
                    let filled = idx < modal.digits.len();
                    let is_current = idx == active_idx && modal.digits.len() < 4;
                    let border_color = if modal.error.is_some() {
                        Palette::ACCENT
                    } else if is_current || filled {
                        accent
                    } else {
                        Palette::BORDER_HOVER
                    };
                    let stroke_w = if is_current { 2.0_f32 } else { 1.2_f32 };

                    ui.painter().rect_filled(
                        slot_rect,
                        CornerRadius::same(Radius::CARD),
                        Palette::ELEVATED,
                    );
                    ui.painter().rect_stroke(
                        slot_rect,
                        CornerRadius::same(Radius::CARD),
                        Stroke::new(stroke_w, border_color),
                        egui::StrokeKind::Inside,
                    );

                    if filled {
                        ui.painter()
                            .circle_filled(slot_rect.center(), 7.0, Palette::INK);
                    }
                }

                ui.add_space(16.0);

                // Error line or subtle keyboard hint.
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

                // Action buttons.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if cinema_button(
                        ui,
                        "pin_modal_submit_btn",
                        None,
                        "Unlock",
                        true,
                        Vec2::new(112.0, 38.0),
                    )
                    .clicked()
                    {
                        submit_now = true;
                    }
                    ui.add_space(8.0);
                    if cinema_button(
                        ui,
                        "pin_modal_cancel_btn",
                        None,
                        "Cancel",
                        false,
                        Vec2::new(96.0, 38.0),
                    )
                    .clicked()
                    {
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
        if modal.digits.len() != 4 {
            modal.error = Some("Enter all 4 digits".to_string());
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

    let screen = ctx.screen_rect();

    // Backdrop scrim.
    egui::Area::new(egui::Id::new("velvet_editor_modal_scrim"))
        .fixed_pos(screen.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(
                rect,
                0.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, (182.0 * e) as u8),
            );
            if resp.clicked() {
                close_now = true;
            }
        });

    let modal_w = 460.0_f32.min(screen.width() - 32.0).max(340.0);
    let modal_h = 620.0_f32.min(screen.height() - 48.0).max(400.0);
    let modal_size = Vec2::new(modal_w, modal_h);
    let fixed_rect = Rect::from_center_size(screen.center(), modal_size);
    let scale = if reduced { 1.0 } else { 0.95 + 0.05 * e };
    let visual_rect = Rect::from_center_size(screen.center(), modal_size * scale);

    let is_edit = editor.editing_id.is_some();
    let can_delete = is_edit && store.profiles.len() > 1;
    let selected_accent = parse_hex_color(&editor.accent_hex);

    egui::Area::new(egui::Id::new("velvet_editor_modal_card"))
        .fixed_pos(fixed_rect.min)
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            paint_glass_modal_chrome(ui.painter(), visual_rect, e);

            let inner_rect = fixed_rect.shrink(26.0);
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                ui.set_opacity(e);
                ui.set_min_size(inner_rect.size());
                ui.set_max_size(inner_rect.size());

                // Header.
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(if is_edit {
                            "Edit Profile"
                        } else {
                            "Add Profile"
                        })
                        .font(font_bold(22.0))
                        .color(Palette::INK),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if close_icon_button(ui, "editor_modal_close_btn", dt).clicked() {
                            close_now = true;
                        }
                    });
                });

                ui.add_space(14.0);

                // Scrollable body leaving room for footer.
                let scroll_h = (inner_rect.height() - 104.0).max(200.0);
                egui::ScrollArea::vertical()
                    .id_salt("velvet_profile_editor_scroll")
                    .max_height(scroll_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // Name input.
                        field_label(ui, "PROFILE NAME");
                        ui.add_space(6.0);
                        let name_edit = egui::TextEdit::singleline(&mut editor.name)
                            .hint_text("Enter profile name")
                            .char_limit(24)
                            .desired_width(ui.available_width() - 4.0)
                            .font(font_regular(14.5))
                            .margin(egui::Margin::symmetric(12, 9));
                        ui.add(name_edit);

                        ui.add_space(16.0);

                        // 5 clickable avatar thumbnails with accent ring.
                        field_label(ui, "AVATAR");
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            for preset in AVATAR_PRESETS {
                                let selected = editor.avatar_id == preset.id;
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::splat(60.0),
                                    egui::Sense::click(),
                                );
                                let av_id = egui::Id::new(("editor_avatar", preset.id));
                                let hover_e = animate_exp_bool(
                                    ctx,
                                    av_id,
                                    resp.hovered(),
                                    18.0,
                                    14.0,
                                    dt,
                                );
                                let ring_strength = if selected { 1.0 } else { hover_e * 0.55 };
                                paint_avatar_card(
                                    ui,
                                    &mut state.avatars,
                                    ctx,
                                    rect,
                                    preset.id,
                                    selected_accent,
                                    Radius::CARD,
                                    e,
                                    ring_strength,
                                );
                                if selected {
                                    ui.painter().rect_stroke(
                                        rect.expand(2.0),
                                        CornerRadius::same(Radius::CARD + 2),
                                        Stroke::new(2.2_f32, selected_accent),
                                        egui::StrokeKind::Outside,
                                    );
                                }
                                if resp.hovered() {
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    editor.avatar_id = preset.id;
                                }
                            }
                        });

                        ui.add_space(16.0);

                        // 6 accent color swatches.
                        field_label(ui, "ACCENT COLOR");
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            for swatch in ACCENT_SWATCHES {
                                let sw_color = parse_hex_color(swatch);
                                let selected = editor.accent_hex.eq_ignore_ascii_case(swatch);
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::splat(30.0),
                                    egui::Sense::click(),
                                );
                                let c = rect.center();
                                if selected {
                                    ui.painter().circle_stroke(
                                        c,
                                        15.0,
                                        Stroke::new(2.0_f32, Palette::INK),
                                    );
                                }
                                ui.painter().circle_filled(c, 11.5, sw_color);
                                if selected {
                                    paint_icon(
                                        ui.painter(),
                                        Rect::from_center_size(c, Vec2::splat(11.0)),
                                        Icon::Check,
                                        Color32::WHITE,
                                    );
                                }
                                if resp.hovered() {
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    editor.accent_hex = swatch.to_string();
                                }
                            }
                        });

                        ui.add_space(18.0);

                        // Maturity Level segmented pills.
                        field_label(ui, "MATURITY RATING");
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            for level in MaturityLevel::ALL_VARIANTS {
                                let active = editor.maturity_level == level;
                                if pill_button(
                                    ui,
                                    &format!("ed_mat_{:?}", level),
                                    None,
                                    level.as_str(),
                                    active,
                                    true,
                                )
                                .clicked()
                                {
                                    editor.maturity_level = level;
                                }
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(editor.maturity_level.label())
                                .font(font_regular(12.0))
                                .color(Palette::INK_MUTED),
                        );

                        ui.add_space(16.0);

                        // Preferred UI Language.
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

                        ui.add_space(16.0);

                        // Preferred Subtitle Language.
                        field_label(ui, "SUBTITLE LANGUAGE");
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            for (code, label) in SUB_LANG_OPTIONS {
                                let active = editor.preferred_sub_lang.eq_ignore_ascii_case(code);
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

                        ui.add_space(16.0);

                        // Preferred Audio Language.
                        field_label(ui, "AUDIO LANGUAGE");
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            for lang in AUDIO_LANG_OPTIONS {
                                let active = editor.preferred_audio_lang.eq_ignore_ascii_case(lang);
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

                        ui.add_space(16.0);

                        // Optional 4-digit PIN + Clear PIN toggle.
                        field_label(ui, "PROFILE PIN (OPTIONAL)");
                        ui.add_space(6.0);
                        ui.add_enabled_ui(!editor.clear_pin, |ui| {
                            let hint = if editor.has_existing_pin {
                                "Leave blank to keep current PIN"
                            } else {
                                "4-digit PIN (optional)"
                            };
                            let pin_edit = egui::TextEdit::singleline(&mut editor.pin_input)
                                .password(true)
                                .hint_text(hint)
                                .char_limit(4)
                                .desired_width(ui.available_width() - 4.0)
                                .font(font_regular(14.0))
                                .margin(egui::Margin::symmetric(12, 8));
                            ui.add(pin_edit);
                        });
                        // Keep only ASCII digits in pin_input.
                        editor.pin_input.retain(|c| c.is_ascii_digit());
                        if editor.pin_input.len() > 4 {
                            editor.pin_input.truncate(4);
                        }

                        if editor.has_existing_pin {
                            ui.add_space(8.0);
                            if custom_checkbox(
                                ui,
                                "editor_clear_pin_cb",
                                "Remove existing PIN",
                                &mut editor.clear_pin,
                                dt,
                            ) && editor.clear_pin
                            {
                                editor.pin_input.clear();
                            }
                        }

                        if let Some(err) = &editor.error {
                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new(err)
                                    .font(font_bold(12.5))
                                    .color(Palette::ACCENT),
                            );
                        }

                        ui.add_space(8.0);
                    });

                ui.add_space(14.0);

                // Footer buttons: Delete (left, when editing & > 1 profile) | Cancel & Save (right).
                ui.horizontal(|ui| {
                    if can_delete
                        && danger_button(ui, "editor_delete_profile_btn", "Delete Profile", dt)
                            .clicked()
                    {
                        delete_now = true;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let save_label = if is_edit { "Save" } else { "Create" };
                        if cinema_button(
                            ui,
                            "editor_save_btn",
                            None,
                            save_label,
                            true,
                            Vec2::new(104.0, 38.0),
                        )
                        .clicked()
                        {
                            save_now = true;
                        }
                        ui.add_space(8.0);
                        if cinema_button(
                            ui,
                            "editor_cancel_btn",
                            None,
                            "Cancel",
                            false,
                            Vec2::new(92.0, 38.0),
                        )
                        .clicked()
                        {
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

    if delete_now
        && let Some(id) = editor.editing_id
    {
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
            editor.error = Some("Profile name cannot be empty.".to_string());
        } else if !editor.clear_pin
            && !editor.pin_input.is_empty()
            && editor.pin_input.len() != 4
        {
            editor.error = Some("PIN must be exactly 4 digits.".to_string());
        } else {
            let sub_lang = if editor.preferred_sub_lang.eq_ignore_ascii_case("Off")
                || editor.preferred_sub_lang.trim().is_empty()
            {
                None
            } else {
                Some(editor.preferred_sub_lang.clone())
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
                Ok(_) => {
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
    ProfileAction::None
}

// =============================================================================
// 5. NAVBAR PROFILE PILL + TRIGGER-ANCHORED GLASS POPOVER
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
    let accent = active_profile
        .as_ref()
        .map(|p| parse_hex_color(&p.accent_hex))
        .unwrap_or(Palette::ACCENT);

    // Compact 34px-tall avatar + name glass pill button in the navbar.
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
    let hover_e = animate_exp_bool(ctx, pill_id.with("h"), hovered || state.nav_menu_open, 18.0, 14.0, dt);
    let press_e = animate_exp_bool(ctx, pill_id.with("p"), pressed, 28.0, 22.0, dt);
    let pill_scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_pill = Rect::from_center_size(pill_rect.center(), pill_rect.size() * pill_scale);

    let bg = lerp_color(
        Color32::from_rgba_unmultiplied(24, 24, 30, 210),
        Color32::from_rgba_unmultiplied(40, 40, 48, 236),
        hover_e,
    );
    let border = lerp_color(Palette::BORDER_HOVER, accent, hover_e * 0.7);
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
        accent,
        12,
        1.0,
        if state.nav_menu_open { 0.8 } else { hover_e * 0.5 },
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
    let pop_h = 84.0 + others_h + 168.0;

    let anchor_right = trigger.right().min(screen.right() - 12.0);
    let pop_left = (anchor_right - pop_w).max(screen.left() + 12.0);
    let pop_top = (trigger.bottom() + 8.0).min(screen.bottom() - pop_h - 12.0);
    let fixed_pop = Rect::from_min_size(Pos2::new(pop_left, pop_top), Vec2::new(pop_w, pop_h));

    // Scale from top-right trigger anchor (0.95 -> 1.0), zero scale under reduced motion.
    let pop_scale = if reduced { 1.0 } else { 0.95 + 0.05 * pop_e };
    let anchor = Pos2::new(fixed_pop.right(), fixed_pop.top());
    let visual_pop = Rect::from_min_max(
        Pos2::new(
            anchor.x - fixed_pop.width() * pop_scale,
            anchor.y,
        ),
        Pos2::new(
            anchor.x,
            anchor.y + fixed_pop.height() * pop_scale,
        ),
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
        .show(ctx, |ui| {
            let p = ui.painter();
            paint_elevation_shadow(p, visual_pop, Radius::POPOVER, pop_e);
            p.rect_filled(
                visual_pop,
                CornerRadius::same(Radius::POPOVER),
                with_alpha(Palette::GLASS_BG, pop_e),
            );
            p.rect_stroke(
                visual_pop,
                CornerRadius::same(Radius::POPOVER),
                Stroke::new(1.0_f32, with_alpha(Palette::BORDER_HOVER, pop_e)),
                egui::StrokeKind::Inside,
            );

            let inner = fixed_pop.shrink(14.0);
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.set_opacity(pop_e);
                ui.set_min_size(inner.size());
                ui.set_max_size(inner.size());

                // Active profile header.
                if let Some(active) = &active_profile {
                    ui.horizontal(|ui| {
                        let (av_r, _) =
                            ui.allocate_exact_size(Vec2::splat(38.0), egui::Sense::hover());
                        paint_avatar_card(
                            ui,
                            &mut state.avatars,
                            ctx,
                            av_r,
                            active.avatar_id,
                            accent,
                            Radius::CONTROL,
                            pop_e,
                            0.8,
                        );
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(truncate_chars(&active.name, 18))
                                    .font(font_bold(14.5))
                                    .color(Palette::INK),
                            );
                            ui.horizontal(|ui| {
                                let (fg, bg, border) = maturity_badge_colors(active.maturity_level);
                                let badge_pos = ui.cursor().min;
                                let w = paint_badge(
                                    ui.painter(),
                                    badge_pos,
                                    active.maturity_level.as_str(),
                                    with_alpha(fg, pop_e),
                                    with_alpha(bg, pop_e),
                                    Some(with_alpha(border, pop_e)),
                                );
                                ui.allocate_exact_size(Vec2::new(w, 18.0), egui::Sense::hover());
                                if active.has_pin {
                                    ui.add_space(4.0);
                                    let (lr, _) = ui.allocate_exact_size(
                                        Vec2::splat(14.0),
                                        egui::Sense::hover(),
                                    );
                                    paint_lock_icon(
                                        ui.painter(),
                                        lr,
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
                                with_alpha(Palette::ELEVATED_HOVER, rh * pop_e),
                            );
                        }
                        let other_accent = parse_hex_color(&other.accent_hex);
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
                            paint_lock_icon(
                                ui.painter(),
                                lr,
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

                // "Stay signed in" toggle.
                let mut stay = store.stay_signed_in;
                if custom_checkbox(ui, "nav_menu_stay_signed_in", "Stay signed in", &mut stay, dt)
                    && state.nav_menu_open
                {
                    store.set_stay_signed_in(stay);
                }

                ui.add_space(8.0);

                // "Manage Profiles" row.
                if popover_action_row(
                    ui,
                    "nav_menu_manage",
                    None,
                    "Manage Profiles",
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

                // "Settings" row.
                if popover_action_row(
                    ui,
                    "nav_menu_settings",
                    Some(Icon::Settings),
                    "Settings",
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

                // "Switch profile / Sign out" row.
                if popover_action_row(
                    ui,
                    "nav_menu_sign_out",
                    None,
                    "Switch profile / Sign out",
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
// 6. SHARED PAINT & WIDGET HELPERS
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn paint_avatar_card(
    ui: &egui::Ui,
    avatars: &mut AvatarTextures,
    ctx: &egui::Context,
    rect: Rect,
    avatar_id: u8,
    accent: Color32,
    radius: u8,
    alpha: f32,
    border_highlight: f32,
) {
    let cr = CornerRadius::same(radius);
    ui.painter()
        .rect_filled(rect, cr, with_alpha(Palette::ELEVATED, alpha));

    if let Some(tex) = avatars.get(ctx, avatar_id) {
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
        ui.painter()
            .rect_filled(rect, cr, with_alpha(accent, 0.35 * alpha));
    }

    let border_col = lerp_color(Palette::BORDER_HOVER, accent, border_highlight.clamp(0.0, 1.0));
    let stroke_w = 1.2 + 1.2 * border_highlight.clamp(0.0, 1.0);
    ui.painter().rect_stroke(
        rect,
        cr,
        Stroke::new(stroke_w, with_alpha(border_col, alpha)),
        egui::StrokeKind::Inside,
    );
}

fn paint_glass_modal_chrome(painter: &egui::Painter, rect: Rect, alpha: f32) {
    paint_elevation_shadow(painter, rect, Radius::MODAL, alpha);
    painter.rect_filled(
        rect,
        CornerRadius::same(Radius::MODAL),
        with_alpha(Palette::SURFACE, alpha),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(Radius::MODAL),
        Stroke::new(1.0_f32, with_alpha(Palette::BORDER_HOVER, alpha)),
        egui::StrokeKind::Inside,
    );
    let spec_pad = Radius::MODAL as f32;
    painter.line_segment(
        [
            Pos2::new(rect.left() + spec_pad, rect.top() + 0.5),
            Pos2::new(rect.right() - spec_pad, rect.top() + 0.5),
        ],
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(255, 255, 255, (30.0 * alpha) as u8),
        ),
    );
}

fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(font_bold(11.0))
            .color(Palette::INK_MUTED),
    );
}

fn paint_divider(ui: &mut egui::Ui, alpha: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), rect.center().y),
            Pos2::new(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0_f32, with_alpha(Palette::BORDER_HOVER, 0.55 * alpha)),
    );
}

fn maturity_badge_colors(level: MaturityLevel) -> (Color32, Color32, Color32) {
    match level {
        MaturityLevel::Kids => (
            Palette::EMERALD,
            Color32::from_rgba_unmultiplied(34, 197, 94, 28),
            Color32::from_rgba_unmultiplied(34, 197, 94, 96),
        ),
        MaturityLevel::Adults => (
            Palette::INK_SECONDARY,
            Color32::from_rgba_unmultiplied(168, 168, 179, 24),
            Color32::from_rgba_unmultiplied(168, 168, 179, 72),
        ),
    }
}

fn custom_checkbox(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    value: &mut bool,
    dt: f32,
) -> bool {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(id_salt);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_regular(13.5), Palette::INK_SECONDARY);
    let size = Vec2::new(20.0 + 10.0 + galley.size().x + 4.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());

    let hover_e = animate_exp_bool(&ctx, id.with("h"), resp.hovered(), 18.0, 14.0, dt);
    let check_e = animate_exp_bool(&ctx, id.with("c"), *value, 22.0, 18.0, dt);

    let box_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 10.0, rect.center().y),
        Vec2::splat(18.0),
    );
    let bg = lerp_color(
        lerp_color(Palette::ELEVATED, Palette::ELEVATED_HOVER, hover_e),
        Palette::ACCENT,
        check_e,
    );
    let border = lerp_color(Palette::BORDER_HOVER, Palette::ACCENT, check_e);
    ui.painter()
        .rect_filled(box_rect, CornerRadius::same(5), bg);
    ui.painter().rect_stroke(
        box_rect,
        CornerRadius::same(5),
        Stroke::new(1.2_f32, border),
        egui::StrokeKind::Inside,
    );

    if check_e > 0.1 {
        paint_icon(
            ui.painter(),
            box_rect.shrink(3.5),
            Icon::Check,
            with_alpha(Color32::WHITE, check_e),
        );
    }

    let text_color = lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e.max(check_e * 0.6));
    ui.painter().galley(
        Pos2::new(box_rect.right() + 10.0, rect.center().y - galley.size().y * 0.5),
        galley,
        text_color,
    );

    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        *value = !*value;
        true
    } else {
        false
    }
}

fn close_icon_button(ui: &mut egui::Ui, id_salt: &str, dt: f32) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(id_salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::click());
    let hover_e = animate_exp_bool(&ctx, id.with("h"), resp.hovered(), 20.0, 14.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("p"), resp.is_pointer_button_down_on(), 28.0, 22.0, dt);
    let scale = if is_reduced_motion(&ctx) { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_r = Rect::from_center_size(rect.center(), rect.size() * scale);

    ui.painter().circle_filled(
        draw_r.center(),
        draw_r.width() * 0.5,
        lerp_color(Palette::ELEVATED, Palette::ELEVATED_HOVER, hover_e),
    );
    paint_icon(
        ui.painter(),
        Rect::from_center_size(draw_r.center(), Vec2::splat(13.0)),
        Icon::Close,
        lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e),
    );
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn danger_button(ui: &mut egui::Ui, id_salt: &str, label: &str, dt: f32) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(id_salt);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(13.0), Palette::ACCENT);
    let size = Vec2::new(galley.size().x + 28.0, 38.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover_e = animate_exp_bool(&ctx, id.with("h"), resp.hovered(), 18.0, 14.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("p"), resp.is_pointer_button_down_on(), 28.0, 22.0, dt);
    let scale = if is_reduced_motion(&ctx) { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let bg = lerp_color(
        Color32::from_rgba_unmultiplied(229, 9, 20, 24),
        Color32::from_rgba_unmultiplied(229, 9, 20, 56),
        hover_e,
    );
    ui.painter()
        .rect_filled(draw_rect, CornerRadius::same(Radius::CONTROL), bg);
    ui.painter().rect_stroke(
        draw_rect,
        CornerRadius::same(Radius::CONTROL),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(229, 9, 20, 110)),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(
        Pos2::new(
            draw_rect.center().x - galley.size().x * 0.5,
            draw_rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        Palette::ACCENT,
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
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 34.0),
        egui::Sense::click(),
    );
    let hover_e = animate_exp_bool(&ctx, id.with("h"), resp.hovered(), 20.0, 14.0, dt);
    if hover_e > 0.01 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(Radius::CONTROL),
            with_alpha(Palette::ELEVATED_HOVER, hover_e * alpha),
        );
    }
    let fg = with_alpha(lerp_color(base_color, Palette::INK, hover_e), alpha);
    let text_x = if let Some(ic) = icon {
        let ic_rect = Rect::from_center_size(
            Pos2::new(rect.left() + 18.0, rect.center().y),
            Vec2::splat(15.0),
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

/// Crisp geometric padlock vector icon for PIN-protected profile badges.
fn paint_lock_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let sw = (s * 0.13).clamp(1.2, 2.0);
    let body = Rect::from_min_max(
        Pos2::new(c.x - s * 0.34, c.y - s * 0.04),
        Pos2::new(c.x + s * 0.34, c.y + s * 0.42),
    );
    painter.rect_filled(body, CornerRadius::same(2), color);

    // Shackle U-arch above body.
    let r = s * 0.20;
    let arch_c = Pos2::new(c.x, c.y - s * 0.16);
    let steps = 10;
    let mut pts = Vec::with_capacity(steps + 3);
    pts.push(Pos2::new(arch_c.x - r, body.top() + 0.5));
    for i in 0..=steps {
        let angle = std::f32::consts::PI + (i as f32 / steps as f32) * std::f32::consts::PI;
        pts.push(Pos2::new(
            arch_c.x + r * angle.cos(),
            arch_c.y + r * angle.sin(),
        ));
    }
    pts.push(Pos2::new(arch_c.x + r, body.top() + 0.5));
    painter.add(egui::Shape::line(pts, Stroke::new(sw, color)));
}

/// Crisp geometric edit pencil vector icon for Manage Profiles overlay.
fn paint_pencil_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let d = rect.width().min(rect.height()) * 0.34;
    let stroke = Stroke::new(1.8_f32, color);
    painter.line_segment([Pos2::new(c.x - d, c.y + d), Pos2::new(c.x + d, c.y - d)], stroke);
    painter.line_segment(
        [
            Pos2::new(c.x + d * 0.35, c.y - d * 0.85),
            Pos2::new(c.x + d * 0.85, c.y - d * 0.35),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(c.x - d, c.y + d),
            Pos2::new(c.x - d * 0.45, c.y + d * 0.88),
        ],
        Stroke::new(1.5_f32, color),
    );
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
