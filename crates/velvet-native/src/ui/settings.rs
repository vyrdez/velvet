use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use velvet_core::cache::CacheBreakdown;
use velvet_core::models::DebridProvider;
use velvet_core::store::{ALLOWED_SEEK_STEPS, sanitize_seek_step_secs};

use crate::app::VelvetApp;
use crate::icons::{Icon, paint_icon};
use crate::motion::{animate_exp_bool, is_reduced_motion};
use crate::storage::{
    HarborSettings, PreferredQuality, ReduceMotionMode, UserSettingsPathExt, default_cache_root,
};
use crate::theme::{
    ACCENT_SWATCHES, HARBOR_CANVAS, HARBOR_GROUP_LABEL, HARBOR_HAIRLINE, HARBOR_ROW_DIVIDER,
    HARBOR_SURFACE, HARBOR_SURFACE_HOVER, HARBOR_WHITE_PILL, HARBOR_WHITE_PILL_TEXT, Palette,
    Radius, accent_color_or_default, font_bold, font_regular, harbor_ghost_pill_button,
    harbor_toggle_switch, harbor_white_pill_button, lerp_color, paint_focus_ring,
    paint_rounded_image, parse_hex_color, transparent_back_button, with_alpha,
};

const SIDEBAR_BG: Color32 = Color32::from_rgb(0x10, 0x10, 0x14);
const INPUT_BG: Color32 = Color32::from_rgb(0x11, 0x11, 0x15);
const SUBTLE_BORDER_HOVER: Color32 = Color32::from_rgb(0x36, 0x36, 0x42);
const NAV_SELECTED_BG: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x25);
const BADGE_BG: Color32 = Color32::from_rgb(0x23, 0x23, 0x2b);
const SAVED_TOAST_DURATION: Duration = Duration::from_millis(1800);

const SUBTITLE_LANG_OPTIONS: [(Option<&str>, &str); 7] = [
    (None, "Off"),
    (Some("en"), "English"),
    (Some("id"), "Indonesian"),
    (Some("es"), "Spanish"),
    (Some("fr"), "French"),
    (Some("ja"), "Japanese"),
    (Some("ko"), "Korean"),
];

const APP_LANGUAGE_OPTIONS: [(&str, &str); 6] = [
    ("en", "English"),
    ("id", "Indonesian"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
];

const SUBTITLE_COLOR_SWATCHES: [(&str, &str); 5] = [
    ("White", "#FFFFFF"),
    ("Warm Yellow", "#FACC15"),
    ("Cyan", "#38BDF8"),
    ("Mint", "#4ADE80"),
    ("Rose", "#FB7185"),
];

const SHORTCUT_DEFINITIONS: [(&str, &str, &str); 8] = [
    ("play_pause", "Play / Pause", "Space"),
    ("seek_back", "Seek Back", "Left"),
    ("seek_forward", "Seek Forward", "Right"),
    ("fullscreen", "Fullscreen", "F"),
    ("subtitles", "Subtitles", "C"),
    ("mute", "Mute", "M"),
    ("command_palette", "Command Palette", "Ctrl+K"),
    ("shortcuts_help", "Shortcuts Help", "?"),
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

    pub fn heading(self) -> &'static str {
        match self {
            Self::AccountSetup => "Account & setup",
            Self::Playback => "Playback",
            Self::Languages => "Languages & subtitles",
            Self::SourcesLibrary => "Sources & library",
            Self::Appearance => "Appearance",
            Self::ControlsDevices => "Controls & devices",
            Self::System => "System & storage",
            Self::UpdatesBackup => "Updates & backup",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::AccountSetup => {
                "Manage your active profile, parental PIN controls, and taste onboarding."
            }
            Self::Playback => {
                "Tune playback behavior, intro skipping, shaders, picture adjustments, audio, and OSD."
            }
            Self::Languages => {
                "Configure interface language, subtitle priority, timing offset, and live subtitle styling."
            }
            Self::SourcesLibrary => {
                "Connect Debrid providers, filter streams, tune P2P limits, and customize library cards."
            }
            Self::Appearance => {
                "Choose OLED or Harbor surface themes, accent colors, UI scaling, and motion preferences."
            }
            Self::ControlsDevices => {
                "View and remap keyboard shortcuts for playback and navigation."
            }
            Self::System => {
                "Control cache retention, disk limits, storage location, diagnostics, and repair tools."
            }
            Self::UpdatesBackup => {
                "Export or restore .velvet-backup snapshots and manage update checks."
            }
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
                ("filters", "Stream filters"),
                ("p2p", "P2P engine"),
                ("library_cards", "Library & cards"),
            ],
            Self::Appearance => &[
                ("theme", "Surface theme"),
                ("accent", "Accent color"),
                ("scale", "UI scale & motion"),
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
        "stream_filters" => "filters",
        "p2p_engine" => "p2p",
        "library_cards" => "library_cards",
        "surface_theme" => "theme",
        "accent_color" => "accent",
        "ui_scale_motion" => "scale",
        "keyboard_shortcuts" => "shortcuts",
        "storage_cache" => "storage",
        "diagnostics_repair" => "diagnostics",
        "backup_restore" => "backup",
        "updates_version" => "updates",
        _ => "play_behavior",
    }
}

/// Actions emitted by the Harbor Settings screen for `app.rs` to execute.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum SettingsAction {
    SaveHarborSettings(HarborSettings),
    OpenProfileManager,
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
}

#[derive(Debug, Clone)]
pub struct SettingsPageState {
    pub section: SettingsSection,
    pub active_sub_item: Option<&'static str>,
    pub search_query: String,
    pub saved_toast_until: Option<Instant>,
    pub harbor: HarborSettings,
    pub harbor_loaded: bool,
    pub harbor_dirty: bool,
    pub collapsed_categories: BTreeSet<SettingsSection>,
    pub pending_actions: Vec<SettingsAction>,
    pub theintrodb_key_input: String,
    pub theintrodb_status: Option<(String, bool)>,
    pub custom_mpv_flags_input: String,
    pub custom_accent_hex_input: String,
    pub custom_sub_color_input: String,
    pub capturing_shortcut_action: Option<String>,
    pub debrid_test_status: Option<(String, bool)>,
    pub backup_status: Option<(String, bool)>,
    pub p2p_port_input: String,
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
            theintrodb_key_input: harbor.theintrodb_api_key.clone(),
            theintrodb_status: None,
            custom_mpv_flags_input: harbor.custom_mpv_flags.clone(),
            custom_accent_hex_input: harbor.accent_color_hex.clone(),
            custom_sub_color_input: harbor.sub_color.clone(),
            capturing_shortcut_action: None,
            debrid_test_status: None,
            backup_status: None,
            p2p_port_input: if harbor.p2p_port == 0 {
                String::new()
            } else {
                harbor.p2p_port.to_string()
            },
            harbor,
            harbor_loaded: false,
            harbor_dirty: false,
            collapsed_categories: collapsed,
            pending_actions: Vec::new(),
        }
    }
}

impl SettingsPageState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sync_from_harbor(&mut self, harbor: HarborSettings) {
        self.theintrodb_key_input = harbor.theintrodb_api_key.clone();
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

    pub fn drain_actions(&mut self) -> Vec<SettingsAction> {
        std::mem::take(&mut self.pending_actions)
    }

