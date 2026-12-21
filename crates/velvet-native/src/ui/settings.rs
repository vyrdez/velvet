use std::collections::{BTreeSet, HashMap};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Stroke, TextFormat, Vec2};
use velvet_core::cache::CacheBreakdown;
use velvet_core::models::{DebridProvider, HttpBackendConfig};
use velvet_core::normalize_addon_base_url;
use velvet_core::store::{ALLOWED_SEEK_STEPS, sanitize_seek_step_secs};

use crate::app::{HttpBackendStatus, VelvetApp};
use crate::i18n::{AppLanguage, tr};
use crate::icons::{Icon, paint_icon};
use crate::motion::{animate_exp_bool, ease_out_quint, is_reduced_motion};
use crate::storage::{
    HarborSettings, PreferredQuality, ReduceMotionMode, UserSettings, UserSettingsPathExt,
    default_cache_root,
};
use crate::theme::{
    ACCENT_SWATCHES, HARBOR_GROUP_LABEL, HARBOR_HAIRLINE, HARBOR_ROW_DIVIDER,
    HARBOR_SURFACE, HARBOR_SURFACE_HOVER, HARBOR_WHITE_PILL, HARBOR_WHITE_PILL_TEXT, Palette,
    Radius, accent_color_or_default, font_bold, font_regular, glass_dropdown_frame,
    glass_dropdown_open_t, glass_dropdown_snap_closed, harbor_dropdown, harbor_footer_ghost_button, harbor_ghost_pill_button,
    harbor_toggle_switch_accent, harbor_white_pill_button, lerp_color, page_entry_progress,
    paint_focus_ring, paint_glass_dropdown_row, paint_glass_dropdown_trigger, parse_hex_color,
    transparent_back_button, with_alpha,
};

const SIDEBAR_BG: Color32 = Color32::from_rgb(0x10, 0x10, 0x14);
const INPUT_BG: Color32 = Color32::from_rgb(0x11, 0x11, 0x15);
const SUBTLE_BORDER_HOVER: Color32 = Color32::from_rgb(0x36, 0x36, 0x42);
const NAV_SELECTED_BG: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x25);
const BADGE_BG: Color32 = Color32::from_rgb(0x23, 0x23, 0x2b);
const SAVED_TOAST_DURATION: Duration = Duration::from_millis(1800);
const DROPDOWN_WIDTH: f32 = 210.0;
const SCROLLBAR_RIGHT_PAD: f32 = 14.0;

const SUBTITLE_LANG_OPTIONS: [(Option<&str>, &str); 7] = [
    (None, "settings.common.off"),
    (Some("en"), "settings.lang.en"),
    (Some("id"), "settings.lang.id"),
    (Some("es"), "settings.lang.es"),
    (Some("fr"), "settings.lang.fr"),
    (Some("ja"), "settings.lang.ja"),
    (Some("ko"), "settings.lang.ko"),
];

const SUBTITLE_COLOR_SWATCHES: [(&str, &str); 5] = [
    ("settings.sub_style.color_white", "#FFFFFF"),
    ("settings.sub_style.color_yellow", "#FACC15"),
    ("settings.sub_style.color_cyan", "#38BDF8"),
    ("settings.sub_style.color_mint", "#4ADE80"),
    ("settings.sub_style.color_rose", "#FB7185"),
];

const SUBTITLE_FONT_STYLE_OPTIONS: [(&str, &str); 5] = [
    ("sans", "settings.sub_style.font_sans"),
    ("serif", "settings.sub_style.font_serif"),
    ("mono", "settings.sub_style.font_mono"),
    ("rounded", "settings.sub_style.font_rounded"),
    ("bold_sans", "settings.sub_style.font_bold_sans"),
];

const SUBTITLE_ALIGNMENT_OPTIONS: [(&str, &str); 3] = [
    ("left", "settings.sub_style.align_left"),
    ("center", "settings.sub_style.align_center"),
    ("right", "settings.sub_style.align_right"),
];

const SUBTITLE_EDGE_STYLE_OPTIONS: [(&str, &str); 5] = [
    ("none", "settings.sub_style.edge_none"),
    ("outline", "settings.sub_style.edge_outline"),
    ("drop_shadow", "settings.sub_style.edge_drop_shadow"),
    ("raised", "settings.sub_style.edge_raised"),
    ("depressed", "settings.sub_style.edge_depressed"),
];

const SHORTCUT_DEFINITIONS: [(&str, &str, &str); 8] = [
    ("play_pause", "settings.shortcut.play_pause", "Space"),
    ("seek_back", "settings.shortcut.seek_back", "Left"),
    ("seek_forward", "settings.shortcut.seek_forward", "Right"),
    ("fullscreen", "settings.shortcut.fullscreen", "F"),
    ("subtitles", "settings.shortcut.subtitles", "C"),
    ("mute", "settings.shortcut.mute", "M"),
    ("command_palette", "settings.shortcut.command_palette", "Ctrl+K"),
    ("shortcuts_help", "settings.shortcut.shortcuts_help", "?"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum SettingsSection {
    AccountSetup,
    #[default]
    Playback,
    Languages,
    SourcesLibrary,
    Appearance,
    ControlsDevices,
    System,
    UpdatesBackup,
}

impl SettingsSection {
    pub const ALL: [SettingsSection; 8] = [
        Self::AccountSetup,
        Self::Playback,
        Self::Languages,
        Self::SourcesLibrary,
        Self::Appearance,
        Self::ControlsDevices,
        Self::System,
        Self::UpdatesBackup,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::AccountSetup => "Account & setup",
            Self::Playback => "Playback",
            Self::Languages => "Languages",
            Self::SourcesLibrary => "Sources & library",
            Self::Appearance => "Appearance",
            Self::ControlsDevices => "Controls & devices",
            Self::System => "System",
            Self::UpdatesBackup => "Updates & backup",
        }
    }

    pub fn i18n_key(self) -> &'static str {
        match self {
            Self::AccountSetup => "settings.cat.account",
            Self::Playback => "settings.cat.playback",
            Self::Languages => "settings.cat.languages",
            Self::SourcesLibrary => "settings.cat.sources",
            Self::Appearance => "settings.cat.appearance",
            Self::ControlsDevices => "settings.cat.controls",
            Self::System => "settings.cat.system",
            Self::UpdatesBackup => "settings.cat.updates",
        }
    }

    pub fn localized_label(self, lang: &str) -> &'static str {
        tr(lang, self.i18n_key())
    }

    pub fn localized_description(self, lang: &str) -> &'static str {
        match self {
            Self::AccountSetup => tr(lang, "settings.desc.account"),
            Self::Playback => tr(lang, "settings.desc.playback"),
            Self::Languages => tr(lang, "settings.desc.languages"),
            Self::SourcesLibrary => tr(lang, "settings.desc.sources"),
            Self::Appearance => tr(lang, "settings.desc.appearance"),
            Self::ControlsDevices => tr(lang, "settings.desc.controls"),
            Self::System => tr(lang, "settings.desc.system"),
            Self::UpdatesBackup => tr(lang, "settings.desc.updates"),
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::AccountSetup => Icon::User,
            Self::Playback => Icon::Play,
            Self::Languages => Icon::Captions,
            Self::SourcesLibrary => Icon::Speed,
            Self::Appearance => Icon::Sliders,
            Self::ControlsDevices => Icon::Shortcuts,
            Self::System => Icon::Settings,
            Self::UpdatesBackup => Icon::Refresh,
        }
    }

    fn sub_items(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::AccountSetup => &[
                ("profile", "Active profile"),
                ("parental", "Parental & PIN"),
                ("onboarding", "Taste onboarding"),
            ],
            Self::Playback => &[
                ("play_behavior", "When you press Play"),
                ("intros", "Intros & Up Next"),
                ("trailers", "Trailers"),
                ("shaders", "Shaders & mpv.conf"),
                ("picture", "Picture adjustments"),
                ("audio", "Audio"),
                ("osd", "On-screen controls"),
            ],
            Self::Languages => &[
                ("app_lang", "App & track languages"),
                ("sub_priority", "Subtitle priority & sync"),
                ("sub_style", "Subtitle style preview"),
            ],
            Self::SourcesLibrary => &[
                ("debrid", "Debrid providers"),
                ("http_backends", "HTTP/CDN Backends"),
                ("filters", "Stream filters"),
                ("p2p", "P2P engine"),
                ("library_cards", "Library & cards"),
            ],
            Self::Appearance => &[
                ("theme", "Surface theme"),
                ("accent", "Accent color"),
                ("scale", "UI scale & motion"),
                ("navigation", "Navigation"),
            ],
            Self::ControlsDevices => &[("shortcuts", "Keyboard shortcuts")],
            Self::System => &[
                ("storage", "Cache & storage"),
                ("diagnostics", "Diagnostics & repair"),
            ],
            Self::UpdatesBackup => &[
                ("backup", ".velvet-backup"),
                ("updates", "Updates & version"),
            ],
        }
    }

    pub fn sub_items_pub(self) -> &'static [(&'static str, &'static str)] {
        self.sub_items()
    }

    pub fn default_sub_item(self) -> &'static str {
        self.sub_items()[0].0
    }

    #[cfg(test)]
    pub fn localized_sub_item_label(self, sub_key: &str, lang: &str) -> &'static str {
        let i18n_key = match (self, sub_key) {
            (Self::AccountSetup, "profile") => Some("settings.sub.active_profile"),
            (Self::AccountSetup, "parental") => Some("settings.sub.parental_pin"),
            (Self::AccountSetup, "onboarding") => Some("settings.sub.taste_onboarding"),
            (Self::Playback, "play_behavior") => Some("settings.sub.when_press_play"),
            (Self::Playback, "intros") => Some("settings.sub.intros_up_next"),
            (Self::Playback, "trailers") => Some("settings.sub.trailers"),
            (Self::Playback, "shaders") => Some("settings.sub.shaders_mpv"),
            (Self::Playback, "picture") => Some("settings.sub.picture_adjustments"),
            (Self::Playback, "audio") => Some("settings.sub.audio"),
            (Self::Playback, "osd") => Some("settings.sub.on_screen_controls"),
            (Self::Languages, "app_lang") => Some("settings.sub.app_track_languages"),
            (Self::Languages, "sub_priority") => Some("settings.sub.subtitle_priority_sync"),
            (Self::Languages, "sub_style") => Some("settings.sub.subtitle_style_preview"),
            (Self::Appearance, "theme") => Some("settings.surface_theme"),
            (Self::Appearance, "accent") => Some("settings.accent_color"),
            (Self::Appearance, "scale") => Some("settings.sub.scale_motion"),
            (Self::Appearance, "navigation") => Some("settings.sub.navigation"),
            (Self::SourcesLibrary, "debrid") => Some("settings.sub.debrid_providers"),
            (Self::SourcesLibrary, "http_backends") => Some("settings.sub.http_backends"),
            (Self::SourcesLibrary, "filters") => Some("settings.sub.stream_filters"),
            (Self::SourcesLibrary, "p2p") => Some("settings.sub.p2p_engine"),
            (Self::SourcesLibrary, "library_cards") => Some("settings.sub.library_cards"),
            (Self::ControlsDevices, "shortcuts") => Some("settings.sub.keyboard_shortcuts"),
            (Self::System, "storage") => Some("settings.sub.cache_storage"),
            (Self::System, "diagnostics") => Some("settings.sub.diagnostics_repair"),
            (Self::UpdatesBackup, "backup") => Some("settings.sub.backup"),
            (Self::UpdatesBackup, "updates") => Some("settings.sub.updates"),
            _ => None,
        };
        if let Some(k) = i18n_key {
            tr(lang, k)
        } else {
            self.sub_items()
                .iter()
                .find(|(k, _)| *k == sub_key)
                .map(|(_, l)| *l)
                .unwrap_or_else(|| self.sub_items()[0].1)
        }
    }

    #[cfg(test)]
    pub fn sub_item_label(self, key: &str) -> &'static str {
        self.sub_items()
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, l)| *l)
            .unwrap_or_else(|| self.sub_items()[0].1)
    }
}

fn sub_item_for_search_key(key: &str) -> &'static str {
    match key {
        "account_profile" => "profile",
        "account_parental" => "parental",
        "account_onboarding" => "onboarding",
        "play_behavior" => "play_behavior",
        "intros_up_next" => "intros",
        "trailers" => "trailers",
        "shaders_mpv" => "shaders",
        "picture_adjustments" => "picture",
        "audio" => "audio",
        "osd_controls" => "osd",
        "lang_tracks" => "app_lang",
        "sub_priority_sync" => "sub_priority",
        "sub_style" => "sub_style",
        "debrid" => "debrid",
        "http_backends" => "http_backends",
        "stream_filters" => "filters",
        "p2p_engine" => "p2p",
        "library_cards" => "library_cards",
        "surface_theme" => "theme",
        "accent_color" => "accent",
        "ui_scale_motion" => "scale",
        "navigation" => "navigation",
        "keyboard_shortcuts" => "shortcuts",
        "storage_cache" => "storage",
        "diagnostics_repair" => "diagnostics",
        "backup_restore" => "backup",
        "updates_version" => "updates",
        _ => "play_behavior",
    }
}

/// Returns `true` only for tuning/configuration submenus where resetting sliders, dropdowns,
/// or keybindings to factory defaults is meaningful.
#[cfg(test)]
pub(crate) fn sub_item_supports_reset(sec: SettingsSection, sub_key: &str) -> bool {
    matches!(
        (sec, sub_key),
        (
            SettingsSection::Playback,
            "play_behavior" | "intros" | "shaders" | "picture" | "audio"
        ) | (
            SettingsSection::Languages,
            "app_lang" | "sub_priority" | "sub_style"
        ) | (SettingsSection::SourcesLibrary, "filters" | "p2p")
            | (SettingsSection::Appearance, "theme" | "accent" | "scale" | "navigation")
            | (SettingsSection::ControlsDevices, "shortcuts")
    )
}

/// Actions emitted by the Harbor Settings screen for `app.rs` to execute.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum SettingsAction {
    SaveHarborSettings(HarborSettings),
    #[allow(dead_code)]
    OpenProfileManager,
    EditActiveProfile,
    SwitchUser,
    OpenParentalPin,
    RerunOnboarding,
    TestTheIntroDbKey(String),
    BrowseCustomShader,
    ApplyCustomMpvFlags(String),
    TestAndSaveDebrid {
        provider: Option<String>,
        api_key: String,
    },
    OpenLogsFolder,
    ClearMetadataCache,
    ExportBackup,
    ImportBackup,
    CheckForUpdatesNow,
    DownloadUpdateNow,
    ApplyUpdateAndRestart,
    ApplyTmdbKey(String),
    PickDownloadDir,
    ResetDownloadDir,
    OpenDownloadDir,
}

#[derive(Debug, Clone)]
pub struct HttpBackendComposerState {
    pub expanded_backend_id: Option<String>,
    pub composer_open: bool,
    pub name_input: String,
    pub url_input: String,
    pub kind_input: String,
    pub url_placeholder: String,
    pub validation_error: Option<String>,
    pub next_seq: u64,
}

impl Default for HttpBackendComposerState {
    fn default() -> Self {
        Self {
            expanded_backend_id: None,
            composer_open: false,
            name_input: String::new(),
            url_input: String::new(),
            kind_input: "Stremio HTTP".to_owned(),
            url_placeholder: "https://addon.example.com/manifest.json".to_owned(),
            validation_error: None,
            next_seq: 1,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SettingsPageState {
    pub section: SettingsSection,
    pub active_sub_item: Option<&'static str>,
    pub search_query: String,
    pub saved_toast_until: Option<Instant>,
    pub saved_toast_label: String,
    pub harbor: HarborSettings,
    pub harbor_loaded: bool,
    pub harbor_dirty: bool,
    pub collapsed_categories: BTreeSet<SettingsSection>,
    pub pending_actions: Vec<SettingsAction>,
    pub theintrodb_key_input: String,
    pub theintrodb_status: Option<(String, bool)>,
    pub tmdb_key_input: String,
    pub tmdb_status: Option<(String, bool)>,
    pub custom_mpv_flags_input: String,
    pub custom_accent_hex_input: String,
    pub custom_sub_color_input: String,
    pub capturing_shortcut_action: Option<String>,
    pub debrid_test_status: Option<(String, bool)>,
    pub backup_status: Option<(String, bool)>,
    pub update_checking: bool,
    pub update_status: Option<(String, bool)>,
    pub update_release_url: Option<String>,
    pub update_latest_tag: Option<String>,
    pub update_notes: Option<String>,
    pub update_downloading: bool,
    pub update_progress: Option<velvet_core::updater::UpdateDownloadProgress>,
    pub update_ready_to_restart: bool,
    pub p2p_port_input: String,
    pub http_ladder: HttpBackendComposerState,
}

#[allow(dead_code)]
pub type SettingsState = SettingsPageState;

impl Default for SettingsPageState {
    fn default() -> Self {
        let mut collapsed = BTreeSet::new();
        for sec in SettingsSection::ALL {
            if sec != SettingsSection::Playback {
                collapsed.insert(sec);
            }
        }
        let harbor = HarborSettings::default();
        Self {
            section: SettingsSection::Playback,
            active_sub_item: Some(SettingsSection::Playback.default_sub_item()),
            search_query: String::new(),
            saved_toast_until: None,
            saved_toast_label: "Settings saved".to_owned(),
            theintrodb_key_input: harbor.theintrodb_api_key.clone(),
            theintrodb_status: None,
            tmdb_key_input: harbor.tmdb_api_key.clone(),
            tmdb_status: None,
            custom_mpv_flags_input: harbor.custom_mpv_flags.clone(),
            custom_accent_hex_input: harbor.accent_color_hex.clone(),
            custom_sub_color_input: harbor.sub_color.clone(),
            capturing_shortcut_action: None,
            debrid_test_status: None,
            backup_status: None,
            update_checking: false,
            update_status: None,
            update_release_url: None,
            update_latest_tag: None,
            update_notes: None,
            update_downloading: false,
            update_progress: None,
            update_ready_to_restart: false,
            p2p_port_input: if harbor.p2p_port == 0 {
                String::new()
            } else {
                harbor.p2p_port.to_string()
            },
            http_ladder: HttpBackendComposerState::default(),
            harbor,
            harbor_loaded: false,
            harbor_dirty: false,
            collapsed_categories: collapsed,
            pending_actions: Vec::new(),
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct SectionResetEffects {
    pub hwdec_changed: bool,
    pub motion_changed: bool,
    pub tiny_storage_changed: bool,
    pub reset_cache_dir: bool,
    pub set_cache_max_gb: Option<Option<u64>>,
    pub clear_debrid_input: bool,
}

impl SettingsPageState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sync_from_harbor(&mut self, harbor: HarborSettings) {
        self.theintrodb_key_input = harbor.theintrodb_api_key.clone();
        self.tmdb_key_input = harbor.tmdb_api_key.clone();
        self.custom_mpv_flags_input = harbor.custom_mpv_flags.clone();
        self.custom_accent_hex_input = harbor.accent_color_hex.clone();
        self.custom_sub_color_input = harbor.sub_color.clone();
        self.p2p_port_input = if harbor.p2p_port == 0 {
            String::new()
        } else {
            harbor.p2p_port.to_string()
        };
        self.harbor = harbor;
        self.harbor_loaded = true;
        self.harbor_dirty = false;
    }

    /// Toggles a sidebar category header's accordion state.
    ///
    /// - If currently collapsed, expands it and selects that section's default sub-item.
    /// - If currently expanded, folds it shut immediately.
    #[cfg(test)]
    pub fn toggle_category_header(&mut self, sec: SettingsSection) {
        if self.collapsed_categories.contains(&sec) {
            self.collapsed_categories.remove(&sec);
            self.section = sec;
            self.active_sub_item = Some(sec.default_sub_item());
            self.search_query.clear();
        } else {
            self.collapsed_categories.insert(sec);
        }
    }

    /// Selects a sub-item without re-collapsing its parent category.
    pub fn select_sub_item(&mut self, sec: SettingsSection, sub_key: &'static str) {
        self.section = sec;
        self.active_sub_item = Some(sub_key);
        self.search_query.clear();
        self.collapsed_categories.remove(&sec);
    }

    /// Resets ONLY `sec`'s fields back to `HarborSettings::default()` and `UserSettings::default()`.
    pub(crate) fn reset_section_defaults(
        &mut self,
        sec: SettingsSection,
        user: &mut UserSettings,
    ) -> SectionResetEffects {
        let dh = HarborSettings::default();
        let du = UserSettings::default();
        let mut fx = SectionResetEffects::default();

        match sec {
            SettingsSection::AccountSetup => {}
            SettingsSection::Playback => {
                self.harbor.play_behavior = dh.play_behavior;
                self.harbor.show_skip_button = dh.show_skip_button;
                self.harbor.auto_skip_intros = dh.auto_skip_intros;
                self.harbor.auto_skip_recaps = dh.auto_skip_recaps;
                self.harbor.auto_skip_credits = dh.auto_skip_credits;
                self.harbor.auto_hide_skip_secs = dh.auto_hide_skip_secs;
                self.harbor.theintrodb_api_key = dh.theintrodb_api_key.clone();
                self.theintrodb_key_input = dh.theintrodb_api_key;
                self.theintrodb_status = None;
                self.harbor.next_ep_countdown_secs = dh.next_ep_countdown_secs;
                self.harbor.detail_trailer_autoplay = dh.detail_trailer_autoplay;
                self.harbor.hover_preview_dwell_ms = dh.hover_preview_dwell_ms;
                self.harbor.shader_preset = dh.shader_preset;
                self.harbor.custom_shader_path = dh.custom_shader_path;
                self.harbor.custom_mpv_flags = dh.custom_mpv_flags.clone();
                self.custom_mpv_flags_input = dh.custom_mpv_flags;
                self.harbor.pic_brightness = dh.pic_brightness;
                self.harbor.pic_contrast = dh.pic_contrast;
                self.harbor.pic_saturation = dh.pic_saturation;
                self.harbor.pic_gamma = dh.pic_gamma;
                self.harbor.default_volume = dh.default_volume;
                self.harbor.audio_passthrough = dh.audio_passthrough;
                self.harbor.audio_night_mode = dh.audio_night_mode;
                self.harbor.osd_hide_delay_ms = dh.osd_hide_delay_ms;

                user.preferred_quality = du.preferred_quality;
                user.seek_step_secs = du.seek_step_secs;
                if user.hwdec != du.hwdec {
                    user.hwdec = du.hwdec;
                    fx.hwdec_changed = true;
                }
                user.auto_play_next = du.auto_play_next;
            }
            SettingsSection::Languages => {
                self.harbor.app_language = dh.app_language;
                self.harbor.subtitle_source_priority = dh.subtitle_source_priority;
                self.harbor.subtitle_list_languages = dh.subtitle_list_languages;
                self.harbor.default_sub_offset_ms = dh.default_sub_offset_ms;
                self.harbor.sub_font_size = dh.sub_font_size;
                self.harbor.sub_color = dh.sub_color.clone();
                self.custom_sub_color_input = dh.sub_color;
                self.harbor.sub_bg_opacity = dh.sub_bg_opacity;
                self.harbor.sub_outline_size = dh.sub_outline_size;
                self.harbor.sub_vertical_margin = dh.sub_vertical_margin;
                self.harbor.sub_font_style = "sans".into();
                self.harbor.sub_alignment = "center".into();
                self.harbor.sub_edge_style = "outline".into();

                user.last_subtitle_lang = du.last_subtitle_lang;
            }
            SettingsSection::SourcesLibrary => {
                self.harbor.exclude_cam_ts = dh.exclude_cam_ts;
                self.harbor.max_stream_gb = dh.max_stream_gb;
                self.harbor.prefer_codec = dh.prefer_codec;
                self.harbor.prefer_hdr = dh.prefer_hdr;
                self.harbor.p2p_port = dh.p2p_port;
                self.p2p_port_input = if dh.p2p_port == 0 {
                    String::new()
                } else {
                    dh.p2p_port.to_string()
                };
                self.harbor.p2p_max_concurrent = dh.p2p_max_concurrent;
                self.harbor.p2p_peer_limit = dh.p2p_peer_limit;
                self.harbor.show_imdb_badge = dh.show_imdb_badge;
                self.harbor.show_tmdb_badge = dh.show_tmdb_badge;
                self.harbor.show_top10_row = dh.show_top10_row;
                self.harbor.country_auto_detect = dh.country_auto_detect;
                self.harbor.country_override = dh.country_override;

                user.debrid_provider = du.debrid_provider;
                user.debrid_api_key = du.debrid_api_key;
                user.show_sources_in_detail = du.show_sources_in_detail;
                self.debrid_test_status = None;
                fx.clear_debrid_input = true;
            }
            SettingsSection::Appearance => {
                self.harbor.surface_theme = dh.surface_theme;
                self.harbor.accent_color_hex = dh.accent_color_hex.clone();
                self.custom_accent_hex_input = dh.accent_color_hex;
                self.harbor.ui_scale_pct = dh.ui_scale_pct;
                self.harbor.show_anime_tab = dh.show_anime_tab;

                if user.reduce_motion != du.reduce_motion {
                    user.reduce_motion = du.reduce_motion;
                    fx.motion_changed = true;
                }
            }
            SettingsSection::ControlsDevices => {
                self.harbor.shortcut_overrides.clear();
                self.capturing_shortcut_action = None;
            }
            SettingsSection::System => {
                self.harbor.cache_ttl_hours = dh.cache_ttl_hours;
                self.harbor.delete_after_watch = dh.delete_after_watch;

                if user.cache_dir.is_some() {
                    user.cache_dir = None;
                    fx.reset_cache_dir = true;
                }
                if user.cache_max_gb != du.cache_max_gb {
                    user.cache_max_gb = du.cache_max_gb;
                    fx.set_cache_max_gb = Some(du.cache_max_gb);
                }
                if user.tiny_storage_mode != du.tiny_storage_mode {
                    user.tiny_storage_mode = du.tiny_storage_mode;
                    fx.tiny_storage_changed = true;
                }
            }
            SettingsSection::UpdatesBackup => {
                self.harbor.check_updates_opt_in = dh.check_updates_opt_in;
                self.backup_status = None;
            }
        }
        fx
    }

    pub fn drain_actions(&mut self) -> Vec<SettingsAction> {
        std::mem::take(&mut self.pending_actions)
    }

    pub fn mark_toast(&mut self, ctx: &egui::Context, label: impl Into<String>) {
        self.saved_toast_label = label.into();
        self.saved_toast_until = Some(Instant::now() + SAVED_TOAST_DURATION);
        ctx.request_repaint();
    }

    pub fn mark_saved_toast(&mut self, ctx: &egui::Context) {
        let lbl = tr(&self.harbor.app_language, "settings.saved").to_owned();
        self.mark_toast(ctx, lbl);
    }

    pub fn push_action(&mut self, action: SettingsAction) {
        if matches!(action, SettingsAction::SaveHarborSettings(_)) {
            self.pending_actions
                .retain(|a| !matches!(a, SettingsAction::SaveHarborSettings(_)));
        }
        self.pending_actions.push(action);
    }
}

#[derive(Default)]
struct InternalActions {
    user_settings_changed: bool,
    harbor_changed: bool,
    reset_section: Option<SettingsSection>,
    hwdec_changed: bool,
    motion_changed: bool,
    tiny_storage_changed: bool,
    close_now: bool,
    do_retest: bool,
    do_pick_cache: bool,
    do_reset_cache_dir: bool,
    do_clear_cache: bool,
    set_cache_max_gb: Option<Option<u64>>,
    test_http_backends: Vec<(String, String)>,
    clear_http_backend_status: Vec<String>,
    http_auto_sort_turned_on: bool,
    emitted: Vec<SettingsAction>,
}

impl InternalActions {
    fn emit(&mut self, action: SettingsAction) {
        self.emitted.push(action);
    }
}
#[derive(Debug, Clone, Copy)]
pub(crate) struct SettingSearchEntry {
    pub section: SettingsSection,
    pub key: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub keywords: &'static [&'static str],
}

pub(crate) const SETTINGS_CATALOG: &[SettingSearchEntry] = &[
    SettingSearchEntry {
        section: SettingsSection::AccountSetup,
        key: "account_profile",
        title: "Active profile",
        subtitle: "Switch profiles, edit avatar, or manage maturity settings.",
        keywords: &["account", "profile", "avatar", "switch", "edit", "setup"],
    },
    SettingSearchEntry {
        section: SettingsSection::AccountSetup,
        key: "account_parental",
        title: "Parental controls & PIN",
        subtitle: "Configure profile PIN lock and maturity restrictions.",
        keywords: &["parental", "pin", "lock", "kids", "maturity", "account"],
    },
    SettingSearchEntry {
        section: SettingsSection::AccountSetup,
        key: "account_onboarding",
        title: "Onboarding preferences",
        subtitle: "Re-run the taste onboarding picker to refresh recommendations.",
        keywords: &["onboarding", "taste", "recommendations", "rerun", "setup"],
    },
    SettingSearchEntry {
        section: SettingsSection::Playback,
        key: "play_behavior",
        title: "When you press Play",
        subtitle: "Auto-play best source or ask before starting playback.",
        keywords: &["play", "behavior", "auto best", "ask source", "playback", "quality", "seek", "hwdec"],
    },
    SettingSearchEntry {
        section: SettingsSection::Playback,
        key: "intros_up_next",
        title: "Intros & Up Next",
        subtitle: "Skip button, auto-skip intros/recaps/credits, TheIntroDB key, and next episode countdown.",
        keywords: &["intro", "recap", "credits", "skip", "theintrodb", "up next", "countdown", "autoplay"],
    },
    SettingSearchEntry {
        section: SettingsSection::Playback,
        key: "trailers",
        title: "Trailers",
        subtitle: "Detail backdrop trailer autoplay and hover preview dwell delay.",
        keywords: &["trailer", "backdrop", "hover", "preview", "dwell"],
    },
    SettingSearchEntry {
        section: SettingsSection::Playback,
        key: "shaders_mpv",
        title: "Shaders & mpv.conf",
        subtitle: "Anime4K Fast/High, Cinema Upscale, custom .glsl shaders, and raw mpv.conf flags.",
        keywords: &["shader", "anime4k", "cinema", "upscale", "glsl", "mpv", "mpv.conf", "flags"],
    },
    SettingSearchEntry {
        section: SettingsSection::Playback,
        key: "picture_adjustments",
        title: "Picture adjustments",
        subtitle: "Brightness, contrast, saturation, and gamma sliders.",
        keywords: &["picture", "brightness", "contrast", "saturation", "gamma", "color", "video"],
    },
    SettingSearchEntry {
        section: SettingsSection::Playback,
        key: "audio",
        title: "Audio",
        subtitle: "Default volume, HDMI passthrough, and Night mode (DRC).",
        keywords: &["audio", "volume", "hdmi", "passthrough", "night mode", "drc", "sound"],
    },
    SettingSearchEntry {
        section: SettingsSection::Playback,
        key: "osd_controls",
        title: "On-screen controls",
        subtitle: "Control how quickly the player OSD hides after inactivity.",
        keywords: &["osd", "controls", "hide delay", "overlay", "player"],
    },
    SettingSearchEntry {
        section: SettingsSection::Languages,
        key: "lang_tracks",
        title: "App & track languages",
        subtitle: "Application language and preferred audio & subtitle track language.",
        keywords: &["language", "app language", "audio", "subtitle", "track", "captions"],
    },
    SettingSearchEntry {
        section: SettingsSection::Languages,
        key: "sub_priority_sync",
        title: "Subtitle source priority & sync offset",
        subtitle: "Choose subtitle provider order and default millisecond timing offset.",
        keywords: &["subtitle", "priority", "opensubtitles", "sync", "offset", "delay", "ms"],
    },
    SettingSearchEntry {
        section: SettingsSection::Languages,
        key: "sub_style",
        title: "Subtitle style",
        subtitle: "Live visual preview with font size, color, backdrop opacity, outline, and margin.",
        keywords: &["subtitle", "style", "font", "size", "color", "opacity", "outline", "margin", "preview"],
    },
    SettingSearchEntry {
        section: SettingsSection::SourcesLibrary,
        key: "debrid",
        title: "Debrid providers",
        subtitle: "Real-Debrid, TorBox, and AllDebrid API keys for instant cached streaming.",
        keywords: &["debrid", "real-debrid", "torbox", "alldebrid", "api key", "cached", "https"],
    },
    SettingSearchEntry {
        section: SettingsSection::SourcesLibrary,
        key: "http_backends",
        title: "HTTP/CDN Backends",
        subtitle: "Stream directly from Stremio-compatible HTTP/CDN addons with automatic failover.",
        keywords: &[
            "http",
            "cdn",
            "addon",
            "nuvio",
            "aiostreams",
            "direct",
            "ladder",
            "notorrent",
            "stremio",
            "instant",
        ],
    },
    SettingSearchEntry {
        section: SettingsSection::SourcesLibrary,
        key: "stream_filters",
        title: "Stream filters",
        subtitle: "Exclude CAM/TS, set max stream size (GB), preferred codec, and HDR preference.",
        keywords: &["stream", "filter", "cam", "ts", "screener", "codec", "hevc", "av1", "h264", "hdr", "dolby vision", "max size"],
    },
    SettingSearchEntry {
        section: SettingsSection::SourcesLibrary,
        key: "p2p_engine",
        title: "P2P engine",
        subtitle: "Listen port, max concurrent torrents, and peer connection limit.",
        keywords: &["p2p", "torrent", "port", "concurrent", "peers", "engine"],
    },
    SettingSearchEntry {
        section: SettingsSection::SourcesLibrary,
        key: "library_cards",
        title: "Library & cards",
        subtitle: "Toggle IMDb/TMDB badges, Top 10 row, detail server selector, and local history.",
        keywords: &["library", "cards", "imdb", "tmdb", "badge", "top 10", "country", "region", "history", "watchlist", "server selector"],
    },
    SettingSearchEntry {
        section: SettingsSection::Appearance,
        key: "surface_theme",
        title: "Surface theme",
        subtitle: "Switch between Pure Black, Cinema Obsidian, and Graphite Slate surfaces.",
        keywords: &["appearance", "surface", "theme", "pure", "black", "oled", "obsidian", "graphite", "slate"],
    },
    SettingSearchEntry {
        section: SettingsSection::Appearance,
        key: "accent_color",
        title: "Accent color",
        subtitle: "Pick a curated swatch or enter a custom #RRGGBB hex accent.",
        keywords: &["appearance", "accent", "color", "swatch", "hex", "crimson", "blue"],
    },
    SettingSearchEntry {
        section: SettingsSection::Appearance,
        key: "ui_scale_motion",
        title: "UI scale & Reduce Motion",
        subtitle: "Adjust interface scale (50%–125%) and OS-synced reduced motion mode.",
        keywords: &["appearance", "ui scale", "zoom", "reduce motion", "animation", "accessibility"],
    },
    SettingSearchEntry {
        section: SettingsSection::Appearance,
        key: "navigation",
        title: "Navigation",
        subtitle: "Show a dedicated Anime tab in the top bar with year and seasonal filters.",
        keywords: &["appearance", "navigation", "anime", "tab", "top bar", "seasonal"],
    },
    SettingSearchEntry {
        section: SettingsSection::ControlsDevices,
        key: "keyboard_shortcuts",
        title: "Keyboard shortcuts",
        subtitle: "Inspect and remap playback, subtitle, mute, and command palette bindings.",
        keywords: &["controls", "devices", "keyboard", "shortcuts", "hotkey", "remap", "keycap", "bindings"],
    },
    SettingSearchEntry {
        section: SettingsSection::System,
        key: "storage_cache",
        title: "Storage & cache",
        subtitle: "Cache TTL (12h/24h/7d/Forever), max GB cap, delete after watch, folder, and usage.",
        keywords: &["system", "storage", "cache", "ttl", "folder", "disk", "clear", "tiny-storage", "delete after watch", "streams", "images"],
    },
    SettingSearchEntry {
        section: SettingsSection::System,
        key: "diagnostics_repair",
        title: "Diagnostics & repair",
        subtitle: "Performance HUD, player engine status, bandwidth test, logs folder, and metadata cache.",
        keywords: &["system", "diagnostics", "repair", "perf hud", "fps", "logs", "metadata", "libmpv", "network", "bandwidth"],
    },
    SettingSearchEntry {
        section: SettingsSection::UpdatesBackup,
        key: "backup_restore",
        title: ".velvet-backup",
        subtitle: "Export or import profiles, watchlists, ratings, and Harbor settings.",
        keywords: &["backup", "export", "import", "restore", "velvet-backup", "snapshot"],
    },
    SettingSearchEntry {
        section: SettingsSection::UpdatesBackup,
        key: "updates_version",
        title: "Updates & version",
        subtitle: "Opt-in update checks and Velvet Desktop version info.",
        keywords: &["updates", "version", "check for updates", "about", "desktop"],
    },
];

pub(crate) fn localized_card_title(lang: &str, id: &str) -> &'static str {
    let key = match id {
        "account_profile" => "settings.active_profile",
        "account_parental" => "settings.parental.title",
        "account_onboarding" => "settings.onboarding.title",
        "play_behavior" => "settings.sub.when_press_play",
        "intros_up_next" => "settings.sub.intros_up_next",
        "trailers" => "settings.sub.trailers",
        "shaders_mpv" => "settings.sub.shaders_mpv",
        "picture_adjustments" => "settings.sub.picture_adjustments",
        "audio" => "settings.sub.audio",
        "osd_controls" => "settings.sub.on_screen_controls",
        "lang_tracks" => "settings.sub.app_track_languages",
        "sub_priority_sync" => "settings.card.sub_priority_sync.title",
        "sub_style" => "settings.card.sub_style.title",
        "debrid" => "settings.sub.debrid_providers",
        "http_backends" => "settings.http.title",
        "stream_filters" => "settings.sub.stream_filters",
        "p2p_engine" => "settings.sub.p2p_engine",
        "library_cards" => "settings.sub.library_cards",
        "surface_theme" => "settings.surface_theme",
        "accent_color" => "settings.accent_color",
        "ui_scale_motion" => "settings.card.ui_scale_motion.title",
        "navigation" => "settings.sub.navigation",
        "keyboard_shortcuts" => "settings.sub.keyboard_shortcuts",
        "storage_cache" => "settings.card.storage_cache.title",
        "diagnostics_repair" => "settings.sub.diagnostics_repair",
        "backup_restore" => "settings.sub.backup",
        "updates_version" => "settings.sub.updates",
        _ => return "",
    };
    tr(lang, key)
}

pub(crate) fn localized_card_subtitle(lang: &str, id: &str) -> &'static str {
    let key = match id {
        "account_profile" => "settings.card.account_profile.sub",
        "account_parental" => "settings.card.account_parental.sub",
        "account_onboarding" => "settings.card.account_onboarding.sub",
        "play_behavior" => "settings.card.play_behavior.sub",
        "intros_up_next" => "settings.card.intros_up_next.sub",
        "trailers" => "settings.card.trailers.sub",
        "shaders_mpv" => "settings.card.shaders_mpv.sub",
        "picture_adjustments" => "settings.card.picture_adjustments.sub",
        "audio" => "settings.card.audio.sub",
        "osd_controls" => "settings.card.osd_controls.sub",
        "lang_tracks" => "settings.card.lang_tracks.sub",
        "sub_priority_sync" => "settings.card.sub_priority_sync.sub",
        "sub_style" => "settings.card.sub_style.sub",
        "debrid" => "settings.card.debrid.sub",
        "http_backends" => "settings.http.subtitle",
        "stream_filters" => "settings.card.stream_filters.sub",
        "p2p_engine" => "settings.card.p2p_engine.sub",
        "library_cards" => "settings.card.library_cards.sub",
        "surface_theme" => "settings.card.surface_theme.sub",
        "accent_color" => "settings.card.accent_color.sub",
        "ui_scale_motion" => "settings.card.ui_scale_motion.sub",
        "navigation" => "settings.card.navigation.sub",
        "keyboard_shortcuts" => "settings.card.keyboard_shortcuts.sub",
        "storage_cache" => "settings.card.storage_cache.sub",
        "diagnostics_repair" => "settings.card.diagnostics_repair.sub",
        "backup_restore" => "settings.card.backup_restore.sub",
        "updates_version" => "settings.card.updates_version.sub",
        _ => return "",
    };
    tr(lang, key)
}

#[cfg(test)]
pub(crate) fn filter_settings_catalog(query: &str) -> Vec<&'static SettingSearchEntry> {
    filter_settings_catalog_localized(query, "en")
}

pub(crate) fn filter_settings_catalog_localized(
    query: &str,
    lang: &str,
) -> Vec<&'static SettingSearchEntry> {
    let trimmed = query.trim().to_lowercase();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    SETTINGS_CATALOG
        .iter()
        .filter(|entry| {
            let sec_lbl = entry.section.label().to_lowercase();
            let loc_sec_lbl = entry.section.localized_label(lang).to_lowercase();
            let title_l = entry.title.to_lowercase();
            let loc_title_l = localized_card_title(lang, entry.key).to_lowercase();
            let sub_l = entry.subtitle.to_lowercase();
            let loc_sub_l = localized_card_subtitle(lang, entry.key).to_lowercase();
            tokens.iter().all(|tok| {
                sec_lbl.contains(tok)
                    || loc_sec_lbl.contains(tok)
                    || title_l.contains(tok)
                    || loc_title_l.contains(tok)
                    || sub_l.contains(tok)
                    || loc_sub_l.contains(tok)
                    || entry
                        .keywords
                        .iter()
                        .any(|kw| kw.to_lowercase().contains(tok))
            })
        })
        .collect()
}