    pub fn mark_saved_toast(&mut self, ctx: &egui::Context) {
        self.saved_toast_until = Some(Instant::now() + SAVED_TOAST_DURATION);
        ctx.request_repaint();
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
    hwdec_changed: bool,
    motion_changed: bool,
    tiny_storage_changed: bool,
    close_now: bool,
    do_retest: bool,
    do_pick_cache: bool,
    do_reset_cache_dir: bool,
    do_clear_cache: bool,
    set_cache_max_gb: Option<Option<u64>>,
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
        keywords: &["library", "cards", "imdb", "tmdb", "badge", "top 10", "history", "watchlist", "server selector"],
    },
    SettingSearchEntry {
        section: SettingsSection::Appearance,
        key: "surface_theme",
        title: "Surface theme",
        subtitle: "Switch between OLED Pure Black and Harbor Charcoal surfaces.",
        keywords: &["appearance", "surface", "theme", "oled", "black", "harbor", "charcoal"],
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
        subtitle: "Adjust interface scale (90%–125%) and OS-synced reduced motion mode.",
        keywords: &["appearance", "ui scale", "zoom", "reduce motion", "animation", "accessibility"],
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

pub(crate) fn filter_settings_catalog(query: &str) -> Vec<&'static SettingSearchEntry> {
    let trimmed = query.trim().to_lowercase();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    SETTINGS_CATALOG
        .iter()
        .filter(|entry| {
            let sec_lbl = entry.section.label().to_lowercase();
            let title_l = entry.title.to_lowercase();
            let sub_l = entry.subtitle.to_lowercase();
            tokens.iter().all(|tok| {
                sec_lbl.contains(tok)
                    || title_l.contains(tok)
                    || sub_l.contains(tok)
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

    let full_rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(full_rect, 0.0, HARBOR_CANVAS);

    let sidebar_w = 260.0_f32.min((full_rect.width() * 0.32).max(210.0));
    let sidebar_rect = Rect::from_min_size(full_rect.min, Vec2::new(sidebar_w, full_rect.height()));
    let main_rect = Rect::from_min_max(
        Pos2::new(sidebar_rect.right(), full_rect.top()),
        full_rect.max,
    );

    // -------------------------------------------------------------------------
    // Left Collapsible Accordion Sidebar (~260px)
    // -------------------------------------------------------------------------
    ui.painter().rect_filled(sidebar_rect, 0.0, SIDEBAR_BG);
    ui.painter().line_segment(
        [
            Pos2::new(sidebar_rect.right() - 0.5, sidebar_rect.top()),
            Pos2::new(sidebar_rect.right() - 0.5, sidebar_rect.bottom()),
        ],
        Stroke::new(1.0_f32, HARBOR_HAIRLINE),
    );

    let search_matches = filter_settings_catalog(&app.settings_page.search_query);
    let is_searching = !app.settings_page.search_query.trim().is_empty();

    let sidebar_inner = sidebar_rect.shrink2(Vec2::new(14.0, 16.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(sidebar_inner), |ui| {
        ui.set_min_size(sidebar_inner.size());
        ui.set_max_size(sidebar_inner.size());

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
                    egui::RichText::new("Settings")
                        .font(font_bold(19.0))
                        .color(Palette::INK),
                );
            },
        );

        ui.add_space(12.0);
        render_sidebar_search_box(ui, &mut app.settings_page.search_query);

        ui.add_space(12.0);
        if render_sidebar_profile_card(app, ctx, ui, dt) {
            act.emit(SettingsAction::OpenProfileManager);
        }

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(10.0);

        // 8 Collapsible Accordion Categories
        egui::ScrollArea::vertical()
            .id_salt("harbor_settings_sidebar_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for sec in SettingsSection::ALL {
                    let match_count = if is_searching {
                        search_matches.iter().filter(|m| m.section == sec).count()
                    } else {
                        0
                    };
                    let collapsed = app.settings_page.collapsed_categories.contains(&sec);
                    let is_selected = !is_searching && app.settings_page.section == sec;

                    let (row_clicked, chevron_clicked) = render_accordion_category_header(
                        ui,
                        sec,
                        is_selected,
                        !collapsed,
                        if is_searching && match_count > 0 {
                            Some(match_count)
                        } else {
                            None
                        },
                        dt,
                    );

                    if chevron_clicked {
                        if collapsed {
                            app.settings_page.collapsed_categories.remove(&sec);
                        } else {
                            app.settings_page.collapsed_categories.insert(sec);
                        }
                    } else if row_clicked {
                        app.settings_page.section = sec;
                        app.settings_page.active_sub_item = Some(sec.default_sub_item());
                        app.settings_page.search_query.clear();
                        app.settings_page.collapsed_categories.remove(&sec);
                    }

                    if !collapsed {
                        ui.add_space(2.0);
                        let resolved_sub = app
                            .settings_page
                            .active_sub_item
                            .unwrap_or_else(|| sec.default_sub_item());
                        for (sub_key, sub_label) in sec.sub_items() {
                            let sub_active = is_selected && resolved_sub == *sub_key;
                            if render_accordion_sub_item(
                                ui,
                                &format!("harbor_sub_{:?}_{sub_key}", sec),
                                sub_label,
                                sub_active,
                                dt,
                            )
                            .clicked()
                            {
                                app.settings_page.section = sec;
                                app.settings_page.active_sub_item = Some(*sub_key);
                                app.settings_page.search_query.clear();
                            }
                        }
                        ui.add_space(4.0);
                    }
                    ui.add_space(2.0);
                }
            });
    });

    // -------------------------------------------------------------------------
    // Right Content Pane: Subtle Header + Auto-Save "Saved" Micro-Toast + Body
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

    let header_inner = content_header_rect.shrink2(Vec2::new(32.0, 0.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(header_inner), |ui| {
        ui.set_min_size(header_inner.size());
        ui.set_max_size(header_inner.size());
        ui.horizontal_centered(|ui| {
            if is_searching {
                ui.label(
                    egui::RichText::new("Search results")
                        .font(font_bold(20.0))
                        .color(Palette::INK),
                );
            } else {
                let sec = app.settings_page.section;
                ui.label(
                    egui::RichText::new(sec.heading())
                        .font(font_bold(20.0))
                        .color(Palette::INK),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                render_saved_micro_toast(app, ctx, ui);
            });
        });
    });

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(content_body_rect), |ui| {
        ui.set_min_size(content_body_rect.size());
        ui.set_max_size(content_body_rect.size());

        egui::ScrollArea::vertical()
            .id_salt("harbor_settings_content_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let avail_w = ui.available_width();
                let pad_x = 40.0_f32.min((avail_w * 0.06).max(20.0));
                let col_w = (avail_w - pad_x * 2.0).clamp(320.0, 740.0);

                ui.add_space(26.0);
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
                                    dt,
                                    &mut act,
                                );
                            } else {
                                let sec = app.settings_page.section;
                                let sub_key = app
                                    .settings_page
                                    .active_sub_item
                                    .unwrap_or_else(|| sec.default_sub_item());
                                ui.label(
                                    egui::RichText::new(sec.sub_item_label(sub_key))
                                        .font(font_bold(18.0))
                                        .color(Palette::INK),
                                );
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(sec.description())
                                            .font(font_regular(13.0))
                                            .color(Palette::INK_MUTED),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(22.0);

                                match sec {
                                    SettingsSection::AccountSetup => {
                                        render_account_setup_pane(app, ui, sub_key, &mut act);
                                    }
                                    SettingsSection::Playback => {
                                        render_playback_pane(app, ui, sub_key, col_w, dt, &mut act);
                                    }
                                    SettingsSection::Languages => {
                                        render_languages_pane(app, ui, sub_key, col_w, &mut act);
                                    }
                                    SettingsSection::SourcesLibrary => {
                                        render_sources_library_pane(app, ui, sub_key, col_w, &mut act);
                                    }
                                    SettingsSection::Appearance => {
                                        render_appearance_pane(app, ui, sub_key, dt, &mut act);
                                    }
                                    SettingsSection::ControlsDevices => {
                                        render_controls_devices_pane(app, ui, dt, &mut act);
                                    }
                                    SettingsSection::System => {
                                        render_system_pane(app, ui, sub_key, col_w, dt, &mut act);
                                    }
                                    SettingsSection::UpdatesBackup => {
                                        render_updates_backup_pane(app, ui, sub_key, &mut act);
                                    }
                                }
                            }
                            ui.add_space(36.0);
                        },
                    );
                });
            });
    });

    ui.advance_cursor_after_rect(full_rect);

    // -------------------------------------------------------------------------
    // Commit Auto-Save & Side Effects
    // -------------------------------------------------------------------------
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
        app.settings_page.mark_saved_toast(ctx);
    }
    if act.harbor_changed {
        let sanitized = app.settings_page.harbor.sanitized();
        app.settings_page.harbor = sanitized.clone();
        app.settings_page.harbor_dirty = true;
        let _ = app.store.save_harbor_settings(&sanitized);
        app.settings_page
            .push_action(SettingsAction::SaveHarborSettings(sanitized));
        app.settings_page.mark_saved_toast(ctx);
    }
    for action in act.emitted {
        app.settings_page.push_action(action);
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
        app.settings_page.mark_saved_toast(ctx);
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
                    egui::RichText::new("Saved")
                        .font(font_bold(12.0))
                        .color(fg),
                );
            });
        });
}

// =============================================================================
// Sidebar Primitives (Search, Profile Card, Collapsible Accordion Categories)
// =============================================================================

fn render_sidebar_search_box(ui: &mut egui::Ui, query: &mut String) {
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
                            egui::RichText::new("Search settings")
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
    dt: f32,
) -> bool {
    let profile = app.store.active_profile().cloned();
    let (name, accent, avatar_tex) = match profile {
        Some(p) => {
            let acc = accent_color_or_default(&p.accent_hex);
            let tex = app
                .profile_ui
                .avatars
                .get(ctx, p.avatar_id)
                .map(|t| t.id());
            (p.name, acc, tex)
        }
        None => ("Default Profile".to_owned(), HARBOR_WHITE_PILL, None),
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
    if let Some(tex_id) = avatar_tex {
        paint_rounded_image(
            ui,
            av_rect,
            tex_id,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            CornerRadius::same(15),
            Color32::WHITE,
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
    painter.circle_stroke(av_center, 15.0 * scale, Stroke::new(1.0_f32, HARBOR_HAIRLINE));

    let text_x = draw_rect.left() + 50.0;
    let name_g = painter.layout_no_wrap(name, font_bold(13.5), Palette::INK);
    painter.galley(
        Pos2::new(text_x, draw_rect.center().y - name_g.size().y - 1.0),
        name_g,
        Palette::INK,
    );
    let sub_g = painter.layout_no_wrap(
        "Switch / Edit".to_owned(),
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

fn render_accordion_category_header(
    ui: &mut egui::Ui,
    sec: SettingsSection,
    selected: bool,
    expanded: bool,
    match_badge: Option<usize>,
    dt: f32,
) -> (bool, bool) {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(format!("harbor_cat_{:?}", sec));
    let w = ui.available_width().max(150.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 36.0), egui::Sense::click());

    let chev_hit = Rect::from_min_max(
        Pos2::new(rect.right() - 30.0, rect.top()),
        rect.max,
    );

    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let reduced = is_reduced_motion(&ctx);
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 18.0, 14.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);
    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let painter = ui.painter();
    if selected {
        painter.rect_filled(draw_rect, CornerRadius::same(8), NAV_SELECTED_BG);
        let indicator = Rect::from_min_max(
            Pos2::new(draw_rect.left() + 2.0, draw_rect.top() + 8.0),
            Pos2::new(draw_rect.left() + 4.5, draw_rect.bottom() - 8.0),
        );
        painter.rect_filled(indicator, CornerRadius::same(2), HARBOR_WHITE_PILL);
    } else if hover_e > 0.01 {
        painter.rect_filled(
            draw_rect,
            CornerRadius::same(8),
            with_alpha(HARBOR_SURFACE_HOVER, hover_e),
        );
    }

    let icon_col = if selected {
        HARBOR_WHITE_PILL
    } else {
        lerp_color(Palette::INK_MUTED, Palette::INK, hover_e)
    };
    let text_col = if selected {
        Palette::INK
    } else {
        lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e)
    };

    let ic_rect = Rect::from_center_size(
        Pos2::new(draw_rect.left() + 20.0, draw_rect.center().y),
        Vec2::splat(14.5),
    );
    paint_icon(painter, ic_rect, sec.icon(), icon_col);

    let font = if selected {
        font_bold(13.0)
    } else {
        font_regular(13.0)
    };
    let g = painter.layout_no_wrap(sec.label().to_owned(), font, text_col);
    painter.galley(
        Pos2::new(draw_rect.left() + 36.0, draw_rect.center().y - g.size().y * 0.5),
        g,
        text_col,
    );

    if let Some(count) = match_badge {
        let badge_txt = count.to_string();
        let bg = painter.layout_no_wrap(badge_txt, font_bold(10.5), HARBOR_WHITE_PILL_TEXT);
        let badge_rect = Rect::from_center_size(
            Pos2::new(draw_rect.right() - 36.0, draw_rect.center().y),
            Vec2::new((bg.size().x + 10.0).max(18.0), 17.0),
        );
        painter.rect_filled(badge_rect, CornerRadius::same(9), HARBOR_WHITE_PILL);
        painter.galley(badge_rect.center() - bg.size() * 0.5, bg, HARBOR_WHITE_PILL_TEXT);
    }

    let chev_icon = if expanded {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let chev_rect = Rect::from_center_size(
        Pos2::new(draw_rect.right() - 15.0, draw_rect.center().y),
        Vec2::splat(12.0),
    );
    paint_icon(
        painter,
        chev_rect,
        chev_icon,
        lerp_color(Palette::INK_MUTED, Palette::INK, hover_e),
    );

    if resp.has_focus() {
        paint_focus_ring(painter, draw_rect, 8.0, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if resp.clicked() {
        let on_chev = resp
            .interact_pointer_pos()
            .is_some_and(|pos| chev_hit.contains(pos));
        (true, on_chev)
    } else {
        (false, false)
    }
}

fn render_accordion_sub_item(
    ui: &mut egui::Ui,
    salt: &str,
    label: &str,
    active: bool,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(salt);
    let w = ui.available_width().max(140.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 18.0, 14.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);
    let scale = if is_reduced_motion(&ctx) { 1.0 } else { 1.0 - 0.03 * press_e };

    let painter = ui.painter();
    let base_inner = Rect::from_min_max(Pos2::new(rect.left() + 26.0, rect.top()), rect.max);
    let inner_rect = Rect::from_center_size(base_inner.center(), base_inner.size() * scale);
    if active {
        painter.rect_filled(inner_rect, CornerRadius::same(6), HARBOR_SURFACE_HOVER);
    } else if hover_e > 0.01 {
        painter.rect_filled(
            inner_rect,
            CornerRadius::same(6),
            with_alpha(HARBOR_SURFACE, hover_e),
        );
    }

    let col = if active {
        HARBOR_WHITE_PILL
    } else {
        lerp_color(Palette::INK_MUTED, Palette::INK_SECONDARY, hover_e)
    };
    let g = painter.layout_no_wrap(
        label.to_owned(),
        if active { font_bold(12.0) } else { font_regular(12.0) },
        col,
    );
    painter.galley(
        Pos2::new(inner_rect.left() + 10.0, inner_rect.center().y - g.size().y * 0.5),
        g,
        col,
    );

    if resp.has_focus() {
        paint_focus_ring(painter, inner_rect, 6.0, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

// =============================================================================
// Cross-Category Search Results
// =============================================================================

fn render_search_results(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    matches: &[&'static SettingSearchEntry],
    col_w: f32,
    dt: f32,
    act: &mut InternalActions,
) {
    ui.label(
        egui::RichText::new(format!(
            "{} matching setting{} for \"{}\"",
            matches.len(),
            if matches.len() == 1 { "" } else { "s" },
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
                    egui::RichText::new("No matching settings")
                        .font(font_bold(15.0))
                        .color(Palette::INK),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Try searching for anime4k, subtitle, debrid, ttl, shortcut, or backup.",
                    )
                    .font(font_regular(12.5))
                    .color(Palette::INK_MUTED),
                );
                ui.add_space(12.0);
                if harbor_ghost_pill_button(ui, "Clear search").clicked() {
                    app.settings_page.search_query.clear();
                }
                ui.add_space(10.0);
            });
        });
        return;
    }

    for entry in matches {
        ui.horizontal(|ui| {
            harbor_group_header(ui, &entry.section.label().to_uppercase());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if harbor_inline_link(ui, &format!("jump_{}", entry.key), "Open section ->")
                    .clicked()
                {
                    app.settings_page.section = entry.section;
                    app.settings_page.active_sub_item = Some(sub_item_for_search_key(entry.key));
                    app.settings_page.collapsed_categories.remove(&entry.section);
                    app.settings_page.search_query.clear();
                }
            });
        });
        ui.add_space(6.0);
        match entry.key {
            "account_profile" => render_card_account_profile(app, ui, act),
            "account_parental" => render_card_parental_pin(ui, act),
            "account_onboarding" => render_card_onboarding(ui, act),
            "play_behavior" => render_card_play_behavior(app, ui, act),
            "intros_up_next" => render_card_intros_up_next(app, ui, act),
            "trailers" => render_card_trailers(app, ui, act),
            "shaders_mpv" => render_card_shaders_mpv(app, ui, act),
            "picture_adjustments" => render_card_picture_adjustments(app, ui, act),
            "audio" => render_card_audio(app, ui, act),
            "osd_controls" => render_card_osd_controls(app, ui, act),
            "lang_tracks" => render_card_languages_tracks(app, ui, act),
            "sub_priority_sync" => render_card_subtitle_priority_sync(app, ui, act),
            "sub_style" => render_card_subtitle_style(app, ui, col_w, act),
            "debrid" => render_card_debrid(app, ui, act),
            "stream_filters" => render_card_stream_filters(app, ui, act),
            "p2p_engine" => render_card_p2p_engine(app, ui, act),
            "library_cards" => render_card_library_cards(app, ui, act),
            "surface_theme" => render_card_surface_theme(app, ui, act),
            "accent_color" => render_card_accent_color(app, ui, dt, act),
            "ui_scale_motion" => render_card_ui_scale_and_motion(app, ui, act),
            "keyboard_shortcuts" => render_card_keyboard_shortcuts(app, ui, dt, act),
            "storage_cache" => render_card_storage_pane(app, ui, col_w, dt, act),
            "diagnostics_repair" => render_card_diagnostics_repair(app, ui, col_w, act),
            "backup_restore" => render_card_backup_restore(app, ui, act),
            "updates_version" => render_card_updates_version(app, ui, act),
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
    sub_key: &str,
    act: &mut InternalActions,
) {
    match sub_key {
        "parental" => {
            harbor_group_header(ui, "PARENTAL CONTROLS & PIN");
            ui.add_space(10.0);
            render_card_parental_pin(ui, act);
        }
        "onboarding" => {
            harbor_group_header(ui, "PERSONALIZATION");
            ui.add_space(10.0);
            render_card_onboarding(ui, act);
        }
        _ => {
            harbor_group_header(ui, "PROFILE & ACCESS");
            ui.add_space(10.0);
            render_card_account_profile(app, ui, act);
        }
    }
}

fn render_card_account_profile(app: &VelvetApp, ui: &mut egui::Ui, act: &mut InternalActions) {
    let profile_summary = match app.store.active_profile() {
        Some(p) => format!("Signed in as {} ({:?})", p.name, p.maturity_level),
        None => "No active profile selected".to_owned(),
    };
    harbor_action_row_card(
        ui,
        "Active profile",
        &profile_summary,
        "Switch / Edit",
        true,
        || act.emit(SettingsAction::OpenProfileManager),
    );
}

fn render_card_parental_pin(ui: &mut egui::Ui, act: &mut InternalActions) {
    harbor_action_row_card(
        ui,
        "Parental controls & PIN",
        "Lock adult profiles behind a 4-digit PIN and manage maturity ratings.",
        "Manage PIN",
        false,
        || act.emit(SettingsAction::OpenParentalPin),
    );
}

fn render_card_onboarding(ui: &mut egui::Ui, act: &mut InternalActions) {
    harbor_action_row_card(
        ui,
        "Onboarding preferences",
        "Re-run the taste onboarding flow to update your personalized Home rows.",
        "Re-run onboarding",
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
    sub_key: &str,
    _col_w: f32,
    _dt: f32,
    act: &mut InternalActions,
) {
    match sub_key {
        "intros" => {
            harbor_group_header(ui, "SKIP INTROS & CREDITS");
            ui.add_space(10.0);
            render_card_intros_up_next(app, ui, act);
        }
        "trailers" => {
            harbor_group_header(ui, "TRAILERS & PREVIEWS");
            ui.add_space(10.0);
            render_card_trailers(app, ui, act);
        }
        "shaders" => {
            harbor_group_header(ui, "ANIME4K & UPSCALE SHADERS");
            ui.add_space(10.0);
            render_card_shaders_mpv(app, ui, act);
        }
        "picture" => {
            harbor_group_header(ui, "COLOR & PICTURE ADJUSTMENTS");
            ui.add_space(10.0);
            render_card_picture_adjustments(app, ui, act);
        }
        "audio" => {
            harbor_group_header(ui, "AUDIO & PASSTHROUGH");
            ui.add_space(10.0);
            render_card_audio(app, ui, act);
        }
        "osd" => {
            harbor_group_header(ui, "ON-SCREEN CONTROLS");
            ui.add_space(10.0);
            render_card_osd_controls(app, ui, act);
        }
        _ => {
            harbor_group_header(ui, "PLAYBACK BEHAVIOR");
            ui.add_space(10.0);
            render_card_play_behavior(app, ui, act);
        }
    }
}

fn render_card_play_behavior(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut InternalActions) {
    harbor_card(ui, |ui| {
        harbor_split_row(
            ui,
            "When you press Play",
            "Start the healthiest stream immediately or ask you to pick a source.",
            |ui| {
                let behavior_opts = [("auto_best", "Auto-play best"), ("ask_source", "Ask source")];
                if let Some(new_val) = harbor_segmented_pills(
                    ui,
                    "play_behavior",
                    &behavior_opts,
                    &app.settings_page.harbor.play_behavior,
                ) {
                    app.settings_page.harbor.play_behavior = new_val.to_owned();
                    act.harbor_changed = true;
                }
            },
        );

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(14.0);

        harbor_split_row(
            ui,
            "Default stream quality",
            "Preferred resolution tier when Smart Auto ranks streams.",
            |ui| {
                ui.with_layout(
                    egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
                    |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        for q in [
                            PreferredQuality::Auto,
                            PreferredQuality::Uhd4k,
                            PreferredQuality::Qhd1440p,
                            PreferredQuality::Fhd1080p,
                            PreferredQuality::Hd720p,
                        ] {
                            let active = app.store.settings.preferred_quality == q;
                            if harbor_choice_pill(ui, &format!("set_q_{:?}", q), q.label(), active)
                                .clicked()
                            {
                                app.store.settings.preferred_quality = q;
                                act.user_settings_changed = true;
                            }
                        }
                    },
                );
            },
        );

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(14.0);

        let cur_step = app.store.seek_step_secs();
        if let Some(new_step) = render_seek_step_selector(ui, cur_step) {
            app.store.settings.seek_step_secs = new_step;
            act.user_settings_changed = true;
        }

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(14.0);

        if harbor_toggle_row(
            ui,
            "Hardware video decoding",
            "Use GPU decoding inside the built-in libmpv engine for smooth 4K HDR.",
            &mut app.store.settings.hwdec,
        ) {
            act.user_settings_changed = true;
            act.hwdec_changed = true;
        }

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(14.0);

        if harbor_toggle_row(
            ui,
            "Auto-play next episode",
            "Automatically queue the next episode when watching a series.",
            &mut app.store.settings.auto_play_next,
        ) {
            act.user_settings_changed = true;
        }
    });
}

fn render_card_intros_up_next(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut InternalActions) {
    harbor_card(ui, |ui| {
        if harbor_toggle_row(
            ui,
            "Show Skip button",
            "Display an unobtrusive Skip pill during detected intros, recaps, and credits.",
            &mut app.settings_page.harbor.show_skip_button,
        ) {
            act.harbor_changed = true;
        }

        ui.add_space(12.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        if harbor_toggle_row(
            ui,
            "Auto-skip intros",
            "Jump past opening title sequences automatically without pressing Skip.",
            &mut app.settings_page.harbor.auto_skip_intros,
        ) {
            act.harbor_changed = true;
        }

        ui.add_space(12.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        if harbor_toggle_row(
            ui,
            "Auto-skip recaps",
            "Automatically skip \"Previously on...\" recaps at the start of episodes.",
            &mut app.settings_page.harbor.auto_skip_recaps,
        ) {
            act.harbor_changed = true;
        }

        ui.add_space(12.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        if harbor_toggle_row(
            ui,
            "Auto-skip credit outros",
            "Skip end credits and jump straight to the next episode countdown.",
            &mut app.settings_page.harbor.auto_skip_credits,
        ) {
            act.harbor_changed = true;
        }

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        harbor_row_header(
            ui,
            "Auto-hide Skip button",
            "Automatically fade out the Skip button if you don't interact with it.",
        );
        ui.add_space(8.0);
        let hide_opts: [(u32, &str); 5] = [
            (0, "Off"),
            (5, "5s"),
            (10, "10s"),
            (15, "15s"),
            (30, "30s"),
        ];
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            for (secs, label) in hide_opts {
                let active = app.settings_page.harbor.auto_hide_skip_secs == secs;
                if harbor_choice_pill(ui, &format!("auto_hide_skip_{secs}"), label, active)
                    .clicked()
                {
                    app.settings_page.harbor.auto_hide_skip_secs = secs;
                    act.harbor_changed = true;
                }
            }
        });

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        harbor_row_header(
            ui,
            "TheIntroDB API key",
            "Optional API key for community-verified intro, recap, and outro timestamps.",
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            harbor_text_input(
                ui,
                "theintrodb_api_key",
                &mut app.settings_page.theintrodb_key_input,
                "Paste TheIntroDB API key...",
                260.0,
                true,
            );
            if harbor_white_pill_button(ui, "Apply / Test").clicked() {
                let trimmed = app.settings_page.theintrodb_key_input.trim().to_owned();
                app.settings_page.harbor.theintrodb_api_key = trimmed.clone();
                act.harbor_changed = true;
                act.emit(SettingsAction::TestTheIntroDbKey(trimmed));
            }
            if !app.settings_page.theintrodb_key_input.is_empty()
                && harbor_ghost_pill_button(ui, "Clear").clicked()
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

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        let mut countdown = app.settings_page.harbor.next_ep_countdown_secs;
        let lbl = if countdown == 0 {
            "Instant".to_owned()
        } else {
            format!("{countdown}s")
        };
        if harbor_slider_u32(
            ui,
            "Next Episode countdown",
            "Seconds to show the Up Next card before automatically starting the next episode.",
            &mut countdown,
            0..=30,
            &lbl,
        ) {
            app.settings_page.harbor.next_ep_countdown_secs = countdown;
            act.harbor_changed = true;
        }
    });
}

fn render_card_trailers(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut InternalActions) {
    harbor_card(ui, |ui| {
        if harbor_toggle_row(
            ui,
            "Detail backdrop autoplay",
            "Automatically play muted trailers behind the title hero on the Detail page.",
            &mut app.settings_page.harbor.detail_trailer_autoplay,
        ) {
            act.harbor_changed = true;
        }

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        let mut dwell = app.settings_page.harbor.hover_preview_dwell_ms;
        let dwell_lbl = format!("{dwell} ms");
        if harbor_slider_u32(
            ui,
            "Hover preview dwell",
            "Delay before expanding a hovered poster card preview.",
            &mut dwell,
            200..=1500,
            &dwell_lbl,
        ) {
            app.settings_page.harbor.hover_preview_dwell_ms = dwell;
            act.harbor_changed = true;
        }
    });
}

fn render_card_shaders_mpv(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut InternalActions) {
    harbor_card(ui, |ui| {
        harbor_row_header(
            ui,
            "Shader preset",
            "Apply real-time GPU upscaling and restoration shaders in libmpv.",
        );
        ui.add_space(8.0);
        let presets = [
            ("off", "Off"),
            ("anime4k_fast", "Anime4K Fast"),
            ("anime4k_high", "Anime4K High"),
            ("cinema_upscale", "Cinema Upscale"),
            ("custom", "Custom"),
        ];
        if let Some(new_preset) = harbor_segmented_pills(
            ui,
            "shader_preset",
            &presets,
            &app.settings_page.harbor.shader_preset,
        ) {
            app.settings_page.harbor.shader_preset = new_preset.to_owned();
            act.harbor_changed = true;
        }

        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            if harbor_ghost_pill_button(ui, "Browse .glsl...").clicked() {
                act.emit(SettingsAction::BrowseCustomShader);
            }
            let path_label = if app.settings_page.harbor.custom_shader_path.trim().is_empty() {
                "No custom .glsl shader selected".to_owned()
            } else {
                app.settings_page.harbor.custom_shader_path.clone()
            };
            ui.label(
                egui::RichText::new(path_label)
                    .font(font_regular(12.0))
                    .color(Palette::INK_MUTED),
            );
        });

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        harbor_row_header(
            ui,
            "Custom mpv.conf flags",
            "Advanced key=value lines passed to libmpv. sRGB / HDR color management invariants remain locked.",
        );
        ui.add_space(8.0);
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
            if harbor_white_pill_button(ui, "Apply").clicked() {
                let flags = app.settings_page.custom_mpv_flags_input.clone();
                app.settings_page.harbor.custom_mpv_flags = flags.clone();
                act.harbor_changed = true;
                act.emit(SettingsAction::ApplyCustomMpvFlags(flags));
            }
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("sRGB/HDR color invariants remain locked.")
                    .font(font_regular(11.5))
                    .color(Palette::INK_MUTED),
            );
        });
    });
}

fn render_card_picture_adjustments(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    act: &mut InternalActions,
) {
    harbor_card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                harbor_row_header(
                    ui,
                    "Picture adjustments",
                    "Fine-tune libmpv video equalizer values from -50 to +50.",
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if harbor_ghost_pill_button(ui, "Reset").clicked() {
                    app.settings_page.harbor.pic_brightness = 0;
                    app.settings_page.harbor.pic_contrast = 0;
                    app.settings_page.harbor.pic_saturation = 0;
                    app.settings_page.harbor.pic_gamma = 0;
                    act.harbor_changed = true;
                }
            });
        });

        ui.add_space(12.0);
        let mut br = app.settings_page.harbor.pic_brightness;
        let br_lbl = format!("{br:+}");
        if harbor_slider_i32(ui, "Brightness", "", &mut br, -50..=50, &br_lbl) {
            app.settings_page.harbor.pic_brightness = br;
            act.harbor_changed = true;
        }
        ui.add_space(8.0);
        let mut co = app.settings_page.harbor.pic_contrast;
        let co_lbl = format!("{co:+}");
        if harbor_slider_i32(ui, "Contrast", "", &mut co, -50..=50, &co_lbl) {
            app.settings_page.harbor.pic_contrast = co;
            act.harbor_changed = true;
        }
        ui.add_space(8.0);
        let mut sa = app.settings_page.harbor.pic_saturation;
        let sa_lbl = format!("{sa:+}");
        if harbor_slider_i32(ui, "Saturation", "", &mut sa, -50..=50, &sa_lbl) {
            app.settings_page.harbor.pic_saturation = sa;
            act.harbor_changed = true;
        }
        ui.add_space(8.0);
        let mut ga = app.settings_page.harbor.pic_gamma;
        let ga_lbl = format!("{ga:+}");
        if harbor_slider_i32(ui, "Gamma", "", &mut ga, -50..=50, &ga_lbl) {
            app.settings_page.harbor.pic_gamma = ga;
            act.harbor_changed = true;
        }
    });
}