/// Full-page Harbor Neutral Matte Settings screen (`Screen::Settings`).
pub fn render_settings_page(app: &mut VelvetApp, ctx: &egui::Context, ui: &mut egui::Ui) {
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);

    // Lazily load persisted HarborSettings once.
    if !app.settings_page.harbor_loaded {
        let loaded = app.store.load_harbor_settings().unwrap_or_default();
        app.settings_page.sync_from_harbor(loaded);
    }

    // Trigger lazy off-thread disk usage scan once when Settings opens.
    if app.cache_usage.is_none() && !app.cache_busy {
        app.refresh_cache_usage(ctx);
    }

    let mut act = InternalActions::default();

    // Handle active keyboard shortcut capture before Escape-to-close logic.
    if let Some(action_id) = app.settings_page.capturing_shortcut_action.clone() {
        if let Some(captured) = poll_shortcut_capture(ctx) {
            match captured {
                ShortcutCapture::Cancelled => {
                    app.settings_page.capturing_shortcut_action = None;
                }
                ShortcutCapture::Key(binding) => {
                    app.settings_page
                        .harbor
                        .shortcut_overrides
                        .insert(action_id, binding);
                    app.settings_page.capturing_shortcut_action = None;
                    act.harbor_changed = true;
                }
            }
        }
    } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.wants_keyboard_input() {
        if !app.settings_page.search_query.is_empty() {
            app.settings_page.search_query.clear();
        } else {
            act.close_now = true;
        }
    }

    if let Some(pending_lang) =
        ctx.data_mut(|d| d.remove_temp::<String>(egui::Id::new("velvet_pending_app_language")))
    {
        let normalized = AppLanguage::from_code(&pending_lang).code().to_owned();
        if app.settings_page.harbor.app_language != normalized {
            app.settings_page.harbor.app_language = normalized;
        }
    }
    let lang = app.settings_page.harbor.app_language.clone();
    let accent = app.accent_color();
    let canvas_bg =
        crate::theme::surface_canvas_color(&app.settings_page.harbor.surface_theme);

    let full_rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(full_rect, 0.0, canvas_bg);

    // Smooth entry transition whenever Settings is opened (detects non-contiguous passes).
    let page_open_key = {
        let pass_nr = ctx.cumulative_pass_nr();
        let state_id = egui::Id::new("harbor_settings_open_gen");
        ctx.data_mut(|d| {
            let (last_pass, mut gen_id) =
                d.get_temp::<(u64, u64)>(state_id).unwrap_or((0, 0));
            if pass_nr > last_pass.saturating_add(2) || gen_id == 0 {
                gen_id = gen_id.saturating_add(1);
            }
            d.insert_temp(state_id, (pass_nr, gen_id));
            gen_id
        })
    };
    let (page_alpha, page_y_offset) = page_entry_progress(
        ctx,
        egui::Id::new("harbor_settings_page_entry"),
        page_open_key,
        0.20,
    );

    let portrait = crate::theme::is_android_portrait(ctx);
    let drawer_id = egui::Id::new("android_settings_burger_open");
    let mut drawer_open = if portrait {
        ctx.data(|d| d.get_temp::<bool>(drawer_id).unwrap_or(false))
    } else {
        ctx.data_mut(|d| d.insert_temp(drawer_id, false));
        false
    };
    if portrait
        && drawer_open
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        drawer_open = false;
    }

    let sidebar_w = 284.0_f32.min((full_rect.width() * 0.34).max(234.0));
    let sidebar_rect = Rect::from_min_size(full_rect.min, Vec2::new(sidebar_w, full_rect.height()));
    let main_rect = if portrait {
        full_rect
    } else {
        Rect::from_min_max(
            Pos2::new(sidebar_rect.right(), full_rect.top()),
            full_rect.max,
        )
    };

    let search_matches = filter_settings_catalog_localized(&app.settings_page.search_query, &lang);
    let is_searching = !app.settings_page.search_query.trim().is_empty();

    // -------------------------------------------------------------------------
    // Left Collapsible Accordion Sidebar (desktop/landscape fixed, portrait drawer)
    // -------------------------------------------------------------------------
    if !portrait {
    ui.painter().rect_filled(sidebar_rect, 0.0, SIDEBAR_BG);
    ui.painter().line_segment(
        [
            Pos2::new(sidebar_rect.right() - 0.5, sidebar_rect.top()),
            Pos2::new(sidebar_rect.right() - 0.5, sidebar_rect.bottom()),
        ],
        Stroke::new(1.0_f32, HARBOR_HAIRLINE),
    );

    let sidebar_inner = sidebar_rect.shrink2(Vec2::new(14.0, 16.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(sidebar_inner), |ui| {
        ui.multiply_opacity(page_alpha);
        ui.set_min_size(sidebar_inner.size());
        ui.set_max_size(sidebar_inner.size());
        if page_y_offset > 0.05 {
            ui.add_space(page_y_offset);
        }

        // Top row: ← Back + "Settings" (fixed 38px height so it never consumes the sidebar!)
        ui.allocate_ui_with_layout(
            Vec2::new(sidebar_inner.width(), 38.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                let back_resp = transparent_back_button(ui, "settings_back");
                if back_resp.has_focus() {
                    paint_focus_ring(ui.painter(), back_resp.rect, 19.0, HARBOR_WHITE_PILL);
                }
                if back_resp.clicked() {
                    act.close_now = true;
                }
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(tr(&lang, "settings.title"))
                        .font(font_bold(19.0))
                        .color(Palette::INK),
                );
            },
        );

        ui.add_space(12.0);
        render_sidebar_search_box(ui, &mut app.settings_page.search_query, &lang);

        ui.add_space(12.0);
        if render_sidebar_profile_card(app, ctx, ui, &lang, dt) {
            act.emit(SettingsAction::EditActiveProfile);
        }
        ui.add_space(6.0);
        if switch_user_surface_button(ui, tr(&lang, "settings.switch_user"), true, None).clicked() {
            act.emit(SettingsAction::SwitchUser);
        }

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(10.0);

        // 8 Collapsible Accordion Categories (14px right inner margin so scrollbar never squeezes items)
        egui::ScrollArea::vertical()
            .id_salt("harbor_settings_sidebar_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let inner_w = (ui.available_width() - SCROLLBAR_RIGHT_PAD).max(170.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.allocate_ui_with_layout(
                        Vec2::new(inner_w, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(inner_w);
                            for sec in SettingsSection::ALL {
                                let match_count = if is_searching {
                                    search_matches.iter().filter(|m| m.section == sec).count()
                                } else {
                                    0
                                };
                                let is_selected = !is_searching && app.settings_page.section == sec;

                                let header_clicked = render_accordion_category_header(
                                    ui,
                                    sec,
                                    sec.localized_label(&lang),
                                    is_selected,
                                    false,
                                    if is_searching && match_count > 0 {
                                        Some(match_count)
                                    } else {
                                        None
                                    },
                                    accent,
                                    dt,
                                );

                                if header_clicked {
                                    app.settings_page
                                        .select_sub_item(sec, sec.default_sub_item());
                                }
                                ui.add_space(4.0);
                            }
                        },
                    );
                    ui.add_space(SCROLLBAR_RIGHT_PAD);
                });
            });
    });
    }

    // -------------------------------------------------------------------------
    // Right Content Pane: Subtle Header + Auto-Save Micro-Toast + Body
    // -------------------------------------------------------------------------
    let header_h = 64.0_f32;
    let content_header_rect =
        Rect::from_min_size(main_rect.min, Vec2::new(main_rect.width(), header_h));
    let content_body_rect = Rect::from_min_max(
        Pos2::new(main_rect.left(), content_header_rect.bottom()),
        main_rect.max,
    );

    ui.painter().line_segment(
        [
            Pos2::new(content_header_rect.left(), content_header_rect.bottom() - 0.5),
            Pos2::new(content_header_rect.right(), content_header_rect.bottom() - 0.5),
        ],
        Stroke::new(1.0_f32, HARBOR_HAIRLINE),
    );

    let header_inner = content_header_rect.shrink2(Vec2::new(if portrait { 16.0 } else { 32.0 }, 0.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(header_inner), |ui| {
        ui.multiply_opacity(page_alpha);
        ui.set_min_size(header_inner.size());
        ui.set_max_size(header_inner.size());
        ui.horizontal_centered(|ui| {
            if portrait {
                let back_resp = transparent_back_button(ui, "settings_back_portrait");
                if back_resp.clicked() {
                    act.close_now = true;
                }
                ui.add_space(4.0);
                let (brect, bresp) =
                    ui.allocate_exact_size(Vec2::new(36.0, 36.0), egui::Sense::click());
                ui.painter().rect_filled(
                    brect,
                    CornerRadius::same(Radius::CONTROL),
                    if drawer_open {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 28)
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 12)
                    },
                );
                ui.painter().rect_stroke(
                    brect,
                    CornerRadius::same(Radius::CONTROL),
                    Stroke::new(
                        1.0_f32,
                        if drawer_open {
                            with_alpha(accent, 0.75)
                        } else {
                            Palette::BORDER
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                crate::icons::paint_icon(
                    ui.painter(),
                    Rect::from_center_size(brect.center(), Vec2::splat(17.0)),
                    crate::icons::Icon::Menu,
                    Palette::INK,
                );
                if bresp.clicked() {
                    drawer_open = !drawer_open;
                }
                ui.add_space(8.0);
            }
            if is_searching {
                ui.label(
                    egui::RichText::new(tr(&lang, "settings.search_results"))
                        .font(font_bold(if portrait { 18.0 } else { 20.0 }))
                        .color(Palette::INK),
                );
            } else {
                let sec = app.settings_page.section;
                ui.label(
                    egui::RichText::new(sec.localized_label(&lang))
                        .font(font_bold(if portrait { 18.0 } else { 20.0 }))
                        .color(Palette::INK),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                render_saved_micro_toast(app, ctx, ui);
            });
        });
    });

    // Android Portrait: Slide-over Settings Sidebar Drawer
    if portrait {
        if drawer_open {
            egui::Area::new(egui::Id::new("android_settings_drawer_scrim"))
                .order(egui::Order::Foreground)
                .fixed_pos(full_rect.min)
                .fade_in(false)
                .show(ctx, |ui| {
                    let sresp = ui.allocate_response(full_rect.size(), egui::Sense::click());
                    ui.painter().rect_filled(
                        full_rect,
                        CornerRadius::ZERO,
                        Color32::from_rgba_unmultiplied(0, 0, 0, 160),
                    );
                    if sresp.clicked() {
                        drawer_open = false;
                    }
                });

            let d_w = 280.0_f32.min((full_rect.width() - 48.0).max(220.0));
            let d_rect = Rect::from_min_size(full_rect.min, Vec2::new(d_w, full_rect.height()));
            let mut close_drawer = false;
            egui::Area::new(egui::Id::new("android_settings_drawer_panel"))
                .order(egui::Order::Tooltip)
                .fixed_pos(d_rect.min)
                .fade_in(false)
                .show(ctx, |ui| {
                    ui.painter().rect_filled(d_rect, 0.0, SIDEBAR_BG);
                    ui.painter().line_segment(
                        [
                            Pos2::new(d_rect.right() - 0.5, d_rect.top()),
                            Pos2::new(d_rect.right() - 0.5, d_rect.bottom()),
                        ],
                        Stroke::new(1.0_f32, HARBOR_HAIRLINE),
                    );
                    let d_inner = d_rect.shrink2(Vec2::new(14.0, 16.0));
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(d_inner), |ui| {
                        ui.set_min_size(d_inner.size());
                        ui.set_max_size(d_inner.size());

                        ui.allocate_ui_with_layout(
                            Vec2::new(d_inner.width(), 38.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label(
                                    egui::RichText::new(tr(&lang, "settings.title"))
                                        .font(font_bold(19.0))
                                        .color(Palette::INK),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let (crect, cresp) = ui.allocate_exact_size(
                                            Vec2::splat(32.0),
                                            egui::Sense::click(),
                                        );
                                        crate::icons::paint_icon(
                                            ui.painter(),
                                            Rect::from_center_size(
                                                crect.center(),
                                                Vec2::splat(14.0),
                                            ),
                                            crate::icons::Icon::Close,
                                            Palette::INK_SECONDARY,
                                        );
                                        if cresp.clicked() {
                                            close_drawer = true;
                                        }
                                    },
                                );
                            },
                        );

                        ui.add_space(12.0);
                        render_sidebar_search_box(ui, &mut app.settings_page.search_query, &lang);

                        ui.add_space(12.0);
                        if render_sidebar_profile_card(app, ctx, ui, &lang, dt) {
                            act.emit(SettingsAction::EditActiveProfile);
                            close_drawer = true;
                        }
                        ui.add_space(6.0);
                        if switch_user_surface_button(
                            ui,
                            tr(&lang, "settings.switch_user"),
                            true,
                            None,
                        )
                        .clicked()
                        {
                            act.emit(SettingsAction::SwitchUser);
                            close_drawer = true;
                        }

                        ui.add_space(14.0);
                        paint_hairline_divider(ui);
                        ui.add_space(10.0);

                        egui::ScrollArea::vertical()
                            .id_salt("harbor_settings_drawer_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let inner_w =
                                    (ui.available_width() - SCROLLBAR_RIGHT_PAD).max(170.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(inner_w, 0.0),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            ui.set_width(inner_w);
                                            for sec in SettingsSection::ALL {
                                                let match_count = if is_searching {
                                                    search_matches
                                                        .iter()
                                                        .filter(|m| m.section == sec)
                                                        .count()
                                                } else {
                                                    0
                                                };
                                                let is_selected = !is_searching
                                                    && app.settings_page.section == sec;

                                                let header_clicked =
                                                    render_accordion_category_header(
                                                        ui,
                                                        sec,
                                                        sec.localized_label(&lang),
                                                        is_selected,
                                                        false,
                                                        if is_searching && match_count > 0 {
                                                            Some(match_count)
                                                        } else {
                                                            None
                                                        },
                                                        accent,
                                                        dt,
                                                    );

                                                if header_clicked {
                                                    app.settings_page.select_sub_item(
                                                        sec,
                                                        sec.default_sub_item(),
                                                    );
                                                    close_drawer = true;
                                                }
                                                ui.add_space(4.0);
                                            }
                                        },
                                    );
                                    ui.add_space(SCROLLBAR_RIGHT_PAD);
                                });
                            });
                    });
                });
            if close_drawer {
                drawer_open = false;
            }
        }
        ctx.data_mut(|d| d.insert_temp(drawer_id, drawer_open));
    }

    // Smooth 0.18s section/submenu transition keyed by (active_section, active_sub_item).
    let pane_key = {
        let mut h = DefaultHasher::new();
        is_searching.hash(&mut h);
        app.settings_page.section.hash(&mut h);
        app.settings_page.active_sub_item.hash(&mut h);
        h.finish()
    };
    let (pane_alpha, pane_y_offset) = page_entry_progress(
        ctx,
        egui::Id::new("harbor_settings_pane_entry"),
        pane_key,
        0.18,
    );

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(content_body_rect), |ui| {
        ui.multiply_opacity(page_alpha * pane_alpha);
        ui.set_min_size(content_body_rect.size());
        ui.set_max_size(content_body_rect.size());

        egui::ScrollArea::vertical()
            .id_salt("harbor_settings_content_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let avail_w = (ui.available_width() - SCROLLBAR_RIGHT_PAD).max(320.0);
                let pad_x = 40.0_f32.min((avail_w * 0.06).max(20.0));
                let col_w = (avail_w - pad_x * 2.0).clamp(320.0, 760.0);

                ui.add_space(28.0 + page_y_offset.max(pane_y_offset));
                ui.horizontal(|ui| {
                    ui.add_space(pad_x);
                    ui.allocate_ui_with_layout(
                        Vec2::new(col_w, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(col_w);
                            if is_searching {
                                render_search_results(
                                    app,
                                    ui,
                                    &search_matches,
                                    col_w,
                                    &lang,
                                    accent,
                                    dt,
                                    &mut act,
                                );
                            } else {
                                let sec = app.settings_page.section;
                                let sub_key = "";
                                ui.label(
                                    egui::RichText::new(sec.localized_label(&lang))
                                        .font(font_bold(24.0))
                                        .color(Palette::INK),
                                );
                                ui.add_space(6.0);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(sec.localized_description(&lang))
                                            .font(font_regular(13.0))
                                            .color(Palette::INK_MUTED),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(24.0);

                                match sec {
                                    SettingsSection::AccountSetup => {
                                        render_account_setup_pane(app, ui, sub_key, &lang, &mut act);
                                    }
                                    SettingsSection::Playback => {
                                        render_playback_pane(
                                            app, ui, sub_key, &lang, accent, &mut act,
                                        );
                                    }
                                    SettingsSection::Languages => {
                                        render_languages_pane(
                                            app, ui, sub_key, col_w, &lang, accent, &mut act,
                                        );
                                    }
                                    SettingsSection::SourcesLibrary => {
                                        render_sources_library_pane(
                                            app, ui, sub_key, col_w, &lang, accent, dt, &mut act,
                                        );
                                    }
                                    SettingsSection::Appearance => {
                                        render_appearance_pane(
                                            app, ui, sub_key, &lang, accent, dt, &mut act,
                                        );
                                    }
                                    SettingsSection::ControlsDevices => {
                                        render_controls_devices_pane(
                                            app, ui, &lang, accent, dt, &mut act,
                                        );
                                    }
                                    SettingsSection::System => {
                                        render_system_pane(
                                            app, ui, sub_key, col_w, &lang, accent, dt, &mut act,
                                        );
                                    }
                                    SettingsSection::UpdatesBackup => {
                                        render_updates_backup_pane(
                                            app, ui, sub_key, &lang, accent, &mut act,
                                        );
                                    }
                                }

                                if matches!(
                                    sec,
                                    SettingsSection::Playback
                                        | SettingsSection::Languages
                                        | SettingsSection::SourcesLibrary
                                        | SettingsSection::Appearance
                                        | SettingsSection::ControlsDevices
                                ) {
                                    render_section_footer_bar(ui, &lang, sec, &mut act);
                                }
                            }
                            ui.add_space(40.0);
                        },
                    );
                    ui.add_space(SCROLLBAR_RIGHT_PAD);
                });
            });
    });

    ui.advance_cursor_after_rect(full_rect);

    // -------------------------------------------------------------------------
    // Commit Auto-Save, Explicit Save, Section Reset & Side Effects
    // -------------------------------------------------------------------------
    let mut custom_toast_shown = false;
    if let Some(reset_sec) = act.reset_section {
        let fx = app
            .settings_page
            .reset_section_defaults(reset_sec, &mut app.store.settings);
        if fx.clear_debrid_input {
            app.debrid_api_key_input.clear();
        }
        if fx.hwdec_changed {
            act.hwdec_changed = true;
        }
        if fx.motion_changed {
            act.motion_changed = true;
        }
        if fx.tiny_storage_changed {
            act.tiny_storage_changed = true;
        }
        if fx.reset_cache_dir {
            act.do_reset_cache_dir = true;
        }
        if let Some(cap) = fx.set_cache_max_gb {
            act.set_cache_max_gb = Some(cap);
        }
        app.store.save_settings();
        let sanitized = app.settings_page.harbor.sanitized();
        app.settings_page.harbor = sanitized.clone();
        app.settings_page.harbor_dirty = true;
        let _ = app.store.save_harbor_settings(&sanitized);
        app.settings_page
            .push_action(SettingsAction::SaveHarborSettings(sanitized));
        let toast_lang = app.settings_page.harbor.app_language.clone();
        app.settings_page
            .mark_toast(ctx, tr(&toast_lang, "settings.reset_done"));
        custom_toast_shown = true;
    }

    if act.hwdec_changed
        && let Some(mpv) = &app.mpv
    {
        mpv.set_hwdec(app.store.settings.hwdec);
    }
    if act.motion_changed {
        app.sync_reduced_motion(ctx, false);
    }
    if act.user_settings_changed {
        app.store.save_settings();
        if !custom_toast_shown {
            app.settings_page.mark_saved_toast(ctx);
        }
    }
    if act.harbor_changed {
        let sanitized = app.settings_page.harbor.sanitized();
        app.settings_page.harbor = sanitized.clone();
        app.settings_page.harbor_dirty = true;
        let _ = app.store.save_harbor_settings(&sanitized);
        app.settings_page
            .push_action(SettingsAction::SaveHarborSettings(sanitized));
        if !custom_toast_shown {
            app.settings_page.mark_saved_toast(ctx);
        }
    }
    for action in act.emitted {
        app.settings_page.push_action(action);
    }
    for id in act.clear_http_backend_status {
        app.http_backend_status.remove(&id);
    }
    for (backend_id, url) in act.test_http_backends {
        app.test_http_backend_async(backend_id, url, ctx);
    }
    if act.http_auto_sort_turned_on {
        app.on_http_auto_sort_enabled();
    }
    if act.tiny_storage_changed {
        app.sync_streamer_storage_mode();
    }
    if act.do_retest {
        app.retest_bandwidth(ctx);
    }
    if act.do_pick_cache {
        app.pick_cache_folder(ctx);
    }
    if act.do_reset_cache_dir {
        app.apply_cache_root(default_cache_root(), ctx);
    }
    if act.do_clear_cache {
        app.clear_cache_now(ctx);
    }
    if let Some(new_cap) = act.set_cache_max_gb {
        app.apply_cache_max_gb(new_cap, ctx);
        if !custom_toast_shown {
            app.settings_page.mark_saved_toast(ctx);
        }
    }
    if act.close_now {
        app.close_settings();
    }
}

// =============================================================================
// Top-Right "Saved" Micro-Toast Badge (Fade / Hold 1.8s)
// =============================================================================

fn render_saved_micro_toast(app: &mut VelvetApp, ctx: &egui::Context, ui: &mut egui::Ui) {
    let Some(until) = app.settings_page.saved_toast_until else {
        return;
    };
    let now = Instant::now();
    if now >= until {
        app.settings_page.saved_toast_until = None;
        return;
    }
    let remaining = until.saturating_duration_since(now).as_secs_f32();
    let alpha = if is_reduced_motion(ctx) {
        1.0
    } else if remaining < 0.20 {
        crate::motion::ease_out_quint((remaining / 0.20).clamp(0.0, 1.0))
    } else {
        1.0
    };
    let repaint_ms = if remaining < 0.22 && !is_reduced_motion(ctx) { 16 } else { 60 };
    ctx.request_repaint_after(Duration::from_millis(repaint_ms));

    let fill = with_alpha(HARBOR_SURFACE, alpha);
    let border = with_alpha(HARBOR_HAIRLINE, alpha);
    let fg = with_alpha(HARBOR_WHITE_PILL, alpha);

    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                paint_icon(ui.painter(), ic_r, Icon::Check, with_alpha(Palette::EMERALD, alpha));
                ui.label(
                    egui::RichText::new(app.settings_page.saved_toast_label.as_str())
                        .font(font_bold(12.0))
                        .color(fg),
                );
            });
        });
}

// =============================================================================
// Sidebar Primitives (Search, Profile Card, Collapsible Accordion Categories)
// =============================================================================