fn render_card_audio(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut InternalActions) {
    harbor_card(ui, |ui| {
        let mut vol = app.settings_page.harbor.default_volume;
        let vol_lbl = format!("{vol}%");
        if harbor_slider_u32(
            ui,
            "Default volume",
            "Initial player volume level when starting a new session.",
            &mut vol,
            0..=100,
            &vol_lbl,
        ) {
            app.settings_page.harbor.default_volume = vol;
            act.harbor_changed = true;
        }

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        if harbor_toggle_row(
            ui,
            "HDMI passthrough",
            "Pass Dolby Digital / DTS bitstreams directly to an external AVR or soundbar.",
            &mut app.settings_page.harbor.audio_passthrough,
        ) {
            act.harbor_changed = true;
        }

        ui.add_space(12.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        if harbor_toggle_row(
            ui,
            "Night mode (DRC)",
            "Compress dynamic range so quiet dialogue stays clear without loud explosions.",
            &mut app.settings_page.harbor.audio_night_mode,
        ) {
            act.harbor_changed = true;
        }
    });
}

fn render_card_osd_controls(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut InternalActions) {
    harbor_card(ui, |ui| {
        let mut osd = app.settings_page.harbor.osd_hide_delay_ms;
        let osd_lbl = format!("{:.1}s", osd as f32 / 1000.0);
        if harbor_slider_u32(
            ui,
            "OSD hide delay",
            "Milliseconds of pointer inactivity before player controls fade away.",
            &mut osd,
            1000..=8000,
            &osd_lbl,
        ) {
            app.settings_page.harbor.osd_hide_delay_ms = osd;
            act.harbor_changed = true;
        }
    });
}

// =============================================================================
// 3. Languages Pane (+ Live Visual Subtitle Preview Widget)
// =============================================================================

fn render_languages_pane(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    sub_key: &str,
    col_w: f32,
    act: &mut InternalActions,
) {
    match sub_key {
        "sub_priority" => {
            harbor_group_header(ui, "SUBTITLE PRIORITY & SYNC");
            ui.add_space(10.0);
            render_card_subtitle_priority_sync(app, ui, act);
        }
        "sub_style" => {
            harbor_group_header(ui, "SUBTITLE STYLE & LIVE PREVIEW");
            ui.add_space(10.0);
            render_card_subtitle_style(app, ui, col_w, act);
        }
        _ => {
            harbor_group_header(ui, "APP & TRACK LANGUAGES");
            ui.add_space(10.0);
            render_card_languages_tracks(app, ui, act);
        }
    }
}

fn render_card_languages_tracks(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    act: &mut InternalActions,
) {
    harbor_card(ui, |ui| {
        harbor_row_header(
            ui,
            "App language",
            "Interface language for menus, labels, and metadata requests.",
        );
        ui.add_space(8.0);
        if let Some(new_lang) = harbor_segmented_pills(
            ui,
            "app_language",
            &APP_LANGUAGE_OPTIONS,
            &app.settings_page.harbor.app_language,
        ) {
            app.settings_page.harbor.app_language = new_lang.to_owned();
            act.harbor_changed = true;
        }

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        let profile_audio = app
            .store
            .active_profile()
            .map(|p| p.preferred_audio_lang.clone())
            .unwrap_or_else(|| "Original".to_owned());
        harbor_row_header(
            ui,
            "Preferred audio & subtitle language",
            &format!(
                "Profile audio track preference: {profile_audio}. Choose default subtitle language below."
            ),
        );
        ui.add_space(8.0);
        let active_lang = app.store.settings.last_subtitle_lang.clone();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            for (code, label) in SUBTITLE_LANG_OPTIONS {
                let active = match (active_lang.as_deref(), code) {
                    (None, None) => true,
                    (Some(cur), Some(c)) => cur.eq_ignore_ascii_case(c),
                    _ => false,
                };
                let suffix = code.unwrap_or("off");
                if harbor_choice_pill(ui, &format!("set_sub_lang_{suffix}"), label, active)
                    .clicked()
                {
                    app.store.settings.last_subtitle_lang = code.map(str::to_owned);
                    act.user_settings_changed = true;
                }
            }
        });
    });
}

fn render_card_subtitle_priority_sync(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    act: &mut InternalActions,
) {
    harbor_card(ui, |ui| {
        harbor_row_header(
            ui,
            "Subtitle source priority",
            "Order in which Velvet loads subtitle tracks when playback starts.",
        );
        ui.add_space(8.0);
        let priority_opts = [
            ("opensubtitles_first", "OpenSubtitles first"),
            ("embedded_first", "Embedded tracks first"),
            ("local_first", "Local files first"),
        ];
        if let Some(new_prio) = harbor_segmented_pills(
            ui,
            "sub_source_priority",
            &priority_opts,
            &app.settings_page.harbor.subtitle_source_priority,
        ) {
            app.settings_page.harbor.subtitle_source_priority = new_prio.to_owned();
            act.harbor_changed = true;
        }

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        let mut offset = app.settings_page.harbor.default_sub_offset_ms;
        let offset_lbl = format!("{offset:+} ms");
        if harbor_slider_i32(
            ui,
            "Default sync offset (ms)",
            "Global subtitle timing adjustment applied to external tracks.",
            &mut offset,
            -5000..=5000,
            &offset_lbl,
        ) {
            app.settings_page.harbor.default_sub_offset_ms = offset;
            act.harbor_changed = true;
        }
    });
}