fn render_sidebar_search_box(ui: &mut egui::Ui, query: &mut String, lang: &str) {
    let has_text = !query.is_empty();
    let avail_w = ui.available_width().max(160.0);

    let frame_resp = egui::Frame::new()
        .fill(HARBOR_SURFACE)
        .stroke(Stroke::new(
            1.0_f32,
            if has_text {
                SUBTLE_BORDER_HOVER
            } else {
                HARBOR_HAIRLINE
            },
        ))
        .corner_radius(CornerRadius::same(Radius::CONTROL))
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width((avail_w - 20.0).max(120.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                let (ic_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                paint_icon(ui.painter(), ic_rect, Icon::Search, Palette::INK_MUTED);

                let input_w = if has_text {
                    (avail_w - 64.0).max(80.0)
                } else {
                    (avail_w - 44.0).max(96.0)
                };
                let te_resp = ui.add_sized(
                    Vec2::new(input_w, 22.0),
                    egui::TextEdit::singleline(query)
                        .id_salt("harbor_settings_search_input")
                        .frame(false)
                        .font(font_regular(13.0))
                        .text_color(Palette::INK)
                        .hint_text(
                            egui::RichText::new(tr(lang, "settings.search"))
                                .font(font_regular(13.0))
                                .color(Palette::INK_MUTED),
                        ),
                );

                if has_text {
                    let (clr_rect, clr_resp) =
                        ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::click());
                    if clr_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if clr_resp.has_focus() {
                        paint_focus_ring(ui.painter(), clr_rect, 4.0, HARBOR_WHITE_PILL);
                    }
                    paint_icon(
                        ui.painter(),
                        clr_rect.shrink(2.0),
                        Icon::Close,
                        if clr_resp.hovered() {
                            Palette::INK
                        } else {
                            Palette::INK_MUTED
                        },
                    );
                    if clr_resp.clicked() {
                        query.clear();
                    }
                }
                te_resp.has_focus()
            })
            .inner
        });

    if frame_resp.inner {
        paint_focus_ring(
            ui.painter(),
            frame_resp.response.rect,
            Radius::CONTROL as f32,
            HARBOR_WHITE_PILL,
        );
    }
}

fn render_sidebar_profile_card(
    app: &mut VelvetApp,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    lang: &str,
    dt: f32,
) -> bool {
    let profile = app.store.active_profile().cloned();
    let (name, accent) = match profile.as_ref() {
        Some(p) => (p.name.clone(), accent_color_or_default(&p.accent_hex)),
        None => (tr(lang, "settings.default_profile").to_owned(), HARBOR_WHITE_PILL),
    };

    let w = ui.available_width().max(160.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 54.0), egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let reduced = is_reduced_motion(ctx);
    let id = ui.make_persistent_id("harbor_sidebar_profile_card");
    let hover_e = animate_exp_bool(ctx, id.with("h"), hovered, 18.0, 14.0, dt);
    let press_e = animate_exp_bool(ctx, id.with("p"), pressed, 28.0, 22.0, dt);
    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let bg = lerp_color(HARBOR_SURFACE, HARBOR_SURFACE_HOVER, hover_e);
    let border = lerp_color(HARBOR_HAIRLINE, SUBTLE_BORDER_HOVER, hover_e);

    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(Radius::CARD), bg);
    painter.rect_stroke(
        draw_rect,
        CornerRadius::same(Radius::CARD),
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );

    let av_center = Pos2::new(draw_rect.left() + 26.0, draw_rect.center().y);
    let av_rect = Rect::from_center_size(av_center, Vec2::splat(30.0 * scale));
    if let Some(p) = profile.as_ref() {
        let custom_path = p.custom_avatar_path.as_deref();
        let avatar_bg = crate::ui::profiles::resolve_avatar_bg(
            p.avatar_id,
            custom_path,
            p.avatar_bg_hex.as_deref(),
        );
        crate::ui::profiles::paint_circular_avatar(
            ui,
            &mut app.profile_ui.avatars,
            ctx,
            av_rect,
            p.avatar_id,
            custom_path,
            avatar_bg,
            1.0,
        );
    } else {
        painter.circle_filled(av_center, 15.0 * scale, accent);
        let initial = name
            .chars()
            .next()
            .unwrap_or('V')
            .to_uppercase()
            .to_string();
        let g = painter.layout_no_wrap(initial, font_bold(12.5), Color32::WHITE);
        painter.galley(av_center - g.size() * 0.5, g, Color32::WHITE);
    }
    let painter = ui.painter();
    painter.circle_stroke(av_center, 15.0 * scale, Stroke::new(1.0_f32, HARBOR_HAIRLINE));

    let text_x = draw_rect.left() + 50.0;
    let name_g = painter.layout_no_wrap(name, font_bold(13.5), Palette::INK);
    painter.galley(
        Pos2::new(text_x, draw_rect.center().y - name_g.size().y - 1.0),
        name_g,
        Palette::INK,
    );
    let sub_g = painter.layout_no_wrap(
        tr(lang, "settings.edit_profile").to_owned(),
        font_regular(11.5),
        Palette::INK_MUTED,
    );
    painter.galley(
        Pos2::new(text_x, draw_rect.center().y + 1.5),
        sub_g,
        Palette::INK_MUTED,
    );

    let chev_rect = Rect::from_center_size(
        Pos2::new(draw_rect.right() - 16.0, draw_rect.center().y),
        Vec2::splat(13.0),
    );
    paint_icon(
        painter,
        chev_rect,
        Icon::ChevronRight,
        lerp_color(Palette::INK_MUTED, Palette::INK, hover_e),
    );

    if resp.has_focus() {
        paint_focus_ring(painter, draw_rect, Radius::CARD as f32, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

#[allow(clippy::too_many_arguments)]
fn render_accordion_category_header(
    ui: &mut egui::Ui,
    sec: SettingsSection,
    label: &str,
    selected: bool,
    _expanded: bool,
    match_badge: Option<usize>,
    accent: Color32,
    dt: f32,
) -> bool {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(format!("harbor_cat_{:?}", sec));
    let w = ui.available_width().max(150.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 42.0), egui::Sense::click());

    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let reduced = is_reduced_motion(&ctx);
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 18.0, 14.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);
    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let painter = ui.painter();
    if selected {
        painter.rect_filled(draw_rect, CornerRadius::same(10), NAV_SELECTED_BG);
        let indicator = Rect::from_min_max(
            Pos2::new(draw_rect.left() + 2.0, draw_rect.top() + 9.0),
            Pos2::new(draw_rect.left() + 4.5, draw_rect.bottom() - 9.0),
        );
        painter.rect_filled(indicator, CornerRadius::same(2), accent);
    } else if hover_e > 0.01 {
        painter.rect_filled(
            draw_rect,
            CornerRadius::same(10),
            with_alpha(HARBOR_SURFACE_HOVER, hover_e),
        );
    }

    let icon_col = if selected {
        accent
    } else {
        lerp_color(Palette::INK_MUTED, Palette::INK, hover_e)
    };
    let text_col = if selected {
        Palette::INK
    } else {
        lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e)
    };

    let ic_rect = Rect::from_center_size(
        Pos2::new(draw_rect.left() + 22.0, draw_rect.center().y),
        Vec2::splat(16.0),
    );
    paint_icon(painter, ic_rect, sec.icon(), icon_col);

    let font = if selected {
        font_bold(14.0)
    } else {
        font_regular(14.0)
    };
    let g = painter.layout_no_wrap(label.to_owned(), font, text_col);
    painter.galley(
        Pos2::new(draw_rect.left() + 40.0, draw_rect.center().y - g.size().y * 0.5),
        g,
        text_col,
    );

    if let Some(count) = match_badge {
        let badge_txt = count.to_string();
        let bg = painter.layout_no_wrap(badge_txt, font_bold(10.5), HARBOR_WHITE_PILL_TEXT);
        let badge_rect = Rect::from_center_size(
            Pos2::new(draw_rect.right() - 18.0, draw_rect.center().y),
            Vec2::new((bg.size().x + 10.0).max(18.0), 17.0),
        );
        painter.rect_filled(badge_rect, CornerRadius::same(9), HARBOR_WHITE_PILL);
        painter.galley(badge_rect.center() - bg.size() * 0.5, bg, HARBOR_WHITE_PILL_TEXT);
    }

    if resp.has_focus() {
        paint_focus_ring(painter, draw_rect, 10.0, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    resp.clicked()
}


// =============================================================================
// Cross-Category Search Results
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn render_search_results(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    matches: &[&'static SettingSearchEntry],
    col_w: f32,
    lang: &str,
    accent: Color32,
    dt: f32,
    act: &mut InternalActions,
) {
    ui.label(
        egui::RichText::new(format!(
            "{} {} \"{}\"",
            matches.len(),
            if matches.len() == 1 {
                tr(lang, "settings.search_match_singular")
            } else {
                tr(lang, "settings.search_match_plural")
            },
            app.settings_page.search_query.trim()
        ))
        .font(font_regular(13.0))
        .color(Palette::INK_MUTED),
    );
    ui.add_space(16.0);

    if matches.is_empty() {
        harbor_card(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new(tr(lang, "settings.no_matching_settings"))
                        .font(font_bold(15.0))
                        .color(Palette::INK),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(tr(lang, "settings.no_matching_hint"))
                        .font(font_regular(12.5))
                        .color(Palette::INK_MUTED),
                );
                ui.add_space(12.0);
                if harbor_ghost_pill_button(ui, tr(lang, "settings.clear_search")).clicked() {
                    app.settings_page.search_query.clear();
                }
                ui.add_space(10.0);
            });
        });
        return;
    }

    for entry in matches {
        let card_title = localized_card_title(lang, entry.key);
        let card_sub = localized_card_subtitle(lang, entry.key);
        ui.horizontal(|ui| {
            let hdr = if card_title.is_empty() {
                entry.section.localized_label(lang).to_uppercase()
            } else {
                format!(
                    "{} · {}",
                    entry.section.localized_label(lang).to_uppercase(),
                    card_title
                )
            };
            harbor_group_header(ui, &hdr);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if harbor_inline_link(
                    ui,
                    &format!("jump_{}", entry.key),
                    tr(lang, "settings.open_section"),
                )
                .clicked()
                {
                    app.settings_page
                        .select_sub_item(entry.section, sub_item_for_search_key(entry.key));
                }
            });
        });
        if !card_sub.is_empty() {
            ui.label(
                egui::RichText::new(card_sub)
                    .font(font_regular(12.0))
                    .color(Palette::INK_MUTED),
            );
            ui.add_space(4.0);
        }
        ui.add_space(4.0);
        match entry.key {
            "account_profile" => render_card_account_profile(app, ui, lang, act),
            "account_parental" => render_card_parental_pin(ui, lang, act),
            "account_onboarding" => render_card_onboarding(ui, lang, act),
            "play_behavior" => render_card_play_behavior(app, ui, lang, accent, act),
            "intros_up_next" => render_card_intros_up_next(app, ui, lang, accent, act),
            "trailers" => render_card_trailers(app, ui, lang, accent, act),
            "shaders_mpv" => render_card_shaders_mpv(app, ui, lang, act),
            "picture_adjustments" => render_card_picture_adjustments(app, ui, lang, accent, act),
            "audio" => render_card_audio(app, ui, lang, accent, act),
            "osd_controls" => render_card_osd_controls(app, ui, lang, accent, act),
            "lang_tracks" => render_card_languages_tracks(app, ui, lang, accent, act),
            "sub_priority_sync" => render_card_subtitle_priority_sync(app, ui, lang, accent, act),
            "sub_style" => render_card_subtitle_style(app, ui, col_w, lang, accent, act),
            "debrid" => render_card_debrid(app, ui, lang, act),
            "http_backends" => render_card_http_backends(app, ui, lang, accent, dt, act),
            "stream_filters" => render_card_stream_filters(app, ui, lang, accent, act),
            "p2p_engine" => render_card_p2p_engine(app, ui, lang, accent, act),
            "library_cards" => render_card_library_cards(app, ui, lang, accent, act),
            "surface_theme" => render_card_surface_theme(app, ui, lang, act),
            "accent_color" => render_card_accent_color(app, ui, lang, accent, dt, act),
            "ui_scale_motion" => render_card_ui_scale_and_motion(app, ui, lang, act),
            "navigation" => render_card_navigation(app, ui, lang, accent, act),
            "keyboard_shortcuts" => {
                render_card_keyboard_shortcuts(app, ui, lang, accent, dt, act)
            }
            "storage_cache" => render_card_storage_pane(app, ui, col_w, lang, accent, dt, act),
            "diagnostics_repair" => {
                render_card_diagnostics_repair(app, ui, col_w, lang, accent, act)
            }
            "backup_restore" => render_card_backup_restore(app, ui, lang, act),
            "updates_version" => render_card_updates_version(app, ui, lang, accent, act),
            _ => {}
        }
        ui.add_space(16.0);
    }
}

// =============================================================================
// 1. Account & Setup Pane
// =============================================================================

fn render_account_setup_pane(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    _sub_key: &str,
    lang: &str,
    act: &mut InternalActions,
) {
    harbor_group_header(ui, tr(lang, "settings.grp.profile_access"));
    ui.add_space(8.0);
    render_card_account_profile(app, ui, lang, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.parental_pin"));
    ui.add_space(8.0);
    render_card_parental_pin(ui, lang, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.personalization"));
    ui.add_space(8.0);
    render_card_onboarding(ui, lang, act);
}

fn render_card_account_profile(
    app: &VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    act: &mut InternalActions,
) {
    let profile_summary = match app.store.active_profile() {
        Some(p) => {
            let maturity = match p.maturity_level {
                velvet_core::profiles::MaturityLevel::Kids => tr(lang, "profiles.kids"),
                velvet_core::profiles::MaturityLevel::Adults => tr(lang, "profiles.adults"),
            };
            format!("{} {} ({maturity})", tr(lang, "settings.signed_in_as"), p.name)
        }
        None => tr(lang, "settings.no_active_profile").to_owned(),
    };
    let edit_lbl = tr(lang, "settings.edit_profile");
    let switch_lbl = tr(lang, "settings.switch_user");
    let edit_w = ui
        .painter()
        .layout_no_wrap(edit_lbl.to_owned(), font_bold(13.0), Color32::WHITE)
        .size()
        .x;
    let switch_w = ui
        .painter()
        .layout_no_wrap(switch_lbl.to_owned(), font_bold(13.0), Color32::WHITE)
        .size()
        .x;
    let matched_btn_w = (edit_w.max(switch_w) + 32.0).max(120.0).ceil();
    paint_hairline_divider(ui);
    harbor_flat_row(
        ui,
        tr(lang, "settings.active_profile"),
        &profile_summary,
        matched_btn_w * 2.0 + 12.0,
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if active_profile_edit_button(ui, edit_lbl, matched_btn_w).clicked() {
                act.emit(SettingsAction::EditActiveProfile);
            }
            if switch_user_surface_button(ui, switch_lbl, false, Some(matched_btn_w)).clicked() {
                act.emit(SettingsAction::SwitchUser);
            }
        },
    );
}

fn render_card_parental_pin(ui: &mut egui::Ui, lang: &str, act: &mut InternalActions) {
    harbor_action_row_card(
        ui,
        tr(lang, "settings.parental.title"),
        tr(lang, "settings.parental.desc"),
        tr(lang, "settings.parental.btn"),
        false,
        || act.emit(SettingsAction::OpenParentalPin),
    );
}

fn render_card_onboarding(ui: &mut egui::Ui, lang: &str, act: &mut InternalActions) {
    harbor_action_row_card(
        ui,
        tr(lang, "settings.onboarding.title"),
        tr(lang, "settings.onboarding.desc"),
        tr(lang, "settings.onboarding.btn"),
        false,
        || act.emit(SettingsAction::RerunOnboarding),
    );
}

// =============================================================================
// 2. Playback Pane
// =============================================================================

fn render_playback_pane(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    _sub_key: &str,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    harbor_group_header(ui, tr(lang, "settings.grp.playback_behavior"));
    render_card_play_behavior(app, ui, lang, accent, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.intros_up_next"));
    render_card_intros_up_next(app, ui, lang, accent, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.trailers"));
    render_card_trailers(app, ui, lang, accent, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.shaders_mpv"));
    render_card_shaders_mpv(app, ui, lang, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.picture_adjustments"));
    render_card_picture_adjustments(app, ui, lang, accent, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.audio"));
    render_card_audio(app, ui, lang, accent, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.osd_controls"));
    render_card_osd_controls(app, ui, lang, accent, act);
}

fn render_card_play_behavior(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    let mut auto_best = !app
        .settings_page
        .harbor
        .play_behavior
        .eq_ignore_ascii_case("ask_source");
    if harbor_toggle_row(
        ui,
        tr(lang, "settings.play.auto_best"),
        tr(lang, "settings.play.auto_best_desc"),
        &mut auto_best,
        accent,
    ) {
        app.settings_page.harbor.play_behavior = if auto_best {
            "auto_best".to_owned()
        } else {
            "ask_source".to_owned()
        };
        act.harbor_changed = true;
    }

    let quality_opts = [
        (PreferredQuality::Auto, tr(lang, "settings.play.quality_auto")),
        (PreferredQuality::Uhd4k, tr(lang, "settings.play.quality_4k")),
        (PreferredQuality::Qhd1440p, tr(lang, "settings.play.quality_1440p")),
        (PreferredQuality::Fhd1080p, tr(lang, "settings.play.quality_1080p")),
        (PreferredQuality::Hd720p, tr(lang, "settings.play.quality_720p")),
    ];
    if harbor_dropdown_row(
        ui,
        "default_stream_quality_dd",
        tr(lang, "settings.play.default_quality"),
        tr(lang, "settings.play.default_quality_desc"),
        &mut app.store.settings.preferred_quality,
        &quality_opts,
    ) {
        act.user_settings_changed = true;
    }

    let screen_cap_desc = match crate::app::detected_screen_resolution_px(ui.ctx()) {
        Some((w, h)) => {
            let max_tier = crate::ladder::max_tier_for_screen_pixels(w, h);
            let tier_desc = match max_tier {
                crate::ladder::QualityTier::Uhd4k => tr(lang, "settings.playback.match_screen_4k"),
                crate::ladder::QualityTier::Qhd1440 => tr(lang, "settings.playback.match_screen_2k"),
                _ => tr(lang, "settings.playback.match_screen_1080p"),
            };
            format!(
                "{} {w}×{h} — {tier_desc}",
                tr(lang, "settings.playback.match_screen_prefix")
            )
        }
        None => tr(lang, "settings.playback.match_screen_unknown").to_owned(),
    };
    if harbor_toggle_row(
        ui,
        tr(lang, "settings.playback.match_screen"),
        &screen_cap_desc,
        &mut app.settings_page.harbor.auto_cap_quality_to_screen,
        accent,
    ) {
        act.harbor_changed = true;
    }

    let cur_step = app.store.seek_step_secs();
    if let Some(new_step) = render_seek_step_selector_localized(ui, cur_step, lang) {
        app.store.settings.seek_step_secs = new_step;
        act.user_settings_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.hardware_decoding"),
        tr(lang, "settings.play.hwdec_desc"),
        &mut app.store.settings.hwdec,
        accent,
    ) {
        act.user_settings_changed = true;
        act.hwdec_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.auto_play_next"),
        tr(lang, "settings.play.auto_play_next_desc"),
        &mut app.store.settings.auto_play_next,
        accent,
    ) {
        act.user_settings_changed = true;
    }
}

fn render_card_intros_up_next(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.intros.show_skip"),
        tr(lang, "settings.intros.show_skip_desc"),
        &mut app.settings_page.harbor.show_skip_button,
        accent,
    ) {
        act.harbor_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.intros.auto_skip_intros"),
        tr(lang, "settings.intros.auto_skip_intros_desc"),
        &mut app.settings_page.harbor.auto_skip_intros,
        accent,
    ) {
        act.harbor_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.intros.auto_skip_recaps"),
        tr(lang, "settings.intros.auto_skip_recaps_desc"),
        &mut app.settings_page.harbor.auto_skip_recaps,
        accent,
    ) {
        act.harbor_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.intros.auto_skip_credits"),
        tr(lang, "settings.intros.auto_skip_credits_desc"),
        &mut app.settings_page.harbor.auto_skip_credits,
        accent,
    ) {
        act.harbor_changed = true;
    }

    let hide_opts: [(u32, &str); 5] = [
        (0, tr(lang, "settings.common.off")),
        (5, tr(lang, "settings.play.sec_5")),
        (10, tr(lang, "settings.play.sec_10")),
        (15, tr(lang, "settings.play.sec_15")),
        (30, tr(lang, "settings.play.sec_30")),
    ];
    if harbor_dropdown_row(
        ui,
        "auto_hide_skip_dd",
        tr(lang, "settings.intros.auto_hide_skip"),
        tr(lang, "settings.intros.auto_hide_skip_desc"),
        &mut app.settings_page.harbor.auto_hide_skip_secs,
        &hide_opts,
    ) {
        act.harbor_changed = true;
    }

    harbor_flat_block_row(
        ui,
        tr(lang, "settings.intros.theintrodb_key"),
        tr(lang, "settings.intros.theintrodb_key_desc"),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                harbor_text_input(
                    ui,
                    "theintrodb_api_key",
                    &mut app.settings_page.theintrodb_key_input,
                    tr(lang, "settings.intros.theintrodb_hint"),
                    260.0,
                    true,
                );
                if harbor_white_pill_button(ui, tr(lang, "settings.common.apply_test")).clicked() {
                    let trimmed = app.settings_page.theintrodb_key_input.trim().to_owned();
                    app.settings_page.harbor.theintrodb_api_key = trimmed.clone();
                    act.harbor_changed = true;
                    act.emit(SettingsAction::TestTheIntroDbKey(trimmed));
                }
                if !app.settings_page.theintrodb_key_input.is_empty()
                    && harbor_ghost_pill_button(ui, tr(lang, "settings.common.clear")).clicked()
                {
                    app.settings_page.theintrodb_key_input.clear();
                    app.settings_page.harbor.theintrodb_api_key.clear();
                    app.settings_page.theintrodb_status = None;
                    act.harbor_changed = true;
                }
            });
            if let Some((ref msg, is_err)) = app.settings_page.theintrodb_status {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(msg)
                        .font(font_regular(12.0))
                        .color(if is_err {
                            Palette::ACCENT
                        } else {
                            Palette::EMERALD
                        }),
                );
            }
        },
    );

    let mut countdown = app.settings_page.harbor.next_ep_countdown_secs;
    let lbl = if countdown == 0 {
        tr(lang, "settings.intros.instant").to_owned()
    } else {
        format!("{countdown}s")
    };
    if harbor_slider_u32(
        ui,
        tr(lang, "settings.intros.next_ep_countdown"),
        tr(lang, "settings.intros.next_ep_countdown_desc"),
        &mut countdown,
        0..=30,
        &lbl,
        accent,
    ) {
        app.settings_page.harbor.next_ep_countdown_secs = countdown;
        act.harbor_changed = true;
    }
}

fn render_card_trailers(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.trailers.backdrop_autoplay"),
        tr(lang, "settings.trailers.backdrop_autoplay_desc"),
        &mut app.settings_page.harbor.detail_trailer_autoplay,
        accent,
    ) {
        act.harbor_changed = true;
    }

    let mut dwell = app.settings_page.harbor.hover_preview_dwell_ms;
    let dwell_lbl = format!("{dwell} ms");
    if harbor_slider_u32(
        ui,
        tr(lang, "settings.trailers.hover_dwell"),
        tr(lang, "settings.trailers.hover_dwell_desc"),
        &mut dwell,
        200..=1500,
        &dwell_lbl,
        accent,
    ) {
        app.settings_page.harbor.hover_preview_dwell_ms = dwell;
        act.harbor_changed = true;
    }
}

fn render_card_shaders_mpv(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    let presets: [(&str, &str); 6] = [
        ("auto", tr(lang, "settings.shaders.opt_auto")),
        ("off", tr(lang, "settings.common.off")),
        ("anime4k_fast", tr(lang, "settings.shaders.opt_anime4k_fast")),
        ("anime4k_high", tr(lang, "settings.shaders.opt_anime4k_high")),
        ("cinema_upscale", tr(lang, "settings.shaders.opt_cinema")),
        ("custom", tr(lang, "settings.shaders.opt_custom")),
    ];
    let mut cur_preset = presets
        .iter()
        .map(|(k, _)| *k)
        .find(|k| k.eq_ignore_ascii_case(&app.settings_page.harbor.shader_preset))
        .unwrap_or("auto");
    if harbor_dropdown_row(
        ui,
        "shader_preset_dd",
        tr(lang, "settings.shaders.preset"),
        tr(lang, "settings.shaders.preset_desc"),
        &mut cur_preset,
        &presets,
    ) {
        app.settings_page.harbor.shader_preset = cur_preset.to_owned();
        act.harbor_changed = true;
    }

    let path_label = if app.settings_page.harbor.custom_shader_path.trim().is_empty() {
        tr(lang, "settings.shaders.no_custom_glsl").to_owned()
    } else {
        app.settings_page.harbor.custom_shader_path.clone()
    };
    harbor_flat_row(
        ui,
        tr(lang, "settings.shaders.custom_glsl"),
        &path_label,
        150.0,
        |ui| {
            if harbor_ghost_pill_button(ui, tr(lang, "settings.shaders.browse_glsl")).clicked() {
                act.emit(SettingsAction::BrowseCustomShader);
            }
        },
    );

    harbor_flat_block_row(
        ui,
        tr(lang, "settings.shaders.mpv_flags"),
        tr(lang, "settings.shaders.mpv_flags_desc"),
        |ui| {
            let avail_w = ui.available_width().max(240.0);
            egui::Frame::new()
                .fill(INPUT_BG)
                .stroke(Stroke::new(1.0_f32, HARBOR_HAIRLINE))
                .corner_radius(CornerRadius::same(Radius::CONTROL))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width((avail_w - 20.0).max(200.0));
                    ui.add(
                        egui::TextEdit::multiline(&mut app.settings_page.custom_mpv_flags_input)
                            .id_salt("harbor_custom_mpv_flags")
                            .desired_rows(3)
                            .desired_width(f32::INFINITY)
                            .frame(false)
                            .font(egui::FontId::monospace(12.5))
                            .text_color(Palette::INK)
                            .hint_text("e.g. deband=yes\nscale=ewa_lanczossharp"),
                    );
                });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if harbor_white_pill_button(ui, tr(lang, "settings.common.apply")).clicked() {
                    let flags = app.settings_page.custom_mpv_flags_input.clone();
                    app.settings_page.harbor.custom_mpv_flags = flags.clone();
                    act.harbor_changed = true;
                    act.emit(SettingsAction::ApplyCustomMpvFlags(flags));
                }
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(tr(lang, "settings.shaders.mpv_flags_note"))
                        .font(font_regular(11.5))
                        .color(Palette::INK_MUTED),
                );
            });
        },
    );
}

fn render_card_picture_adjustments(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    let mut br = app.settings_page.harbor.pic_brightness;
    let br_lbl = format!("{br:+}");
    if harbor_slider_i32(
        ui,
        tr(lang, "settings.pic.brightness"),
        tr(lang, "settings.pic.brightness_desc"),
        &mut br,
        -50..=50,
        &br_lbl,
        accent,
    ) {
        app.settings_page.harbor.pic_brightness = br;
        act.harbor_changed = true;
    }

    let mut co = app.settings_page.harbor.pic_contrast;
    let co_lbl = format!("{co:+}");
    if harbor_slider_i32(
        ui,
        tr(lang, "settings.pic.contrast"),
        tr(lang, "settings.pic.contrast_desc"),
        &mut co,
        -50..=50,
        &co_lbl,
        accent,
    ) {
        app.settings_page.harbor.pic_contrast = co;
        act.harbor_changed = true;
    }

    let mut sa = app.settings_page.harbor.pic_saturation;
    let sa_lbl = format!("{sa:+}");
    if harbor_slider_i32(
        ui,
        tr(lang, "settings.pic.saturation"),
        tr(lang, "settings.pic.saturation_desc"),
        &mut sa,
        -50..=50,
        &sa_lbl,
        accent,
    ) {
        app.settings_page.harbor.pic_saturation = sa;
        act.harbor_changed = true;
    }

    let mut ga = app.settings_page.harbor.pic_gamma;
    let ga_lbl = format!("{ga:+}");
    if harbor_slider_i32(
        ui,
        tr(lang, "settings.pic.gamma"),
        tr(lang, "settings.pic.gamma_desc"),
        &mut ga,
        -50..=50,
        &ga_lbl,
        accent,
    ) {
        app.settings_page.harbor.pic_gamma = ga;
        act.harbor_changed = true;
    }
}

fn render_card_audio(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    let mut vol = app.settings_page.harbor.default_volume;
    let vol_lbl = format!("{vol}%");
    if harbor_slider_u32(
        ui,
        tr(lang, "settings.audio.default_volume"),
        tr(lang, "settings.audio.default_volume_desc"),
        &mut vol,
        0..=100,
        &vol_lbl,
        accent,
    ) {
        app.settings_page.harbor.default_volume = vol;
        act.harbor_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.audio.hdmi_passthrough"),
        tr(lang, "settings.audio.hdmi_passthrough_desc"),
        &mut app.settings_page.harbor.audio_passthrough,
        accent,
    ) {
        act.harbor_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.audio.night_mode"),
        tr(lang, "settings.audio.night_mode_desc"),
        &mut app.settings_page.harbor.audio_night_mode,
        accent,
    ) {
        act.harbor_changed = true;
    }
}

fn render_card_osd_controls(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    let mut osd = app.settings_page.harbor.osd_hide_delay_ms;
    let osd_lbl = format!("{:.1}s", osd as f32 / 1000.0);
    if harbor_slider_u32(
        ui,
        tr(lang, "settings.osd.hide_delay"),
        tr(lang, "settings.osd.hide_delay_desc"),
        &mut osd,
        1000..=8000,
        &osd_lbl,
        accent,
    ) {
        app.settings_page.harbor.osd_hide_delay_ms = osd;
        act.harbor_changed = true;
    }
}

// =============================================================================
// 3. Languages Pane (+ Live Visual Subtitle Preview Widget)
// =============================================================================