fn render_card_subtitle_style(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    _col_w: f32,
    act: &mut InternalActions,
) {
    harbor_card(ui, |ui| {
        harbor_row_header(
            ui,
            "Subtitle style",
            "Preview subtitle readability over a simulated 16:9 cinema frame in real time.",
        );
        ui.add_space(12.0);

        render_subtitle_live_preview(ui, &app.settings_page.harbor);

        ui.add_space(16.0);
        let mut font_sz = app.settings_page.harbor.sub_font_size;
        let font_sz_lbl = format!("{font_sz} px");
        if harbor_slider_u32(
            ui,
            "Font size",
            "",
            &mut font_sz,
            24..=64,
            &font_sz_lbl,
        ) {
            app.settings_page.harbor.sub_font_size = font_sz;
            act.harbor_changed = true;
        }

        ui.add_space(12.0);
        ui.label(
            egui::RichText::new("Subtitle color")
                .font(font_bold(13.0))
                .color(Palette::INK),
        );
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            for (name, hex) in SUBTITLE_COLOR_SWATCHES {
                let active = app
                    .settings_page
                    .harbor
                    .sub_color
                    .eq_ignore_ascii_case(hex);
                let col = parse_hex_color(hex).unwrap_or(Color32::WHITE);
                if render_color_swatch_circle(
                    ui,
                    &format!("sub_col_{name}"),
                    col,
                    active,
                    name,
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

        ui.add_space(12.0);
        let mut opacity = app.settings_page.harbor.sub_bg_opacity as u32;
        let opacity_lbl = format!("{opacity}%");
        if harbor_slider_u32(
            ui,
            "Background opacity",
            "",
            &mut opacity,
            0..=100,
            &opacity_lbl,
        ) {
            app.settings_page.harbor.sub_bg_opacity = opacity.min(100) as u8;
            act.harbor_changed = true;
        }

        ui.add_space(10.0);
        let mut outline = app.settings_page.harbor.sub_outline_size as u32;
        let outline_lbl = format!("{outline} px");
        if harbor_slider_u32(
            ui,
            "Outline size",
            "",
            &mut outline,
            0..=5,
            &outline_lbl,
        ) {
            app.settings_page.harbor.sub_outline_size = outline.min(5) as u8;
            act.harbor_changed = true;
        }

        ui.add_space(10.0);
        let mut margin = app.settings_page.harbor.sub_vertical_margin;
        let margin_lbl = format!("{margin} px");
        if harbor_slider_u32(
            ui,
            "Vertical margin",
            "",
            &mut margin,
            8..=120,
            &margin_lbl,
        ) {
            app.settings_page.harbor.sub_vertical_margin = margin;
            act.harbor_changed = true;
        }
    });
}

/// Interactive 16:9 movie-frame preview widget rendering live subtitle typography,
/// color, backdrop opacity, outline stroke, and bottom vertical margin.
pub(crate) fn render_subtitle_live_preview(ui: &mut egui::Ui, harbor: &HarborSettings) {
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
        "LIVE PREVIEW".to_owned(),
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
    let sample_text = "In the silence between frames,\nevery word should stay effortless to read.";
    let galley = painter.layout(
        sample_text.to_owned(),
        font_bold(preview_font_px),
        sub_color,
        (rect.width() - 48.0).max(160.0),
    );

    let scaled_margin = (harbor.sub_vertical_margin.min(120) as f32 * 0.45)
        .clamp(6.0, (rect.height() - galley.size().y - 16.0).max(6.0));
    let text_pos = Pos2::new(
        rect.center().x - galley.size().x * 0.5,
        (rect.bottom() - scaled_margin - galley.size().y).max(rect.top() + 26.0),
    );

    // Backdrop box opacity (0..=100)
    let opacity_pct = harbor.sub_bg_opacity.min(100);
    if opacity_pct > 0 {
        let bg_alpha = ((opacity_pct as f32 / 100.0) * 235.0).round() as u8;
        let bg_rect = Rect::from_min_size(text_pos, galley.size()).expand2(Vec2::new(12.0, 5.0));
        painter.rect_filled(
            bg_rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(0, 0, 0, bg_alpha),
        );
    }

    // Outline stroke (0..=5) rendered via 8-direction offsets
    let outline_px = harbor.sub_outline_size.min(5) as f32 * 0.65;
    if outline_px > 0.05 {
        let outline_col = Color32::from_rgba_unmultiplied(0, 0, 0, 230);
        let outline_galley = painter.layout(
            sample_text.to_owned(),
            font_bold(preview_font_px),
            outline_col,
            (rect.width() - 48.0).max(160.0),
        );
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

fn render_sources_library_pane(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    sub_key: &str,
    _col_w: f32,
    act: &mut InternalActions,
) {
    match sub_key {
        "filters" => {
            harbor_group_header(ui, "STREAM FILTERS & CODECS");
            ui.add_space(10.0);
            render_card_stream_filters(app, ui, act);
        }
        "p2p" => {
            harbor_group_header(ui, "P2P ENGINE");
            ui.add_space(10.0);
            render_card_p2p_engine(app, ui, act);
        }
        "library_cards" => {
            harbor_group_header(ui, "LIBRARY & CARDS");
            ui.add_space(10.0);
            render_card_library_cards(app, ui, act);
        }
        _ => {
            harbor_group_header(ui, "DEBRID PROVIDERS");
            ui.add_space(10.0);
            render_card_debrid(app, ui, act);
        }
    }
}

fn render_card_debrid(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut InternalActions) {
    harbor_card(ui, |ui| {
        let (prov_change, _key_edited, key_cleared) = render_debrid_controls(
            ui,
            app.store.settings.debrid_provider.as_deref(),
            &mut app.debrid_api_key_input,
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

        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            if harbor_white_pill_button(ui, "Test & Save").clicked() {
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
            if let Some((ref msg, is_err)) = app.settings_page.debrid_test_status {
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
        });
    });
}

fn render_card_stream_filters(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut InternalActions) {
    harbor_card(ui, |ui| {
        if harbor_toggle_row(
            ui,
            "Exclude CAM / TS / Screener",
            "Hide low-quality theatrical camrips and telesync releases from stream results.",
            &mut app.settings_page.harbor.exclude_cam_ts,
        ) {
            act.harbor_changed = true;
        }

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        let mut max_gb = app.settings_page.harbor.max_stream_gb;
        let max_lbl = if max_gb <= 0.05 {
            "Unlimited".to_owned()
        } else {
            format!("{max_gb:.0} GB")
        };
        if harbor_slider_f32(
            ui,
            "Max stream size (GB)",
            "Filter out streams larger than this threshold (0 = Unlimited).",
            &mut max_gb,
            0.0..=80.0,
            &max_lbl,
        ) {
            app.settings_page.harbor.max_stream_gb = if max_gb < 0.5 { 0.0 } else { max_gb.round() };
            act.harbor_changed = true;
        }

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        harbor_row_header(
            ui,
            "Preferred codec",
            "Prioritize matching video codecs when multiple healthy streams are available.",
        );
        ui.add_space(8.0);
        let codecs = [
            ("auto", "Auto"),
            ("hevc", "HEVC"),
            ("av1", "AV1"),
            ("h264", "H.264"),
        ];
        if let Some(new_codec) = harbor_segmented_pills(
            ui,
            "prefer_codec",
            &codecs,
            &app.settings_page.harbor.prefer_codec,
        ) {
            app.settings_page.harbor.prefer_codec = new_codec.to_owned();
            act.harbor_changed = true;
        }

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        if harbor_toggle_row(
            ui,
            "Prefer HDR / Dolby Vision",
            "Rank HDR10 and Dolby Vision streams above SDR when your display supports them.",
            &mut app.settings_page.harbor.prefer_hdr,
        ) {
            act.harbor_changed = true;
        }
    });
}

fn render_card_p2p_engine(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut InternalActions) {
    harbor_card(ui, |ui| {
        harbor_row_header(
            ui,
            "Listen port",
            "Fixed TCP/UDP port for incoming peer connections (leave blank or 0 for automatic).",
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let te = harbor_text_input(
                ui,
                "p2p_listen_port",
                &mut app.settings_page.p2p_port_input,
                "Auto (0)",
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
            ui.label(
                egui::RichText::new(if app.settings_page.harbor.p2p_port == 0 {
                    "Current: Automatic"
                } else {
                    "Current: Custom port"
                })
                .font(font_regular(12.0))
                .color(Palette::INK_MUTED),
            );
        });

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        let mut conc = app.settings_page.harbor.p2p_max_concurrent;
        let conc_lbl = conc.to_string();
        if harbor_slider_u32(
            ui,
            "Max concurrent torrents",
            "Maximum active P2P swarms allowed simultaneously (including preloads).",
            &mut conc,
            1..=8,
            &conc_lbl,
        ) {
            app.settings_page.harbor.p2p_max_concurrent = conc;
            act.harbor_changed = true;
        }

        ui.add_space(12.0);
        let mut peers = app.settings_page.harbor.p2p_peer_limit;
        let peers_lbl = peers.to_string();
        if harbor_slider_u32(
            ui,
            "Peer limit",
            "Maximum connected peers per active stream.",
            &mut peers,
            16..=256,
            &peers_lbl,
        ) {
            app.settings_page.harbor.p2p_peer_limit = peers;
            act.harbor_changed = true;
        }
    });
}

fn render_card_library_cards(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut InternalActions) {
    harbor_card(ui, |ui| {
        if harbor_toggle_row(
            ui,
            "Show IMDb badge",
            "Display IMDb rating badges on movie and series posters.",
            &mut app.settings_page.harbor.show_imdb_badge,
        ) {
            act.harbor_changed = true;
        }

        ui.add_space(12.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        if harbor_toggle_row(
            ui,
            "Show TMDB badge",
            "Display TMDB community score badges on library cards.",
            &mut app.settings_page.harbor.show_tmdb_badge,
        ) {
            act.harbor_changed = true;
        }

        ui.add_space(12.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        if harbor_toggle_row(
            ui,
            "Show Top 10 row",
            "Include the ranked Top 10 carousel on the Home screen.",
            &mut app.settings_page.harbor.show_top10_row,
        ) {
            act.harbor_changed = true;
        }

        ui.add_space(12.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        if harbor_toggle_row(
            ui,
            "Show Server Selector on Detail Page",
            "Reveal the manual server list directly on the Detail page.",
            &mut app.store.settings.show_sources_in_detail,
        ) {
            act.user_settings_changed = true;
        }

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        let h_count = app.store.history.len();
        let w_count = app.store.watchlist.len();
        harbor_row_header(
            ui,
            "Local library history",
            "Clear Continue Watching progress or remove all saved titles from My List.",
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            if harbor_ghost_pill_button(ui, &format!("Clear Continue Watching ({h_count})"))
                .clicked()
            {
                app.store.clear_history();
            }
            if harbor_ghost_pill_button(ui, &format!("Clear My List ({w_count})")).clicked() {
                app.store.clear_watchlist();
            }
        });
    });
}

// =============================================================================
// 5. Appearance Pane
// =============================================================================

fn render_appearance_pane(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    sub_key: &str,
    dt: f32,
    act: &mut InternalActions,
) {
    match sub_key {
        "accent" => {
            harbor_group_header(ui, "ACCENT COLOR");
            ui.add_space(10.0);
            render_card_accent_color(app, ui, dt, act);
        }
        "scale" => {
            harbor_group_header(ui, "SCALE & MOTION");
            ui.add_space(10.0);
            render_card_ui_scale_and_motion(app, ui, act);
        }
        _ => {
            harbor_group_header(ui, "SURFACE THEME");
            ui.add_space(10.0);
            render_card_surface_theme(app, ui, act);
        }
    }
}

fn render_card_surface_theme(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut InternalActions) {
    harbor_card(ui, |ui| {
        harbor_row_header(
            ui,
            "Surface theme",
            "Choose between deep OLED Pure Black and soft matte Harbor Charcoal.",
        );
        ui.add_space(10.0);
        let themes = [
            ("oled_black", "OLED Pure Black"),
            ("harbor_charcoal", "Harbor Charcoal"),
        ];
        if let Some(new_theme) = harbor_segmented_pills(
            ui,
            "surface_theme",
            &themes,
            &app.settings_page.harbor.surface_theme,
        ) {
            app.settings_page.harbor.surface_theme = new_theme.to_owned();
            act.harbor_changed = true;
        }
    });
}

fn render_card_accent_color(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    _dt: f32,
    act: &mut InternalActions,
) {
    harbor_card(ui, |ui| {
        harbor_row_header(
            ui,
            "Accent color",
            "Used for playback progress scrubbers, live highlights, and active accents.",
        );
        ui.add_space(12.0);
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
                egui::RichText::new("Custom hex:")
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
            let preview_col = accent_color_or_default(&app.settings_page.harbor.accent_color_hex);
            let (sw_r, _) = ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::hover());
            ui.painter().circle_filled(sw_r.center(), 8.0, preview_col);
            ui.painter()
                .circle_stroke(sw_r.center(), 8.0, Stroke::new(1.0_f32, HARBOR_HAIRLINE));
        });
    });
}

fn render_card_ui_scale_and_motion(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    act: &mut InternalActions,
) {
    harbor_card(ui, |ui| {
        harbor_row_header(
            ui,
            "UI scale",
            "Scale interface typography and controls for 1080p, 1440p, or 4K displays.",
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            for pct in [90u32, 100, 110, 125] {
                let active = app.settings_page.harbor.ui_scale_pct == pct;
                if harbor_choice_pill(ui, &format!("ui_scale_{pct}"), &format!("{pct}%"), active)
                    .clicked()
                {
                    app.settings_page.harbor.ui_scale_pct = pct;
                    act.harbor_changed = true;
                }
            }
        });

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        let os_state = if app.os_reduced_motion {
            "Windows animation setting: Reduced"
        } else {
            "Windows animation setting: Normal"
        };
        harbor_row_header(
            ui,
            "Reduce Motion",
            &format!("Disables scale/translate motion and caps fades to <= 150 ms. ({os_state})"),
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            for mode in [
                ReduceMotionMode::Auto,
                ReduceMotionMode::On,
                ReduceMotionMode::Off,
            ] {
                let active = app.store.settings.reduce_motion == mode;
                if harbor_choice_pill(ui, &format!("set_motion_{:?}", mode), mode.label(), active)
                    .clicked()
                {
                    app.store.settings.reduce_motion = mode;
                    act.user_settings_changed = true;
                    act.motion_changed = true;
                }
            }
        });
    });
}

// =============================================================================
// 6. Controls & Devices Pane (Interactive Keyboard Shortcuts Remapper)
// =============================================================================

fn render_controls_devices_pane(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    dt: f32,
    act: &mut InternalActions,
) {
    harbor_group_header(ui, "KEYBOARD SHORTCUTS");
    ui.add_space(8.0);
    render_card_keyboard_shortcuts(app, ui, dt, act);
}

fn render_card_keyboard_shortcuts(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    dt: f32,
    act: &mut InternalActions,
) {
    harbor_card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                harbor_row_header(
                    ui,
                    "Keyboard shortcuts",
                    "Click any keycap to rebind it. Press Escape to cancel capture.",
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if harbor_ghost_pill_button(ui, "Reset defaults").clicked() {
                    app.settings_page.harbor.shortcut_overrides.clear();
                    app.settings_page.capturing_shortcut_action = None;
                    act.harbor_changed = true;
                }
            });
        });

        ui.add_space(12.0);
        for (idx, (action_id, action_label, default_key)) in SHORTCUT_DEFINITIONS.iter().enumerate()
        {
            if idx > 0 {
                paint_hairline_divider(ui);
            }
            let is_capturing = app
                .settings_page
                .capturing_shortcut_action
                .as_deref()
                == Some(*action_id);
            let current_binding = app
                .settings_page
                .harbor
                .shortcut_overrides
                .get(*action_id)
                .map(String::as_str)
                .unwrap_or(*default_key);

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(*action_label)
                        .font(font_regular(13.5))
                        .color(Palette::INK),
                );
                if app
                    .settings_page
                    .harbor
                    .shortcut_overrides
                    .contains_key(*action_id)
                {
                    ui.label(
                        egui::RichText::new("Custom")
                            .font(font_regular(11.0))
                            .color(Palette::INK_MUTED),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let cap_label = if is_capturing {
                        "Press key..."
                    } else {
                        current_binding
                    };
                    if render_shortcut_keycap(
                        ui,
                        &format!("shortcut_cap_{action_id}"),
                        cap_label,
                        is_capturing,
                        dt,
                    )
                    .clicked()
                    {
                        if is_capturing {
                            app.settings_page.capturing_shortcut_action = None;
                        } else {
                            app.settings_page.capturing_shortcut_action =
                                Some((*action_id).to_owned());
                        }
                    }
                });
            });
            ui.add_space(8.0);
        }
    });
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
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(salt);
    let fg = if capturing {
        HARBOR_WHITE_PILL_TEXT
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
        HARBOR_WHITE_PILL
    } else {
        lerp_color(INPUT_BG, HARBOR_SURFACE_HOVER, hover_e)
    };
    let border = if capturing {
        HARBOR_WHITE_PILL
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

fn render_system_pane(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    sub_key: &str,
    col_w: f32,
    dt: f32,
    act: &mut InternalActions,
) {
    match sub_key {
        "diagnostics" => {
            harbor_group_header(ui, "DIAGNOSTICS & REPAIR");
            ui.add_space(10.0);
            render_card_diagnostics_repair(app, ui, col_w, act);
        }
        _ => {
            harbor_group_header(ui, "STREAM CACHE & STORAGE");
            ui.add_space(10.0);
            render_card_storage_pane(app, ui, col_w, dt, act);
        }
    }
}

fn render_card_storage_pane(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    col_w: f32,
    dt: f32,
    act: &mut InternalActions,
) {
    harbor_card(ui, |ui| {
        // Keep cached files for (TTL segmented pills)
        harbor_row_header(
            ui,
            "Keep cached files for",
            "Automatically evict inactive cached stream files older than this retention window.",
        );
        ui.add_space(8.0);
        let ttl_opts: [(u32, &str); 4] = [
            (12, "12h"),
            (24, "24h"),
            (168, "7d"),
            (0, "Forever"),
        ];
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            for (hours, label) in ttl_opts {
                let active = app.settings_page.harbor.cache_ttl_hours == hours;
                if harbor_choice_pill(ui, &format!("cache_ttl_{hours}"), label, active).clicked() {
                    app.settings_page.harbor.cache_ttl_hours = hours;
                    act.harbor_changed = true;
                }
            }
        });

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        // Keep at most (GB) slider + Unlimited toggle
        let is_unlimited = app.store.settings.cache_max_gb.is_none();
        let mut cap_gb = app.store.settings.cache_max_gb.unwrap_or(10).clamp(2, 100) as u32;
        let cap_label = if is_unlimited {
            "Unlimited".to_owned()
        } else {
            format!("{cap_gb} GB")
        };
        if harbor_slider_u32(
            ui,
            "Keep at most (GB)",
            "LRU eviction removes oldest inactive streams and images when disk usage exceeds this limit.",
            &mut cap_gb,
            2..=100,
            &cap_label,
        ) {
            act.set_cache_max_gb = Some(Some(cap_gb as u64));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if harbor_choice_pill(ui, "cache_cap_unlimited", "Unlimited", is_unlimited).clicked() {
                if is_unlimited {
                    act.set_cache_max_gb = Some(Some(10));
                } else {
                    act.set_cache_max_gb = Some(None);
                }
            }
        });

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        if harbor_toggle_row(
            ui,
            "Delete after I finish watching",
            "Immediately reclaim cached stream pieces once playback reaches the end.",
            &mut app.settings_page.harbor.delete_after_watch,
        ) {
            act.harbor_changed = true;
        }

        ui.add_space(12.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        if render_tiny_storage_toggle(
            ui,
            &mut app.store.settings.tiny_storage_mode,
            (col_w - 32.0).max(200.0),
            dt,
        ) {
            act.user_settings_changed = true;
            act.tiny_storage_changed = true;
        }

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        // Cache location row with DEFAULT badge + path + Change folder + Reset
        let cache_root = app.store.settings.effective_cache_root();
        let cache_path_str = cache_root.to_string_lossy().into_owned();
        let is_custom_dir = app.store.settings.cache_dir.is_some();

        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Cache location")
                    .font(font_bold(13.5))
                    .color(Palette::INK),
            );
            ui.add_space(6.0);
            harbor_pill_badge(
                ui,
                if is_custom_dir { "CUSTOM" } else { "DEFAULT" },
            );
        });
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(&cache_path_str)
                    .font(egui::FontId::monospace(11.5))
                    .color(Palette::INK_MUTED),
            )
            .wrap(),
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            let change_lbl = if app.cache_busy {
                "Working..."
            } else {
                "Change folder"
            };
            if harbor_ghost_pill_button(ui, change_lbl).clicked() && !app.cache_busy {
                act.do_pick_cache = true;
            }
            if is_custom_dir
                && harbor_ghost_pill_button(ui, "Reset").clicked()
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

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        // Visual progress bar & breakdown of streams/ + images/ (CacheBreakdown)
        let breakdown = app.cache_usage.map(|u| CacheBreakdown {
            streams_bytes: u.streams_bytes,
            images_bytes: u.images_bytes,
            total_bytes: u.total_bytes(),
        });
        render_storage_breakdown_bar(ui, breakdown, app.store.settings.cache_max_gb);

        ui.add_space(10.0);
        if harbor_ghost_pill_button(ui, "Clear cache now").clicked() && !app.cache_busy {
            act.do_clear_cache = true;
        }
    });
}