fn render_languages_pane(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    _sub_key: &str,
    col_w: f32,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    harbor_group_header(ui, tr(lang, "settings.grp.app_track_languages"));
    render_card_languages_tracks(app, ui, lang, accent, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.sub_priority_sync"));
    render_card_subtitle_priority_sync(app, ui, lang, accent, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.sub_style_preview"));
    render_card_subtitle_style(app, ui, col_w, lang, accent, act);
}

fn render_card_languages_tracks(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    let app_lang_opts: Vec<(&'static str, &'static str)> = AppLanguage::ALL
        .iter()
        .map(|l| (l.code(), l.display_name()))
        .collect();
    let mut cur_lang: &str = AppLanguage::from_code(&app.settings_page.harbor.app_language).code();
    if harbor_dropdown_row(
        ui,
        "app_language_dd",
        tr(lang, "settings.app_language"),
        tr(lang, "settings.app_language_desc"),
        &mut cur_lang,
        &app_lang_opts,
    ) {
        app.settings_page.harbor.app_language = cur_lang.to_owned();
        act.harbor_changed = true;
    }

    let profile_audio = app
        .store
        .active_profile()
        .map(|p| p.preferred_audio_lang.clone())
        .unwrap_or_else(|| tr(lang, "settings.lang.original").to_owned());
    harbor_flat_row(
        ui,
        tr(lang, "settings.audio_language"),
        tr(lang, "settings.audio_language_desc"),
        140.0,
        |ui| {
            harbor_pill_badge(ui, &profile_audio);
        },
    );

    let mut cur_sub_lang: Option<&str> = app
        .store
        .settings
        .last_subtitle_lang
        .as_deref()
        .and_then(|cur| {
            SUBTITLE_LANG_OPTIONS
                .iter()
                .filter_map(|(c, _)| *c)
                .find(|c| c.eq_ignore_ascii_case(cur))
        });
    let sub_lang_opts: Vec<(Option<&str>, &str)> = SUBTITLE_LANG_OPTIONS
        .iter()
        .map(|(code, key)| (*code, tr(lang, key)))
        .collect();
    if harbor_dropdown_row(
        ui,
        "subtitle_language_dd",
        tr(lang, "settings.subtitle_language"),
        tr(lang, "settings.subtitle_language_desc"),
        &mut cur_sub_lang,
        &sub_lang_opts,
    ) {
        app.store.settings.last_subtitle_lang = cur_sub_lang.map(str::to_owned);
        act.user_settings_changed = true;
    }

    render_subtitle_list_languages_picker(app, ui, accent, act);
}

fn render_subtitle_list_languages_picker(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    accent: Color32,
    act: &mut InternalActions,
) {
    let effective_country = app
        .settings_page
        .harbor
        .country_override
        .as_deref()
        .or(app.detected_country_code.as_deref())
        .map(str::to_owned);
    let detected_lang =
        velvet_core::models::country_code_to_subtitle_lang(effective_country.as_deref());
    let default_langs =
        velvet_core::models::default_subtitle_list_languages(effective_country.as_deref());
    let effective_langs = velvet_core::models::effective_subtitle_list_languages(
        app.settings_page.harbor.subtitle_list_languages.as_deref(),
        effective_country.as_deref(),
    );
    let is_custom = app.settings_page.harbor.subtitle_list_languages.is_some();

    // Order the default languages first, followed by the remaining catalog alphabetically.
    let mut ordered_items: Vec<(&'static str, &'static str)> = Vec::new();
    for code in &default_langs {
        if let Some(&entry) = velvet_core::models::SUBTITLE_LANGUAGE_CATALOG
            .iter()
            .find(|(c, _)| *c == code.as_str())
        {
            ordered_items.push(entry);
        }
    }
    let mut rest: Vec<(&'static str, &'static str)> =
        velvet_core::models::SUBTITLE_LANGUAGE_CATALOG
            .iter()
            .copied()
            .filter(|(c, _)| !ordered_items.iter().any(|(ec, _)| ec == c))
            .collect();
    rest.sort_by_key(|(_, name)| *name);
    ordered_items.extend(rest);

    let mut toggled_code: Option<&'static str> = None;
    let mut reset_clicked = false;

    harbor_flat_block_row(
        ui,
        "Subtitle list languages",
        "Choose which languages appear in the player's subtitle menu. Defaults to English, Japanese, Korean, Chinese, and your region.",
        |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("{} selected", effective_langs.len()))
                        .font(font_regular(12.0))
                        .color(Palette::INK_MUTED),
                );
                if is_custom {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let resp = ui.add(
                            egui::Button::new(
                                egui::RichText::new("Reset to defaults")
                                    .font(font_regular(12.0))
                                    .color(Palette::INK_SECONDARY),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE)
                            .frame(false),
                        );
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            reset_clicked = true;
                        }
                    });
                }
            });
            ui.add_space(8.0);

            let card_fill = Color32::from_rgb(16, 17, 21);
            let card_border = HARBOR_ROW_DIVIDER;
            egui::Frame::new()
                .fill(card_fill)
                .stroke(Stroke::new(1.0_f32, card_border))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    let avail_w = ui.available_width().max(200.0);
                    let cols = if avail_w >= 540.0 {
                        3
                    } else if avail_w >= 340.0 {
                        2
                    } else {
                        1
                    };
                    let col_gap = 10.0;
                    let row_gap = 4.0;
                    let cell_w = ((avail_w - col_gap * (cols as f32 - 1.0)) / cols as f32)
                        .floor()
                        .max(120.0);

                    let total_rows = ordered_items.len().div_ceil(cols);
                    for row_idx in 0..total_rows {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = col_gap;
                            for col_idx in 0..cols {
                                let idx = row_idx * cols + col_idx;
                                if let Some((code, name)) = ordered_items.get(idx).copied() {
                                    let checked = effective_langs
                                        .iter()
                                        .any(|c| c.eq_ignore_ascii_case(code));
                                    let is_region = detected_lang == Some(code)
                                        && !matches!(code, "en" | "ja" | "ko" | "zh");
                                    if harbor_checkbox_list_row(
                                        ui,
                                        name,
                                        if is_region { Some("Region") } else { None },
                                        checked,
                                        cell_w,
                                        accent,
                                    ) {
                                        toggled_code = Some(code);
                                    }
                                } else {
                                    ui.allocate_exact_size(
                                        Vec2::new(cell_w, 34.0),
                                        egui::Sense::hover(),
                                    );
                                }
                            }
                        });
                        if row_idx + 1 < total_rows {
                            ui.add_space(row_gap);
                        }
                    }
                });
        },
    );

    if reset_clicked {
        app.settings_page.harbor.subtitle_list_languages = None;
        act.harbor_changed = true;
    } else if let Some(code) = toggled_code {
        let mut next = effective_langs;
        if let Some(pos) = next.iter().position(|c| c.eq_ignore_ascii_case(code)) {
            next.remove(pos);
        } else {
            next.push(code.to_string());
        }
        app.settings_page.harbor.subtitle_list_languages = Some(next);
        act.harbor_changed = true;
    }
}

/// Clean multi-select checkbox row (16×16 rounded square checkbox + label + optional muted caption).
fn harbor_checkbox_list_row(
    ui: &mut egui::Ui,
    label: &str,
    caption: Option<&str>,
    checked: bool,
    width: f32,
    accent: Color32,
) -> bool {
    let row_h = 34.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, row_h), egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(7),
            Color32::from_rgba_unmultiplied(255, 255, 255, 11),
        );
    } else if checked {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(7),
            Color32::from_rgba_unmultiplied(255, 255, 255, 5),
        );
    }

    let box_size = 16.0;
    let box_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 8.0, rect.center().y - box_size * 0.5),
        Vec2::splat(box_size),
    );
    let box_radius = egui::CornerRadius::same(4);

    if checked {
        ui.painter().rect_filled(box_rect, box_radius, accent);
        // High-contrast checkmark (dark ink on light accents like Crisp White, white otherwise).
        let p1 = Pos2::new(box_rect.left() + 3.8, box_rect.center().y + 0.3);
        let p2 = Pos2::new(box_rect.left() + 6.7, box_rect.bottom() - 4.2);
        let p3 = Pos2::new(box_rect.right() - 3.5, box_rect.top() + 4.4);
        let check_stroke = Stroke::new(1.9_f32, crate::theme::accent_contrast_fg(accent));
        ui.painter().line_segment([p1, p2], check_stroke);
        ui.painter().line_segment([p2, p3], check_stroke);
    } else {
        let border_col = if resp.hovered() {
            Color32::from_rgb(138, 144, 158)
        } else {
            Color32::from_rgb(78, 82, 94)
        };
        ui.painter().rect_stroke(
            box_rect,
            box_radius,
            Stroke::new(1.5_f32, border_col),
            egui::StrokeKind::Inside,
        );
    }

    let text_x = box_rect.right() + 12.0;
    let text_col = if checked || resp.hovered() {
        Palette::INK
    } else {
        Palette::INK_MUTED
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_regular(13.5), text_col);
    let text_pos = Pos2::new(text_x, rect.center().y - galley.size().y * 0.5);
    let label_right = text_pos.x + galley.size().x;
    ui.painter().galley(text_pos, galley, text_col);

    if let Some(cap) = caption {
        let cap_galley =
            ui.painter()
                .layout_no_wrap(cap.to_owned(), font_regular(11.0), Palette::INK_MUTED);
        let cap_x = (rect.right() - cap_galley.size().x - 8.0).max(label_right + 8.0);
        let cap_pos = Pos2::new(cap_x, rect.center().y - cap_galley.size().y * 0.5);
        ui.painter().galley(cap_pos, cap_galley, Palette::INK_MUTED);
    }

    resp.clicked()
}

fn render_card_subtitle_priority_sync(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    let priority_opts: [(&str, &str); 3] = [
        ("opensubtitles_first", tr(lang, "settings.sub_prio.opensubtitles")),
        ("embedded_first", tr(lang, "settings.sub_prio.embedded")),
        ("local_first", tr(lang, "settings.sub_prio.local")),
    ];
    let mut cur_prio = priority_opts
        .iter()
        .map(|(k, _)| *k)
        .find(|k| k.eq_ignore_ascii_case(&app.settings_page.harbor.subtitle_source_priority))
        .unwrap_or("opensubtitles_first");
    if harbor_dropdown_row(
        ui,
        "sub_source_priority_dd",
        tr(lang, "settings.sub_prio.title"),
        tr(lang, "settings.sub_prio.desc"),
        &mut cur_prio,
        &priority_opts,
    ) {
        app.settings_page.harbor.subtitle_source_priority = cur_prio.to_owned();
        act.harbor_changed = true;
    }

    let mut offset = app.settings_page.harbor.default_sub_offset_ms;
    let offset_lbl = format!("{offset:+} ms");
    if harbor_slider_i32(
        ui,
        tr(lang, "settings.sub_prio.sync_offset"),
        tr(lang, "settings.sub_prio.sync_offset_desc"),
        &mut offset,
        -5000..=5000,
        &offset_lbl,
        accent,
    ) {
        app.settings_page.harbor.default_sub_offset_ms = offset;
        act.harbor_changed = true;
    }
}

fn render_card_subtitle_style(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    _col_w: f32,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    let open_dd_id = egui::Id::new("settings_sub_style_open_dropdown");
    let mut open_dd: Option<&'static str> = ui.ctx().data(|d| d.get_temp(open_dd_id)).flatten();
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        open_dd = None;
    }

    paint_hairline_divider(ui);
    ui.add_space(16.0);
    render_subtitle_live_preview_localized(ui, &app.settings_page.harbor, lang);
    ui.add_space(16.0);
    paint_hairline_divider(ui);

    let mut font_sz = app.settings_page.harbor.sub_font_size;
    let font_sz_lbl = format!("{font_sz} px");
    if harbor_slider_u32(
        ui,
        tr(lang, "settings.sub_style.font_size"),
        tr(lang, "settings.sub_style.font_size_desc"),
        &mut font_sz,
        24..=64,
        &font_sz_lbl,
        accent,
    ) {
        app.settings_page.harbor.sub_font_size = font_sz;
        act.harbor_changed = true;
    }

    if harbor_glass_dropdown_row(
        ui,
        "font_style",
        &mut open_dd,
        tr(lang, "settings.sub_style.font_style"),
        tr(lang, "settings.sub_style.font_style_desc"),
        &mut app.settings_page.harbor.sub_font_style,
        &SUBTITLE_FONT_STYLE_OPTIONS,
        lang,
    ) {
        act.harbor_changed = true;
    }

    harbor_flat_block_row(
        ui,
        tr(lang, "settings.sub_style.color"),
        tr(lang, "settings.sub_style.color_desc"),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                for (name_key, hex) in SUBTITLE_COLOR_SWATCHES {
                    let active = app
                        .settings_page
                        .harbor
                        .sub_color
                        .eq_ignore_ascii_case(hex);
                    let col = parse_hex_color(hex).unwrap_or(Color32::WHITE);
                    if render_color_swatch_circle(
                        ui,
                        &format!("sub_col_{hex}"),
                        col,
                        active,
                        accent,
                        tr(lang, name_key),
                    )
                    .clicked()
                    {
                        app.settings_page.harbor.sub_color = hex.to_owned();
                        app.settings_page.custom_sub_color_input = hex.to_owned();
                        act.harbor_changed = true;
                    }
                }
                ui.add_space(6.0);
                let te = harbor_text_input(
                    ui,
                    "sub_color_hex",
                    &mut app.settings_page.custom_sub_color_input,
                    "#FFFFFF",
                    96.0,
                    false,
                );
                if te.changed()
                    && parse_hex_color(&app.settings_page.custom_sub_color_input).is_some()
                {
                    app.settings_page.harbor.sub_color = app
                        .settings_page
                        .custom_sub_color_input
                        .trim()
                        .to_uppercase();
                    act.harbor_changed = true;
                }
            });
        },
    );

    if harbor_segmented_pill_row(
        ui,
        "sub_alignment",
        tr(lang, "settings.sub_style.alignment"),
        tr(lang, "settings.sub_style.alignment_desc"),
        &mut app.settings_page.harbor.sub_alignment,
        &SUBTITLE_ALIGNMENT_OPTIONS,
        lang,
    ) {
        act.harbor_changed = true;
    }

    if harbor_glass_dropdown_row(
        ui,
        "edge_style",
        &mut open_dd,
        tr(lang, "settings.sub_style.edge_style"),
        tr(lang, "settings.sub_style.edge_style_desc"),
        &mut app.settings_page.harbor.sub_edge_style,
        &SUBTITLE_EDGE_STYLE_OPTIONS,
        lang,
    ) {
        act.harbor_changed = true;
    }

    let mut opacity = app.settings_page.harbor.sub_bg_opacity as u32;
    let opacity_lbl = format!("{opacity}%");
    if harbor_slider_u32(
        ui,
        tr(lang, "settings.sub_style.bg_opacity"),
        tr(lang, "settings.sub_style.bg_opacity_desc"),
        &mut opacity,
        0..=100,
        &opacity_lbl,
        accent,
    ) {
        app.settings_page.harbor.sub_bg_opacity = opacity.min(100) as u8;
        act.harbor_changed = true;
    }

    let mut outline = app.settings_page.harbor.sub_outline_size as u32;
    let outline_lbl = format!("{outline} px");
    if harbor_slider_u32(
        ui,
        tr(lang, "settings.sub_style.outline_size"),
        tr(lang, "settings.sub_style.outline_size_desc"),
        &mut outline,
        0..=5,
        &outline_lbl,
        accent,
    ) {
        app.settings_page.harbor.sub_outline_size = outline.min(5) as u8;
        act.harbor_changed = true;
    }

    let mut margin = app.settings_page.harbor.sub_vertical_margin;
    let margin_lbl = format!("{margin} px");
    if harbor_slider_u32(
        ui,
        tr(lang, "settings.sub_style.vertical_margin"),
        tr(lang, "settings.sub_style.vertical_margin_desc"),
        &mut margin,
        8..=120,
        &margin_lbl,
        accent,
    ) {
        app.settings_page.harbor.sub_vertical_margin = margin;
        act.harbor_changed = true;
    }

    ui.ctx().data_mut(|d| d.insert_temp(open_dd_id, open_dd));
}

#[allow(clippy::too_many_arguments)]
fn harbor_glass_dropdown_row(
    ui: &mut egui::Ui,
    dropdown_key: &'static str,
    open_dropdown: &mut Option<&'static str>,
    title: &str,
    subtitle: &str,
    current: &mut String,
    options: &[(&str, &'static str)],
    lang: &str,
) -> bool {
    let ctx = ui.ctx().clone();
    let mut changed = false;
    let current_label_key = options
        .iter()
        .find(|(val, _)| current.eq_ignore_ascii_case(val))
        .map(|(_, key)| *key)
        .unwrap_or_else(|| options[0].1);
    let current_label = tr(lang, current_label_key);

    let is_open = *open_dropdown == Some(dropdown_key);
    let trigger_id = egui::Id::new(("settings_glass_dd_trigger", dropdown_key));
    let mut trigger_rect = Rect::NOTHING;
    let mut trigger_clicked = false;

    harbor_flat_row(ui, title, subtitle, DROPDOWN_WIDTH, |ui| {
        let resp = paint_glass_dropdown_trigger(
            ui,
            trigger_id,
            current_label,
            is_open,
            DROPDOWN_WIDTH,
        );
        trigger_rect = resp.rect;
        trigger_clicked = resp.clicked();
    });

    if trigger_clicked {
        *open_dropdown = if is_open { None } else { Some(dropdown_key) };
    }

    let open_now = *open_dropdown == Some(dropdown_key);
    let anim_id = egui::Id::new(("settings_glass_dd_anim", dropdown_key));
    if open_now
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        *open_dropdown = None;
        glass_dropdown_snap_closed(&ctx, anim_id);
    }
    let open_now = *open_dropdown == Some(dropdown_key);
    let open_t = glass_dropdown_open_t(&ctx, anim_id, open_now);

    if open_t > 0.005 && trigger_rect != Rect::NOTHING {
        let screen = ctx.screen_rect();
        let popup_w = trigger_rect.width().max(DROPDOWN_WIDTH);
        let est_h = options.len() as f32 * 34.0 + 18.0;
        let popup_x = trigger_rect
            .left()
            .min((screen.right() - popup_w - 8.0).max(screen.left() + 8.0))
            .max(screen.left() + 8.0);
        let below_y = trigger_rect.bottom() + 6.0;
        let flipped_above = below_y + est_h > screen.bottom() - 8.0;
        let base_y = if flipped_above {
            (trigger_rect.top() - 6.0 - est_h).max(screen.top() + 8.0)
        } else {
            below_y
        };
        let slide_y = if is_reduced_motion(&ctx) {
            0.0
        } else if flipped_above {
            4.0 * (1.0 - open_t)
        } else {
            -4.0 * (1.0 - open_t)
        };
        let popup_y = base_y + slide_y;

        let area_resp = egui::Area::new(egui::Id::new(("settings_glass_dd_area", dropdown_key)))
            .order(egui::Order::Foreground)
            .interactable(open_now)
            .fixed_pos(Pos2::new(popup_x, popup_y))
            .show(&ctx, |ui| {
                glass_dropdown_frame(&ctx, open_t).show(ui, |ui| {
                    ui.multiply_opacity(open_t);
                    ui.set_width((popup_w - 16.0).max(160.0));
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for &(val, key) in options {
                        let selected = current.eq_ignore_ascii_case(val);
                        if paint_glass_dropdown_row(ui, tr(lang, key), selected, None).clicked()
                            && open_now
                        {
                            if !selected {
                                *current = val.to_owned();
                                changed = true;
                            }
                            *open_dropdown = None;
                        }
                    }
                });
            });

        if open_now
            && !trigger_clicked
            && ctx.input(|i| i.pointer.any_pressed())
            && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
            && !area_resp.response.rect.contains(pos)
            && !trigger_rect.contains(pos)
        {
            *open_dropdown = None;
        }
    }

    changed
}

fn harbor_segmented_pill_row(
    ui: &mut egui::Ui,
    id_salt: &str,
    title: &str,
    subtitle: &str,
    current: &mut String,
    options: &[(&str, &'static str)],
    lang: &str,
) -> bool {
    let mut changed = false;
    let control_w = 240.0_f32;
    harbor_flat_row(ui, title, subtitle, control_w, |ui| {
        let ctx = ui.ctx().clone();
        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
        let (track_rect, _) =
            ui.allocate_exact_size(Vec2::new(control_w, 34.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(track_rect, CornerRadius::same(10), HARBOR_SURFACE);

        let pad = 3.0_f32;
        let inner = track_rect.shrink(pad);
        let count = options.len().max(1) as f32;
        let seg_w = inner.width() / count;
        let reduced = is_reduced_motion(&ctx);

        let active_idx = options
            .iter()
            .position(|(val, _)| current.eq_ignore_ascii_case(val))
            .unwrap_or(0);
        let target_pill_x = inner.left() + active_idx as f32 * seg_w;
        let pill_x = ctx.animate_value_with_time(
            egui::Id::new((id_salt, "active_pill_x")),
            target_pill_x,
            if reduced { 0.0 } else { 0.16 },
        );
        let active_pill_rect =
            Rect::from_min_size(Pos2::new(pill_x, inner.top()), Vec2::new(seg_w, inner.height()));
        ui.painter()
            .rect_filled(active_pill_rect, CornerRadius::same(7), HARBOR_WHITE_PILL);

        for (idx, &(val, key)) in options.iter().enumerate() {
            let seg_rect = Rect::from_min_size(
                Pos2::new(inner.left() + idx as f32 * seg_w, inner.top()),
                Vec2::new(seg_w, inner.height()),
            );
            let seg_id = ui.make_persistent_id((id_salt, val));
            let resp = ui.interact(seg_rect, seg_id, egui::Sense::click());
            let active = idx == active_idx;
            let hov = animate_exp_bool(&ctx, seg_id.with("hov"), resp.hovered(), 20.0, 14.0, dt);
            let prs = if reduced {
                0.0
            } else {
                animate_exp_bool(
                    &ctx,
                    seg_id.with("prs"),
                    resp.is_pointer_button_down_on(),
                    28.0,
                    22.0,
                    dt,
                )
            };
            let draw_rect =
                Rect::from_center_size(seg_rect.center(), seg_rect.size() * (1.0 - 0.03 * prs));

            if !active && hov > 0.005 {
                let hover_fill = lerp_color(Color32::TRANSPARENT, HARBOR_SURFACE_HOVER, hov);
                ui.painter()
                    .rect_filled(draw_rect, CornerRadius::same(7), hover_fill);
            }

            let text_col = if active {
                HARBOR_WHITE_PILL_TEXT
            } else {
                lerp_color(Palette::INK_SECONDARY, Palette::INK, hov)
            };
            ui.painter().text(
                draw_rect.center(),
                egui::Align2::CENTER_CENTER,
                tr(lang, key),
                if active {
                    font_bold(12.5)
                } else {
                    font_regular(12.5)
                },
                text_col,
            );

            if resp.has_focus() {
                paint_focus_ring(ui.painter(), seg_rect, 7.0, HARBOR_WHITE_PILL);
            }
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() && !active {
                *current = val.to_owned();
                changed = true;
            }
        }
    });
    changed
}

/// Interactive 16:9 movie-frame preview widget rendering live subtitle typography,
/// color, backdrop opacity, outline stroke, and bottom vertical margin.
#[cfg(test)]
pub(crate) fn render_subtitle_live_preview(ui: &mut egui::Ui, harbor: &HarborSettings) {
    render_subtitle_live_preview_localized(ui, harbor, "en");
}

pub(crate) fn render_subtitle_live_preview_localized(
    ui: &mut egui::Ui,
    harbor: &HarborSettings,
    lang: &str,
) {
    let avail_w = ui.available_width().max(260.0);
    let preview_h = (avail_w * 0.34).clamp(150.0, 220.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, preview_h), egui::Sense::hover());

    let painter = ui.painter().with_clip_rect(rect);
    // Cinema frame matte background with subtle simulated horizon glow
    painter.rect_filled(rect, CornerRadius::same(Radius::CARD), Color32::from_rgb(14, 16, 22));
    let upper = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.center().y + 12.0));
    painter.rect_filled(
        upper,
        CornerRadius {
            nw: Radius::CARD,
            ne: Radius::CARD,
            sw: 0,
            se: 0,
        },
        Color32::from_rgb(20, 24, 34),
    );
    // Subtle horizon spotlight ellipse for contrast testing
    painter.circle_filled(
        Pos2::new(rect.center().x, rect.top() + rect.height() * 0.42),
        rect.width() * 0.24,
        Color32::from_rgba_unmultiplied(120, 140, 180, 22),
    );

    // Subtle 16:9 corner label
    let tag_g = painter.layout_no_wrap(
        tr(lang, "settings.sub_style.live_preview").to_owned(),
        font_bold(10.0),
        HARBOR_GROUP_LABEL,
    );
    painter.galley(
        Pos2::new(rect.left() + 12.0, rect.top() + 10.0),
        tag_g,
        HARBOR_GROUP_LABEL,
    );

    let sub_color = parse_hex_color(&harbor.sub_color).unwrap_or(Color32::WHITE);
    let preview_font_px = (harbor.sub_font_size.clamp(24, 64) as f32 * 0.44).clamp(11.0, 28.0);
    let (font_id, italics, extra_letter_spacing) = match harbor.sub_font_style.as_str() {
        "mono" => (
            FontId::new(preview_font_px, FontFamily::Monospace),
            false,
            0.0_f32,
        ),
        "bold_sans" => (
            FontId::new(preview_font_px, FontFamily::Name("Bold".into())),
            false,
            0.0_f32,
        ),
        "serif" => (FontId::proportional(preview_font_px), true, 0.2_f32),
        "rounded" => (
            FontId::proportional((preview_font_px * 1.04).clamp(11.0, 29.0)),
            false,
            0.45_f32,
        ),
        _ => (FontId::proportional(preview_font_px), false, 0.0_f32),
    };
    let halign = match harbor.sub_alignment.as_str() {
        "left" => Align::LEFT,
        "right" => Align::RIGHT,
        _ => Align::Center,
    };
    let max_text_w = (rect.width() - 48.0).max(160.0);
    let sample_text = tr(lang, "settings.sub_style.sample_text");
    let layout_with_color = |color: Color32| {
        let mut job = egui::text::LayoutJob::single_section(
            sample_text.to_owned(),
            TextFormat {
                font_id: font_id.clone(),
                color,
                italics,
                extra_letter_spacing,
                ..Default::default()
            },
        );
        job.halign = halign;
        job.wrap.max_width = max_text_w;
        painter.layout_job(job)
    };
    let galley = layout_with_color(sub_color);

    let h_margin = 20.0_f32;
    let scaled_margin = (harbor.sub_vertical_margin.min(120) as f32 * 0.45)
        .clamp(6.0, (rect.height() - galley.size().y - 16.0).max(6.0));
    // Always keep the subtitle box horizontally centered in the preview;
    // `job.halign` aligns the lines inside the centered box.
    let min_left = rect.left() + h_margin;
    let max_left = rect.right() - h_margin - galley.size().x;
    let box_left = if max_left >= min_left {
        (rect.center().x - galley.size().x * 0.5).clamp(min_left, max_left)
    } else {
        rect.center().x - galley.size().x * 0.5
    };
    let box_top = (rect.bottom() - scaled_margin - galley.size().y).max(rect.top() + 26.0);
    let text_pos = Pos2::new(box_left - galley.rect.min.x, box_top - galley.rect.min.y);

    // Backdrop box opacity (0..=100)
    let opacity_pct = harbor.sub_bg_opacity.min(100);
    if opacity_pct > 0 {
        let bg_alpha = ((opacity_pct as f32 / 100.0) * 235.0).round() as u8;
        let bg_rect =
            Rect::from_min_size(Pos2::new(box_left, box_top), galley.size()).expand2(Vec2::new(12.0, 5.0));
        painter.rect_filled(
            bg_rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(0, 0, 0, bg_alpha),
        );
    }

    // Character edge style: none / outline / drop_shadow / raised / depressed
    match harbor.sub_edge_style.as_str() {
        "none" => {}
        "drop_shadow" => {
            let far_shadow = Color32::from_rgba_unmultiplied(0, 0, 0, 165);
            let near_shadow = Color32::from_rgba_unmultiplied(0, 0, 0, 215);
            painter.galley(
                text_pos + Vec2::new(1.8, 2.2),
                layout_with_color(far_shadow),
                far_shadow,
            );
            painter.galley(
                text_pos + Vec2::new(0.9, 1.2),
                layout_with_color(near_shadow),
                near_shadow,
            );
        }
        "raised" => {
            let highlight = Color32::from_rgba_unmultiplied(255, 255, 255, 145);
            let shadow = Color32::from_rgba_unmultiplied(0, 0, 0, 215);
            painter.galley(
                text_pos + Vec2::new(-1.0, -1.0),
                layout_with_color(highlight),
                highlight,
            );
            painter.galley(
                text_pos + Vec2::new(1.4, 1.4),
                layout_with_color(shadow),
                shadow,
            );
        }
        "depressed" => {
            let shadow = Color32::from_rgba_unmultiplied(0, 0, 0, 215);
            let highlight = Color32::from_rgba_unmultiplied(255, 255, 255, 145);
            painter.galley(
                text_pos + Vec2::new(-1.4, -1.4),
                layout_with_color(shadow),
                shadow,
            );
            painter.galley(
                text_pos + Vec2::new(1.0, 1.0),
                layout_with_color(highlight),
                highlight,
            );
        }
        _ => {
            let outline_px = harbor.sub_outline_size.min(5) as f32 * 0.65;
            if outline_px > 0.05 {
                let outline_col = Color32::from_rgba_unmultiplied(0, 0, 0, 230);
                let outline_galley = layout_with_color(outline_col);
                let offsets = [
                    Vec2::new(-outline_px, 0.0),
                    Vec2::new(outline_px, 0.0),
                    Vec2::new(0.0, -outline_px),
                    Vec2::new(0.0, outline_px),
                    Vec2::new(-outline_px * 0.7, -outline_px * 0.7),
                    Vec2::new(outline_px * 0.7, -outline_px * 0.7),
                    Vec2::new(-outline_px * 0.7, outline_px * 0.7),
                    Vec2::new(outline_px * 0.7, outline_px * 0.7),
                ];
                for off in offsets {
                    painter.galley(text_pos + off, outline_galley.clone(), outline_col);
                }
            }
        }
    }

    painter.galley(text_pos, galley, sub_color);

    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(Radius::CARD),
        Stroke::new(1.0_f32, HARBOR_HAIRLINE),
        egui::StrokeKind::Inside,
    );
}

// =============================================================================
// 4. Sources & Library Pane
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn render_sources_library_pane(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    _sub_key: &str,
    _col_w: f32,
    lang: &str,
    accent: Color32,
    dt: f32,
    act: &mut InternalActions,
) {
    harbor_group_header(ui, tr(lang, "settings.grp.debrid"));
    render_card_debrid(app, ui, lang, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.http.title"));
    render_card_http_backends(app, ui, lang, accent, dt, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.stream_filters"));
    render_card_stream_filters(app, ui, lang, accent, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.p2p"));
    render_card_p2p_engine(app, ui, lang, accent, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.library_cards"));
    render_card_library_cards(app, ui, lang, accent, act);
}

#[derive(Debug, Clone, Copy)]
struct HttpBackendPreset {
    label: &'static str,
    default_name: &'static str,
    kind: &'static str,
    prefill_url: &'static str,
    url_placeholder: &'static str,
}

const HTTP_BACKEND_PRESETS: [HttpBackendPreset; 6] = [
    HttpBackendPreset {
        label: "Custom Stremio Addon",
        default_name: "",
        kind: "Stremio HTTP",
        prefill_url: "",
        url_placeholder: "https://addon.example.com/manifest.json",
    },
    HttpBackendPreset {
        label: "PlavioHD",
        default_name: "PlavioHD (Multi · 4K/1080p)",
        kind: "Stremio HTTP",
        prefill_url: "https://hd.plavio.site/%7B%22multi%22%3A%22on%22%2C%22en%22%3A%22on%22%2C%22plavioLangOnly%22%3A%22on%22%2C%22plavioDedupeBest%22%3A%22on%22%7D",
        url_placeholder: "https://hd.plavio.site/manifest.json",
    },
    HttpBackendPreset {
        label: "HdHub",
        default_name: "HdHub (4K/1080p CDN)",
        kind: "Stremio HTTP",
        prefill_url: "https://hdhub.thevolecitor.qzz.io/eyJ0b3Jib3giOiJ1bnNldCIsInF1YWxpdGllcyI6IjIxNjBwLDEwODBwLDcyMHAiLCJzb3J0IjoiZGVzYyJ9",
        url_placeholder: "https://hdhub.thevolecitor.qzz.io/manifest.json",
    },
    HttpBackendPreset {
        label: "Hyper (MovieBox)",
        default_name: "Hyper (MovieBox CDN)",
        kind: "MovieBox",
        prefill_url: "https://hyper.stravo.site/local",
        url_placeholder: "https://hyper.stravo.site/local/manifest.json",
    },
    HttpBackendPreset {
        label: "Stravo II (MovieBox)",
        default_name: "Stravo II (MovieBox Backup)",
        kind: "MovieBox",
        prefill_url: "https://v2.stravo.site/local",
        url_placeholder: "https://v2.stravo.site/local/manifest.json",
    },
    HttpBackendPreset {
        label: "AIOStreams",
        default_name: "AIOStreams",
        kind: "AIOStreams",
        prefill_url: "",
        url_placeholder: "https://aiostreams.elfhosted.com/stremio/manifest.json",
    },
];

fn has_missing_builtin_http_backends(backends: &[velvet_core::HttpBackendConfig]) -> bool {
    let existing: std::collections::HashSet<String> = backends
        .iter()
        .map(|b| {
            velvet_core::normalize_addon_base_url(&b.url)
                .unwrap_or_else(|_| b.url.trim().to_owned())
                .to_ascii_lowercase()
        })
        .collect();
    velvet_core::builtin_http_backends().iter().any(|b| {
        let key = velvet_core::normalize_addon_base_url(&b.url)
            .unwrap_or_else(|_| b.url.clone())
            .to_ascii_lowercase();
        !existing.contains(&key)
    })
}

const HTTP_STATUS_AMBER: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);
const HTTP_STATUS_RED: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);

fn extract_backend_host(raw_url: &str) -> String {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .or_else(|| trimmed.strip_prefix("HTTPS://"))
        .or_else(|| trimmed.strip_prefix("HTTP://"))
        .unwrap_or(trimmed);
    let authority = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(without_scheme);
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(authority);
    host_port.trim().to_owned()
}

fn http_backend_subtitle_color(
    enabled: bool,
    status: Option<&HttpBackendStatus>,
) -> Color32 {
    if !enabled {
        return Palette::INK_MUTED;
    }
    match status {
        Some(HttpBackendStatus::Testing) => HTTP_STATUS_AMBER,
        Some(HttpBackendStatus::Offline { .. }) => HTTP_STATUS_RED,
        _ => Palette::INK_MUTED,
    }
}

fn format_http_backend_subtitle(
    backend: &HttpBackendConfig,
    status: Option<&HttpBackendStatus>,
    lang: &str,
) -> String {
    let host = if velvet_core::http_addon::is_native_backend_url(&backend.url) {
        tr(lang, "settings.http.native_route_host").to_owned()
    } else {
        extract_backend_host(&backend.url)
    };
    let status_text = if !backend.enabled {
        tr(lang, "settings.http.status_disabled").to_owned()
    } else {
        match status {
            Some(HttpBackendStatus::Ready { latency_ms, .. }) => {
                format!("{} · {}ms", tr(lang, "settings.http.status_ready"), latency_ms)
            }
            Some(HttpBackendStatus::Testing) => {
                tr(lang, "settings.http.status_testing").to_owned()
            }
            Some(HttpBackendStatus::Offline { .. }) => {
                tr(lang, "settings.http.status_offline").to_owned()
            }
            Some(HttpBackendStatus::Untested) | None => {
                tr(lang, "settings.http.status_untested").to_owned()
            }
        }
    };
    if host.is_empty() {
        status_text
    } else {
        format!("{host} · {status_text}")
    }
}

fn move_http_backend_up(backends: &mut [HttpBackendConfig], idx: usize) -> bool {
    if idx > 0 && idx < backends.len() {
        backends.swap(idx - 1, idx);
        true
    } else {
        false
    }
}

fn move_http_backend_down(backends: &mut [HttpBackendConfig], idx: usize) -> bool {
    if idx + 1 < backends.len() {
        backends.swap(idx, idx + 1);
        true
    } else {
        false
    }
}

fn remove_http_backend(backends: &mut Vec<HttpBackendConfig>, idx: usize) -> Option<String> {
    if idx < backends.len() {
        Some(backends.remove(idx).id)
    } else {
        None
    }
}

fn add_http_backend_validated(
    backends: &mut Vec<HttpBackendConfig>,
    name: &str,
    raw_url: &str,
    kind: &str,
    seq: &mut u64,
) -> Result<HttpBackendConfig, String> {
    let trimmed_url = raw_url.trim();
    if trimmed_url.is_empty() {
        return Err("Addon URL cannot be empty.".to_owned());
    }
    let normalized = normalize_addon_base_url(trimmed_url).map_err(|e| e.to_string())?;
    let host = extract_backend_host(&normalized);
    let slug: String = host
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .take(24)
        .collect();
    let slug = slug.trim_matches('_');
    let slug = if slug.is_empty() { "addon" } else { slug };

    let mut id = format!("http_{}_{}", slug, *seq);
    *seq = seq.saturating_add(1);
    while backends.iter().any(|b| b.id == id) {
        id = format!("http_{}_{}", slug, *seq);
        *seq = seq.saturating_add(1);
    }

    let display_name = if name.trim().is_empty() {
        if host.is_empty() {
            "Custom Stremio Addon".to_owned()
        } else {
            host
        }
    } else {
        name.trim().to_owned()
    };

    let kind_str = if kind.trim().is_empty() {
        "Stremio HTTP".to_owned()
    } else {
        kind.trim().to_owned()
    };

    let cfg = HttpBackendConfig {
        id,
        name: display_name,
        url: normalized,
        kind: kind_str,
        enabled: true,
    };
    backends.push(cfg.clone());
    Ok(cfg)
}

fn render_card_http_backends(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    dt: f32,
    act: &mut InternalActions,
) {
    render_http_backends_panel(
        ui,
        &mut app.settings_page.harbor,
        &mut app.settings_page.http_ladder,
        &app.http_backend_status,
        lang,
        accent,
        dt,
        act,
    );
}

const HTTP_COMPOSER_BG: Color32 = Color32::from_rgb(20, 20, 25);
const HTTP_CARD_BG: Color32 = Color32::from_rgb(21, 21, 26);
const HTTP_CARD_BG_HOVER: Color32 = Color32::from_rgb(27, 27, 33);
const HTTP_INPUT_BG: Color32 = Color32::from_rgb(12, 12, 16);
const HTTP_ADD_TRIGGER_BG: Color32 = Color32::from_rgb(22, 22, 28);
const HTTP_ADD_TRIGGER_HOVER: Color32 = Color32::from_rgb(30, 30, 38);
const HTTP_CHIP_ACTIVE_BG: Color32 = Color32::from_rgba_premultiplied(40, 40, 46, 40);
const HTTP_CHIP_IDLE_BG: Color32 = Color32::from_rgba_premultiplied(16, 16, 20, 16);
const HTTP_CHIP_HOVER_BG: Color32 = Color32::from_rgba_premultiplied(28, 28, 34, 28);
const HTTP_SECONDARY_BTN_BG: Color32 = Color32::from_rgba_premultiplied(22, 22, 26, 22);
const HTTP_SECONDARY_BTN_HOVER: Color32 = Color32::from_rgba_premultiplied(36, 36, 42, 36);
const HTTP_ACTION_PILL_BG: Color32 = Color32::from_rgba_premultiplied(20, 20, 24, 20);
const HTTP_ACTION_PILL_HOVER: Color32 = Color32::from_rgba_premultiplied(34, 34, 40, 34);
const HTTP_BADGE_IDLE_BG: Color32 = Color32::from_rgba_premultiplied(28, 28, 34, 28);
const HTTP_KIND_PILL_BG: Color32 = Color32::from_rgba_premultiplied(26, 26, 32, 26);
const HTTP_REMOVE_TEXT: Color32 = Color32::from_rgb(239, 118, 118);
const HTTP_REMOVE_TEXT_HOVER: Color32 = Color32::from_rgb(248, 113, 113);

fn http_borderless_text_input(
    ui: &mut egui::Ui,
    id_salt: &str,
    buf: &mut String,
    hint: &str,
    password: bool,
) -> egui::Response {
    let outer_w = ui.available_width().max(180.0);
    let inner_w = (outer_w - 24.0).max(120.0);
    let frame_resp = egui::Frame::new()
        .fill(HTTP_INPUT_BG)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.add_sized(
                Vec2::new(inner_w, 22.0),
                egui::TextEdit::singleline(buf)
                    .id_salt(id_salt)
                    .password(password)
                    .frame(false)
                    .vertical_align(egui::Align::Center)
                    .font(font_regular(12.5))
                    .text_color(Palette::INK)
                    .hint_text(
                        egui::RichText::new(hint)
                            .font(font_regular(12.5))
                            .color(Palette::INK_MUTED),
                    ),
            )
        });
    if frame_resp.inner.has_focus() {
        ui.painter().rect_stroke(
            frame_resp.response.rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 45)),
            egui::StrokeKind::Inside,
        );
    }
    frame_resp.inner
}

fn http_primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let font = font_bold(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), HARBOR_WHITE_PILL_TEXT);
    let size = Vec2::new((galley.size().x + 32.0).max(96.0), 36.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let pressed = resp.is_pointer_button_down_on();
    let visual_rect = if pressed {
        Rect::from_center_size(rect.center(), rect.size() * 0.97)
    } else {
        rect
    };
    let bg = if pressed {
        Color32::from_rgb(220, 220, 226)
    } else if resp.hovered() {
        Color32::from_rgb(235, 235, 240)
    } else {
        Palette::INK
    };
    let painter = ui.painter();
    painter.rect_filled(visual_rect, CornerRadius::same(8), bg);
    painter.text(
        visual_rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        HARBOR_WHITE_PILL_TEXT,
    );
    if resp.has_focus() {
        paint_focus_ring(painter, rect, 8.0, HARBOR_WHITE_PILL);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn http_secondary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let font = font_bold(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Palette::INK);
    let size = Vec2::new((galley.size().x + 32.0).max(96.0), 36.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let bg = if resp.hovered() {
        HTTP_SECONDARY_BTN_HOVER
    } else {
        HTTP_SECONDARY_BTN_BG
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), bg);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        Palette::INK,
    );
    if resp.has_focus() {
        paint_focus_ring(painter, rect, 8.0, HARBOR_WHITE_PILL);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn http_card_action_pill(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let enabled = ui.is_enabled();
    let font = font_bold(11.5);
    let text_col = if enabled {
        Palette::INK
    } else {
        Palette::INK_MUTED
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), text_col);
    let size = Vec2::new((galley.size().x + 24.0).max(72.0), 32.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let bg = if enabled && resp.hovered() {
        HTTP_ACTION_PILL_HOVER
    } else {
        HTTP_ACTION_PILL_BG
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), bg);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        text_col,
    );
    if enabled && resp.has_focus() {
        paint_focus_ring(painter, rect, 8.0, HARBOR_WHITE_PILL);
    }
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn http_remove_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let font = font_bold(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), HTTP_REMOVE_TEXT);
    let size = Vec2::new((galley.size().x + 20.0).max(68.0), 32.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(
            rect,
            CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(239, 68, 68, 22),
        );
    }
    let text_col = if resp.hovered() {
        HTTP_REMOVE_TEXT_HOVER
    } else {
        HTTP_REMOVE_TEXT
    };
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        text_col,
    );
    if resp.has_focus() {
        paint_focus_ring(painter, rect, 8.0, HARBOR_WHITE_PILL);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

const HTTP_LADDER_ROW_GAP: f32 = 8.0;
const HTTP_LADDER_DEFAULT_CARD_H: f32 = 68.0;
const HTTP_LADDER_DISPLACE_ANIM_SECS: f32 = 0.18;
const HTTP_LADDER_LIFT_ANIM_SECS: f32 = 0.14;
const HTTP_LADDER_LIFT_SCALE: f32 = 1.015;

#[derive(Clone, Copy, Debug)]
struct HttpLadderDragState {
    drag_idx: usize,
    drag_grab_offset_y: f32,
    drag_card_height: f32,
    drag_target_idx: usize,
    last_pointer_y: f32,
}

#[derive(Default)]
struct HttpCardInteraction {
    drag_started: bool,
    toggle_expand: bool,
    move_up: bool,
    move_down: bool,
    remove: bool,
}

/// Computes the live insertion index as the dragged card's vertical center crosses sibling centers.
fn compute_ladder_target_idx(drag_idx: usize, dragged_center_y: f32, base_rects: &[Rect]) -> usize {
    if base_rects.is_empty() {
        return 0;
    }
    let mut target = drag_idx.min(base_rects.len() - 1);
    for (i, r) in base_rects.iter().enumerate() {
        if i < drag_idx && dragged_center_y < r.center().y {
            target = target.min(i);
        } else if i > drag_idx && dragged_center_y > r.center().y {
            target = target.max(i);
        }
    }
    target
}

/// Computes the desired vertical displacement for a non-dragged sibling row `idx`.
fn compute_ladder_sibling_y_offset(
    idx: usize,
    drag_idx: usize,
    target_idx: usize,
    drag_card_height: f32,
    row_gap: f32,
) -> f32 {
    if drag_idx < target_idx && idx > drag_idx && idx <= target_idx {
        -(drag_card_height + row_gap)
    } else if drag_idx > target_idx && idx >= target_idx && idx < drag_idx {
        drag_card_height + row_gap
    } else {
        0.0
    }
}

/// Computes the live 0-based preview rank badge index for row `idx` during a reorder drag.
fn compute_ladder_preview_rank(idx: usize, active_drag: Option<(usize, usize)>) -> usize {
    let Some((drag_idx, target_idx)) = active_drag else {
        return idx;
    };
    if idx == drag_idx {
        target_idx
    } else if drag_idx < target_idx && idx > drag_idx && idx <= target_idx {
        idx - 1
    } else if drag_idx > target_idx && idx >= target_idx && idx < drag_idx {
        idx + 1
    } else {
        idx
    }
}

/// Computes the resting top Y coordinate for the recessed drop placeholder at `target_idx`.
fn compute_ladder_placeholder_top(
    drag_idx: usize,
    target_idx: usize,
    drag_card_height: f32,
    base_rects: &[Rect],
) -> f32 {
    if base_rects.is_empty() {
        return 0.0;
    }
    let clamped_target = target_idx.min(base_rects.len() - 1);
    if drag_idx < clamped_target {
        base_rects[clamped_target].bottom() - drag_card_height
    } else {
        base_rects[clamped_target].top()
    }
}

/// Paints a recessed translucent drop-target slot with a crisp dashed rounded outline.
fn paint_dashed_rounded_slot(
    painter: &egui::Painter,
    rect: Rect,
    rounding: f32,
    fill: Color32,
    stroke: Stroke,
) {
    let r = rounding.min(rect.width() * 0.5).min(rect.height() * 0.5);
    painter.rect_filled(rect, CornerRadius::same(r.round() as u8), fill);

    let dash = 7.0_f32;
    let gap = 5.0_f32;
    let step = dash + gap;

    // Top & bottom straight dashed runs
    let x_start = rect.left() + r;
    let x_end = rect.right() - r;
    let mut x = x_start;
    while x < x_end {
        let x2 = (x + dash).min(x_end);
        painter.line_segment([Pos2::new(x, rect.top()), Pos2::new(x2, rect.top())], stroke);
        painter.line_segment(
            [Pos2::new(x, rect.bottom()), Pos2::new(x2, rect.bottom())],
            stroke,
        );
        x += step;
    }

    // Left & right straight dashed runs
    let y_start = rect.top() + r;
    let y_end = rect.bottom() - r;
    let mut y = y_start;
    while y < y_end {
        let y2 = (y + dash).min(y_end);
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.left(), y2)],
            stroke,
        );
        painter.line_segment(
            [Pos2::new(rect.right(), y), Pos2::new(rect.right(), y2)],
            stroke,
        );
        y += step;
    }

    // Subtle rounded corner arcs (4 quadrants)
    let corners = [
        (Pos2::new(rect.left() + r, rect.top() + r), std::f32::consts::PI, 1.5 * std::f32::consts::PI),
        (Pos2::new(rect.right() - r, rect.top() + r), 1.5 * std::f32::consts::PI, 2.0 * std::f32::consts::PI),
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0, 0.5 * std::f32::consts::PI),
        (Pos2::new(rect.left() + r, rect.bottom() - r), 0.5 * std::f32::consts::PI, std::f32::consts::PI),
    ];
    for (center, a0, a1) in corners {
        let segs = 4;
        let pts: Vec<Pos2> = (0..=segs)
            .map(|k| {
                let a = a0 + (a1 - a0) * (k as f32 / segs as f32);
                Pos2::new(center.x + r * a.cos(), center.y + r * a.sin())
            })
            .collect();
        painter.add(egui::Shape::line(pts, stroke));
    }
}

#[allow(clippy::too_many_arguments)]
fn render_http_backend_card_contents(
    ui: &mut egui::Ui,
    idx: usize,
    display_rank: usize,
    total_len: usize,
    backend: &mut HttpBackendConfig,
    status: Option<&HttpBackendStatus>,
    is_expanded: bool,
    expand_t: f32,
    is_being_dragged: bool,
    drag_active: bool,
    is_floating_preview: bool,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) -> HttpCardInteraction {
    let ctx = ui.ctx().clone();
    let mut out = HttpCardInteraction::default();
    let can_drag = !is_floating_preview && total_len > 1;
    let id_prefix = if is_floating_preview {
        "floating_http_backend"
    } else {
        "http_backend"
    };

    ui.set_width(ui.available_width());

    // Collapsed / always-visible header row
    let mut toggle_clicked = false;
    let mut header_clicked = false;

    ui.horizontal(|ui| {
        let full_w = ui.available_width();
        let grip_w = 22.0_f32;
        let right_controls_w = 88.0_f32;
        let left_w = (full_w - grip_w - right_controls_w - 6.0).max(140.0);

        // Triple-strip burger drag handle on the left
        let (grip_rect, grip_resp) = ui.allocate_exact_size(
            Vec2::new(grip_w, 40.0),
            if can_drag {
                egui::Sense::drag()
            } else {
                egui::Sense::hover()
            },
        );
        if can_drag && grip_resp.drag_started() {
            out.drag_started = true;
        }
        if !is_floating_preview {
            if grip_resp.dragged() || is_being_dragged {
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            } else if grip_resp.hovered() && can_drag && !drag_active {
                ctx.set_cursor_icon(egui::CursorIcon::Grab);
            }
        }
        let grip_col = if is_being_dragged {
            accent
        } else if grip_resp.hovered() && can_drag && !drag_active {
            Palette::INK_SECONDARY
        } else {
            Palette::INK_MUTED
        };
        paint_icon(
            ui.painter(),
            Rect::from_center_size(grip_rect.center(), Vec2::splat(14.0)),
            Icon::GripLines,
            grip_col,
        );

        ui.add_space(6.0);

        let header_sense = if is_floating_preview {
            egui::Sense::hover()
        } else if total_len > 1 {
            egui::Sense::click_and_drag()
        } else {
            egui::Sense::click()
        };
        let (header_rect, header_resp) =
            ui.allocate_exact_size(Vec2::new(left_w, 40.0), header_sense);
        if can_drag && header_resp.drag_started() {
            out.drag_started = true;
        }
        if !is_floating_preview {
            if header_resp.dragged() || is_being_dragged {
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            } else if header_resp.hovered() && !drag_active {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if header_resp.clicked() && !drag_active {
                header_clicked = true;
            }
            if header_resp.has_focus() {
                paint_focus_ring(ui.painter(), header_rect, 8.0, HARBOR_WHITE_PILL);
            }
        }

        let painter = ui.painter();

        // Clean tabular priority chip reflecting live/preview rank
        let rank_rect = Rect::from_center_size(
            Pos2::new(header_rect.left() + 14.0, header_rect.center().y),
            Vec2::new(26.0, 22.0),
        );
        let is_primary = display_rank == 0 && backend.enabled;
        let rank_bg = if is_being_dragged {
            with_alpha(accent, 0.18)
        } else {
            HTTP_BADGE_IDLE_BG
        };
        let rank_fg = if is_primary || is_being_dragged {
            accent
        } else {
            Palette::INK_MUTED
        };
        painter.rect_filled(rank_rect, CornerRadius::same(6), rank_bg);
        painter.text(
            rank_rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("{:02}", display_rank + 1),
            font_bold(11.0),
            rank_fg,
        );

        // Name + type pill (top line) & host/status subtitle (bottom line)
        let text_left = header_rect.left() + 38.0;
        let name_str = if backend.name.trim().is_empty() {
            "Unnamed Backend"
        } else {
            backend.name.as_str()
        };
        let name_galley = painter.layout_no_wrap(
            name_str.to_owned(),
            font_bold(13.5),
            if backend.enabled {
                Palette::INK
            } else {
                Palette::INK_MUTED
            },
        );
        let name_pos = Pos2::new(text_left, header_rect.top() + 2.0);
        let name_w = name_galley.size().x;
        painter.galley(
            name_pos,
            name_galley,
            if backend.enabled {
                Palette::INK
            } else {
                Palette::INK_MUTED
            },
        );

        // Compact kind pill beside display name (borderless)
        let kind_label = if backend.kind.trim().is_empty() {
            "Stremio HTTP"
        } else {
            backend.kind.as_str()
        };
        let kind_galley = painter.layout_no_wrap(
            kind_label.to_owned(),
            font_bold(9.5),
            Palette::INK_SECONDARY,
        );
        let pill_w = kind_galley.size().x + 12.0;
        let pill_h = 18.0;
        let pill_left =
            (text_left + name_w + 8.0).min(header_rect.right() - pill_w - 4.0);
        if pill_left > text_left + name_w + 2.0 {
            let pill_rect = Rect::from_min_size(
                Pos2::new(pill_left, header_rect.top() + 2.5),
                Vec2::new(pill_w, pill_h),
            );
            painter.rect_filled(pill_rect, CornerRadius::same(6), HTTP_KIND_PILL_BG);
            painter.galley(
                Pos2::new(
                    pill_rect.center().x - kind_galley.size().x * 0.5,
                    pill_rect.center().y - kind_galley.size().y * 0.5,
                ),
                kind_galley,
                Palette::INK_SECONDARY,
            );
        }

        let subtitle = format_http_backend_subtitle(backend, status, lang);
        let sub_col = http_backend_subtitle_color(backend.enabled, status);
        let sub_galley = painter.layout_no_wrap(subtitle, font_regular(11.5), sub_col);
        painter.galley(
            Pos2::new(text_left, header_rect.top() + 22.0),
            sub_galley,
            sub_col,
        );

        // Right-aligned toggle + centered vector expand chevron
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (chev_rect, chev_resp) = ui.allocate_exact_size(
                Vec2::new(26.0, 26.0),
                if is_floating_preview {
                    egui::Sense::hover()
                } else {
                    egui::Sense::click()
                },
            );
            if !is_floating_preview {
                if chev_resp.hovered() && !drag_active {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if chev_resp.clicked() && !drag_active {
                    header_clicked = true;
                }
            }
            let chev_col = if (!is_floating_preview && chev_resp.hovered()) || is_expanded {
                Palette::INK
            } else {
                Palette::INK_SECONDARY
            };
            paint_icon(
                ui.painter(),
                Rect::from_center_size(chev_rect.center(), Vec2::splat(14.5)),
                if is_expanded {
                    Icon::ChevronUp
                } else {
                    Icon::ChevronDown
                },
                chev_col,
            );

            ui.add_space(6.0);
            if is_floating_preview {
                let mut enabled_copy = backend.enabled;
                let _ = harbor_toggle_switch_accent(ui, &mut enabled_copy, accent);
            } else {
                let prev_enabled = backend.enabled;
                let _ = harbor_toggle_switch_accent(ui, &mut backend.enabled, accent);
                if backend.enabled != prev_enabled {
                    toggle_clicked = true;
                }
            }
        });
    });

    if !is_floating_preview && toggle_clicked {
        act.harbor_changed = true;
    }
    if !is_floating_preview && header_clicked {
        out.toggle_expand = true;
    }

    // Inline expanded accordion
    if expand_t > 0.02 {
        let is_native = velvet_core::http_addon::is_native_backend_url(&backend.url);
        ui.add_space(12.0 * expand_t);
        paint_hairline_divider(ui);
        ui.add_space(12.0 * expand_t);

        if is_native {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(tr(lang, "settings.http.native_route_note"))
                        .font(font_regular(12.0))
                        .color(Palette::INK_SECONDARY),
                )
                .wrap(),
            );
        } else {
            ui.label(
                egui::RichText::new(tr(lang, "settings.http.display_name"))
                    .font(font_bold(11.5))
                    .color(Palette::INK_SECONDARY),
            );
            ui.add_space(6.0);
            let name_te = http_borderless_text_input(
                ui,
                &format!("{id_prefix}_name_{}", backend.id),
                &mut backend.name,
                "Nuvio Streams",
                false,
            );
            if !is_floating_preview && name_te.changed() {
                act.harbor_changed = true;
            }

            ui.add_space(12.0);
            ui.label(
                egui::RichText::new(tr(lang, "settings.http.addon_url"))
                    .font(font_bold(11.5))
                    .color(Palette::INK_SECONDARY),
            );
            ui.add_space(6.0);
            let url_te = http_borderless_text_input(
                ui,
                &format!("{id_prefix}_url_{}", backend.id),
                &mut backend.url,
                "https://addon.example.com/manifest.json",
                false,
            );
            if !is_floating_preview && url_te.changed() {
                act.harbor_changed = true;
            }
        }

        if let Some(HttpBackendStatus::Offline { error }) = status
            && !error.trim().is_empty()
        {
            ui.add_space(8.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(error.trim())
                        .font(font_regular(11.5))
                        .color(HTTP_STATUS_RED),
                )
                .wrap(),
            );
        }

        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_enabled_ui(idx > 0, |ui| {
                if http_card_action_pill(ui, tr(lang, "settings.http.move_up")).clicked()
                    && !is_floating_preview
                {
                    out.move_up = true;
                }
            });
            ui.add_space(6.0);
            ui.add_enabled_ui(idx + 1 < total_len, |ui| {
                if http_card_action_pill(ui, tr(lang, "settings.http.move_down")).clicked()
                    && !is_floating_preview
                {
                    out.move_down = true;
                }
            });
            ui.add_space(6.0);
            if http_card_action_pill(ui, tr(lang, "settings.http.test_connection")).clicked()
                && !is_floating_preview
            {
                act.test_http_backends
                    .push((backend.id.clone(), backend.url.clone()));
            }

            if !is_native {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if http_remove_button(ui, tr(lang, "settings.http.remove")).clicked()
                        && !is_floating_preview
                    {
                        out.remove = true;
                    }
                });
            }
        });
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn render_http_backends_panel(
    ui: &mut egui::Ui,
    harbor: &mut HarborSettings,
    composer: &mut HttpBackendComposerState,
    statuses: &HashMap<String, HttpBackendStatus>,
    lang: &str,
    accent: Color32,
    dt: f32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.http.enabled"),
        tr(lang, "settings.http.enabled_desc"),
        &mut harbor.http_streams_enabled,
        accent,
    ) {
        act.harbor_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.http.use_cdn_first"),
        tr(lang, "settings.http.use_cdn_first_desc"),
        &mut harbor.use_cdn_first,
        accent,
    ) {
        act.harbor_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.http.prefer_4k_debrid"),
        tr(lang, "settings.http.prefer_4k_debrid_desc"),
        &mut harbor.prefer_4k_debrid_over_http,
        accent,
    ) {
        act.harbor_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.http.auto_sort"),
        tr(lang, "settings.http.auto_sort_desc"),
        &mut harbor.http_auto_sort_by_latency,
        accent,
    ) {
        act.harbor_changed = true;
        if harbor.http_auto_sort_by_latency {
            act.http_auto_sort_turned_on = true;
        }
    }

    ui.add_space(18.0);
    harbor_group_header(ui, tr(lang, "settings.http.ladder_heading"));

    let total_len = harbor.http_backends.len();
    if total_len == 0 {
        if !composer.composer_open {
            egui::Frame::new()
                .fill(HTTP_COMPOSER_BG)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(12))
                .inner_margin(egui::Margin::symmetric(18, 16))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(tr(lang, "settings.http.empty"))
                                .font(font_regular(12.5))
                                .color(Palette::INK_MUTED),
                        )
                        .wrap(),
                    );
                });
        }
    } else {
        let ctx = ui.ctx().clone();
        let reduced = is_reduced_motion(&ctx);
        let mut pending_move_up: Option<usize> = None;
        let mut pending_move_down: Option<usize> = None;
        let mut pending_remove: Option<usize> = None;

        let drag_state_id = egui::Id::new("http_ladder_drag_state");
        let base_rects_id = egui::Id::new("http_ladder_base_rects");
        let lift_anim_id = egui::Id::new("http_ladder_drag_lift");
        let placeholder_y_id = egui::Id::new("http_ladder_placeholder_y");

        let mut active_drag: Option<HttpLadderDragState> =
            ctx.data(|d| d.get_temp(drag_state_id));
        if active_drag.is_some_and(|d| d.drag_idx >= total_len || total_len <= 1) {
            ctx.data_mut(|d| d.remove::<HttpLadderDragState>(drag_state_id));
            active_drag = None;
        }

        let prev_base_rects: Vec<Rect> = ctx
            .data(|d| d.get_temp::<Vec<Rect>>(base_rects_id))
            .unwrap_or_default();
        let pointer_y_opt = ctx.input(|i| i.pointer.interact_pos()).map(|p| p.y);

        // Update live target index before laying out rows so sibling displacement and
        // preview rank badges respond immediately on the current frame.
        if let Some(ref mut drag) = active_drag {
            if let Some(py) = pointer_y_opt {
                drag.last_pointer_y = py;
            }
            if prev_base_rects.len() == total_len {
                let ladder_top = prev_base_rects[0].top();
                let ladder_bottom = prev_base_rects[total_len - 1].bottom();
                let max_top = (ladder_bottom - drag.drag_card_height).max(ladder_top);
                let floating_top =
                    (drag.last_pointer_y - drag.drag_grab_offset_y).clamp(ladder_top, max_top);
                let dragged_center_y = floating_top + drag.drag_card_height * 0.5;
                drag.drag_target_idx =
                    compute_ladder_target_idx(drag.drag_idx, dragged_center_y, &prev_base_rects);
            }
            ctx.data_mut(|d| d.insert_temp(drag_state_id, *drag));
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);

            // Paint the recessed dashed drop-target slot behind sliding sibling cards
            if prev_base_rects.len() == total_len {
                let target_placeholder_top = compute_ladder_placeholder_top(
                    drag.drag_idx,
                    drag.drag_target_idx,
                    drag.drag_card_height,
                    &prev_base_rects,
                );
                let placeholder_y = ctx.animate_value_with_time(
                    placeholder_y_id,
                    target_placeholder_top,
                    if reduced {
                        0.0
                    } else {
                        HTTP_LADDER_DISPLACE_ANIM_SECS
                    },
                );
                let placeholder_rect = Rect::from_min_size(
                    Pos2::new(prev_base_rects[0].left(), placeholder_y),
                    Vec2::new(prev_base_rects[0].width(), drag.drag_card_height),
                );
                paint_dashed_rounded_slot(
                    ui.painter(),
                    placeholder_rect,
                    12.0,
                    Color32::from_rgba_unmultiplied(12, 12, 16, 128),
                    Stroke::new(1.25_f32, with_alpha(accent, 0.42)),
                );
            }
        }

        let ladder_w = ui.available_width();
        let mut base_rects: Vec<Rect> = Vec::with_capacity(total_len);
        let mut started_drag_this_frame: Option<(usize, Rect)> = None;
        let mut floating_card_snapshot: Option<(usize, HttpBackendConfig, bool, f32)> = None;

        for (idx, backend) in harbor.http_backends.iter_mut().enumerate() {
            let status = statuses.get(&backend.id);
            let is_expanded = composer
                .expanded_backend_id
                .as_deref()
                .is_some_and(|id| id == backend.id);
            let anim_id = egui::Id::new(("http_backend_accordion", &backend.id));
            let expand_t = if reduced {
                if is_expanded { 1.0 } else { 0.0 }
            } else {
                animate_exp_bool(&ctx, anim_id, is_expanded, 14.0, 14.0, dt)
            };

            let card_rect_id = egui::Id::new(("http_backend_card_rect", &backend.id));
            let offset_anim_id = egui::Id::new(("http_ladder_row_y_offset", &backend.id));
            let display_rank = compute_ladder_preview_rank(
                idx,
                active_drag.map(|d| (d.drag_idx, d.drag_target_idx)),
            );

            if let Some(drag) = active_drag {
                let slot_h = if idx == drag.drag_idx {
                    drag.drag_card_height
                } else {
                    prev_base_rects
                        .get(idx)
                        .map_or(HTTP_LADDER_DEFAULT_CARD_H, |r| r.height())
                };
                let (slot_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ladder_w, slot_h), egui::Sense::hover());
                base_rects.push(slot_rect);

                if idx == drag.drag_idx {
                    let _ = ctx.animate_value_with_time(offset_anim_id, 0.0, 0.0);
                    floating_card_snapshot =
                        Some((idx, backend.clone(), is_expanded, expand_t));
                } else {
                    let desired_y_offset = compute_ladder_sibling_y_offset(
                        idx,
                        drag.drag_idx,
                        drag.drag_target_idx,
                        drag.drag_card_height,
                        HTTP_LADDER_ROW_GAP,
                    );
                    let current_y_offset = ctx.animate_value_with_time(
                        offset_anim_id,
                        desired_y_offset,
                        if reduced {
                            0.0
                        } else {
                            HTTP_LADDER_DISPLACE_ANIM_SECS
                        },
                    );
                    let displaced_rect = slot_rect.translate(Vec2::new(0.0, current_y_offset));
                    let mut child_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(displaced_rect)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    egui::Frame::new()
                        .fill(HTTP_CARD_BG)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(egui::Margin::symmetric(14, 14))
                        .show(&mut child_ui, |ui| {
                            let _ = render_http_backend_card_contents(
                                ui,
                                idx,
                                display_rank,
                                total_len,
                                backend,
                                status,
                                is_expanded,
                                expand_t,
                                false,
                                true,
                                false,
                                lang,
                                accent,
                                act,
                            );
                        });
                }
            } else {
                let _ = ctx.animate_value_with_time(offset_anim_id, 0.0, 0.0);
                let card_hovered = ctx
                    .memory(|m| m.data.get_temp::<Rect>(card_rect_id))
                    .is_some_and(|r| ui.rect_contains_pointer(r));
                let card_fill = if card_hovered && !is_expanded {
                    HTTP_CARD_BG_HOVER
                } else {
                    HTTP_CARD_BG
                };

                let mut interaction = HttpCardInteraction::default();
                let card_frame = egui::Frame::new()
                    .fill(card_fill)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(egui::Margin::symmetric(14, 14))
                    .show(ui, |ui| {
                        interaction = render_http_backend_card_contents(
                            ui,
                            idx,
                            display_rank,
                            total_len,
                            backend,
                            status,
                            is_expanded,
                            expand_t,
                            false,
                            false,
                            false,
                            lang,
                            accent,
                            act,
                        );
                    });
                let rect = card_frame.response.rect;
                ctx.memory_mut(|m| m.data.insert_temp(card_rect_id, rect));
                base_rects.push(rect);

                if interaction.drag_started && total_len > 1 {
                    started_drag_this_frame = Some((idx, rect));
                }
                if interaction.toggle_expand {
                    if is_expanded {
                        composer.expanded_backend_id = None;
                    } else {
                        composer.expanded_backend_id = Some(backend.id.clone());
                    }
                }
                if interaction.move_up {
                    pending_move_up = Some(idx);
                }
                if interaction.move_down {
                    pending_move_down = Some(idx);
                }
                if interaction.remove {
                    pending_remove = Some(idx);
                }
            }

            ui.add_space(HTTP_LADDER_ROW_GAP);
        }

        ctx.data_mut(|d| d.insert_temp(base_rects_id, base_rects.clone()));

        // Begin drag on the exact frame the grip handle or row header crosses the drag threshold
        if let Some((drag_idx, rect)) = started_drag_this_frame {
            let py = pointer_y_opt.unwrap_or_else(|| rect.center().y);
            let grab_offset_y = (py - rect.top()).clamp(0.0, rect.height());
            let new_drag = HttpLadderDragState {
                drag_idx,
                drag_grab_offset_y: grab_offset_y,
                drag_card_height: rect.height(),
                drag_target_idx: drag_idx,
                last_pointer_y: py,
            };
            ctx.data_mut(|d| d.insert_temp(drag_state_id, new_drag));
            let _ = ctx.animate_value_with_time(lift_anim_id, 0.0, 0.0);
            let _ = ctx.animate_value_with_time(placeholder_y_id, rect.top(), 0.0);
            active_drag = Some(new_drag);
            ctx.request_repaint();
        }

        // Floating foreground lifted card & drop commit
        if let Some(drag) = active_drag {
            if let Some((snap_idx, mut snap_backend, snap_expanded, snap_expand_t)) =
                floating_card_snapshot
                && !base_rects.is_empty()
            {
                let lift_raw = ctx.animate_value_with_time(
                    lift_anim_id,
                    1.0,
                    if reduced {
                        0.0
                    } else {
                        HTTP_LADDER_LIFT_ANIM_SECS
                    },
                );
                let lift_t = if reduced {
                    1.0
                } else {
                    ease_out_quint(lift_raw)
                };
                let scale = 1.0 + (HTTP_LADDER_LIFT_SCALE - 1.0) * lift_t;

                let ladder_top = base_rects[0].top();
                let ladder_bottom = base_rects[base_rects.len() - 1].bottom();
                let ladder_left = base_rects[0].left();
                let card_w = base_rects[0].width();
                let max_top = (ladder_bottom - drag.drag_card_height).max(ladder_top);
                let floating_top =
                    (drag.last_pointer_y - drag.drag_grab_offset_y).clamp(ladder_top, max_top);

                let extra_w = card_w * (scale - 1.0);
                let extra_h = drag.drag_card_height * (scale - 1.0);
                let pad_x = (14.0 + extra_w * 0.5).round().clamp(14.0, 32.0) as i8;
                let pad_y = (14.0 + extra_h * 0.5).round().clamp(14.0, 32.0) as i8;
                let shadow_alpha = (145.0 * lift_t).round().clamp(0.0, 255.0) as u8;
                let status = statuses.get(&snap_backend.id);

                egui::Area::new(egui::Id::new("http_ladder_floating_card"))
                    .order(egui::Order::Foreground)
                    .interactable(false)
                    .constrain(false)
                    .fixed_pos(Pos2::new(
                        ladder_left - extra_w * 0.5,
                        floating_top - extra_h * 0.5,
                    ))
                    .show(&ctx, |ui| {
                        egui::Frame::new()
                            .fill(HTTP_CARD_BG_HOVER)
                            .stroke(Stroke::new(1.25_f32, with_alpha(accent, 0.72 * lift_t)))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(egui::Margin::symmetric(pad_x, pad_y))
                            .shadow(egui::epaint::Shadow {
                                offset: [0, 8],
                                blur: 24,
                                spread: 0,
                                color: Color32::from_black_alpha(shadow_alpha),
                            })
                            .show(ui, |ui| {
                                ui.set_width((card_w - 28.0).max(160.0));
                                let _ = render_http_backend_card_contents(
                                    ui,
                                    snap_idx,
                                    drag.drag_target_idx,
                                    total_len,
                                    &mut snap_backend,
                                    status,
                                    snap_expanded,
                                    snap_expand_t,
                                    true,
                                    true,
                                    true,
                                    lang,
                                    accent,
                                    act,
                                );
                            });
                    });
            }

            let released =
                ctx.input(|i| i.pointer.any_released() || !i.pointer.primary_down());
            if started_drag_this_frame.is_none() && released {
                ctx.data_mut(|d| d.remove::<HttpLadderDragState>(drag_state_id));
                let _ = ctx.animate_value_with_time(lift_anim_id, 0.0, 0.0);
                // Reset all sibling animation offsets to 0 instantly so committing the
                // reordered Vec never causes a post-drop double-jump.
                for b in &harbor.http_backends {
                    let row_offset_id = egui::Id::new(("http_ladder_row_y_offset", &b.id));
                    let _ = ctx.animate_value_with_time(row_offset_id, 0.0, 0.0);
                }
                if drag.drag_idx < harbor.http_backends.len()
                    && drag.drag_target_idx < harbor.http_backends.len()
                    && drag.drag_idx != drag.drag_target_idx
                {
                    let item = harbor.http_backends.remove(drag.drag_idx);
                    harbor.http_backends.insert(drag.drag_target_idx, item);
                    harbor.http_auto_sort_by_latency = false;
                    act.harbor_changed = true;
                }
            }
        }

        if let Some(idx) = pending_move_up
            && move_http_backend_up(&mut harbor.http_backends, idx)
        {
            harbor.http_auto_sort_by_latency = false;
            act.harbor_changed = true;
        }
        if let Some(idx) = pending_move_down
            && move_http_backend_down(&mut harbor.http_backends, idx)
        {
            harbor.http_auto_sort_by_latency = false;
            act.harbor_changed = true;
        }
        if let Some(idx) = pending_remove
            && let Some(removed_id) = remove_http_backend(&mut harbor.http_backends, idx)
        {
            if composer.expanded_backend_id.as_deref() == Some(removed_id.as_str()) {
                composer.expanded_backend_id = None;
            }
            act.clear_http_backend_status.push(removed_id);
            act.harbor_changed = true;
        }
    }

    // "+ Add backend" full-width trigger or inline composer card
    if total_len > 0 || !composer.composer_open {
        ui.add_space(8.0);
    }
    if !composer.composer_open {
        let missing_builtins = has_missing_builtin_http_backends(&harbor.http_backends);
        ui.horizontal(|ui| {
            let restore_w = if missing_builtins { 156.0 } else { 0.0 };
            let btn_w = (ui.available_width() - restore_w).max(160.0);
            let (btn_rect, btn_resp) =
                ui.allocate_exact_size(Vec2::new(btn_w, 40.0), egui::Sense::click());
            let bg = if btn_resp.hovered() {
                HTTP_ADD_TRIGGER_HOVER
            } else {
                HTTP_ADD_TRIGGER_BG
            };
            let painter = ui.painter();
            painter.rect_filled(btn_rect, CornerRadius::same(10), bg);
            painter.text(
                btn_rect.center(),
                egui::Align2::CENTER_CENTER,
                tr(lang, "settings.http.add_backend"),
                font_bold(13.0),
                Palette::INK,
            );
            if btn_resp.has_focus() {
                paint_focus_ring(painter, btn_rect, 10.0, HARBOR_WHITE_PILL);
            }
            if btn_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if btn_resp.clicked() {
                composer.composer_open = true;
                composer.validation_error = None;
                if composer.kind_input.trim().is_empty() {
                    composer.kind_input = "Stremio HTTP".to_owned();
                }
            }

            if missing_builtins {
                ui.add_space(8.0);
                if http_secondary_button(ui, "Restore built-in").clicked() {
                    let before_ids: std::collections::HashSet<String> =
                        harbor.http_backends.iter().map(|b| b.id.clone()).collect();
                    let added = velvet_core::merge_builtin_http_backends(&mut harbor.http_backends);
                    if added > 0 {
                        harbor.http_streams_enabled = true;
                        act.harbor_changed = true;
                        for b in &harbor.http_backends {
                            if !before_ids.contains(&b.id) {
                                act.test_http_backends.push((b.id.clone(), b.url.clone()));
                            }
                        }
                    }
                }
            }
        });
    } else {
        egui::Frame::new()
            .fill(HTTP_COMPOSER_BG)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::same(18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                ui.label(
                    egui::RichText::new(tr(lang, "settings.http.presets_label"))
                        .font(font_bold(11.0))
                        .color(HARBOR_GROUP_LABEL)
                        .extra_letter_spacing(1.2),
                );
                ui.add_space(10.0);

                ui.horizontal_wrapped(|ui| {
                    for preset in HTTP_BACKEND_PRESETS {
                        let selected = composer.kind_input == preset.kind
                            && (preset.default_name.is_empty()
                                || composer.name_input == preset.default_name);
                        let font = font_bold(11.5);
                        let galley = ui.painter().layout_no_wrap(
                            preset.label.to_owned(),
                            font.clone(),
                            Palette::INK,
                        );
                        let dot_extra = if selected { 12.0 } else { 0.0 };
                        let chip_size = Vec2::new(galley.size().x + 24.0 + dot_extra, 30.0);
                        let (chip_rect, chip_resp) =
                            ui.allocate_exact_size(chip_size, egui::Sense::click());
                        let chip_bg = if selected {
                            HTTP_CHIP_ACTIVE_BG
                        } else if chip_resp.hovered() {
                            HTTP_CHIP_HOVER_BG
                        } else {
                            HTTP_CHIP_IDLE_BG
                        };
                        let text_col = if selected || chip_resp.hovered() {
                            Palette::INK
                        } else {
                            Palette::INK_SECONDARY
                        };
                        let painter = ui.painter();
                        painter.rect_filled(chip_rect, CornerRadius::same(8), chip_bg);
                        if selected {
                            let dot_center =
                                Pos2::new(chip_rect.left() + 14.0, chip_rect.center().y);
                            painter.circle_filled(dot_center, 3.0, accent);
                            painter.text(
                                Pos2::new(chip_rect.left() + 23.0, chip_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                preset.label,
                                font,
                                text_col,
                            );
                        } else {
                            painter.text(
                                chip_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                preset.label,
                                font,
                                text_col,
                            );
                        }
                        if chip_resp.has_focus() {
                            paint_focus_ring(painter, chip_rect, 8.0, HARBOR_WHITE_PILL);
                        }
                        if chip_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if chip_resp.clicked() {
                            composer.name_input = preset.default_name.to_owned();
                            composer.kind_input = preset.kind.to_owned();
                            if !preset.prefill_url.is_empty() {
                                composer.url_input = preset.prefill_url.to_owned();
                            } else if HTTP_BACKEND_PRESETS
                                .iter()
                                .any(|p| p.prefill_url == composer.url_input.trim())
                            {
                                composer.url_input.clear();
                            }
                            composer.url_placeholder = preset.url_placeholder.to_owned();
                            composer.validation_error = None;
                        }
                        ui.add_space(6.0);
                    }
                });

                ui.add_space(16.0);

                ui.label(
                    egui::RichText::new(tr(lang, "settings.http.display_name"))
                        .font(font_bold(11.5))
                        .color(Palette::INK_SECONDARY),
                );
                ui.add_space(6.0);
                let _ = http_borderless_text_input(
                    ui,
                    "http_composer_name",
                    &mut composer.name_input,
                    "Nuvio Streams",
                    false,
                );

                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new(tr(lang, "settings.http.addon_url"))
                        .font(font_bold(11.5))
                        .color(Palette::INK_SECONDARY),
                );
                ui.add_space(6.0);
                let url_resp = http_borderless_text_input(
                    ui,
                    "http_composer_url",
                    &mut composer.url_input,
                    &composer.url_placeholder,
                    false,
                );
                if url_resp.changed() {
                    composer.validation_error = None;
                }

                if let Some(ref err) = composer.validation_error {
                    ui.add_space(8.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(err)
                                .font(font_regular(11.5))
                                .color(HTTP_STATUS_RED),
                        )
                        .wrap(),
                    );
                }

                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if http_primary_button(ui, tr(lang, "settings.http.add")).clicked() {
                        match add_http_backend_validated(
                            &mut harbor.http_backends,
                            &composer.name_input,
                            &composer.url_input,
                            &composer.kind_input,
                            &mut composer.next_seq,
                        ) {
                            Ok(new_cfg) => {
                                composer.name_input.clear();
                                composer.url_input.clear();
                                composer.kind_input = "Stremio HTTP".to_owned();
                                composer.validation_error = None;
                                composer.composer_open = false;
                                act.harbor_changed = true;
                                act.test_http_backends.push((new_cfg.id, new_cfg.url));
                            }
                            Err(msg) => {
                                composer.validation_error = Some(msg);
                            }
                        }
                    }
                    ui.add_space(8.0);
                    if http_secondary_button(ui, tr(lang, "profiles.cancel")).clicked() {
                        composer.composer_open = false;
                        composer.validation_error = None;
                    }
                });
            });
    }
}
fn render_card_debrid(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    let (prov_change, _key_edited, key_cleared) = render_debrid_controls_localized(
        ui,
        app.store.settings.debrid_provider.as_deref(),
        &mut app.debrid_api_key_input,
        lang,
    );
    if let Some(new_prov) = prov_change {
        app.store.settings.debrid_provider = new_prov;
        act.user_settings_changed = true;
    }
    if key_cleared {
        app.debrid_api_key_input.clear();
        app.store.settings.debrid_api_key = None;
        app.settings_page.debrid_test_status = None;
        act.user_settings_changed = true;
    }

    harbor_flat_row(
        ui,
        tr(lang, "settings.debrid.verify"),
        tr(lang, "settings.debrid.verify_desc"),
        180.0,
        |ui| {
            if harbor_white_pill_button(ui, tr(lang, "settings.debrid.test_save")).clicked() {
                let trimmed = app.debrid_api_key_input.trim().to_owned();
                app.store.settings.debrid_api_key = if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.clone())
                };
                act.user_settings_changed = true;
                act.emit(SettingsAction::TestAndSaveDebrid {
                    provider: app.store.settings.debrid_provider.clone(),
                    api_key: trimmed,
                });
            }
        },
    );

    if let Some((ref msg, is_err)) = app.settings_page.debrid_test_status {
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(msg)
                .font(font_regular(12.0))
                .color(if is_err {
                    Palette::ACCENT
                } else {
                    Palette::EMERALD
                }),
        );
    }
}