fn render_storage_breakdown_bar(
    ui: &mut egui::Ui,
    breakdown: Option<CacheBreakdown>,
    max_gb: Option<u64>,
) {
    let Some(b) = breakdown else {
        ui.label(
            egui::RichText::new("Calculating disk usage...")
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
        painter.rect_filled(sr, CornerRadius::same(4), HARBOR_WHITE_PILL);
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
        None => "Unlimited".to_owned(),
    };
    ui.add(
        egui::Label::new(
            egui::RichText::new(format!(
                "{} used of {}  ·  streams/ {}  ·  images/ {}",
                velvet_core::cache::format_bytes(b.total_bytes),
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
    act: &mut InternalActions,
) {
    harbor_card(ui, |ui| {
        let _ = harbor_toggle_row(
            ui,
            "Performance HUD",
            "Show live frame-time, repaint rate, and process RAM telemetry overlay (shortcut: F3).",
            &mut app.perf_hud.visible,
        );

        ui.add_space(12.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        let engine_ok = app.mpv.is_some();
        let status_text = if engine_ok {
            "Embedded libmpv OpenGL Active"
        } else {
            "libmpv-2.dll not loaded"
        };
        ui.horizontal(|ui| {
            let dot_col = if engine_ok {
                Palette::EMERALD
            } else {
                Palette::ACCENT
            };
            let (dr, _) = ui.allocate_exact_size(Vec2::new(10.0, 16.0), egui::Sense::hover());
            ui.painter().circle_filled(dr.center(), 4.0, dot_col);
            ui.label(
                egui::RichText::new(format!("Player engine: {status_text}"))
                    .font(font_regular(12.5))
                    .color(Palette::INK_SECONDARY),
            );
        });

        ui.add_space(8.0);
        let bw_text = if app.bandwidth_checking {
            "Checking download speed...".to_owned()
        } else if let Some(mbps) = app.bandwidth_mbps {
            format!("Network speed: {:.1} Mbps", mbps)
        } else {
            "Network speed: Offline / Unknown".to_owned()
        };
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(bw_text)
                    .font(font_regular(12.5))
                    .color(Palette::INK_SECONDARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !app.bandwidth_checking && harbor_ghost_pill_button(ui, "Re-test").clicked() {
                    act.do_retest = true;
                }
            });
        });

        ui.add_space(14.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            if harbor_ghost_pill_button(ui, "Open logs folder").clicked() {
                act.emit(SettingsAction::OpenLogsFolder);
            }
            if harbor_ghost_pill_button(ui, "Clear metadata cache").clicked() {
                act.emit(SettingsAction::ClearMetadataCache);
            }
        });
    });
}

// =============================================================================
// 8. Updates & Backup Pane
// =============================================================================

fn render_updates_backup_pane(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    sub_key: &str,
    act: &mut InternalActions,
) {
    match sub_key {
        "updates" => {
            harbor_group_header(ui, "UPDATES & VERSION");
            ui.add_space(10.0);
            render_card_updates_version(app, ui, act);
        }
        _ => {
            harbor_group_header(ui, "BACKUP & RESTORE");
            ui.add_space(10.0);
            render_card_backup_restore(app, ui, act);
        }
    }
}

fn render_card_backup_restore(
    app: &VelvetApp,
    ui: &mut egui::Ui,
    act: &mut InternalActions,
) {
    harbor_card(ui, |ui| {
        harbor_row_header(
            ui,
            ".velvet-backup",
            "Export or import a portable snapshot of your profiles, ratings, watchlists, and Harbor settings.",
        );
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
            if harbor_white_pill_button(ui, "Export backup...").clicked() {
                act.emit(SettingsAction::ExportBackup);
            }
            if harbor_ghost_pill_button(ui, "Import backup...").clicked() {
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
    });
}

fn render_card_updates_version(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    act: &mut InternalActions,
) {
    harbor_card(ui, |ui| {
        if harbor_toggle_row(
            ui,
            "Check for updates",
            "Periodically check GitHub Releases for newer Velvet Desktop builds.",
            &mut app.settings_page.harbor.check_updates_opt_in,
        ) {
            act.harbor_changed = true;
        }

        ui.add_space(12.0);
        paint_hairline_divider(ui);
        ui.add_space(12.0);

        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Velvet Desktop")
                    .font(font_bold(13.5))
                    .color(Palette::INK),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                harbor_pill_badge(ui, &format!("v{}", env!("CARGO_PKG_VERSION")));
            });
        });
    });
}

// =============================================================================
// Harbor Neutral Matte Reusable Primitives
// =============================================================================

fn harbor_group_header(ui: &mut egui::Ui, label: &str) {
    ui.label(
        egui::RichText::new(label)
            .font(font_bold(11.0))
            .color(HARBOR_GROUP_LABEL)
            .extra_letter_spacing(1.5),
    );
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

/// Harbor unboxed editorial section container (renders cleanly on `#0d0d10` with hairline top divider).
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

/// Modern web-design split setting row: title + 1-line subtitle on left, control right-aligned.
fn harbor_split_row(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    right_control: impl FnOnce(&mut egui::Ui),
) {
    let avail_w = ui.available_width();
    if avail_w >= 540.0 {
        let text_w = (avail_w * 0.44).clamp(180.0, 320.0);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(text_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    harbor_row_header(ui, title, subtitle);
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Force LeftToRight inside the right-aligned slot so pills never reverse order.
                ui.horizontal(|ui| {
                    right_control(ui);
                });
            });
        });
    } else {
        harbor_row_header(ui, title, subtitle);
        ui.add_space(8.0);
        right_control(ui);
    }
}

fn harbor_row_header(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(
        egui::RichText::new(title)
            .font(font_bold(13.5))
            .color(Palette::INK),
    );
    if !subtitle.is_empty() {
        ui.add_space(2.0);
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
) -> bool {
    let mut changed = false;
    let row_w = ui.available_width();
    let text_w = (row_w - 64.0).max(160.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(text_w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                harbor_row_header(ui, title, subtitle);
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let prev = *value;
            let _ = harbor_toggle_switch(ui, value);
            changed = *value != prev;
        });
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
    harbor_card(ui, |ui| {
        let row_w = ui.available_width();
        let text_w = (row_w - 160.0).max(160.0);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(text_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    harbor_row_header(ui, title, subtitle);
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let resp = if primary {
                    harbor_white_pill_button(ui, button_label)
                } else {
                    harbor_ghost_pill_button(ui, button_label)
                };
                if resp.clicked() {
                    on_click();
                }
            });
        });
    });
}