fn render_card_stream_filters(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.filters.exclude_cam"),
        tr(lang, "settings.filters.exclude_cam_desc"),
        &mut app.settings_page.harbor.exclude_cam_ts,
        accent,
    ) {
        act.harbor_changed = true;
    }

    let mut max_gb = app.settings_page.harbor.max_stream_gb;
    let max_lbl = if max_gb <= 0.05 {
        tr(lang, "settings.common.unlimited").to_owned()
    } else {
        format!("{max_gb:.0} GB")
    };
    if harbor_slider_f32(
        ui,
        tr(lang, "settings.filters.max_size"),
        tr(lang, "settings.filters.max_size_desc"),
        &mut max_gb,
        0.0..=80.0,
        &max_lbl,
        accent,
    ) {
        app.settings_page.harbor.max_stream_gb = if max_gb < 0.5 { 0.0 } else { max_gb.round() };
        act.harbor_changed = true;
    }

    let codecs: [(&str, &str); 4] = [
        ("auto", tr(lang, "settings.common.auto")),
        ("hevc", "HEVC"),
        ("av1", "AV1"),
        ("h264", "H.264"),
    ];
    let mut cur_codec = codecs
        .iter()
        .map(|(k, _)| *k)
        .find(|k| k.eq_ignore_ascii_case(&app.settings_page.harbor.prefer_codec))
        .unwrap_or("auto");
    if harbor_dropdown_row(
        ui,
        "prefer_codec_dd",
        tr(lang, "settings.filters.prefer_codec"),
        tr(lang, "settings.filters.prefer_codec_desc"),
        &mut cur_codec,
        &codecs,
    ) {
        app.settings_page.harbor.prefer_codec = cur_codec.to_owned();
        act.harbor_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.filters.prefer_hdr"),
        tr(lang, "settings.filters.prefer_hdr_desc"),
        &mut app.settings_page.harbor.prefer_hdr,
        accent,
    ) {
        act.harbor_changed = true;
    }
}

fn render_card_p2p_engine(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    let port_sub = if app.settings_page.harbor.p2p_port == 0 {
        tr(lang, "settings.p2p.listen_port_auto")
    } else {
        tr(lang, "settings.p2p.listen_port_custom")
    };
    harbor_flat_row(
        ui,
        tr(lang, "settings.p2p.listen_port"),
        port_sub,
        140.0,
        |ui| {
            let te = harbor_text_input(
                ui,
                "p2p_listen_port",
                &mut app.settings_page.p2p_port_input,
                tr(lang, "settings.p2p.listen_port_hint"),
                110.0,
                false,
            );
            if te.changed() {
                let trimmed = app.settings_page.p2p_port_input.trim();
                if trimmed.is_empty() {
                    app.settings_page.harbor.p2p_port = 0;
                    act.harbor_changed = true;
                } else if let Ok(port) = trimmed.parse::<u16>() {
                    app.settings_page.harbor.p2p_port = port;
                    act.harbor_changed = true;
                }
            }
        },
    );

    let mut conc = app.settings_page.harbor.p2p_max_concurrent;
    let conc_lbl = conc.to_string();
    if harbor_slider_u32(
        ui,
        tr(lang, "settings.p2p.max_concurrent"),
        tr(lang, "settings.p2p.max_concurrent_desc"),
        &mut conc,
        1..=8,
        &conc_lbl,
        accent,
    ) {
        app.settings_page.harbor.p2p_max_concurrent = conc;
        act.harbor_changed = true;
    }

    let mut peers = app.settings_page.harbor.p2p_peer_limit;
    let peers_lbl = peers.to_string();
    if harbor_slider_u32(
        ui,
        tr(lang, "settings.p2p.peer_limit"),
        tr(lang, "settings.p2p.peer_limit_desc"),
        &mut peers,
        16..=256,
        &peers_lbl,
        accent,
    ) {
        app.settings_page.harbor.p2p_peer_limit = peers;
        act.harbor_changed = true;
    }
}

fn render_card_library_cards(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.lib.show_imdb"),
        tr(lang, "settings.lib.show_imdb_desc"),
        &mut app.settings_page.harbor.show_imdb_badge,
        accent,
    ) {
        act.harbor_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.lib.show_tmdb"),
        tr(lang, "settings.lib.show_tmdb_desc"),
        &mut app.settings_page.harbor.show_tmdb_badge,
        accent,
    ) {
        act.harbor_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.lib.show_top10"),
        tr(lang, "settings.lib.show_top10_desc"),
        &mut app.settings_page.harbor.show_top10_row,
        accent,
    ) {
        act.harbor_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.lib.country_auto_detect"),
        tr(lang, "settings.lib.country_auto_detect_desc"),
        &mut app.settings_page.harbor.country_auto_detect,
        accent,
    ) {
        act.harbor_changed = true;
    }

    {
        let mut country_opts: Vec<(&str, &str)> =
            Vec::with_capacity(1 + velvet_core::country::COUNTRY_PRESETS.len());
        country_opts.push(("", tr(lang, "settings.lib.country_auto")));
        country_opts.extend_from_slice(velvet_core::country::COUNTRY_PRESETS);

        let mut cur_country: &str = app
            .settings_page
            .harbor
            .country_override
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|code| {
                country_opts
                    .iter()
                    .map(|(k, _)| *k)
                    .find(|k| k.eq_ignore_ascii_case(code))
            })
            .unwrap_or("");

        if harbor_dropdown_row(
            ui,
            "country_override_dd",
            tr(lang, "settings.lib.country_override"),
            tr(lang, "settings.lib.country_override_desc"),
            &mut cur_country,
            &country_opts,
        ) {
            app.settings_page.harbor.country_override = if cur_country.is_empty() {
                None
            } else {
                Some(cur_country.to_ascii_uppercase())
            };
            act.harbor_changed = true;
        }
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.lib.show_server_selector"),
        tr(lang, "settings.lib.show_server_selector_desc"),
        &mut app.store.settings.show_sources_in_detail,
        accent,
    ) {
        act.user_settings_changed = true;
    }

    harbor_flat_block_row(
        ui,
        tr(lang, "settings.lib.tmdb_key"),
        tr(lang, "settings.lib.tmdb_key_desc"),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                harbor_text_input(
                    ui,
                    "tmdb_api_key",
                    &mut app.settings_page.tmdb_key_input,
                    tr(lang, "settings.lib.tmdb_key_hint"),
                    260.0,
                    true,
                );
                if harbor_white_pill_button(ui, tr(lang, "settings.lib.apply_reload")).clicked() {
                    let trimmed = app.settings_page.tmdb_key_input.trim().to_owned();
                    app.settings_page.harbor.tmdb_api_key = trimmed.clone();
                    act.harbor_changed = true;
                    act.emit(SettingsAction::ApplyTmdbKey(trimmed));
                }
                if !app.settings_page.tmdb_key_input.is_empty()
                    && harbor_ghost_pill_button(ui, tr(lang, "settings.common.reset")).clicked()
                {
                    app.settings_page.tmdb_key_input.clear();
                    app.settings_page.harbor.tmdb_api_key.clear();
                    app.settings_page.tmdb_status = None;
                    act.harbor_changed = true;
                    act.emit(SettingsAction::ApplyTmdbKey(String::new()));
                }
            });
            if let Some((ref msg, is_err)) = app.settings_page.tmdb_status {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(msg)
                        .font(font_regular(12.0))
                        .color(if is_err {
                            Palette::ACCENT
                        } else {
                            Palette::EMERALD
                        }),
                );
            }
        },
    );

    let h_count = app.store.history.len();
    let w_count = app.store.watchlist.len();
    harbor_flat_block_row(
        ui,
        tr(lang, "settings.lib.local_history"),
        tr(lang, "settings.lib.local_history_desc"),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                if harbor_ghost_pill_button(
                    ui,
                    &format!("{} ({h_count})", tr(lang, "settings.lib.clear_continue")),
                )
                .clicked()
                {
                    app.store.clear_history();
                }
                if harbor_ghost_pill_button(
                    ui,
                    &format!("{} ({w_count})", tr(lang, "settings.lib.clear_my_list")),
                )
                .clicked()
                {
                    app.store.clear_watchlist();
                }
            });
        },
    );
}

// =============================================================================
// 5. Appearance Pane
// =============================================================================

fn render_appearance_pane(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    _sub_key: &str,
    lang: &str,
    accent: Color32,
    dt: f32,
    act: &mut InternalActions,
) {
    harbor_group_header(ui, tr(lang, "settings.grp.surface_theme"));
    render_card_surface_theme(app, ui, lang, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.accent_color"));
    render_card_accent_color(app, ui, lang, accent, dt, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.scale_motion"));
    render_card_ui_scale_and_motion(app, ui, lang, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.navigation"));
    render_card_navigation(app, ui, lang, accent, act);
}

fn render_card_surface_theme(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    let themes: [(&str, &str); 3] = [
        ("pure_black", tr(lang, "settings.theme.pure_black")),
        ("cinema_obsidian", tr(lang, "settings.theme.cinema_obsidian")),
        ("graphite_slate", tr(lang, "settings.theme.graphite_slate")),
    ];
    let mut cur_theme =
        crate::theme::normalize_surface_theme(&app.settings_page.harbor.surface_theme);
    if harbor_dropdown_row(
        ui,
        "surface_theme_dd",
        tr(lang, "settings.surface_theme"),
        tr(lang, "settings.theme.desc"),
        &mut cur_theme,
        &themes,
    ) {
        app.settings_page.harbor.surface_theme = cur_theme.to_owned();
        act.harbor_changed = true;
    }
}

fn render_card_accent_color(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    _dt: f32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    harbor_flat_block_row(
        ui,
        tr(lang, "settings.accent_color"),
        tr(lang, "settings.accent.desc"),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                for (name, hex) in ACCENT_SWATCHES {
                    let active = app
                        .settings_page
                        .harbor
                        .accent_color_hex
                        .eq_ignore_ascii_case(hex);
                    let col = accent_color_or_default(hex);
                    if render_color_swatch_circle(
                        ui,
                        &format!("accent_swatch_{name}"),
                        col,
                        active,
                        accent,
                        name,
                    )
                    .clicked()
                    {
                        app.settings_page.harbor.accent_color_hex = (*hex).to_owned();
                        app.settings_page.custom_accent_hex_input = (*hex).to_owned();
                        act.harbor_changed = true;
                    }
                }
            });

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(tr(lang, "settings.accent.custom_hex"))
                        .font(font_regular(12.5))
                        .color(Palette::INK_SECONDARY),
                );
                let te = harbor_text_input(
                    ui,
                    "custom_accent_hex",
                    &mut app.settings_page.custom_accent_hex_input,
                    "#E50914",
                    104.0,
                    false,
                );
                if te.changed()
                    && parse_hex_color(&app.settings_page.custom_accent_hex_input).is_some()
                {
                    app.settings_page.harbor.accent_color_hex = app
                        .settings_page
                        .custom_accent_hex_input
                        .trim()
                        .to_uppercase();
                    act.harbor_changed = true;
                }
                let preview_col =
                    accent_color_or_default(&app.settings_page.harbor.accent_color_hex);
                let (sw_r, _) = ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::hover());
                ui.painter().circle_filled(sw_r.center(), 8.0, preview_col);
                ui.painter().circle_stroke(
                    sw_r.center(),
                    8.0,
                    Stroke::new(1.0_f32, HARBOR_HAIRLINE),
                );
            });
        },
    );
}

fn render_card_ui_scale_and_motion(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    let scale_opts: [(u32, &str); 8] = [
        (50, "50%"),
        (60, "60%"),
        (70, "70%"),
        (80, "80%"),
        (90, "90%"),
        (100, tr(lang, "settings.scale.default_100")),
        (110, "110%"),
        (125, "125%"),
    ];
    if harbor_dropdown_row(
        ui,
        "ui_scale_dd",
        tr(lang, "settings.scale.title"),
        tr(lang, "settings.scale.desc"),
        &mut app.settings_page.harbor.ui_scale_pct,
        &scale_opts,
    ) {
        act.harbor_changed = true;
    }

    let os_state = if app.os_reduced_motion {
        tr(lang, "settings.motion.os_reduced")
    } else {
        tr(lang, "settings.motion.os_normal")
    };
    let motion_opts = [
        (ReduceMotionMode::Auto, tr(lang, "settings.motion.auto")),
        (ReduceMotionMode::On, tr(lang, "settings.common.on")),
        (ReduceMotionMode::Off, tr(lang, "settings.common.off")),
    ];
    if harbor_dropdown_row(
        ui,
        "reduce_motion_dd",
        tr(lang, "settings.reduced_motion"),
        &format!("{} ({os_state})", tr(lang, "settings.motion.desc")),
        &mut app.store.settings.reduce_motion,
        &motion_opts,
    ) {
        act.user_settings_changed = true;
        act.motion_changed = true;
    }
}

fn render_card_navigation(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.show_anime_tab"),
        tr(lang, "settings.nav.show_anime_desc"),
        &mut app.settings_page.harbor.show_anime_tab,
        accent,
    ) {
        act.harbor_changed = true;
    }
}

// =============================================================================
// 6. Controls & Devices Pane (Interactive Keyboard Shortcuts Remapper)
// =============================================================================

fn render_controls_devices_pane(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    dt: f32,
    act: &mut InternalActions,
) {
    harbor_group_header(ui, tr(lang, "settings.grp.keyboard_shortcuts"));
    render_card_keyboard_shortcuts(app, ui, lang, accent, dt, act);
}

fn render_card_keyboard_shortcuts(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    dt: f32,
    _act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    for (action_id, label_key, default_key) in SHORTCUT_DEFINITIONS.iter() {
        let is_capturing = app
            .settings_page
            .capturing_shortcut_action
            .as_deref()
            == Some(*action_id);
        let is_custom = app
            .settings_page
            .harbor
            .shortcut_overrides
            .contains_key(*action_id);
        let current_binding = app
            .settings_page
            .harbor
            .shortcut_overrides
            .get(*action_id)
            .map(String::as_str)
            .unwrap_or(*default_key);
        let sub = if is_capturing {
            tr(lang, "settings.shortcut.capturing_sub")
        } else if is_custom {
            tr(lang, "settings.shortcut.custom_sub")
        } else {
            tr(lang, "settings.shortcut.default_sub")
        };

        harbor_flat_row(ui, tr(lang, label_key), sub, 120.0, |ui| {
            let cap_label = if is_capturing {
                tr(lang, "settings.shortcut.press_key")
            } else {
                current_binding
            };
            if render_shortcut_keycap(
                ui,
                &format!("shortcut_cap_{action_id}"),
                cap_label,
                is_capturing,
                accent,
                dt,
            )
            .clicked()
            {
                if is_capturing {
                    app.settings_page.capturing_shortcut_action = None;
                } else {
                    app.settings_page.capturing_shortcut_action = Some((*action_id).to_owned());
                }
            }
        });
    }
}

enum ShortcutCapture {
    Cancelled,
    Key(String),
}

fn poll_shortcut_capture(ctx: &egui::Context) -> Option<ShortcutCapture> {
    ctx.input(|i| {
        for ev in &i.events {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = ev
            {
                if *key == egui::Key::Escape {
                    return Some(ShortcutCapture::Cancelled);
                }
                let mut parts: Vec<String> = Vec::new();
                if modifiers.ctrl || modifiers.command {
                    parts.push("Ctrl".to_owned());
                }
                if modifiers.alt {
                    parts.push("Alt".to_owned());
                }
                if modifiers.shift {
                    parts.push("Shift".to_owned());
                }
                parts.push(key.name().to_owned());
                return Some(ShortcutCapture::Key(parts.join("+")));
            }
        }
        None
    })
}

fn render_shortcut_keycap(
    ui: &mut egui::Ui,
    salt: &str,
    label: &str,
    capturing: bool,
    accent: Color32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(salt);
    let fg = if capturing {
        Color32::WHITE
    } else {
        Palette::INK
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), egui::FontId::monospace(12.0), fg);
    let size = Vec2::new((galley.size().x + 22.0).max(68.0), 28.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let reduced = is_reduced_motion(&ctx);
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 18.0, 14.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);
    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let bg = if capturing {
        accent
    } else {
        lerp_color(INPUT_BG, HARBOR_SURFACE_HOVER, hover_e)
    };
    let border = if capturing {
        accent
    } else {
        lerp_color(HARBOR_HAIRLINE, SUBTLE_BORDER_HOVER, hover_e)
    };

    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(6), bg);
    painter.rect_stroke(
        draw_rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    painter.galley(draw_rect.center() - galley.size() * 0.5, galley, fg);

    if resp.has_focus() {
        paint_focus_ring(painter, draw_rect, 6.0, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

// =============================================================================
// 7. System Pane (Harbor-Style Storage Pane + Diagnostics & Repair)
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn render_system_pane(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    _sub_key: &str,
    col_w: f32,
    lang: &str,
    accent: Color32,
    dt: f32,
    act: &mut InternalActions,
) {
    harbor_group_header(ui, tr(lang, "settings.grp.storage"));
    render_card_storage_pane(app, ui, col_w, lang, accent, dt, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.diagnostics"));
    render_card_diagnostics_repair(app, ui, col_w, lang, accent, act);
}

fn render_card_storage_pane(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    _col_w: f32,
    lang: &str,
    accent: Color32,
    _dt: f32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    let ttl_opts: [(u32, &str); 4] = [
        (12, tr(lang, "settings.storage.ttl_12h")),
        (24, tr(lang, "settings.storage.ttl_24h")),
        (168, tr(lang, "settings.storage.ttl_7d")),
        (0, tr(lang, "settings.storage.ttl_forever")),
    ];
    if harbor_dropdown_row(
        ui,
        "cache_ttl_dd",
        tr(lang, "settings.storage.ttl"),
        tr(lang, "settings.storage.ttl_desc"),
        &mut app.settings_page.harbor.cache_ttl_hours,
        &ttl_opts,
    ) {
        act.harbor_changed = true;
    }

    let is_unlimited = app.store.settings.cache_max_gb.is_none();
    let mut cap_gb = app.store.settings.cache_max_gb.unwrap_or(10).clamp(2, 100) as u32;
    let cap_label = if is_unlimited {
        tr(lang, "settings.common.unlimited").to_owned()
    } else {
        format!("{cap_gb} GB")
    };
    if harbor_slider_u32(
        ui,
        tr(lang, "settings.storage.max_gb"),
        tr(lang, "settings.storage.max_gb_desc"),
        &mut cap_gb,
        2..=100,
        &cap_label,
        accent,
    ) {
        act.set_cache_max_gb = Some(Some(cap_gb as u64));
    }

    let mut unlimited_toggle = is_unlimited;
    if harbor_toggle_row(
        ui,
        tr(lang, "settings.storage.unlimited"),
        tr(lang, "settings.storage.unlimited_desc"),
        &mut unlimited_toggle,
        accent,
    ) {
        if unlimited_toggle {
            act.set_cache_max_gb = Some(None);
        } else {
            act.set_cache_max_gb = Some(Some(10));
        }
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.storage.delete_after"),
        tr(lang, "settings.storage.delete_after_desc"),
        &mut app.settings_page.harbor.delete_after_watch,
        accent,
    ) {
        act.harbor_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.storage.tiny_storage"),
        tr(lang, "settings.storage.tiny_storage_desc"),
        &mut app.store.settings.tiny_storage_mode,
        accent,
    ) {
        act.user_settings_changed = true;
        act.tiny_storage_changed = true;
    }

    let cache_root = app.store.settings.effective_cache_root();
    let cache_path_str = cache_root.to_string_lossy().into_owned();
    let is_custom_dir = app.store.settings.cache_dir.is_some();

    harbor_flat_block_row(
        ui,
        tr(lang, "settings.storage.cache_location"),
        &cache_path_str,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                harbor_pill_badge(
                    ui,
                    if is_custom_dir {
                        tr(lang, "settings.storage.badge_custom")
                    } else {
                        tr(lang, "settings.storage.badge_default")
                    },
                );
                let change_lbl = if app.cache_busy {
                    tr(lang, "settings.storage.working")
                } else {
                    tr(lang, "settings.storage.change_folder")
                };
                if harbor_ghost_pill_button(ui, change_lbl).clicked() && !app.cache_busy {
                    act.do_pick_cache = true;
                }
                if is_custom_dir
                    && harbor_ghost_pill_button(ui, tr(lang, "settings.common.reset")).clicked()
                    && !app.cache_busy
                {
                    act.do_reset_cache_dir = true;
                }
            });
            if let Some((ref msg, is_err)) = app.cache_status {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(msg)
                        .font(font_regular(12.0))
                        .color(if is_err {
                            Palette::ACCENT
                        } else {
                            Palette::EMERALD
                        }),
                );
            }
        },
    );

    let breakdown = app.cache_usage.map(|u| CacheBreakdown {
        streams_bytes: u.streams_bytes,
        images_bytes: u.images_bytes,
        total_bytes: u.total_bytes(),
    });
    harbor_flat_block_row(
        ui,
        tr(lang, "settings.storage.disk_usage"),
        tr(lang, "settings.storage.disk_usage_desc"),
        |ui| {
            render_storage_breakdown_bar_localized(
                ui,
                breakdown,
                app.store.settings.cache_max_gb,
                accent,
                lang,
            );
            ui.add_space(10.0);
            if harbor_ghost_pill_button(ui, tr(lang, "settings.storage.clear_now")).clicked()
                && !app.cache_busy
            {
                act.do_clear_cache = true;
            }
        },
    );

    // Downloads section directly below Stream cache
    ui.add_space(16.0);
    paint_hairline_divider(ui);
    ui.add_space(8.0);
    ui.label(
        egui::RichText::new(tr(lang, "settings.downloads.heading"))
            .font(font_bold(15.0))
            .color(Palette::INK),
    );
    ui.add_space(4.0);

    let dl_root = crate::storage::effective_download_root(&app.settings_page.harbor);
    let dl_path_str = dl_root.to_string_lossy().into_owned();
    let dl_is_custom = app.settings_page.harbor.download_dir.is_some();

    harbor_flat_block_row(
        ui,
        tr(lang, "settings.downloads.location"),
        &dl_path_str,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                if !dl_is_custom {
                    harbor_pill_badge(ui, tr(lang, "settings.downloads.default_badge"));
                } else {
                    harbor_pill_badge(ui, tr(lang, "settings.storage.badge_custom"));
                }
                if harbor_ghost_pill_button(ui, tr(lang, "settings.downloads.change_folder"))
                    .clicked()
                {
                    act.emit(SettingsAction::PickDownloadDir);
                }
                if harbor_ghost_pill_button(ui, tr(lang, "settings.downloads.open_folder"))
                    .clicked()
                {
                    act.emit(SettingsAction::OpenDownloadDir);
                }
                if dl_is_custom
                    && harbor_ghost_pill_button(ui, tr(lang, "settings.downloads.reset")).clicked()
                {
                    act.emit(SettingsAction::ResetDownloadDir);
                }
            });
            let downloaded_bytes: u64 = app
                .downloads
                .iter()
                .filter(|r| {
                    r.status == velvet_core::downloads::DownloadStatus::Completed && !r.file_missing
                })
                .map(|r| r.downloaded_bytes)
                .sum();
            let free_bytes = velvet_core::cache::available_disk_space_bytes(&dl_root).unwrap_or(0);
            let dl_gb = downloaded_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
            let free_gb = free_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(format!(
                    "{dl_gb:.2} {} · {free_gb:.1} {}",
                    tr(lang, "downloads.gb_downloaded"),
                    tr(lang, "downloads.gb_free"),
                ))
                .font(font_regular(12.0))
                .color(Palette::INK_SECONDARY),
            );
        },
    );

    if harbor_segmented_u32_row(
        ui,
        "dl_max_concurrent_seg",
        tr(lang, "settings.downloads.max_concurrent"),
        tr(lang, "settings.downloads.max_concurrent_desc"),
        &mut app.settings_page.harbor.download_max_concurrent,
        &[1, 2, 3, 4],
    ) {
        act.harbor_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.downloads.auto_subtitles"),
        tr(lang, "settings.downloads.auto_subtitles_desc"),
        &mut app.settings_page.harbor.download_auto_subtitles,
        accent,
    ) {
        act.harbor_changed = true;
    }

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.downloads.delete_after_watch"),
        tr(lang, "settings.downloads.delete_after_watch_desc"),
        &mut app.settings_page.harbor.download_delete_after_watch,
        accent,
    ) {
        act.harbor_changed = true;
    }
}

fn harbor_segmented_u32_row(
    ui: &mut egui::Ui,
    id_salt: &str,
    title: &str,
    subtitle: &str,
    current: &mut u32,
    options: &[u32],
) -> bool {
    let mut changed = false;
    let control_w = 188.0_f32;
    harbor_flat_row(ui, title, subtitle, control_w, |ui| {
        let ctx = ui.ctx().clone();
        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
        let (track_rect, _) =
            ui.allocate_exact_size(Vec2::new(control_w, 34.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(track_rect, CornerRadius::same(10), HARBOR_SURFACE);

        let pad = 3.0_f32;
        let inner = track_rect.shrink(pad);
        let count = options.len().max(1) as f32;
        let seg_w = inner.width() / count;
        let reduced = is_reduced_motion(&ctx);

        let active_idx = options
            .iter()
            .position(|&val| val == *current)
            .unwrap_or(0);
        let target_pill_x = inner.left() + active_idx as f32 * seg_w;
        let pill_x = ctx.animate_value_with_time(
            egui::Id::new((id_salt, "active_pill_x")),
            target_pill_x,
            if reduced { 0.0 } else { 0.16 },
        );
        let active_pill_rect =
            Rect::from_min_size(Pos2::new(pill_x, inner.top()), Vec2::new(seg_w, inner.height()));
        ui.painter()
            .rect_filled(active_pill_rect, CornerRadius::same(7), HARBOR_WHITE_PILL);

        for (idx, &val) in options.iter().enumerate() {
            let seg_rect = Rect::from_min_size(
                Pos2::new(inner.left() + idx as f32 * seg_w, inner.top()),
                Vec2::new(seg_w, inner.height()),
            );
            let seg_id = ui.make_persistent_id((id_salt, val));
            let resp = ui.interact(seg_rect, seg_id, egui::Sense::click());
            let active = idx == active_idx;
            let hov = animate_exp_bool(&ctx, seg_id.with("hov"), resp.hovered(), 20.0, 14.0, dt);
            let prs = if reduced {
                0.0
            } else {
                animate_exp_bool(
                    &ctx,
                    seg_id.with("prs"),
                    resp.is_pointer_button_down_on(),
                    28.0,
                    22.0,
                    dt,
                )
            };
            let draw_rect =
                Rect::from_center_size(seg_rect.center(), seg_rect.size() * (1.0 - 0.03 * prs));

            if !active && hov > 0.005 {
                let hover_fill = lerp_color(Color32::TRANSPARENT, HARBOR_SURFACE_HOVER, hov);
                ui.painter()
                    .rect_filled(draw_rect, CornerRadius::same(7), hover_fill);
            }

            let text_col = if active {
                HARBOR_WHITE_PILL_TEXT
            } else {
                lerp_color(Palette::INK_SECONDARY, Palette::INK, hov)
            };
            ui.painter().text(
                draw_rect.center(),
                egui::Align2::CENTER_CENTER,
                val.to_string(),
                if active {
                    font_bold(12.5)
                } else {
                    font_regular(12.5)
                },
                text_col,
            );

            if resp.has_focus() {
                paint_focus_ring(ui.painter(), seg_rect, 7.0, HARBOR_WHITE_PILL);
            }
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() && !active {
                *current = val;
                changed = true;
            }
        }
    });
    changed
}

#[cfg(test)]
fn render_storage_breakdown_bar(
    ui: &mut egui::Ui,
    breakdown: Option<CacheBreakdown>,
    max_gb: Option<u64>,
    accent: Color32,
) {
    render_storage_breakdown_bar_localized(ui, breakdown, max_gb, accent, "en");
}

fn render_storage_breakdown_bar_localized(
    ui: &mut egui::Ui,
    breakdown: Option<CacheBreakdown>,
    max_gb: Option<u64>,
    accent: Color32,
    lang: &str,
) {
    let Some(b) = breakdown else {
        ui.label(
            egui::RichText::new(tr(lang, "settings.storage.calculating"))
                .font(font_regular(12.0))
                .color(Palette::INK_MUTED),
        );
        return;
    };

    let cap_bytes = max_gb.map(|g| g.saturating_mul(1024 * 1024 * 1024));
    let denom = cap_bytes
        .unwrap_or_else(|| b.total_bytes.max(1024 * 1024 * 1024))
        .max(1) as f32;
    let streams_frac = (b.streams_bytes as f32 / denom).clamp(0.0, 1.0);
    let images_frac = (b.images_bytes as f32 / denom).clamp(0.0, (1.0 - streams_frac).max(0.0));

    let bar_w = ui.available_width().max(180.0);
    let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 8.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(bar_rect, CornerRadius::same(4), Color32::from_rgb(0x26, 0x26, 0x30));

    let streams_w = bar_rect.width() * streams_frac;
    if streams_w > 1.0 {
        let sr = Rect::from_min_size(bar_rect.min, Vec2::new(streams_w, bar_rect.height()));
        painter.rect_filled(sr, CornerRadius::same(4), accent);
    }
    let images_w = bar_rect.width() * images_frac;
    if images_w > 1.0 {
        let ir = Rect::from_min_size(
            Pos2::new(bar_rect.left() + streams_w, bar_rect.top()),
            Vec2::new(images_w, bar_rect.height()),
        );
        painter.rect_filled(ir, CornerRadius::same(4), Color32::from_rgb(0x71, 0x71, 0x82));
    }

    ui.add_space(6.0);
    let cap_lbl = match max_gb {
        Some(gb) => format!("{gb} GB"),
        None => tr(lang, "settings.common.unlimited").to_owned(),
    };
    ui.add(
        egui::Label::new(
            egui::RichText::new(format!(
                "{} {} {}  ·  streams/ {}  ·  images/ {}",
                velvet_core::cache::format_bytes(b.total_bytes),
                tr(lang, "settings.storage.used_of"),
                cap_lbl,
                velvet_core::cache::format_bytes(b.streams_bytes),
                velvet_core::cache::format_bytes(b.images_bytes),
            ))
            .font(font_regular(12.0))
            .color(Palette::INK_SECONDARY),
        )
        .wrap(),
    );
}

fn render_card_diagnostics_repair(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    _col_w: f32,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    let _ = harbor_toggle_row(
        ui,
        tr(lang, "settings.diag.perf_hud"),
        tr(lang, "settings.diag.perf_hud_desc"),
        &mut app.perf_hud.visible,
        accent,
    );

    let engine_ok = app.mpv.is_some();
    let status_text = if engine_ok {
        tr(lang, "settings.diag.mpv_active")
    } else {
        tr(lang, "settings.diag.mpv_missing")
    };
    harbor_flat_row(
        ui,
        tr(lang, "settings.diag.player_engine"),
        status_text,
        32.0,
        |ui| {
            let dot_col = if engine_ok {
                Palette::EMERALD
            } else {
                Palette::ACCENT
            };
            let (dr, _) = ui.allocate_exact_size(Vec2::new(12.0, 16.0), egui::Sense::hover());
            ui.painter().circle_filled(dr.center(), 4.5, dot_col);
        },
    );

    let bw_text = if app.bandwidth_checking {
        tr(lang, "settings.diag.checking_speed").to_owned()
    } else if let Some(mbps) = app.bandwidth_mbps {
        format!("{:.1} {}", mbps, tr(lang, "settings.diag.mbps_measured"))
    } else {
        tr(lang, "settings.diag.offline").to_owned()
    };
    harbor_flat_row(
        ui,
        tr(lang, "settings.diag.network_speed"),
        &bw_text,
        120.0,
        |ui| {
            if !app.bandwidth_checking
                && harbor_ghost_pill_button(ui, tr(lang, "settings.diag.retest")).clicked()
            {
                act.do_retest = true;
            }
        },
    );

    harbor_flat_block_row(
        ui,
        tr(lang, "settings.diag.repair_tools"),
        tr(lang, "settings.diag.repair_tools_desc"),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                if harbor_ghost_pill_button(ui, tr(lang, "settings.diag.open_logs")).clicked() {
                    act.emit(SettingsAction::OpenLogsFolder);
                }
                if harbor_ghost_pill_button(ui, tr(lang, "settings.diag.clear_metadata")).clicked()
                {
                    act.emit(SettingsAction::ClearMetadataCache);
                }
            });
        },
    );
}

// =============================================================================
// 8. Updates & Backup Pane
// =============================================================================

fn render_updates_backup_pane(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    _sub_key: &str,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    harbor_group_header(ui, tr(lang, "settings.grp.backup"));
    render_card_backup_restore(app, ui, lang, act);

    ui.add_space(28.0);
    harbor_group_header(ui, tr(lang, "settings.grp.updates"));
    render_card_updates_version(app, ui, lang, accent, act);
}

fn render_card_backup_restore(
    app: &VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    harbor_flat_block_row(
        ui,
        tr(lang, "settings.sub.backup"),
        tr(lang, "settings.backup.desc"),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
                if harbor_white_pill_button(ui, tr(lang, "settings.backup.export")).clicked() {
                    act.emit(SettingsAction::ExportBackup);
                }
                if harbor_ghost_pill_button(ui, tr(lang, "settings.backup.import")).clicked() {
                    act.emit(SettingsAction::ImportBackup);
                }
            });
            if let Some((ref msg, is_err)) = app.settings_page.backup_status {
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(msg)
                        .font(font_regular(12.0))
                        .color(if is_err {
                            Palette::ACCENT
                        } else {
                            Palette::EMERALD
                        }),
                );
            }
        },
    );
}

fn render_card_updates_version(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    lang: &str,
    accent: Color32,
    act: &mut InternalActions,
) {
    paint_hairline_divider(ui);

    if harbor_toggle_row(
        ui,
        tr(lang, "settings.updates.check_opt_in"),
        tr(lang, "settings.updates.check_opt_in_desc"),
        &mut app.settings_page.harbor.check_updates_opt_in,
        accent,
    ) {
        if !app.settings_page.harbor.check_updates_opt_in {
            app.settings_page.update_checking = false;
            app.settings_page.update_status = None;
            app.settings_page.update_release_url = None;
            app.settings_page.update_latest_tag = None;
            app.settings_page.update_notes = None;
            app.settings_page.update_downloading = false;
            app.settings_page.update_progress = None;
            app.settings_page.update_ready_to_restart = false;
        }
        act.harbor_changed = true;
    }

    let current_ver = env!("CARGO_PKG_VERSION");
    harbor_flat_block_row(
        ui,
        tr(lang, "settings.updates.app_name"),
        &format!(
            "{} v{current_ver} · {}",
            tr(lang, "settings.updates.installed_prefix"),
            tr(lang, "settings.updates.zero_telemetry")
        ),
        |ui| {
            let has_update = app.settings_page.update_latest_tag.is_some();
            if has_update {
                let latest_tag = app
                    .settings_page
                    .update_latest_tag
                    .clone()
                    .unwrap_or_default();
                let card_w = ui.available_width().min(620.0);
                egui::Frame::new()
                    .fill(Color32::from_rgb(18, 19, 24))
                    .stroke(Stroke::new(1.0_f32, HARBOR_HAIRLINE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(18, 16))
                    .show(ui, |ui| {
                        ui.set_width((card_w - 36.0).max(200.0));
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("Velvet {latest_tag} available"))
                                    .font(font_bold(13.5))
                                    .color(Palette::INK),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format!("Current {current_ver}"))
                                            .font(font_regular(12.0))
                                            .color(Palette::INK_MUTED),
                                    );
                                },
                            );
                        });

                        if let Some(ref notes) = app.settings_page.update_notes
                            && !notes.trim().is_empty()
                        {
                            ui.add_space(10.0);
                            paint_hairline_divider(ui);
                            ui.add_space(10.0);
                            for line in notes.lines().map(str::trim).filter(|l| !l.is_empty()) {
                                ui.horizontal_top(|ui| {
                                    ui.label(
                                        egui::RichText::new("•")
                                            .font(font_regular(12.0))
                                            .color(Palette::INK_MUTED),
                                    );
                                    ui.add_space(2.0);
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(line)
                                                .font(font_regular(12.5))
                                                .color(Palette::INK_SECONDARY),
                                        )
                                        .wrap(),
                                    );
                                });
                                ui.add_space(3.0);
                            }
                        }

                        if app.settings_page.update_downloading {
                            ui.add_space(12.0);
                            let (frac, dl_label) =
                                if let Some(ref prog) = app.settings_page.update_progress {
                                    let tot = prog.total_bytes.max(1) as f32;
                                    let f = (prog.downloaded_bytes as f32 / tot).clamp(0.0, 1.0);
                                    let mb_done = prog.downloaded_bytes as f64 / (1024.0 * 1024.0);
                                    let mb_tot = prog.total_bytes as f64 / (1024.0 * 1024.0);
                                    (
                                        f,
                                        format!(
                                            "Downloading {} ({mb_done:.1} / {mb_tot:.1} MB)",
                                            prog.current_file
                                        ),
                                    )
                                } else {
                                    (0.08, "Fetching update manifest...".to_owned())
                                };
                            let bar_w = ui.available_width();
                            let (rect, _) = ui
                                .allocate_exact_size(Vec2::new(bar_w, 4.0), egui::Sense::hover());
                            ui.painter()
                                .rect_filled(rect, CornerRadius::same(2), HARBOR_HAIRLINE);
                            let fill_rect = Rect::from_min_size(
                                rect.min,
                                Vec2::new((rect.width() * frac).max(6.0), rect.height()),
                            );
                            ui.painter()
                                .rect_filled(fill_rect, CornerRadius::same(2), accent);
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(dl_label)
                                    .font(font_regular(12.0))
                                    .color(Palette::INK_MUTED),
                            );
                        }

                        ui.add_space(14.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
                            if app.settings_page.update_ready_to_restart {
                                if harbor_white_pill_button(ui, "Restart to Update").clicked() {
                                    act.emit(SettingsAction::ApplyUpdateAndRestart);
                                }
                            } else if !app.settings_page.update_downloading
                                && harbor_white_pill_button(ui, "Download & Update").clicked()
                            {
                                act.emit(SettingsAction::DownloadUpdateNow);
                            }
                            if let Some(ref url) = app.settings_page.update_release_url
                                && harbor_ghost_pill_button(
                                    ui,
                                    tr(lang, "settings.updates.open_release"),
                                )
                                .clicked()
                            {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                            }
                            let check_lbl = if app.settings_page.update_checking {
                                tr(lang, "settings.updates.checking")
                            } else {
                                tr(lang, "settings.updates.check_now")
                            };
                            if harbor_ghost_pill_button(ui, check_lbl).clicked()
                                && !app.settings_page.update_checking
                                && !app.settings_page.update_downloading
                            {
                                act.emit(SettingsAction::CheckForUpdatesNow);
                            }
                        });

                        if let Some((ref msg, is_err)) = app.settings_page.update_status
                            && (is_err || app.settings_page.update_ready_to_restart)
                        {
                            ui.add_space(10.0);
                            ui.label(
                                egui::RichText::new(msg)
                                    .font(font_regular(12.0))
                                    .color(if is_err {
                                        Palette::ACCENT
                                    } else {
                                        Palette::INK_SECONDARY
                                    }),
                            );
                        }
                    });
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
                    let check_lbl = if app.settings_page.update_checking {
                        tr(lang, "settings.updates.checking")
                    } else {
                        tr(lang, "settings.updates.check_now")
                    };
                    if harbor_ghost_pill_button(ui, check_lbl).clicked()
                        && !app.settings_page.update_checking
                        && !app.settings_page.update_downloading
                    {
                        act.emit(SettingsAction::CheckForUpdatesNow);
                    }
                });
                if let Some((ref msg, is_err)) = app.settings_page.update_status {
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(msg)
                            .font(font_regular(12.0))
                            .color(if is_err {
                                Palette::ACCENT
                            } else {
                                Palette::INK_SECONDARY
                            }),
                    );
                }
            }
        },
    );
}

// =============================================================================
// Section Footer Bar (Subtle Reset Defaults on Tuning Submenus Only)
// =============================================================================

fn render_section_footer_bar(
    ui: &mut egui::Ui,
    lang: &str,
    sec: SettingsSection,
    act: &mut InternalActions,
) {
    ui.add_space(22.0);
    ui.horizontal(|ui| {
        if harbor_footer_ghost_button(ui, tr(lang, "settings.reset_defaults")).clicked() {
            act.reset_section = Some(sec);
        }
    });
}

/// Clean, modern borderless dark glass/surface button for `Switch user` (`Stroke::NONE`,
/// `from_rgba_premultiplied(22, 22, 26, 22)` rest -> `from_rgba_premultiplied(38, 38, 44, 38)` hover,
/// crisp white semibold text, `8px` radius, `scale(0.97)` press feedback).
fn switch_user_surface_button(
    ui: &mut egui::Ui,
    label: &str,
    full_width: bool,
    fixed_width: Option<f32>,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(13.0), Color32::WHITE);
    let w = if let Some(fw) = fixed_width {
        fw
    } else if full_width {
        ui.available_width().max(120.0)
    } else {
        (galley.size().x + 32.0).max(120.0)
    };
    let size = Vec2::new(w, 36.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());

    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let reduced = is_reduced_motion(&ctx);
    let press_e = animate_exp_bool(&ctx, response.id.with("sus_p"), pressed, 28.0, 22.0, dt);
    let hover_e = animate_exp_bool(&ctx, response.id.with("sus_h"), hovered, 18.0, 14.0, dt);

    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let rest_bg = Color32::from_rgba_premultiplied(22, 22, 26, 22);
    let hover_bg = Color32::from_rgba_premultiplied(38, 38, 44, 38);
    let bg = lerp_color(rest_bg, hover_bg, hover_e);

    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(8), bg);
    // Explicitly borderless (`Stroke::NONE`).
    painter.rect_stroke(
        draw_rect,
        CornerRadius::same(8),
        Stroke::NONE,
        egui::StrokeKind::Inside,
    );
    painter.text(
        draw_rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font_bold(13.0),
        Color32::WHITE,
    );

    if response.has_focus() {
        paint_focus_ring(painter, draw_rect, 8.0, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Primary white pill button matched to the exact width and height (`36px`, `8px` radius)
/// of `switch_user_surface_button` inside `Account & setup -> Active profile`.
fn active_profile_edit_button(ui: &mut egui::Ui, label: &str, width: f32) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let size = Vec2::new(width.max(120.0), 36.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());

    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let reduced = is_reduced_motion(&ctx);
    let press_e = animate_exp_bool(&ctx, response.id.with("ape_p"), pressed, 28.0, 22.0, dt);
    let hover_e = animate_exp_bool(&ctx, response.id.with("ape_h"), hovered, 18.0, 14.0, dt);

    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let bg = lerp_color(HARBOR_WHITE_PILL, Color32::from_rgb(232, 232, 238), hover_e);
    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(8), bg);
    painter.text(
        draw_rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font_bold(13.0),
        HARBOR_WHITE_PILL_TEXT,
    );

    if response.has_focus() {
        paint_focus_ring(painter, draw_rect, 8.0, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

// =============================================================================
// Harbor Neutral Matte Reusable Primitives (Flat Editorial Layout)
// =============================================================================

fn harbor_group_header(ui: &mut egui::Ui, label: &str) {
    ui.label(
        egui::RichText::new(label)
            .font(font_bold(11.0))
            .color(HARBOR_GROUP_LABEL)
            .extra_letter_spacing(1.5),
    );
    ui.add_space(8.0);
}

fn paint_hairline_divider(ui: &mut egui::Ui) {
    let w = ui.available_width().max(40.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), rect.center().y),
            Pos2::new(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0_f32, HARBOR_ROW_DIVIDER),
    );
}

/// Harbor unboxed editorial container (used for empty search state).
fn harbor_card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    paint_hairline_divider(ui);
    egui::Frame::new()
        .fill(Color32::TRANSPARENT)
        .inner_margin(egui::Margin::symmetric(0, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

/// Flat setting row with left title+subtitle, right-aligned control, and 1px hairline bottom divider.
fn harbor_flat_row(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    control_w: f32,
    right_control: impl FnOnce(&mut egui::Ui),
) {
    ui.add_space(16.0);
    let avail_w = ui.available_width().max(240.0);
    if avail_w >= control_w + 200.0 {
        let text_w = (avail_w - control_w - 24.0).max(160.0);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(text_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    harbor_row_header(ui, title, subtitle);
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.horizontal(|ui| {
                    right_control(ui);
                });
            });
        });
    } else {
        harbor_row_header(ui, title, subtitle);
        ui.add_space(10.0);
        right_control(ui);
    }
    ui.add_space(16.0);
    paint_hairline_divider(ui);
}

/// Flat stacked setting row (for multi-line editors, color swatches, or button strips) with bottom hairline.
fn harbor_flat_block_row(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    body: impl FnOnce(&mut egui::Ui),
) {
    ui.add_space(16.0);
    harbor_row_header(ui, title, subtitle);
    ui.add_space(10.0);
    body(ui);
    ui.add_space(16.0);
    paint_hairline_divider(ui);
}

fn harbor_row_header(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(
        egui::RichText::new(title)
            .font(font_bold(14.0))
            .color(Palette::INK),
    );
    if !subtitle.is_empty() {
        ui.add_space(3.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(subtitle)
                    .font(font_regular(12.0))
                    .color(Palette::INK_MUTED),
            )
            .wrap(),
        );
    }
}

fn harbor_toggle_row(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    value: &mut bool,
    accent: Color32,
) -> bool {
    let mut changed = false;
    harbor_flat_row(ui, title, subtitle, 52.0, |ui| {
        let prev = *value;
        let _ = harbor_toggle_switch_accent(ui, value, accent);
        changed = *value != prev;
    });
    changed
}

fn harbor_dropdown_row<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    title: &str,
    subtitle: &str,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    harbor_flat_row(ui, title, subtitle, DROPDOWN_WIDTH, |ui| {
        changed = harbor_dropdown(ui, id_salt, current, options, DROPDOWN_WIDTH);
    });
    changed
}

fn harbor_action_row_card(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    button_label: &str,
    primary: bool,
    on_click: impl FnOnce(),
) {
    paint_hairline_divider(ui);
    harbor_flat_row(ui, title, subtitle, 160.0, |ui| {
        let resp = if primary {
            harbor_white_pill_button(ui, button_label)
        } else {
            harbor_ghost_pill_button(ui, button_label)
        };
        if resp.clicked() {
            on_click();
        }
    });
}

fn harbor_text_input(
    ui: &mut egui::Ui,
    id_salt: &str,
    buf: &mut String,
    hint: &str,
    width: f32,
    password: bool,
) -> egui::Response {
    let frame_resp = egui::Frame::new()
        .fill(INPUT_BG)
        .stroke(Stroke::new(1.0_f32, HARBOR_HAIRLINE))
        .corner_radius(CornerRadius::same(Radius::CONTROL))
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.add_sized(
                Vec2::new(width, 22.0),
                egui::TextEdit::singleline(buf)
                    .id_salt(id_salt)
                    .password(password)
                    .frame(false)
                    .font(font_regular(12.5))
                    .text_color(Palette::INK)
                    .hint_text(
                        egui::RichText::new(hint)
                            .font(font_regular(12.5))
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

fn harbor_pill_badge(ui: &mut egui::Ui, text: &str) {
    let font = font_bold(10.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), Palette::INK_SECONDARY);
    let size = Vec2::new((galley.size().x + 22.0).max(58.0), 26.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(13), BADGE_BG);
    painter.rect_stroke(
        rect,
        CornerRadius::same(13),
        Stroke::new(1.0_f32, HARBOR_HAIRLINE),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        font,
        Palette::INK_SECONDARY,
    );
}

fn harbor_inline_link(ui: &mut egui::Ui, salt: &str, label: &str) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_regular(11.5), Palette::INK_SECONDARY);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(6.0, 4.0), egui::Sense::click());
    let col = if resp.hovered() {
        HARBOR_WHITE_PILL
    } else {
        Palette::INK_MUTED
    };
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, col);
    if resp.has_focus() {
        paint_focus_ring(ui.painter(), rect, 4.0, HARBOR_WHITE_PILL);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let _ = salt;
    resp
}

fn render_color_swatch_circle(
    ui: &mut egui::Ui,
    salt: &str,
    color: Color32,
    active: bool,
    accent: Color32,
    tooltip: &str,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let id = ui.make_persistent_id(salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let reduced = is_reduced_motion(&ctx);
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);
    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };

    let center = rect.center();
    let radius = 11.0 * scale;
    let painter = ui.painter();
    painter.circle_filled(center, radius, color);
    if active {
        painter.circle_stroke(center, radius + 3.0, Stroke::new(2.0_f32, accent));
    } else {
        painter.circle_stroke(
            center,
            radius,
            Stroke::new(
                1.0_f32,
                if hovered {
                    SUBTLE_BORDER_HOVER
                } else {
                    HARBOR_HAIRLINE
                },
            ),
        );
    }
    if resp.has_focus() {
        paint_focus_ring(painter, rect, 14.0, accent);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(tooltip)
}

fn harbor_slider_u32(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    value_label: &str,
    accent: Color32,
) -> bool {
    let mut changed = false;
    harbor_flat_row(ui, title, subtitle, DROPDOWN_WIDTH, |ui| {
        ui.scope(|ui| {
            apply_harbor_slider_visuals(ui, accent);
            ui.spacing_mut().item_spacing.x = 10.0;
            let resp = ui.add(
                egui::Slider::new(value, range)
                    .show_value(false)
                    .trailing_fill(true),
            );
            if resp.has_focus() {
                paint_focus_ring(ui.painter(), resp.rect, 6.0, accent);
            }
            changed = resp.changed();
            ui.add_sized(
                Vec2::new(58.0, 20.0),
                egui::Label::new(
                    egui::RichText::new(value_label)
                        .font(egui::FontId::monospace(12.0))
                        .color(HARBOR_WHITE_PILL),
                ),
            );
        });
    });
    changed
}

fn harbor_slider_i32(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    value: &mut i32,
    range: std::ops::RangeInclusive<i32>,
    value_label: &str,
    accent: Color32,
) -> bool {
    let mut changed = false;
    harbor_flat_row(ui, title, subtitle, DROPDOWN_WIDTH, |ui| {
        ui.scope(|ui| {
            apply_harbor_slider_visuals(ui, accent);
            ui.spacing_mut().item_spacing.x = 10.0;
            let resp = ui.add(
                egui::Slider::new(value, range)
                    .show_value(false)
                    .trailing_fill(true),
            );
            if resp.has_focus() {
                paint_focus_ring(ui.painter(), resp.rect, 6.0, accent);
            }
            changed = resp.changed();
            ui.add_sized(
                Vec2::new(58.0, 20.0),
                egui::Label::new(
                    egui::RichText::new(value_label)
                        .font(egui::FontId::monospace(12.0))
                        .color(HARBOR_WHITE_PILL),
                ),
            );
        });
    });
    changed
}