fn harbor_choice_pill(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    active: bool,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let id = ui.make_persistent_id(id_salt);
    let fg = if active {
        HARBOR_WHITE_PILL_TEXT
    } else {
        Palette::INK_SECONDARY
    };
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        if active {
            font_bold(12.5)
        } else {
            font_regular(12.5)
        },
        fg,
    );
    let size = Vec2::new((galley.size().x + 24.0).max(52.0), 30.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let reduced = is_reduced_motion(&ctx);
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 18.0, 14.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);
    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let bg = if active {
        HARBOR_WHITE_PILL
    } else {
        lerp_color(INPUT_BG, HARBOR_SURFACE_HOVER, hover_e)
    };
    let draw_fg = if active {
        HARBOR_WHITE_PILL_TEXT
    } else {
        lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e)
    };
    let radius = (draw_rect.height() * 0.5).round() as u8;

    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(radius), bg);
    if !active {
        painter.rect_stroke(
            draw_rect,
            CornerRadius::same(radius),
            Stroke::new(
                1.0_f32,
                lerp_color(HARBOR_HAIRLINE, SUBTLE_BORDER_HOVER, hover_e),
            ),
            egui::StrokeKind::Inside,
        );
    }
    painter.galley(draw_rect.center() - galley.size() * 0.5, galley, draw_fg);

    if resp.has_focus() {
        paint_focus_ring(painter, draw_rect, radius as f32, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn harbor_segmented_pills<'a>(
    ui: &mut egui::Ui,
    group_id: &str,
    options: &[(&'a str, &'a str)],
    current: &str,
) -> Option<&'a str> {
    let mut picked = None;
    ui.with_layout(
        egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            for &(val, label) in options {
                let active = current.eq_ignore_ascii_case(val);
                if harbor_choice_pill(ui, &format!("{group_id}_{val}"), label, active).clicked() {
                    picked = Some(val);
                }
            }
        },
    );
    picked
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
    egui::Frame::new()
        .fill(BADGE_BG)
        .stroke(Stroke::new(1.0_f32, HARBOR_HAIRLINE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(text)
                    .font(font_bold(10.0))
                    .color(Palette::INK_SECONDARY)
                    .extra_letter_spacing(0.8),
            );
        });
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
        painter.circle_stroke(center, radius + 3.0, Stroke::new(2.0_f32, HARBOR_WHITE_PILL));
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
        paint_focus_ring(painter, rect, 14.0, HARBOR_WHITE_PILL);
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
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(font_bold(13.0))
                .color(Palette::INK),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(value_label)
                    .font(egui::FontId::monospace(12.0))
                    .color(HARBOR_WHITE_PILL),
            );
        });
    });
    if !subtitle.is_empty() {
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(subtitle)
                    .font(font_regular(12.0))
                    .color(Palette::INK_MUTED),
            )
            .wrap(),
        );
    }
    ui.add_space(4.0);
    ui.scope(|ui| {
        apply_harbor_slider_visuals(ui);
        let resp = ui.add(
            egui::Slider::new(value, range)
                .show_value(false)
                .trailing_fill(true),
        );
        if resp.has_focus() {
            paint_focus_ring(ui.painter(), resp.rect, 6.0, HARBOR_WHITE_PILL);
        }
        changed = resp.changed();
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
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(font_bold(13.0))
                .color(Palette::INK),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(value_label)
                    .font(egui::FontId::monospace(12.0))
                    .color(HARBOR_WHITE_PILL),
            );
        });
    });
    if !subtitle.is_empty() {
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(subtitle)
                    .font(font_regular(12.0))
                    .color(Palette::INK_MUTED),
            )
            .wrap(),
        );
    }
    ui.add_space(4.0);
    ui.scope(|ui| {
        apply_harbor_slider_visuals(ui);
        let resp = ui.add(
            egui::Slider::new(value, range)
                .show_value(false)
                .trailing_fill(true),
        );
        if resp.has_focus() {
            paint_focus_ring(ui.painter(), resp.rect, 6.0, HARBOR_WHITE_PILL);
        }
        changed = resp.changed();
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
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(font_bold(13.0))
                .color(Palette::INK),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(value_label)
                    .font(egui::FontId::monospace(12.0))
                    .color(HARBOR_WHITE_PILL),
            );
        });
    });
    if !subtitle.is_empty() {
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(subtitle)
                    .font(font_regular(12.0))
                    .color(Palette::INK_MUTED),
            )
            .wrap(),
        );
    }
    ui.add_space(4.0);
    ui.scope(|ui| {
        apply_harbor_slider_visuals(ui);
        let resp = ui.add(
            egui::Slider::new(value, range)
                .show_value(false)
                .trailing_fill(true),
        );
        if resp.has_focus() {
            paint_focus_ring(ui.painter(), resp.rect, 6.0, HARBOR_WHITE_PILL);
        }
        changed = resp.changed();
    });
    changed
}

fn apply_harbor_slider_visuals(ui: &mut egui::Ui) {
    let w = &mut ui.visuals_mut().widgets;
    w.inactive.bg_fill = Color32::from_rgb(0x2a, 0x2a, 0x32);
    w.hovered.bg_fill = Color32::from_rgb(0x3a, 0x3a, 0x44);
    w.active.bg_fill = HARBOR_WHITE_PILL;
    ui.visuals_mut().selection.bg_fill = HARBOR_WHITE_PILL;
    ui.spacing_mut().slider_width = (ui.available_width() - 12.0).clamp(160.0, 420.0);
}

// =============================================================================
// Preserved Crate-Public Control Helpers (Harbor Styled)
// =============================================================================

pub(crate) fn render_seek_step_selector(ui: &mut egui::Ui, current_step: u32) -> Option<u32> {
    let mut picked = None;
    let active_step = sanitize_seek_step_secs(current_step);
    harbor_split_row(
        ui,
        "Seek Step",
        "Controls both the player OSD seek buttons and Arrow / J / L skip duration.",
        |ui| {
            ui.with_layout(
                egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
                |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    for secs in ALLOWED_SEEK_STEPS {
                        let active = active_step == secs;
                        let lbl = format!("{secs}s");
                        if harbor_choice_pill(ui, &format!("set_seek_step_{secs}"), &lbl, active)
                            .clicked()
                        {
                            picked = Some(secs);
                        }
                    }
                },
            );
        },
    );
    picked
}

pub(crate) fn render_debrid_controls(
    ui: &mut egui::Ui,
    selected_provider: Option<&str>,
    api_key_buf: &mut String,
) -> (Option<Option<String>>, bool, bool) {
    let mut prov_change: Option<Option<String>> = None;
    let mut key_edited = false;
    let mut key_cleared = false;

    let active_prov = selected_provider.and_then(DebridProvider::parse);
    harbor_row_header(
        ui,
        "Debrid Provider",
        "Optional cached HTTPS CDN streaming (ranks cached streams first with zero torrent disk cache).",
    );
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        let options: [(Option<DebridProvider>, &str, &str); 4] = [
            (None, "none", "None"),
            (Some(DebridProvider::RealDebrid), "real_debrid", "Real-Debrid"),
            (Some(DebridProvider::TorBox), "torbox", "TorBox"),
            (Some(DebridProvider::AllDebrid), "alldebrid", "AllDebrid"),
        ];
        for (prov_opt, id_str, label) in options {
            let active = active_prov == prov_opt;
            if harbor_choice_pill(ui, &format!("set_debrid_{id_str}"), label, active).clicked() {
                prov_change = Some(prov_opt.map(|p| p.as_str().to_owned()));
            }
        }
    });

    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        ui.label(
            egui::RichText::new("API Key:")
                .font(font_regular(12.5))
                .color(Palette::INK_SECONDARY),
        );
        let te = harbor_text_input(
            ui,
            "set_debrid_api_key_input",
            api_key_buf,
            "Paste Debrid API key...",
            260.0,
            true,
        );
        if te.changed() {
            key_edited = true;
        }
        if !api_key_buf.is_empty() && harbor_ghost_pill_button(ui, "Clear").clicked() {
            key_cleared = true;
        }
    });
    if let Some(prov) = active_prov {
        let (msg, col) = if api_key_buf.trim().is_empty() {
            (
                format!(
                    "Enter your {} API key to enable cached HTTPS checks.",
                    prov.display_name()
                ),
                Palette::INK_MUTED,
            )
        } else {
            (
                format!(
                    "{} enabled — cached streams bypass P2P disk writes.",
                    prov.display_name()
                ),
                Palette::EMERALD,
            )
        };
        ui.add_space(6.0);
        ui.label(egui::RichText::new(msg).font(font_regular(11.5)).color(col));
    }

    (prov_change, key_edited, key_cleared)
}

pub(crate) fn render_tiny_storage_toggle(
    ui: &mut egui::Ui,
    value: &mut bool,
    avail_w: f32,
    _dt: f32,
) -> bool {
    let mut toggled = false;
    let text_w = (avail_w - 64.0).max(160.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(text_w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                harbor_row_header(
                    ui,
                    "Tiny-Storage Sliding-Window (512 MB–1 GB)",
                    "Evicts played pieces behind the playhead on small storage caps; cached Debrid uses zero disk cache.",
                );
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let prev = *value;
            let _ = harbor_toggle_switch(ui, value);
            toggled = *value != prev;
        });
    });
    toggled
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
        for lbl in ["5s", "10s", "15s", "30s"] {
            assert!(texts.iter().any(|t| t == lbl), "missing {lbl}");
        }
        for lbl in ["None", "Real-Debrid", "TorBox", "AllDebrid"] {
            assert!(texts.iter().any(|t| t == lbl), "missing {lbl}");
        }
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
                let _ = harbor_choice_pill(ui, "test_pill_focus", "Harbor Charcoal", true);
                let _ = harbor_toggle_row(
                    ui,
                    "Auto-skip intros",
                    "Skip opening sequences automatically.",
                    &mut toggle_val,
                );
                let _ = render_shortcut_keycap(ui, "test_cap_focus", "Ctrl+K", false, 0.016);
                let _ = render_color_swatch_circle(
                    ui,
                    "test_swatch_focus",
                    HARBOR_WHITE_PILL,
                    true,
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
                );
            });
        });

        let texts = collect_text(&out.shapes);
        assert!(texts.iter().any(|t| t == "Harbor Charcoal"));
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
}