fn harbor_slider_f32(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    value_label: &str,
    accent: Color32,
) -> bool {
    let mut changed = false;
    harbor_flat_row(ui, title, subtitle, DROPDOWN_WIDTH, |ui| {
        ui.scope(|ui| {
            apply_harbor_slider_visuals(ui, accent);
            ui.spacing_mut().item_spacing.x = 10.0;
            let resp = ui.add(
                egui::Slider::new(value, range)
                    .show_value(false)
                    .trailing_fill(true),
            );
            if resp.has_focus() {
                paint_focus_ring(ui.painter(), resp.rect, 6.0, accent);
            }
            changed = resp.changed();
            ui.add_sized(
                Vec2::new(58.0, 20.0),
                egui::Label::new(
                    egui::RichText::new(value_label)
                        .font(egui::FontId::monospace(12.0))
                        .color(HARBOR_WHITE_PILL),
                ),
            );
        });
    });
    changed
}

fn apply_harbor_slider_visuals(ui: &mut egui::Ui, accent: Color32) {
    let w = &mut ui.visuals_mut().widgets;
    w.inactive.bg_fill = Color32::from_rgb(0x2a, 0x2a, 0x32);
    w.inactive.fg_stroke = Stroke::new(1.5_f32, accent);
    w.hovered.bg_fill = Color32::from_rgb(0x3a, 0x3a, 0x44);
    w.hovered.fg_stroke = Stroke::new(1.5_f32, accent);
    w.active.bg_fill = accent;
    w.active.fg_stroke = Stroke::new(2.0_f32, HARBOR_WHITE_PILL);
    ui.visuals_mut().selection.bg_fill = accent;
    ui.spacing_mut().slider_width = 140.0;
}

// =============================================================================
// Preserved Crate-Public Control Helpers (Harbor Styled)
// =============================================================================

#[cfg(test)]
pub(crate) fn render_seek_step_selector(ui: &mut egui::Ui, current_step: u32) -> Option<u32> {
    render_seek_step_selector_localized(ui, current_step, "en")
}

pub(crate) fn render_seek_step_selector_localized(
    ui: &mut egui::Ui,
    current_step: u32,
    lang: &str,
) -> Option<u32> {
    let mut active_step = sanitize_seek_step_secs(current_step);
    let step_opts: [(u32, &str); 4] = [
        (ALLOWED_SEEK_STEPS[0], tr(lang, "settings.play.sec_5")),
        (ALLOWED_SEEK_STEPS[1], tr(lang, "settings.play.sec_10")),
        (ALLOWED_SEEK_STEPS[2], tr(lang, "settings.play.sec_15")),
        (ALLOWED_SEEK_STEPS[3], tr(lang, "settings.play.sec_30")),
    ];
    if harbor_dropdown_row(
        ui,
        "seek_step_dd",
        tr(lang, "settings.play.seek_step"),
        tr(lang, "settings.play.seek_step_desc"),
        &mut active_step,
        &step_opts,
    ) {
        Some(active_step)
    } else {
        None
    }
}

#[cfg(test)]
pub(crate) fn render_debrid_controls(
    ui: &mut egui::Ui,
    selected_provider: Option<&str>,
    api_key_buf: &mut String,
) -> (Option<Option<String>>, bool, bool) {
    render_debrid_controls_localized(ui, selected_provider, api_key_buf, "en")
}

pub(crate) fn render_debrid_controls_localized(
    ui: &mut egui::Ui,
    selected_provider: Option<&str>,
    api_key_buf: &mut String,
    lang: &str,
) -> (Option<Option<String>>, bool, bool) {
    let mut prov_change: Option<Option<String>> = None;
    let mut key_edited = false;
    let mut key_cleared = false;

    let mut active_prov = selected_provider.and_then(DebridProvider::parse);
    let options: [(Option<DebridProvider>, &str); 4] = [
        (None, tr(lang, "settings.common.none")),
        (Some(DebridProvider::RealDebrid), "Real-Debrid"),
        (Some(DebridProvider::TorBox), "TorBox"),
        (Some(DebridProvider::AllDebrid), "AllDebrid"),
    ];
    if harbor_dropdown_row(
        ui,
        "debrid_provider_dd",
        tr(lang, "settings.debrid.provider"),
        tr(lang, "settings.debrid.provider_desc"),
        &mut active_prov,
        &options,
    ) {
        prov_change = Some(active_prov.map(|p| p.as_str().to_owned()));
    }

    harbor_flat_block_row(
        ui,
        tr(lang, "settings.debrid.api_key"),
        tr(lang, "settings.debrid.api_key_desc"),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                let te = harbor_text_input(
                    ui,
                    "set_debrid_api_key_input",
                    api_key_buf,
                    tr(lang, "settings.debrid.api_key_hint"),
                    260.0,
                    true,
                );
                if te.changed() {
                    key_edited = true;
                }
                if !api_key_buf.is_empty()
                    && harbor_ghost_pill_button(ui, tr(lang, "settings.common.clear")).clicked()
                {
                    key_cleared = true;
                }
            });
            if let Some(prov) = active_prov {
                let (msg, col) = if api_key_buf.trim().is_empty() {
                    (
                        format!(
                            "{} {} {}",
                            tr(lang, "settings.debrid.enter_key_prefix"),
                            prov.display_name(),
                            tr(lang, "settings.debrid.enter_key_suffix"),
                        ),
                        Palette::INK_MUTED,
                    )
                } else {
                    (
                        format!(
                            "{} {}",
                            prov.display_name(),
                            tr(lang, "settings.debrid.enabled_suffix"),
                        ),
                        Palette::EMERALD,
                    )
                };
                ui.add_space(6.0);
                ui.label(egui::RichText::new(msg).font(font_regular(11.5)).color(col));
            }
        },
    );

    (prov_change, key_edited, key_cleared)
}

#[allow(dead_code)]
pub(crate) fn render_tiny_storage_toggle(
    ui: &mut egui::Ui,
    value: &mut bool,
    _avail_w: f32,
    _dt: f32,
) -> bool {
    harbor_toggle_row(
        ui,
        tr("en", "settings.storage.tiny_storage"),
        tr("en", "settings.storage.tiny_storage_desc"),
        value,
        Palette::ACCENT,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::set_reduced_motion;

    fn collect_text(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => out.push(t.galley.job.text.clone()),
                egui::Shape::Vec(v) => {
                    for s in v {
                        walk(s, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for cs in shapes {
            walk(&cs.shape, &mut out);
        }
        out
    }

    #[test]
    fn playback_debrid_and_tiny_storage_settings_render_and_handle_clicks() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        let mut key_buf = "secret-token-value".to_owned();
        let mut tiny = true;

        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = render_seek_step_selector(ui, 15);
                let _ = render_debrid_controls(ui, Some("real_debrid"), &mut key_buf);
                let _ = render_tiny_storage_toggle(ui, &mut tiny, 480.0, 0.016);
            });
        });
        let texts = collect_text(&out.shapes);
        assert!(texts.iter().any(|t| t == "Seek Step"));
        assert!(
            texts.iter().any(|t| t == "15 seconds"),
            "missing selected seek step dropdown value"
        );
        assert!(
            texts.iter().any(|t| t == "Real-Debrid"),
            "missing selected debrid provider dropdown value"
        );
        assert!(
            texts
                .iter()
                .any(|t| t.contains("Tiny-Storage Sliding-Window (512 MB–1 GB)"))
        );
        // Password masking must prevent raw secret token from appearing in painted text
        assert!(!texts.iter().any(|t| t.contains("secret-token-value")));
    }

    #[test]
    fn live_search_filters_across_all_harbor_categories() {
        let anime_hits = filter_settings_catalog("anime4k");
        assert!(
            anime_hits
                .iter()
                .any(|e| e.section == SettingsSection::Playback && e.key == "shaders_mpv"),
            "expected shaders_mpv match for 'anime4k'"
        );

        let ttl_hits = filter_settings_catalog("ttl");
        assert!(
            ttl_hits
                .iter()
                .any(|e| e.section == SettingsSection::System && e.key == "storage_cache"),
            "expected storage_cache match for 'ttl'"
        );

        let sub_hits = filter_settings_catalog("subtitle");
        assert!(
            sub_hits
                .iter()
                .any(|e| e.section == SettingsSection::Languages && e.key == "sub_style"),
            "expected sub_style match for 'subtitle'"
        );
        assert!(
            sub_hits
                .iter()
                .any(|e| e.section == SettingsSection::Languages && e.key == "sub_priority_sync"),
            "expected sub_priority_sync match for 'subtitle'"
        );

        assert!(filter_settings_catalog("   ").is_empty());
        assert!(filter_settings_catalog("nonexistent_xyz_setting").is_empty());
    }

    #[test]
    fn subtitle_style_live_preview_renders_across_bounds_without_panic() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);

        let cases = [
            HarborSettings {
                sub_font_size: 24,
                sub_color: "#FFFFFF".to_owned(),
                sub_bg_opacity: 0,
                sub_outline_size: 0,
                sub_vertical_margin: 8,
                ..HarborSettings::default()
            },
            HarborSettings {
                sub_font_size: 64,
                sub_color: "#FACC15".to_owned(),
                sub_bg_opacity: 100,
                sub_outline_size: 5,
                sub_vertical_margin: 120,
                ..HarborSettings::default()
            },
            HarborSettings {
                sub_font_size: 999,
                sub_color: "invalid-hex".to_owned(),
                sub_bg_opacity: 255,
                sub_outline_size: 255,
                sub_vertical_margin: 500,
                sub_font_style: "mono".to_owned(),
                sub_alignment: "left".to_owned(),
                sub_edge_style: "drop_shadow".to_owned(),
                ..HarborSettings::default()
            },
            HarborSettings {
                sub_font_style: "bold_sans".to_owned(),
                sub_alignment: "right".to_owned(),
                sub_edge_style: "raised".to_owned(),
                ..HarborSettings::default()
            },
            HarborSettings {
                sub_font_style: "serif".to_owned(),
                sub_alignment: "center".to_owned(),
                sub_edge_style: "depressed".to_owned(),
                ..HarborSettings::default()
            },
            HarborSettings {
                sub_font_style: "rounded".to_owned(),
                sub_alignment: "center".to_owned(),
                sub_edge_style: "none".to_owned(),
                ..HarborSettings::default()
            },
        ];

        for harbor in &cases {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    render_subtitle_live_preview(ui, harbor);
                });
            });
            let texts = collect_text(&out.shapes);
            assert!(
                texts.iter().any(|t| t.contains("LIVE PREVIEW")),
                "missing LIVE PREVIEW header"
            );
            assert!(
                texts.iter().any(|t| t.contains("In the silence between frames")),
                "missing sample subtitle text"
            );
        }
    }

    #[test]
    fn focus_visible_and_reduced_motion_paths_render_cleanly() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        set_reduced_motion(&ctx, true);

        let mut toggle_val = true;
        let mut theme_val = "cinema_obsidian";
        let mut raw_input = egui::RawInput::default();
        raw_input.events.push(egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });

        let out = ctx.run(raw_input, |ctx| {
            assert!(is_reduced_motion(ctx));
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = harbor_dropdown_row(
                    ui,
                    "test_dd_focus",
                    "Surface Theme",
                    "Choose surface theme.",
                    &mut theme_val,
                    &[
                        ("pure_black", "Pure Black"),
                        ("cinema_obsidian", "Cinema Obsidian"),
                        ("graphite_slate", "Graphite Slate"),
                    ],
                );
                let _ = harbor_toggle_row(
                    ui,
                    "Auto-skip intros",
                    "Skip opening sequences automatically.",
                    &mut toggle_val,
                    Palette::ACCENT,
                );
                let _ = render_shortcut_keycap(
                    ui,
                    "test_cap_focus",
                    "Ctrl+K",
                    false,
                    Palette::ACCENT,
                    0.016,
                );
                let _ = render_color_swatch_circle(
                    ui,
                    "test_swatch_focus",
                    HARBOR_WHITE_PILL,
                    true,
                    Palette::ACCENT,
                    "Crisp White",
                );
                render_storage_breakdown_bar(
                    ui,
                    Some(CacheBreakdown {
                        streams_bytes: 2 * 1024 * 1024 * 1024,
                        images_bytes: 128 * 1024 * 1024,
                        total_bytes: 2 * 1024 * 1024 * 1024 + 128 * 1024 * 1024,
                    }),
                    Some(10),
                    Palette::ACCENT,
                );
                let _ = switch_user_surface_button(ui, "Switch user", false, None);
            });
        });

        let texts = collect_text(&out.shapes);
        assert!(texts.iter().any(|t| t == "Cinema Obsidian"));
        assert!(texts.iter().any(|t| t == "Auto-skip intros"));
        assert!(texts.iter().any(|t| t == "Ctrl+K"));
        assert!(texts.iter().any(|t| t.contains("streams/")));
    }

    #[test]
    fn settings_sub_items_resolve_cleanly() {
        let state = SettingsPageState::default();
        assert_eq!(state.section, SettingsSection::Playback);
        assert_eq!(state.active_sub_item, Some("play_behavior"));
        for sec in SettingsSection::ALL {
            let def = sec.default_sub_item();
            assert!(!sec.sub_item_label(def).is_empty());
        }
    }

    #[test]
    fn sidebar_accordion_expands_and_folds_back_in_cleanly() {
        let mut state = SettingsPageState::default();
        // Playback starts expanded; Languages starts collapsed.
        assert!(!state.collapsed_categories.contains(&SettingsSection::Playback));
        assert!(state.collapsed_categories.contains(&SettingsSection::Languages));

        // Clicking an already-expanded & selected category header MUST fold it shut immediately.
        state.toggle_category_header(SettingsSection::Playback);
        assert!(state.collapsed_categories.contains(&SettingsSection::Playback));

        // Clicking it again expands it back open and selects it.
        state.toggle_category_header(SettingsSection::Playback);
        assert!(!state.collapsed_categories.contains(&SettingsSection::Playback));
        assert_eq!(state.section, SettingsSection::Playback);

        // Clicking a collapsed category expands it AND selects its default sub-item.
        state.toggle_category_header(SettingsSection::Languages);
        assert!(!state.collapsed_categories.contains(&SettingsSection::Languages));
        assert_eq!(state.section, SettingsSection::Languages);
        assert_eq!(state.active_sub_item, Some("app_lang"));

        // Selecting a sub-item keeps its parent expanded and updates active_sub_item.
        state.select_sub_item(SettingsSection::Languages, "sub_style");
        assert!(!state.collapsed_categories.contains(&SettingsSection::Languages));
        assert_eq!(state.section, SettingsSection::Languages);
        assert_eq!(state.active_sub_item, Some("sub_style"));

        // Clicking the expanded category header folds it back shut!
        state.toggle_category_header(SettingsSection::Languages);
        assert!(state.collapsed_categories.contains(&SettingsSection::Languages));
    }

    #[test]
    fn reset_section_defaults_resets_only_target_section() {
        let mut state = SettingsPageState::default();
        let mut user = UserSettings::default();

        // Mutate fields across Playback and Languages.
        state.harbor.play_behavior = "ask_source".to_owned();
        state.harbor.auto_skip_intros = true;
        state.harbor.app_language = "id".to_owned();
        state.harbor.sub_font_size = 56;
        user.seek_step_secs = 30;
        user.hwdec = false;
        user.last_subtitle_lang = Some("id".to_owned());

        // Reset ONLY Playback.
        let fx = state.reset_section_defaults(SettingsSection::Playback, &mut user);
        assert!(fx.hwdec_changed);
        assert_eq!(state.harbor.play_behavior, "auto_best");
        assert!(!state.harbor.auto_skip_intros);
        assert_eq!(user.seek_step_secs, UserSettings::default().seek_step_secs);
        assert_eq!(user.hwdec, UserSettings::default().hwdec);

        // Languages settings MUST remain untouched.
        assert_eq!(state.harbor.app_language, "id");
        assert_eq!(state.harbor.sub_font_size, 56);
        assert_eq!(user.last_subtitle_lang.as_deref(), Some("id"));

        // Mutate new subtitle style fields, then reset Languages.
        state.harbor.sub_font_style = "mono".to_owned();
        state.harbor.sub_alignment = "left".to_owned();
        state.harbor.sub_edge_style = "raised".to_owned();
        let _ = state.reset_section_defaults(SettingsSection::Languages, &mut user);
        assert_eq!(state.harbor.sub_font_style, "sans");
        assert_eq!(state.harbor.sub_alignment, "center");
        assert_eq!(state.harbor.sub_edge_style, "outline");
    }

    #[test]
    fn reset_defaults_button_only_appears_on_tuning_submenus() {
        // Excluded submenus must NOT show Reset Defaults.
        for (sec, sub) in [
            (SettingsSection::AccountSetup, "profile"),
            (SettingsSection::AccountSetup, "parental"),
            (SettingsSection::AccountSetup, "onboarding"),
            (SettingsSection::UpdatesBackup, "updates"),
            (SettingsSection::UpdatesBackup, "backup"),
            (SettingsSection::SourcesLibrary, "debrid"),
            (SettingsSection::System, "diagnostics"),
            (SettingsSection::System, "storage"),
            (SettingsSection::Playback, "trailers"),
            (SettingsSection::Playback, "osd"),
            (SettingsSection::SourcesLibrary, "library_cards"),
        ] {
            assert!(
                !sub_item_supports_reset(sec, sub),
                "expected Reset Defaults hidden on {:?}::{sub}",
                sec
            );
        }

        // Tuning/configuration submenus MUST show Reset Defaults.
        for (sec, sub) in [
            (SettingsSection::Playback, "play_behavior"),
            (SettingsSection::Playback, "intros"),
            (SettingsSection::Playback, "shaders"),
            (SettingsSection::Playback, "picture"),
            (SettingsSection::Playback, "audio"),
            (SettingsSection::Languages, "app_lang"),
            (SettingsSection::Languages, "sub_priority"),
            (SettingsSection::Languages, "sub_style"),
            (SettingsSection::SourcesLibrary, "filters"),
            (SettingsSection::SourcesLibrary, "p2p"),
            (SettingsSection::Appearance, "theme"),
            (SettingsSection::Appearance, "accent"),
            (SettingsSection::Appearance, "scale"),
            (SettingsSection::ControlsDevices, "shortcuts"),
        ] {
            assert!(
                sub_item_supports_reset(sec, sub),
                "expected Reset Defaults shown on {:?}::{sub}",
                sec
            );
        }
    }

    #[test]
    fn profile_split_actions_queue_distinct_variants() {
        let mut state = SettingsPageState::default();
        state.push_action(SettingsAction::EditActiveProfile);
        state.push_action(SettingsAction::SwitchUser);
        let drained = state.drain_actions();
        assert_eq!(
            drained,
            vec![
                SettingsAction::EditActiveProfile,
                SettingsAction::SwitchUser
            ]
        );
    }

    #[test]
    fn catalog_card_titles_and_subtitles_localize_across_all_languages() {
        for entry in SETTINGS_CATALOG {
            assert_eq!(localized_card_title("en", entry.key), entry.title);
            assert_eq!(localized_card_subtitle("en", entry.key), entry.subtitle);
            for &lang in AppLanguage::ALL {
                assert!(!localized_card_title(lang.code(), entry.key).is_empty());
                assert!(!localized_card_subtitle(lang.code(), entry.key).is_empty());
            }
        }
        // English keywords still match even when searching in localized mode.
        assert!(
            filter_settings_catalog_localized("anime4k", "ja")
                .iter()
                .any(|e| e.key == "shaders_mpv")
        );
    }

    #[test]
    fn http_backends_search_catalog_matches_expected_terms_and_routes_to_sources_library() {
        for query in ["http", "cdn", "nuvio", "aiostreams", "addon", "direct", "ladder"] {
            let hits = filter_settings_catalog(query);
            assert!(
                hits.iter().any(|e| {
                    e.section == SettingsSection::SourcesLibrary && e.key == "http_backends"
                }),
                "expected http_backends match for query '{query}'"
            );
        }
        assert_eq!(sub_item_for_search_key("http_backends"), "http_backends");
        assert_eq!(
            SettingsSection::SourcesLibrary.localized_sub_item_label("http_backends", "en"),
            "HTTP/CDN Backends"
        );
    }

    #[test]
    fn http_backend_ladder_helpers_reorder_add_remove_validate_and_format() {
        let mut backends = Vec::new();
        let mut seq = 1u64;

        // SSRF / invalid URLs must be rejected by normalize_addon_base_url
        assert!(add_http_backend_validated(&mut backends, "Bad", "", "Stremio HTTP", &mut seq).is_err());
        assert!(
            add_http_backend_validated(
                &mut backends,
                "Local",
                "http://127.0.0.1:4242/manifest.json",
                "Stremio HTTP",
                &mut seq
            )
            .is_err()
        );
        assert!(
            add_http_backend_validated(
                &mut backends,
                "File",
                "file:///etc/passwd",
                "Stremio HTTP",
                &mut seq
            )
            .is_err()
        );
        assert!(backends.is_empty());

        // Valid additions normalize URLs and assign unique IDs
        let first = add_http_backend_validated(
            &mut backends,
            "Nuvio Streams",
            "https://nuvio.example.com/manifest.json",
            "Nuvio",
            &mut seq,
        )
        .expect("valid nuvio backend");
        let second = add_http_backend_validated(
            &mut backends,
            "AIOStreams",
            "https://aiostreams.example.com/cfg/token/manifest.json",
            "AIOStreams",
            &mut seq,
        )
        .expect("valid aiostreams backend");
        let third = add_http_backend_validated(
            &mut backends,
            "",
            "https://notorrent.example.org/",
            "Stremio HTTP",
            &mut seq,
        )
        .expect("valid notorrent backend");

        assert_eq!(backends.len(), 3);
        assert_ne!(first.id, second.id);
        assert_ne!(second.id, third.id);
        assert_eq!(first.url, "https://nuvio.example.com");
        assert_eq!(third.name, "notorrent.example.org");

        // Host extraction & subtitle formatting across all statuses
        assert_eq!(
            extract_backend_host("https://aiostreams.example.com/cfg/token/manifest.json"),
            "aiostreams.example.com"
        );
        assert_eq!(
            format_http_backend_subtitle(
                &first,
                Some(&HttpBackendStatus::Ready {
                    latency_ms: 118,
                    detected_name: Some("Nuvio".to_owned()),
                    detected_kind: Some("Nuvio".to_owned()),
                }),
                "en"
            ),
            "nuvio.example.com · Ready · 118ms"
        );
        assert_eq!(
            format_http_backend_subtitle(&first, Some(&HttpBackendStatus::Testing), "en"),
            "nuvio.example.com · Testing"
        );
        assert_eq!(
            format_http_backend_subtitle(
                &first,
                Some(&HttpBackendStatus::Offline {
                    error: "timeout".to_owned()
                }),
                "en"
            ),
            "nuvio.example.com · Offline"
        );
        assert_eq!(
            format_http_backend_subtitle(&first, Some(&HttpBackendStatus::Untested), "en"),
            "nuvio.example.com · Not tested"
        );
        let mut disabled_cfg = first.clone();
        disabled_cfg.enabled = false;
        assert_eq!(
            format_http_backend_subtitle(&disabled_cfg, None, "en"),
            "nuvio.example.com · Disabled"
        );

        // Move Up / Move Down bounds & swaps
        assert!(!move_http_backend_up(&mut backends, 0));
        assert!(!move_http_backend_down(&mut backends, 2));
        assert!(move_http_backend_up(&mut backends, 1));
        assert_eq!(backends[0].id, second.id);
        assert_eq!(backends[1].id, first.id);
        assert!(move_http_backend_down(&mut backends, 0));
        assert_eq!(backends[0].id, first.id);
        assert_eq!(backends[1].id, second.id);

        // Remove returns removed id
        let removed = remove_http_backend(&mut backends, 1);
        assert_eq!(removed.as_deref(), Some(second.id.as_str()));
        assert_eq!(backends.len(), 2);
    }

    #[test]
    fn http_backend_ladder_and_composer_render_headless_without_panic() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        set_reduced_motion(&ctx, true);

        let mut harbor = HarborSettings {
            http_streams_enabled: true,
            prefer_4k_debrid_over_http: false,
            http_backends: vec![
                HttpBackendConfig {
                    id: "b1".to_owned(),
                    name: "Nuvio Streams".to_owned(),
                    url: "https://nuvio.example.com".to_owned(),
                    kind: "Nuvio".to_owned(),
                    enabled: true,
                },
                HttpBackendConfig {
                    id: "b2".to_owned(),
                    name: "AIOStreams".to_owned(),
                    url: "https://aiostreams.example.com".to_owned(),
                    kind: "AIOStreams".to_owned(),
                    enabled: true,
                },
                HttpBackendConfig {
                    id: "b3".to_owned(),
                    name: "NoTorrent".to_owned(),
                    url: "https://notorrent.example.org".to_owned(),
                    kind: "Stremio HTTP".to_owned(),
                    enabled: false,
                },
            ],
            ..HarborSettings::default()
        };

        let mut statuses = HashMap::new();
        statuses.insert(
            "b1".to_owned(),
            HttpBackendStatus::Ready {
                latency_ms: 118,
                detected_name: None,
                detected_kind: None,
            },
        );
        statuses.insert("b2".to_owned(), HttpBackendStatus::Testing);

        let mut composer = HttpBackendComposerState {
            expanded_backend_id: Some("b1".to_owned()),
            composer_open: true,
            name_input: "Custom".to_owned(),
            url_input: "https://custom.example.com/manifest.json".to_owned(),
            kind_input: "Stremio HTTP".to_owned(),
            ..HttpBackendComposerState::default()
        };
        let mut act = InternalActions::default();

        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_http_backends_panel(
                    ui,
                    &mut harbor,
                    &mut composer,
                    &statuses,
                    "en",
                    Palette::ACCENT,
                    0.016,
                    &mut act,
                );
            });
        });

        let texts = collect_text(&out.shapes);
        assert!(texts.iter().any(|t| t == "Instant HTTP/CDN Streams"));
        assert!(texts.iter().any(|t| t == "Use CDN First"));
        assert!(texts.iter().any(|t| t == "Prefer 4K HDR Debrid over HTTP"));
        assert!(texts.iter().any(|t| t == "BACKEND PRIORITY LADDER"));
        assert!(texts.iter().any(|t| t == "01"));
        assert!(texts.iter().any(|t| t == "02"));
        assert!(texts.iter().any(|t| t == "03"));
        assert!(texts.iter().any(|t| t.contains("nuvio.example.com · Ready · 118ms")));
        assert!(texts.iter().any(|t| t.contains("aiostreams.example.com · Testing")));
        assert!(texts.iter().any(|t| t.contains("notorrent.example.org · Disabled")));
        assert!(texts.iter().any(|t| t == "Test connection"));
        assert!(texts.iter().any(|t| t == "Quick presets"));
        assert!(texts.iter().any(|t| t == "Custom Stremio Addon"));
    }

    #[test]
    fn http_backends_panel_hides_empty_state_when_composer_open() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        set_reduced_motion(&ctx, true);
        let mut harbor = HarborSettings::default();
        harbor.http_backends.clear();
        let statuses: HashMap<String, HttpBackendStatus> = HashMap::new();
        let mut act = InternalActions::default();

        // Closed composer: empty-state hint is visible.
        let mut composer_closed = HttpBackendComposerState {
            composer_open: false,
            ..HttpBackendComposerState::default()
        };
        let out_closed = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_http_backends_panel(
                    ui,
                    &mut harbor,
                    &mut composer_closed,
                    &statuses,
                    "en",
                    Palette::ACCENT,
                    0.016,
                    &mut act,
                );
            });
        });
        let closed_texts = collect_text(&out_closed.shapes);
        assert!(closed_texts.iter().any(|t| t.contains("No HTTP/CDN backends configured yet")));

        // Open composer: empty-state hint is hidden so cards do not stack.
        let mut composer_open = HttpBackendComposerState {
            composer_open: true,
            ..HttpBackendComposerState::default()
        };
        let out_open = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_http_backends_panel(
                    ui,
                    &mut harbor,
                    &mut composer_open,
                    &statuses,
                    "en",
                    Palette::ACCENT,
                    0.016,
                    &mut act,
                );
            });
        });
        let open_texts = collect_text(&out_open.shapes);
        assert!(!open_texts.iter().any(|t| t.contains("No HTTP/CDN backends configured yet")));
        assert!(open_texts.iter().any(|t| t == "Quick presets"));
    }

    #[test]
    fn http_ladder_reorder_math_and_preview_ranks() {
        let base_rects = vec![
            Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(400.0, 68.0)),
            Rect::from_min_size(Pos2::new(0.0, 76.0), Vec2::new(400.0, 68.0)),
            Rect::from_min_size(Pos2::new(0.0, 152.0), Vec2::new(400.0, 68.0)),
        ];

        // Dragging item 0 downward across centers (34, 110, 186)
        assert_eq!(compute_ladder_target_idx(0, 34.0, &base_rects), 0);
        assert_eq!(compute_ladder_target_idx(0, 109.0, &base_rects), 0);
        assert_eq!(compute_ladder_target_idx(0, 111.0, &base_rects), 1);
        assert_eq!(compute_ladder_target_idx(0, 187.0, &base_rects), 2);

        // Dragging item 2 upward
        assert_eq!(compute_ladder_target_idx(2, 186.0, &base_rects), 2);
        assert_eq!(compute_ladder_target_idx(2, 109.0, &base_rects), 1);
        assert_eq!(compute_ladder_target_idx(2, 33.0, &base_rects), 0);

        // Sibling displacement when dragging 0 -> 2: items 1 and 2 shift UP by -(68 + 8)
        assert_eq!(compute_ladder_sibling_y_offset(1, 0, 2, 68.0, 8.0), -76.0);
        assert_eq!(compute_ladder_sibling_y_offset(2, 0, 2, 68.0, 8.0), -76.0);

        // Sibling displacement when dragging 2 -> 0: items 0 and 1 shift DOWN by +(68 + 8)
        assert_eq!(compute_ladder_sibling_y_offset(0, 2, 0, 68.0, 8.0), 76.0);
        assert_eq!(compute_ladder_sibling_y_offset(1, 2, 0, 68.0, 8.0), 76.0);

        // Live preview rank badges when dragging 0 -> 2
        assert_eq!(compute_ladder_preview_rank(0, Some((0, 2))), 2);
        assert_eq!(compute_ladder_preview_rank(1, Some((0, 2))), 0);
        assert_eq!(compute_ladder_preview_rank(2, Some((0, 2))), 1);

        // Placeholder top aligns cleanly for both downward and upward drags
        assert_eq!(compute_ladder_placeholder_top(0, 2, 68.0, &base_rects), 152.0);
        assert_eq!(compute_ladder_placeholder_top(2, 0, 68.0, &base_rects), 0.0);
    }

    #[test]
    fn native_backend_card_subtitle_note_and_auto_sort_toggle_render() {
        let native_cfg = HttpBackendConfig {
            id: "native-4khdhub".to_string(),
            name: "4KHDHub".to_string(),
            url: "native://4khdhub".to_string(),
            kind: "Native CDN".to_string(),
            enabled: true,
        };
        let addon_cfg = HttpBackendConfig {
            id: "builtin-plaviohd".to_string(),
            name: "PlavioHD".to_string(),
            url: "https://hd.plavio.site/local".to_string(),
            kind: "Stremio HTTP".to_string(),
            enabled: true,
        };
        assert_eq!(
            format_http_backend_subtitle(
                &native_cfg,
                Some(&HttpBackendStatus::Ready {
                    latency_ms: 379,
                    detected_name: Some("4KHDHub".to_string()),
                    detected_kind: Some("Native CDN".to_string()),
                }),
                "en",
            ),
            "native route · Ready · 379ms"
        );

        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        set_reduced_motion(&ctx, true);
        let mut harbor = HarborSettings {
            http_streams_enabled: true,
            http_auto_sort_by_latency: true,
            http_backends: vec![addon_cfg, native_cfg],
            ..HarborSettings::default()
        };
        let mut composer = HttpBackendComposerState {
            expanded_backend_id: Some("native-4khdhub".to_string()),
            ..HttpBackendComposerState::default()
        };
        let statuses = HashMap::new();
        let mut act = InternalActions::default();

        // Warm up expand animation
        let mut texts = Vec::new();
        for _ in 0..4 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    render_http_backends_panel(
                        ui,
                        &mut harbor,
                        &mut composer,
                        &statuses,
                        "en",
                        Palette::ACCENT,
                        0.5,
                        &mut act,
                    );
                });
            });
            texts = collect_text(&out.shapes);
        }

        assert!(texts.iter().any(|t| t == "Auto-sort by latency"));
        assert!(texts.iter().any(|t| t.contains("Built-in direct route")));
        assert!(!texts.iter().any(|t| t == "Addon URL (base or manifest.json)"));
    }
}
