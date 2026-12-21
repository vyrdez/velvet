use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect, Stroke,
    Vec2,
};

use crate::icons::{Icon, paint_icon};
use crate::motion::{DurationToken, animate_exp_bool, ease_out_quint, is_reduced_motion};

pub const GUTTER_X: f32 = 48.0;

/// Returns `true` on Android when the viewport is in portrait orientation (`height > width`).
/// Landscape Android (tablet UI) and all desktop platforms return `false`.
pub fn is_android_portrait(ctx: &egui::Context) -> bool {
    if !cfg!(target_os = "android") {
        return false;
    }
    let r = ctx.screen_rect();
    r.height() > r.width()
}

/// Top safe-area inset in logical points to clear the Android status bar / display cutout (notch)
/// in portrait mode. Returns `0.0` on desktop and in Android landscape.
pub fn android_safe_top_inset(ctx: &egui::Context) -> f32 {
    if !is_android_portrait(ctx) {
        return 0.0;
    }
    #[cfg(target_os = "android")]
    {
        crate::android_safe_top_dp().max(32.0)
    }
    #[cfg(not(target_os = "android"))]
    {
        0.0
    }
}

/// Bottom safe-area inset in logical points to clear the Android gesture / navigation bar
/// in portrait mode. Returns `0.0` on desktop and in Android landscape.
pub fn android_safe_bottom_inset(ctx: &egui::Context) -> f32 {
    if !is_android_portrait(ctx) {
        return 0.0;
    }
    #[cfg(target_os = "android")]
    {
        crate::android_safe_bottom_dp().max(14.0)
    }
    #[cfg(not(target_os = "android"))]
    {
        0.0
    }
}

/// Height reserved for the Android portrait bottom navigation bar (0.0 on desktop/landscape).
pub fn android_portrait_bottom_nav_height(ctx: &egui::Context) -> f32 {
    if is_android_portrait(ctx) {
        56.0 + android_safe_bottom_inset(ctx)
    } else {
        0.0
    }
}

/// Active horizontal page gutter (`16.0` in Android portrait, `GUTTER_X = 48.0` elsewhere).
pub fn active_gutter_x(ctx: &egui::Context) -> f32 {
    if is_android_portrait(ctx) {
        16.0
    } else {
        GUTTER_X
    }
}

/// Canonical action button corner radius (`8px`) unified across all action buttons in the app.
pub const BTN_RADIUS: f32 = 8.0;

/// Strict 8pt spacing scale (`DESIGN_SYSTEM.md`).
#[allow(dead_code)]
pub struct Space;

#[allow(dead_code)]
impl Space {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 16.0;
    pub const LG: f32 = 24.0;
    pub const XL: f32 = 32.0;
    pub const XXL: f32 = 48.0;
}

/// Responsive layout & typography scale across 1080p, 1440p, and 4K logical viewport widths.
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct LayoutScale {
    pub gutter_x: f32,
    pub rail_gap: f32,
    pub section_gap: f32,
    pub poster_size: Vec2,
    pub continue_size: Vec2,
    pub hero_title_size: f32,
    pub section_title_size: f32,
    pub body_size: f32,
}

impl LayoutScale {
    pub fn for_viewport(width: f32) -> Self {
        if width >= 2400.0 {
            // 4K logical viewport
            Self {
                gutter_x: 72.0,
                rail_gap: 24.0,
                section_gap: 40.0,
                poster_size: Vec2::new(224.0, 336.0),
                continue_size: Vec2::new(384.0, 216.0),
                hero_title_size: 64.0,
                section_title_size: 24.0,
                body_size: 16.0,
            }
        } else if width >= 1680.0 {
            // 1440p logical viewport
            Self {
                gutter_x: 56.0,
                rail_gap: 16.0,
                section_gap: 32.0,
                poster_size: Vec2::new(192.0, 288.0),
                continue_size: Vec2::new(320.0, 180.0),
                hero_title_size: 56.0,
                section_title_size: 20.0,
                body_size: 15.0,
            }
        } else if cfg!(target_os = "android") && width < 640.0 {
            // Android portrait phone / narrow vertical viewport
            Self {
                gutter_x: 16.0,
                rail_gap: 10.0,
                section_gap: 18.0,
                poster_size: Vec2::new(112.0, 168.0),
                continue_size: Vec2::new(204.0, 115.0),
                hero_title_size: 28.0,
                section_title_size: 16.5,
                body_size: 13.0,
            }
        } else {
            // 1080p / standard desktop logical viewport
            Self {
                gutter_x: GUTTER_X,
                rail_gap: 16.0,
                section_gap: 24.0,
                poster_size: Vec2::new(168.0, 252.0),
                continue_size: Vec2::new(288.0, 162.0),
                hero_title_size: 48.0,
                section_title_size: 19.0,
                body_size: 14.5,
            }
        }
    }
}

pub struct Radius;

impl Radius {
    pub const MODAL: u8 = 14;
    pub const POPOVER: u8 = 12;
    pub const CARD: u8 = 10;
    pub const CONTROL: u8 = 8;
    pub const BADGE: u8 = 6;
    pub const PILL: u8 = 18;
}

/// Netflix-inspired Obsidian OLED palette — zero violet/purple slop.
pub struct Palette;

impl Palette {
    pub const CANVAS: Color32 = Color32::from_rgb(10, 10, 13);           // #0A0A0D
    pub const SURFACE: Color32 = Color32::from_rgb(20, 20, 24);          // #141418
    pub const ELEVATED: Color32 = Color32::from_rgb(28, 28, 34);         // #1C1C22
    pub const ELEVATED_HOVER: Color32 = Color32::from_rgb(38, 38, 46);   // #26262E

    pub const INK: Color32 = Color32::from_rgb(245, 245, 247);           // #F5F5F7
    pub const INK_SECONDARY: Color32 = Color32::from_rgb(168, 168, 179); // #A8A8B3
    pub const INK_MUTED: Color32 = Color32::from_rgb(113, 113, 122);     // #71717A

    /// Disciplined Netflix Cinema Red — primary scrub bar, active indicator, live accents only.
    pub const ACCENT: Color32 = Color32::from_rgb(229, 9, 20);           // #E50914
    #[allow(dead_code)]
    pub const ACCENT_HOVER: Color32 = Color32::from_rgb(246, 18, 29);    // #F6121D

    pub const GOLD: Color32 = Color32::from_rgb(245, 197, 24);           // #F5C518
    pub const EMERALD: Color32 = Color32::from_rgb(34, 197, 94);         // #22C55E
    pub const BORDER: Color32 = Color32::from_rgba_premultiplied(22, 22, 22, 22);
    pub const BORDER_HOVER: Color32 = Color32::from_rgba_premultiplied(64, 64, 64, 64);
}

// Harbor Neutral Matte design tokens (Settings, Profile Picker, Avatar Studio, harmonized modals)
#[allow(dead_code)]
pub const HARBOR_CANVAS: Color32 = Color32::from_rgb(0x0d, 0x0d, 0x10);
#[allow(dead_code)]
pub const HARBOR_SURFACE: Color32 = Color32::from_rgb(0x14, 0x14, 0x18);
#[allow(dead_code)]
pub const HARBOR_SURFACE_HOVER: Color32 = Color32::from_rgb(0x1d, 0x1d, 0x23);
#[allow(dead_code)]
pub const HARBOR_HAIRLINE: Color32 = Color32::from_rgb(0x23, 0x23, 0x2b);
#[allow(dead_code)]
pub const HARBOR_ROW_DIVIDER: Color32 = Color32::from_rgb(0x1b, 0x1b, 0x22);
#[allow(dead_code)]
pub const HARBOR_WHITE_PILL: Color32 = Color32::from_rgb(0xf6, 0xf5, 0xf3);
#[allow(dead_code)]
pub const HARBOR_WHITE_PILL_TEXT: Color32 = Color32::from_rgb(0x0d, 0x0d, 0x10);
#[allow(dead_code)]
pub const HARBOR_GROUP_LABEL: Color32 = Color32::from_rgb(0x76, 0x76, 0x82);

/// Curated accent swatches (`(label, hex)`) for runtime theme customization.
#[allow(dead_code)]
pub const ACCENT_SWATCHES: &[(&str, &str)] = &[
    ("Velvet Crimson", "#E50914"),
    ("Harbor Blue", "#3B82F6"),
    ("Emerald", "#10B981"),
    ("Amber", "#F59E0B"),
    ("Violet", "#8B5CF6"),
    ("Rose", "#F43F5E"),
    ("Crisp White", "#F6F5F3"),
];

/// Parses `#RRGGBB` or `RRGGBB` hex strings into an opaque `Color32`.
#[allow(dead_code)]
pub fn parse_hex_color(hex: &str) -> Option<Color32> {
    let trimmed = hex.trim();
    let s = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

/// Resolves a user accent hex color, falling back to Velvet Crimson (`#E50914`).
#[allow(dead_code)]
pub fn accent_color_or_default(hex: &str) -> Color32 {
    parse_hex_color(hex).unwrap_or(Palette::ACCENT)
}

/// High-contrast foreground (dark ink on light accents such as Crisp White, white otherwise).
pub fn accent_contrast_fg(accent: Color32) -> Color32 {
    if toggle_track_luminance(accent) > 160.0 {
        Color32::from_rgb(16, 16, 20)
    } else {
        Color32::WHITE
    }
}

/// Surface theme `(id, English label)` options.
#[allow(dead_code)]
pub const SURFACE_THEMES: &[(&str, &str)] = &[
    ("pure_black", "Pure Black"),
    ("cinema_obsidian", "Cinema Obsidian"),
    ("graphite_slate", "Graphite Slate"),
];

pub const SURFACE_PURE_BLACK: Color32 = Color32::from_rgb(0x00, 0x00, 0x00); // #000000
pub const SURFACE_CINEMA_OBSIDIAN: Color32 = Color32::from_rgb(0x0A, 0x0A, 0x0D); // #0A0A0D
pub const SURFACE_GRAPHITE_SLATE: Color32 = Color32::from_rgb(0x12, 0x12, 0x16); // #121216

/// Normalizes surface theme identifiers, aliasing legacy `"oled_black"` -> `"pure_black"`
/// and `"harbor_charcoal"` -> `"cinema_obsidian"`.
#[allow(dead_code)]
pub fn normalize_surface_theme(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pure_black" | "oled_black" => "pure_black",
        "cinema_obsidian" | "harbor_charcoal" => "cinema_obsidian",
        "graphite_slate" => "graphite_slate",
        _ => "pure_black",
    }
}

/// Resolves the app canvas background for the selected surface theme
/// (`"pure_black"` -> `#000000`, `"cinema_obsidian"` -> `#0A0A0D`, `"graphite_slate"` -> `#121216`).
#[allow(dead_code)]
pub fn surface_canvas_color(surface_theme: &str) -> Color32 {
    match normalize_surface_theme(surface_theme) {
        "cinema_obsidian" => SURFACE_CINEMA_OBSIDIAN,
        "graphite_slate" => SURFACE_GRAPHITE_SLATE,
        _ => SURFACE_PURE_BLACK,
    }
}

/// Resolves the elevated surface color for Chrome/panels in the selected surface theme.
#[allow(dead_code)]
pub fn surface_elevated_color(surface_theme: &str) -> Color32 {
    match normalize_surface_theme(surface_theme) {
        "cinema_obsidian" => Palette::SURFACE,
        "graphite_slate" => Color32::from_rgb(0x1C, 0x1C, 0x22),
        _ => Color32::from_rgb(0x0C, 0x0C, 0x0F),
    }
}

/// Resolves the card surface color for the selected surface theme.
#[allow(dead_code)]
pub fn surface_card_color(surface_theme: &str) -> Color32 {
    match normalize_surface_theme(surface_theme) {
        "cinema_obsidian" => Palette::ELEVATED,
        "graphite_slate" => Color32::from_rgb(0x24, 0x24, 0x2C),
        _ => Color32::from_rgb(0x12, 0x12, 0x16),
    }
}

/// Resolves the translucent scrim/backdrop color matching the selected surface theme.
#[allow(dead_code)]
pub fn surface_scrim_color(surface_theme: &str) -> Color32 {
    let c = surface_canvas_color(surface_theme);
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 224)
}

/// Paints a WCAG AA high-contrast `:focus-visible` keyboard focus ring (`2.0px` stroke,
/// expanded `2.0px` outside `rect`).
#[allow(dead_code)]
pub fn paint_focus_ring(painter: &egui::Painter, rect: egui::Rect, rounding: f32, accent: Color32) {
    let [r, g, b, _] = accent.to_array();
    let luma = 0.2126 * (r as f32 / 255.0) + 0.7152 * (g as f32 / 255.0) + 0.0722 * (b as f32 / 255.0);
    let ring_color = if luma < 0.22 {
        lerp_color(Color32::from_rgb(r, g, b), HARBOR_WHITE_PILL, 0.55)
    } else {
        Color32::from_rgb(r, g, b)
    };
    let ring_rect = rect.expand(2.0);
    let ring_radius = (rounding + 2.0).clamp(0.0, 255.0).round() as u8;
    painter.rect_stroke(
        ring_rect,
        CornerRadius::same(ring_radius),
        Stroke::new(2.0_f32, ring_color),
        egui::StrokeKind::Outside,
    );
}

/// Loads available Windows system CJK fallback fonts so Korean (`한국어`),
/// Japanese (`日本語`), and Simplified Chinese (`中文`) render cleanly without
/// tofu boxes (`□□□`). Never panics if a font file is missing on disk.
fn read_font_data(path: &str, ttc_index: u32) -> Option<FontData> {
    let bytes = std::fs::read(path).ok()?;
    let mut data = FontData::from_owned(bytes);
    data.index = ttc_index;
    Some(data)
}

fn register_cjk_fallback_fonts(fonts: &mut FontDefinitions) {
    #[cfg(windows)]
    {
        // Load Yu Gothic UI (index 1 inside YuGothR.ttc / YuGothB.ttc) so Japanese glyphs share
        // Windows UI baseline metrics with Segoe UI instead of Yu Gothic's tall vertical padding.
        const REG_GROUPS: &[(&str, &[(&str, u32)])] = &[
            (
                "velvet_cjk_ja",
                &[
                    (r"C:\Windows\Fonts\YuGothR.ttc", 1),
                    (r"C:\Windows\Fonts\meiryo.ttc", 1),
                    (r"C:\Windows\Fonts\msgothic.ttc", 0),
                ],
            ),
            (
                "velvet_cjk_zh",
                &[
                    (r"C:\Windows\Fonts\msyh.ttc", 0),
                    (r"C:\Windows\Fonts\simhei.ttf", 0),
                ],
            ),
            ("velvet_cjk_ko", &[(r"C:\Windows\Fonts\malgun.ttf", 0)]),
        ];
        const BOLD_GROUPS: &[(&str, &[(&str, u32)])] = &[
            (
                "velvet_cjk_ja_bold",
                &[
                    (r"C:\Windows\Fonts\YuGothB.ttc", 1),
                    (r"C:\Windows\Fonts\YuGothR.ttc", 1),
                ],
            ),
            (
                "velvet_cjk_zh_bold",
                &[
                    (r"C:\Windows\Fonts\msyhbd.ttc", 0),
                    (r"C:\Windows\Fonts\msyh.ttc", 0),
                ],
            ),
            (
                "velvet_cjk_ko_bold",
                &[
                    (r"C:\Windows\Fonts\malgunbd.ttf", 0),
                    (r"C:\Windows\Fonts\malgun.ttf", 0),
                ],
            ),
        ];

        for (font_name, candidates) in REG_GROUPS.iter().chain(BOLD_GROUPS.iter()) {
            for &(path, idx) in *candidates {
                if let Some(data) = read_font_data(path, idx) {
                    fonts.font_data.insert((*font_name).to_owned(), data.into());
                    break;
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let mut dirs: Vec<std::path::PathBuf> = Vec::new();
        if let Some(appdir) = std::env::var_os("APPDIR") {
            dirs.push(std::path::PathBuf::from(appdir).join("usr/share/fonts"));
        }
        dirs.extend([
            std::path::PathBuf::from("/usr/share/fonts/opentype/noto"),
            std::path::PathBuf::from("/usr/share/fonts/noto-cjk"),
            std::path::PathBuf::from("/usr/share/fonts/google-noto-cjk"),
            std::path::PathBuf::from("/usr/share/fonts/truetype/wqy"),
            std::path::PathBuf::from("/usr/share/fonts/truetype/droid"),
            std::path::PathBuf::from("/usr/share/fonts"),
            std::path::PathBuf::from("/usr/local/share/fonts"),
        ]);
        const GROUPS: &[(&str, &[(&str, u32)])] = &[
            (
                "velvet_cjk_ja",
                &[
                    ("NotoSansCJK-Regular.ttc", 0),
                    ("NotoSansJP-Regular.otf", 0),
                    ("NotoSansJP-Regular.ttf", 0),
                    ("wqy-microhei.ttc", 0),
                    ("DroidSansFallbackFull.ttf", 0),
                ],
            ),
            (
                "velvet_cjk_zh",
                &[
                    ("NotoSansCJK-Regular.ttc", 2),
                    ("NotoSansSC-Regular.otf", 0),
                    ("NotoSansSC-Regular.ttf", 0),
                    ("wqy-microhei.ttc", 0),
                    ("DroidSansFallbackFull.ttf", 0),
                ],
            ),
            (
                "velvet_cjk_ko",
                &[
                    ("NotoSansCJK-Regular.ttc", 1),
                    ("NotoSansKR-Regular.otf", 0),
                    ("NotoSansKR-Regular.ttf", 0),
                    ("DroidSansFallbackFull.ttf", 0),
                ],
            ),
            (
                "velvet_cjk_ja_bold",
                &[
                    ("NotoSansCJK-Bold.ttc", 0),
                    ("NotoSansJP-Bold.otf", 0),
                    ("NotoSansJP-Bold.ttf", 0),
                    ("NotoSansCJK-Regular.ttc", 0),
                ],
            ),
            (
                "velvet_cjk_zh_bold",
                &[
                    ("NotoSansCJK-Bold.ttc", 2),
                    ("NotoSansSC-Bold.otf", 0),
                    ("NotoSansSC-Bold.ttf", 0),
                    ("NotoSansCJK-Regular.ttc", 2),
                ],
            ),
            (
                "velvet_cjk_ko_bold",
                &[
                    ("NotoSansCJK-Bold.ttc", 1),
                    ("NotoSansKR-Bold.otf", 0),
                    ("NotoSansKR-Bold.ttf", 0),
                    ("NotoSansCJK-Regular.ttc", 1),
                ],
            ),
        ];
        for (font_name, candidates) in GROUPS {
            'found: for dir in &dirs {
                for &(file, idx) in *candidates {
                    let full = dir.join(file);
                    if let Some(p) = full.to_str()
                        && let Some(data) = read_font_data(p, idx)
                    {
                        fonts.font_data.insert((*font_name).to_owned(), data.into());
                        break 'found;
                    }
                }
            }
        }
    }

    #[cfg(target_os = "android")]
    {
        const GROUPS: &[(&str, &[(&str, u32)])] = &[
            ("velvet_cjk_ja", &[("/system/fonts/NotoSansCJK-Regular.ttc", 0)]),
            ("velvet_cjk_zh", &[("/system/fonts/NotoSansCJK-Regular.ttc", 2)]),
            ("velvet_cjk_ko", &[("/system/fonts/NotoSansCJK-Regular.ttc", 1)]),
            ("velvet_cjk_ja_bold", &[("/system/fonts/NotoSansCJK-Regular.ttc", 0)]),
            ("velvet_cjk_zh_bold", &[("/system/fonts/NotoSansCJK-Regular.ttc", 2)]),
            ("velvet_cjk_ko_bold", &[("/system/fonts/NotoSansCJK-Regular.ttc", 1)]),
        ];
        for (font_name, candidates) in GROUPS {
            for &(path, idx) in *candidates {
                if let Some(data) = read_font_data(path, idx) {
                    fonts.font_data.insert((*font_name).to_owned(), data.into());
                    break;
                }
            }
        }
    }
}

fn apply_cjk_order_to_defs(fonts: &mut FontDefinitions, app_lang: &str) {
    let base = app_lang
        .trim()
        .split(['-', '_'])
        .next()
        .unwrap_or("en")
        .to_ascii_lowercase();
    let reg_order: [&str; 3] = match base.as_str() {
        "ko" => ["velvet_cjk_ko", "velvet_cjk_ja", "velvet_cjk_zh"],
        "zh" => ["velvet_cjk_zh", "velvet_cjk_ja", "velvet_cjk_ko"],
        _ => ["velvet_cjk_ja", "velvet_cjk_zh", "velvet_cjk_ko"],
    };
    let bold_order: [&str; 3] = match base.as_str() {
        "ko" => ["velvet_cjk_ko_bold", "velvet_cjk_ja_bold", "velvet_cjk_zh_bold"],
        "zh" => ["velvet_cjk_zh_bold", "velvet_cjk_ja_bold", "velvet_cjk_ko_bold"],
        _ => ["velvet_cjk_ja_bold", "velvet_cjk_zh_bold", "velvet_cjk_ko_bold"],
    };

    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        let list = fonts.families.entry(family).or_default();
        list.retain(|f| {
            !matches!(
                f.as_str(),
                "velvet_cjk_ja" | "velvet_cjk_zh" | "velvet_cjk_ko"
            )
        });
        for name in reg_order {
            if fonts.font_data.contains_key(name) {
                list.push(name.to_owned());
            }
        }
    }

    let bold_list = fonts.families.entry(FontFamily::Name("Bold".into())).or_default();
    bold_list.retain(|f| {
        !matches!(
            f.as_str(),
            "velvet_cjk_ja_bold"
                | "velvet_cjk_zh_bold"
                | "velvet_cjk_ko_bold"
                | "velvet_cjk_ja"
                | "velvet_cjk_zh"
                | "velvet_cjk_ko"
        )
    });
    for name in bold_order.into_iter().chain(reg_order) {
        if fonts.font_data.contains_key(name) && !bold_list.iter().any(|x| x == name) {
            bold_list.push(name.to_owned());
        }
    }
}

pub fn sync_cjk_font_order(ctx: &egui::Context, app_lang: &str) {
    let norm = app_lang
        .trim()
        .split(['-', '_'])
        .next()
        .unwrap_or("en")
        .to_ascii_lowercase();
    let lang_key = egui::Id::new("velvet_cjk_font_lang");
    let already = ctx.data(|d| d.get_temp::<String>(lang_key)).as_deref() == Some(norm.as_str());
    if already {
        return;
    }
    let Some(mut defs) =
        ctx.data(|d| d.get_temp::<FontDefinitions>(egui::Id::new("velvet_base_font_defs")))
    else {
        return;
    };
    apply_cjk_order_to_defs(&mut defs, &norm);
    ctx.set_fonts(defs);
    ctx.data_mut(|d| d.insert_temp(lang_key, norm));
}

pub fn install_fonts_and_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    #[cfg(windows)]
    {
        let regular_candidates = [
            r"C:\Windows\Fonts\SegUIVar.ttf",
            r"C:\Windows\Fonts\segoeui.ttf",
        ];
        for path in regular_candidates {
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert("velvet_sans".to_owned(), FontData::from_owned(bytes).into());
                fonts
                    .families
                    .entry(FontFamily::Proportional)
                    .or_default()
                    .insert(0, "velvet_sans".to_owned());
                break;
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        let mut font_dirs: Vec<std::path::PathBuf> = Vec::new();
        if let Some(appdir) = std::env::var_os("APPDIR") {
            font_dirs.push(std::path::PathBuf::from(appdir).join("usr/share/fonts"));
        }
        font_dirs.extend([
            std::path::PathBuf::from("/usr/share/fonts/opentype/inter"),
            std::path::PathBuf::from("/usr/share/fonts/truetype/noto"),
            std::path::PathBuf::from("/usr/share/fonts/noto"),
            std::path::PathBuf::from("/usr/share/fonts/truetype/ubuntu"),
            std::path::PathBuf::from("/usr/share/fonts/opentype/cantarell"),
            std::path::PathBuf::from("/usr/share/fonts/truetype/liberation"),
            std::path::PathBuf::from("/usr/share/fonts/truetype/dejavu"),
            std::path::PathBuf::from("/usr/share/fonts/TTF"),
            std::path::PathBuf::from("/usr/share/fonts"),
            std::path::PathBuf::from("/usr/local/share/fonts"),
        ]);
        let regular_files = [
            "Inter-Regular.ttf",
            "NotoSans-Regular.ttf",
            "Ubuntu-R.ttf",
            "Cantarell-Regular.otf",
            "LiberationSans-Regular.ttf",
        ];
        'reg: for file in regular_files {
            for dir in &font_dirs {
                let p = dir.join(file);
                if let Ok(bytes) = std::fs::read(&p) {
                    fonts
                        .font_data
                        .insert("velvet_sans".to_owned(), FontData::from_owned(bytes).into());
                    fonts
                        .families
                        .entry(FontFamily::Proportional)
                        .or_default()
                        .insert(0, "velvet_sans".to_owned());
                    break 'reg;
                }
            }
        }
    }
    #[cfg(target_os = "android")]
    {
        // Android 12+ ships Roboto-Regular.ttf as an OpenType variable font (fvar/gvar),
        // which ab_glyph 0.2 cannot rasterize cleanly (causing vertical hairline artifacts
        // on glyphs). Prefer static fonts and reject any TTF containing an `fvar` table.
        fn is_variable_font(bytes: &[u8]) -> bool {
            if bytes.len() < 12 {
                return false;
            }
            let num_tables = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
            let table_end = 12usize.saturating_add(num_tables.saturating_mul(16));
            if bytes.len() < table_end {
                return false;
            }
            for i in 0..num_tables {
                let off = 12 + i * 16;
                if &bytes[off..off + 4] == b"fvar" {
                    return true;
                }
            }
            false
        }

        for path in [
            "/system/fonts/RobotoStatic-Regular.ttf",
            "/system/fonts/Roboto-Regular.ttf",
            "/system/fonts/DroidSans.ttf",
        ] {
            if let Ok(bytes) = std::fs::read(path) {
                if is_variable_font(&bytes) {
                    continue;
                }
                fonts
                    .font_data
                    .insert("velvet_sans".to_owned(), FontData::from_owned(bytes).into());
                fonts
                    .families
                    .entry(FontFamily::Proportional)
                    .or_default()
                    .insert(0, "velvet_sans".to_owned());
                break;
            }
        }
    }

    register_cjk_fallback_fonts(&mut fonts);

    let mut bold_family: Vec<String> = Vec::new();
    #[cfg(windows)]
    {
        let bold_candidates = [
            r"C:\Windows\Fonts\seguisb.ttf",
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\SegUIVar.ttf",
        ];
        for path in bold_candidates {
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert("velvet_bold".to_owned(), FontData::from_owned(bytes).into());
                bold_family.push("velvet_bold".to_owned());
                break;
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        let mut font_dirs: Vec<std::path::PathBuf> = Vec::new();
        if let Some(appdir) = std::env::var_os("APPDIR") {
            font_dirs.push(std::path::PathBuf::from(appdir).join("usr/share/fonts"));
        }
        font_dirs.extend([
            std::path::PathBuf::from("/usr/share/fonts/opentype/inter"),
            std::path::PathBuf::from("/usr/share/fonts/truetype/noto"),
            std::path::PathBuf::from("/usr/share/fonts/noto"),
            std::path::PathBuf::from("/usr/share/fonts/truetype/ubuntu"),
            std::path::PathBuf::from("/usr/share/fonts/opentype/cantarell"),
            std::path::PathBuf::from("/usr/share/fonts/truetype/liberation"),
            std::path::PathBuf::from("/usr/share/fonts/truetype/dejavu"),
            std::path::PathBuf::from("/usr/share/fonts/TTF"),
            std::path::PathBuf::from("/usr/share/fonts"),
            std::path::PathBuf::from("/usr/local/share/fonts"),
        ]);
        let bold_files = [
            "Inter-SemiBold.ttf",
            "Inter-Bold.ttf",
            "NotoSans-Bold.ttf",
            "Ubuntu-B.ttf",
            "Cantarell-Bold.otf",
            "LiberationSans-Bold.ttf",
        ];
        'bold: for file in bold_files {
            for dir in &font_dirs {
                let p = dir.join(file);
                if let Ok(bytes) = std::fs::read(&p) {
                    fonts
                        .font_data
                        .insert("velvet_bold".to_owned(), FontData::from_owned(bytes).into());
                    bold_family.push("velvet_bold".to_owned());
                    break 'bold;
                }
            }
        }
    }
    #[cfg(target_os = "android")]
    {
        fn is_variable_font_bold(bytes: &[u8]) -> bool {
            if bytes.len() < 12 {
                return false;
            }
            let num_tables = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
            let table_end = 12usize.saturating_add(num_tables.saturating_mul(16));
            if bytes.len() < table_end {
                return false;
            }
            for i in 0..num_tables {
                let off = 12 + i * 16;
                if &bytes[off..off + 4] == b"fvar" {
                    return true;
                }
            }
            false
        }

        for path in [
            "/system/fonts/RobotoStatic-Medium.ttf",
            "/system/fonts/RobotoStatic-Bold.ttf",
            "/system/fonts/Roboto-Medium.ttf",
            "/system/fonts/Roboto-Bold.ttf",
            "/system/fonts/Roboto-Regular.ttf",
        ] {
            if let Ok(bytes) = std::fs::read(path) {
                if is_variable_font_bold(&bytes) {
                    continue;
                }
                fonts
                    .font_data
                    .insert("velvet_bold".to_owned(), FontData::from_owned(bytes).into());
                bold_family.push("velvet_bold".to_owned());
                break;
            }
        }
    }
    if let Some(prop) = fonts.families.get(&FontFamily::Proportional) {
        for f in prop {
            if !bold_family.contains(f) {
                bold_family.push(f.clone());
            }
        }
    }
    fonts
        .families
        .insert(FontFamily::Name("Bold".into()), bold_family);

    apply_cjk_order_to_defs(&mut fonts, "en");
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::new("velvet_base_font_defs"), fonts.clone());
        d.insert_temp(egui::Id::new("velvet_cjk_font_lang"), "en".to_owned());
    });
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = SURFACE_PURE_BLACK;
    style.visuals.window_fill = Palette::SURFACE;
    style.visuals.extreme_bg_color = SURFACE_PURE_BLACK;
    style.visuals.faint_bg_color = Palette::SURFACE;
    style.visuals.override_text_color = Some(Palette::INK);
    style.visuals.widgets.noninteractive.bg_fill = Palette::SURFACE;
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Palette::INK_SECONDARY);
    style.visuals.widgets.inactive.bg_fill = Palette::ELEVATED;
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Palette::INK);
    style.visuals.widgets.hovered.bg_fill = Palette::ELEVATED_HOVER;
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Palette::INK);
    style.visuals.widgets.active.bg_fill = Palette::ACCENT;
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Palette::INK);
    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(229, 9, 20, 90);
    style.visuals.selection.stroke = Stroke::new(1.0_f32, Palette::ACCENT);
    style.spacing.scroll = egui::style::ScrollStyle {
        floating: false,
        bar_width: 6.0,
        handle_min_length: 28.0,
        bar_inner_margin: 6.0,
        bar_outer_margin: 4.0,
        dormant_background_opacity: 0.0,
        active_background_opacity: 0.0,
        interact_background_opacity: 0.0,
        dormant_handle_opacity: 0.18,
        active_handle_opacity: 0.30,
        interact_handle_opacity: 0.40,
        ..egui::style::ScrollStyle::solid()
    };
    style.animation_time = 0.16;
    #[cfg(target_os = "android")]
    {
        style.interaction.selectable_labels = false;
        style.spacing.scroll = egui::style::ScrollStyle {
            floating: true,
            bar_width: 4.0,
            handle_min_length: 32.0,
            ..egui::style::ScrollStyle::floating()
        };
        ctx.options_mut(|o| {
            o.input_options.max_click_dist = 14.0;
            o.input_options.max_click_duration = 0.55;
        });
    }
    ctx.set_style(style);
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Bold".into()))
}

pub fn font_regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Safe UTF-8 character-boundary truncation (never panics on multi-byte characters).
pub fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        let trimmed = taken.trim_end();
        format!("{trimmed}...")
    } else {
        taken
    }
}

/// Paints a texture inside `rect` with true rounded corners and custom UV cropping.
pub fn paint_rounded_image(
    ui: &egui::Ui,
    rect: Rect,
    tex: egui::TextureId,
    uv: Rect,
    corner_radius: CornerRadius,
    tint: Color32,
) {
    egui::Image::new(egui::load::SizedTexture::new(tex, rect.size()))
        .uv(uv)
        .corner_radius(corner_radius)
        .tint(tint)
        .paint_at(ui, rect);
}

/// Smooth GPU-interpolated vertical gradient using a single shared-vertex `egui::epaint::Mesh`
/// (zero overlapping strips, zero alpha seams, zero banding).
pub fn paint_vertical_gradient(
    painter: &egui::Painter,
    rect: Rect,
    top: Color32,
    bottom: Color32,
    steps: usize,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let steps = steps.clamp(8, 32);
    let mut mesh = egui::epaint::Mesh::default();
    let white_uv = egui::epaint::WHITE_UV;

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let s = t * t * (3.0 - 2.0 * t);
        let color = lerp_color(top, bottom, s);
        let y = rect.top() + rect.height() * t;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(rect.left(), y),
            uv: white_uv,
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(rect.right(), y),
            uv: white_uv,
            color,
        });
        if i > 0 {
            let base = ((i - 1) * 2) as u32;
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 1, base + 3, base + 2);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Smooth GPU-interpolated vertical gradient with rounded bottom corners (shared-vertex `Mesh`,
/// zero overlapping strips and zero square corner bleed).
pub fn paint_vertical_gradient_rounded(
    painter: &egui::Painter,
    rect: Rect,
    top: Color32,
    bottom: Color32,
    steps: usize,
    bottom_radius: u8,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let r = (bottom_radius as f32).min(rect.width() * 0.5).min(rect.height());
    if r <= 0.5 {
        paint_vertical_gradient(painter, rect, top, bottom, steps);
        return;
    }

    let arc_start = rect.bottom() - r;
    let body_steps = steps.clamp(6, 20);
    let arc_steps = 8_usize;

    let mut ys: Vec<f32> = Vec::with_capacity(body_steps + arc_steps + 2);
    if arc_start > rect.top() {
        for i in 0..=body_steps {
            let t = i as f32 / body_steps as f32;
            ys.push(rect.top() + (arc_start - rect.top()) * t);
        }
    } else {
        ys.push(rect.top());
    }
    for j in 1..=arc_steps {
        let angle = (j as f32 / arc_steps as f32) * std::f32::consts::FRAC_PI_2;
        let y = (arc_start + r * angle.sin()).min(rect.bottom());
        if y > *ys.last().unwrap_or(&rect.top()) + 0.01 {
            ys.push(y);
        }
    }
    if (*ys.last().unwrap_or(&rect.top()) - rect.bottom()).abs() > 0.01 {
        ys.push(rect.bottom());
    }

    let mut mesh = egui::epaint::Mesh::default();
    let white_uv = egui::epaint::WHITE_UV;
    let total_h = rect.height().max(1.0);

    for (idx, &y) in ys.iter().enumerate() {
        let t = ((y - rect.top()) / total_h).clamp(0.0, 1.0);
        let s = t * t * (3.0 - 2.0 * t);
        let color = lerp_color(top, bottom, s);
        let inset = if y > arc_start {
            let dy = (y - arc_start).clamp(0.0, r);
            (r - (r * r - dy * dy).max(0.0).sqrt()).max(0.0)
        } else {
            0.0
        };
        let x0 = (rect.left() + inset).min(rect.center().x);
        let x1 = (rect.right() - inset).max(rect.center().x);
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(x0, y),
            uv: white_uv,
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(x1, y),
            uv: white_uv,
            color,
        });
        if idx > 0 {
            let base = ((idx - 1) * 2) as u32;
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 1, base + 3, base + 2);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Smooth GPU-interpolated horizontal gradient using a single shared-vertex `egui::epaint::Mesh`
/// (zero overlapping strips, zero alpha seams, zero banding).
pub fn paint_horizontal_gradient(
    painter: &egui::Painter,
    rect: Rect,
    left: Color32,
    right: Color32,
    steps: usize,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let steps = steps.clamp(8, 32);
    let mut mesh = egui::epaint::Mesh::default();
    let white_uv = egui::epaint::WHITE_UV;

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let s = t * t * (3.0 - 2.0 * t);
        let color = lerp_color(left, right, s);
        let x = rect.left() + rect.width() * t;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(x, rect.top()),
            uv: white_uv,
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(x, rect.bottom()),
            uv: white_uv,
            color,
        });
        if i > 0 {
            let base = ((i - 1) * 2) as u32;
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 1, base + 3, base + 2);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Caps hero backdrop aspect at `1.85:1` anchored flush-right on wide/fullscreen viewports so
/// `16:9` posters/art keep their full vertical composition without zooming in on faces.
pub fn hero_stage_art_rect(hero_rect: Rect) -> Rect {
    if hero_rect.width() <= 0.0 || hero_rect.height() <= 0.0 {
        return hero_rect;
    }
    let max_art_w = (hero_rect.height() * 1.85).round();
    if hero_rect.width() <= max_art_w + 4.0 {
        hero_rect
    } else {
        Rect::from_min_max(
            Pos2::new(hero_rect.right() - max_art_w, hero_rect.top()),
            hero_rect.max,
        )
    }
}

/// Centers a `2.20:1` widescreen cinema stage horizontally inside `hero_rect` on wide/fullscreen
/// viewports (for centered Detail trailer playback with tight symmetric edge feathers).
pub fn hero_stage_center_rect(hero_rect: Rect) -> Rect {
    if hero_rect.width() <= 0.0 || hero_rect.height() <= 0.0 {
        return hero_rect;
    }
    let max_art_w = (hero_rect.height() * 2.20).round();
    if hero_rect.width() <= max_art_w + 4.0 {
        hero_rect
    } else {
        Rect::from_center_size(hero_rect.center(), Vec2::new(max_art_w, hero_rect.height()))
    }
}

fn paint_mesh_horizontal_scrim(painter: &egui::Painter, rect: Rect, stops: &[(f32, Color32)]) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 || stops.len() < 2 {
        return;
    }
    let mut mesh = egui::epaint::Mesh::default();
    let white_uv = egui::epaint::WHITE_UV;
    for (i, &(t, color)) in stops.iter().enumerate() {
        let x = rect.left() + rect.width() * t.clamp(0.0, 1.0);
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(x, rect.top()),
            uv: white_uv,
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(x, rect.bottom()),
            uv: white_uv,
            color,
        });
        if i > 0 {
            let base = ((i - 1) * 2) as u32;
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 1, base + 3, base + 2);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn paint_mesh_vertical_scrim(painter: &egui::Painter, rect: Rect, stops: &[(f32, Color32)]) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 || stops.len() < 2 {
        return;
    }
    let mut mesh = egui::epaint::Mesh::default();
    let white_uv = egui::epaint::WHITE_UV;
    for (i, &(t, color)) in stops.iter().enumerate() {
        let y = rect.top() + rect.height() * t.clamp(0.0, 1.0);
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(rect.left(), y),
            uv: white_uv,
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(rect.right(), y),
            uv: white_uv,
            color,
        });
        if i > 0 {
            let base = ((i - 1) * 2) as u32;
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 1, base + 3, base + 2);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Paints Netflix / Apple TV+ directional horizontal scrims (with seamless `100% -> 0%` left-edge
/// feathering when `art_rect` sits inside a wider fullscreen canvas), bottom canvas fade, and
/// top navbar/header vignette.
pub fn paint_hero_stage_scrims(
    painter: &egui::Painter,
    hero_rect: Rect,
    art_rect: Rect,
    canvas_bg: Color32,
    details_vis: f32,
    top_vignette_h: f32,
) {
    let stop_col = |alpha_f: f32| {
        Color32::from_rgba_unmultiplied(
            canvas_bg.r(),
            canvas_bg.g(),
            canvas_bg.b(),
            (alpha_f.clamp(0.0, 1.0) * 255.0).round() as u8,
        )
    };
    let vis = details_vis.clamp(0.0, 1.0);
    let has_left_margin = art_rect.left() > hero_rect.left() + 4.0;

    if has_left_margin {
        // Feather seamlessly from opaque `canvas_bg` right at `art_rect.left()` into the backdrop/video.
        let wide_stops: [(f32, f32); 7] = [
            (0.00, 1.00),
            (0.08, 0.94),
            (0.20, 0.78),
            (0.35, 0.46),
            (0.50, 0.16),
            (0.64, 0.03),
            (0.76, 0.00),
        ];
        let trailer_stops: [(f32, f32); 7] = [
            (0.00, 1.00),
            (0.04, 0.80),
            (0.09, 0.46),
            (0.15, 0.16),
            (0.22, 0.03),
            (0.28, 0.00),
            (0.30, 0.00),
        ];
        let mut stops = [(0.0_f32, Color32::TRANSPARENT); 7];
        for i in 0..7 {
            let t = trailer_stops[i].0 + (wide_stops[i].0 - trailer_stops[i].0) * vis;
            let a = trailer_stops[i].1 + (wide_stops[i].1 - trailer_stops[i].1) * vis;
            stops[i] = (t, stop_col(a));
        }
        paint_mesh_horizontal_scrim(painter, art_rect, &stops);
    } else {
        let s = 0.25 + 0.75 * vis;
        paint_mesh_horizontal_scrim(
            painter,
            hero_rect,
            &[
                (0.00, stop_col(0.65 * s)),
                (0.26, stop_col(0.49 * s)),
                (0.44, stop_col(0.24 * s)),
                (0.60, stop_col(0.04 * s)),
                (1.00, stop_col(0.0)),
            ],
        );
    }

    paint_mesh_vertical_scrim(
        painter,
        hero_rect,
        &[
            (0.56, stop_col(0.0)),
            (0.78, stop_col(0.38)),
            (0.92, stop_col(0.82)),
            (1.00, canvas_bg),
        ],
    );

    if top_vignette_h > 0.0 {
        let top_vig = Rect::from_min_size(
            art_rect.min,
            Vec2::new(art_rect.width(), top_vignette_h.min(hero_rect.height())),
        );
        paint_vertical_gradient(
            painter,
            top_vig,
            stop_col(0.68),
            stop_col(0.0),
            16,
        );
    }
}

/// Paints symmetric left/right canvas fades, bottom canvas fade, and top vignette around a
/// horizontally centered trailer stage (`hero_stage_center_rect`), scaled by `scrim_alpha`
/// so crossfading in/out on trailer start/pause never leaves dark edge bands over the backdrop.
pub fn paint_centered_trailer_scrims(
    painter: &egui::Painter,
    hero_rect: Rect,
    trailer_rect: Rect,
    canvas_bg: Color32,
    details_vis: f32,
    scrim_alpha: f32,
    top_vignette_h: f32,
) {
    let sa = scrim_alpha.clamp(0.0, 1.0);
    if sa <= 0.005 {
        return;
    }
    let stop_col = |alpha_f: f32| {
        Color32::from_rgba_unmultiplied(
            canvas_bg.r(),
            canvas_bg.g(),
            canvas_bg.b(),
            (alpha_f.clamp(0.0, 1.0) * sa * 255.0).round() as u8,
        )
    };
    let vis = details_vis.clamp(0.0, 1.0);
    let has_left = trailer_rect.left() > hero_rect.left() + 4.0;
    let has_right = trailer_rect.right() < hero_rect.right() - 4.0;

    if has_left || has_right {
        let left_reach = 0.065 + 0.05 * vis;
        let mut stops = Vec::with_capacity(9);
        if has_left {
            stops.push((0.00_f32, stop_col(1.00)));
            stops.push((0.015, stop_col(0.72)));
            stops.push((0.038 + 0.02 * vis, stop_col(0.28)));
            stops.push((left_reach, stop_col(0.0)));
        } else {
            stops.push((0.00_f32, stop_col(0.26 * (0.25 + 0.75 * vis))));
            stops.push((0.18, stop_col(0.0)));
        }
        if has_right {
            stops.push((0.935, stop_col(0.0)));
            stops.push((0.962, stop_col(0.28)));
            stops.push((0.985, stop_col(0.72)));
            stops.push((1.00, stop_col(1.00)));
        } else {
            stops.push((1.00, stop_col(0.0)));
        }
        paint_mesh_horizontal_scrim(painter, trailer_rect, &stops);
    }

    paint_mesh_vertical_scrim(
        painter,
        hero_rect,
        &[
            (0.66, stop_col(0.0)),
            (0.83, stop_col(0.34)),
            (0.94, stop_col(0.80)),
            (1.00, stop_col(1.00)),
        ],
    );

    if top_vignette_h > 0.0 {
        let top_vig = Rect::from_min_size(
            trailer_rect.min,
            Vec2::new(trailer_rect.width(), top_vignette_h.min(hero_rect.height())),
        );
        paint_vertical_gradient(
            painter,
            top_vig,
            stop_col(0.52),
            stop_col(0.0),
            14,
        );
    }
}

/// Three-layer soft ambient elevation shadow for floating modals, popovers, and lifted cards.
pub fn paint_elevation_shadow(painter: &egui::Painter, rect: Rect, radius: u8, alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.005 {
        return;
    }
    let layers = [
        (10.0_f32, 6.0_f32, 8u8, 28.0_f32),
        (5.0_f32, 3.5_f32, 4u8, 44.0_f32),
        (1.5_f32, 1.5_f32, 1u8, 62.0_f32),
    ];
    for (expand, dy, r_add, base_a) in layers {
        let shadow_rect = rect.expand(expand).translate(Vec2::new(0.0, dy));
        painter.rect_filled(
            shadow_rect,
            CornerRadius::same(radius.saturating_add(r_add)),
            Color32::from_rgba_unmultiplied(0, 0, 0, (base_a * a) as u8),
        );
    }
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

pub fn with_alpha(c: Color32, alpha: f32) -> Color32 {
    c.gamma_multiply(alpha.clamp(0.0, 1.0))
}

/// Emil Kowalski pressable button with optional crisp vector icon and interruptible `exp_decay` `scale(0.97)` press feedback.
pub fn cinema_button(
    ui: &mut egui::Ui,
    id_salt: &str,
    icon: Option<Icon>,
    label: &str,
    primary: bool,
    min_size: Vec2,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let id = ui.make_persistent_id(id_salt);
    let fg = if primary { Color32::BLACK } else { Palette::INK };
    let font_sz = if min_size.y >= 42.0 { 15.0 } else { 13.5 };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font_bold(font_sz), fg);
    let icon_sz = if min_size.y >= 42.0 { 17.0 } else { 15.0 };
    let icon_gap = if icon.is_some() && !label.is_empty() { 9.0 } else { 0.0 };
    let content_w = galley.size().x + if icon.is_some() { icon_sz + icon_gap } else { 0.0 };

    let size = Vec2::new(
        (content_w + 36.0).max(min_size.x),
        min_size.y.max(34.0),
    );
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();

    let press_e = animate_exp_bool(&ctx, id.with("press"), pressed, 28.0, 22.0, dt);
    let hover_e = animate_exp_bool(&ctx, id.with("hover"), hovered, 18.0, 14.0, dt);

    let scale = if is_reduced_motion(&ctx) { 1.0 } else { 1.0 - 0.03 * press_e };
    let scaled_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let bg = if primary {
        lerp_color(
            Color32::from_rgb(245, 245, 247),
            Color32::from_rgb(212, 212, 220),
            hover_e * 0.65 + press_e * 0.35,
        )
    } else {
        lerp_color(
            Color32::from_rgba_unmultiplied(44, 44, 52, 220),
            Color32::from_rgba_unmultiplied(68, 68, 80, 238),
            hover_e,
        )
    };

    let painter = ui.painter();
    let btn_cr = CornerRadius::same(BTN_RADIUS as u8);
    painter.rect_filled(scaled_rect, btn_cr, bg);
    if !primary {
        painter.rect_stroke(
            scaled_rect,
            btn_cr,
            Stroke::new(
                1.0_f32,
                lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e),
            ),
            egui::StrokeKind::Inside,
        );
    }

    let start_x = scaled_rect.center().x - content_w * 0.5;
    let mut cursor_x = start_x;
    if let Some(ic) = icon {
        let ic_rect = Rect::from_center_size(
            Pos2::new(cursor_x + icon_sz * 0.5, scaled_rect.center().y),
            Vec2::splat(icon_sz * scale),
        );
        paint_icon(painter, ic_rect, ic, fg);
        cursor_x += icon_sz + icon_gap;
    }
    if !label.is_empty() {
        let text_pos = Pos2::new(cursor_x, scaled_rect.center().y - galley.size().y * 0.5);
        painter.galley(text_pos, galley, fg);
    }

    if response.has_focus() {
        paint_focus_ring(painter, scaled_rect, BTN_RADIUS, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Reusable pressable pill button (`scale(0.97)` on press) for filters, seasons, settings options, and actions.
#[allow(dead_code)]
pub fn pill_button(
    ui: &mut egui::Ui,
    id_salt: &str,
    icon: Option<Icon>,
    label: &str,
    active: bool,
    accent_active: bool,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let id = ui.make_persistent_id(id_salt);
    let fg = if active {
        if accent_active { Color32::WHITE } else { Color32::BLACK }
    } else {
        Palette::INK_SECONDARY
    };
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        if active { font_bold(12.5) } else { font_regular(12.5) },
        fg,
    );
    let icon_sz = 14.0_f32;
    let icon_gap = if icon.is_some() && !label.is_empty() { 6.0 } else { 0.0 };
    let content_w = galley.size().x + if icon.is_some() { icon_sz + icon_gap } else { 0.0 };
    let size = Vec2::new((content_w + 26.0).max(52.0), 32.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());

    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 18.0, 14.0, dt);

    let scale = if is_reduced_motion(&ctx) { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let bg = if active {
        if accent_active { Palette::ACCENT } else { Palette::INK }
    } else {
        lerp_color(Palette::ELEVATED, Palette::ELEVATED_HOVER, hover_e)
    };
    let draw_fg = if active {
        fg
    } else {
        lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e)
    };

    let painter = ui.painter();
    let btn_cr = CornerRadius::same(BTN_RADIUS as u8);
    painter.rect_filled(draw_rect, btn_cr, bg);
    if !active {
        painter.rect_stroke(
            draw_rect,
            btn_cr,
            Stroke::new(1.0_f32, lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e)),
            egui::StrokeKind::Inside,
        );
    }

    let mut cx = draw_rect.center().x - content_w * 0.5;
    if let Some(ic) = icon {
        let ic_rect = Rect::from_center_size(
            Pos2::new(cx + icon_sz * 0.5, draw_rect.center().y),
            Vec2::splat(icon_sz * scale),
        );
        paint_icon(painter, ic_rect, ic, draw_fg);
        cx += icon_sz + icon_gap;
    }
    if !label.is_empty() {
        if icon.is_none() {
            painter.text(
                draw_rect.center(),
                egui::Align2::CENTER_CENTER,
                label,
                if active { font_bold(12.5) } else { font_regular(12.5) },
                draw_fg,
            );
        } else {
            let text_pos = Pos2::new(cx, draw_rect.center().y - galley.size().y * 0.5);
            painter.galley(text_pos, galley, draw_fg);
        }
    }

    if response.has_focus() {
        paint_focus_ring(painter, draw_rect, BTN_RADIUS, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Modern minimal transparent `←` back arrow button with a circular glass hover halo,
/// subtle `1px` dark drop shadow for legibility over bright artwork, and `scale(0.97)` press feedback.
#[allow(dead_code)]
pub fn transparent_back_button(ui: &mut egui::Ui, id: &str) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let pid = ui.make_persistent_id(id);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(38.0), egui::Sense::click());

    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, pid.with("hover"), hovered, 18.0, 14.0, dt);
    let press_e = animate_exp_bool(&ctx, pid.with("press"), pressed, 28.0, 22.0, dt);

    let scale = if is_reduced_motion(&ctx) { 1.0 } else { 1.0 - 0.03 * press_e };
    let center = rect.center();
    let painter = ui.painter();

    let halo_alpha = (24.0 * hover_e.max(press_e) + 14.0 * press_e)
        .clamp(0.0, 38.0)
        .round() as u8;
    if halo_alpha > 0 {
        painter.circle_filled(
            center,
            (rect.width() * 0.5) * scale,
            Color32::from_rgba_unmultiplied(255, 255, 255, halo_alpha),
        );
    }

    let icon_sz = 20.0 * scale;
    let shadow_rect = Rect::from_center_size(center + Vec2::new(0.0, 1.0), Vec2::splat(icon_sz));
    paint_icon(
        painter,
        shadow_rect,
        Icon::ArrowLeft,
        Color32::from_rgba_unmultiplied(0, 0, 0, 140),
    );
    let icon_rect = Rect::from_center_size(center, Vec2::splat(icon_sz));
    paint_icon(painter, icon_rect, Icon::ArrowLeft, Color32::WHITE);

    if response.has_focus() {
        let focus_rect = Rect::from_center_size(center, rect.size() * scale);
        paint_focus_ring(painter, focus_rect, (rect.width() * 0.5) * scale, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Sleek animated pill toggle switch (`44 x 24`) for Settings UI.
#[allow(dead_code)]
pub fn settings_toggle_switch(ui: &mut egui::Ui, on: &mut bool, id: &str) -> egui::Response {
    let ctx = ui.ctx().clone();
    let pid = ui.make_persistent_id(id);
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(44.0, 24.0), egui::Sense::click());

    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    let anim_time = if is_reduced_motion(&ctx) { 0.0 } else { 0.16 };
    let linear_t = ctx.animate_bool_with_time(pid, *on, anim_time);
    let t = linear_t * linear_t * (3.0 - 2.0 * linear_t);

    let off_track = Color32::from_rgb(52, 52, 64);
    let track_bg = lerp_color(off_track, Palette::ACCENT, t);
    let track_radius = CornerRadius::same(12);

    let painter = ui.painter();
    painter.rect_filled(rect, track_radius, track_bg);

    if t < 0.99 {
        let base_border = if response.hovered() {
            Color32::from_rgba_unmultiplied(255, 255, 255, 64)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 32)
        };
        painter.rect_stroke(
            rect,
            track_radius,
            Stroke::new(1.0_f32, with_alpha(base_border, 1.0 - t)),
            egui::StrokeKind::Inside,
        );
    }

    let thumb_radius = 9.0_f32;
    let thumb_x = egui::lerp((rect.left() + 12.0)..=(rect.right() - 12.0), t);
    let thumb_center = Pos2::new(thumb_x, rect.center().y);

    painter.circle_filled(
        thumb_center + Vec2::new(0.0, 1.0),
        thumb_radius + 0.5,
        Color32::from_rgba_unmultiplied(0, 0, 0, 64),
    );
    painter.circle_filled(thumb_center, thumb_radius, Color32::WHITE);

    if response.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Harbor Neutral Matte toggle switch (`44 x 24`): crisp white `#f6f5f3` track with `#0d0d10` thumb
/// when ON, matte `#2a2a32` track with `#9ca3af` thumb when OFF, cubic-interpolated knob, `0.97`
/// active press scale, reduced-motion compliance, and `:focus-visible` keyboard ring.
#[allow(dead_code)]
pub fn harbor_toggle_switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(44.0, 24.0), egui::Sense::click());

    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    let reduced = is_reduced_motion(&ctx);
    let anim_time = if reduced { 0.0 } else { 0.16 };
    let linear_t = ctx.animate_bool_with_time(response.id.with("harbor_toggle"), *on, anim_time);
    let t = if reduced {
        if *on { 1.0 } else { 0.0 }
    } else {
        linear_t * linear_t * (3.0 - 2.0 * linear_t)
    };

    let pressed = response.is_pointer_button_down_on();
    let press_e = animate_exp_bool(&ctx, response.id.with("harbor_toggle_press"), pressed, 28.0, 22.0, dt);
    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let off_track = Color32::from_rgb(0x2a, 0x2a, 0x32);
    let off_thumb = Color32::from_rgb(0x9c, 0xa3, 0xaf);
    let on_track = HARBOR_WHITE_PILL;
    let on_thumb = if toggle_track_luminance(on_track) > 160.0 {
        Color32::from_rgb(16, 16, 20)
    } else {
        Color32::WHITE
    };
    let track_bg = lerp_color(off_track, on_track, t);
    let thumb_fg = lerp_color(off_thumb, on_thumb, t);
    let track_radius = CornerRadius::same((draw_rect.height() * 0.5).round() as u8);

    let painter = ui.painter();
    painter.rect_filled(draw_rect, track_radius, track_bg);

    if t < 0.99 {
        let border = if response.hovered() {
            Color32::from_rgba_premultiplied(42, 42, 42, 42)
        } else {
            HARBOR_HAIRLINE
        };
        painter.rect_stroke(
            draw_rect,
            track_radius,
            Stroke::new(1.0_f32, with_alpha(border, 1.0 - t)),
            egui::StrokeKind::Inside,
        );
    }

    let thumb_inset = 12.0 * scale;
    let thumb_radius = 8.5_f32 * scale;
    let thumb_x = egui::lerp((draw_rect.left() + thumb_inset)..=(draw_rect.right() - thumb_inset), t);
    let thumb_center = Pos2::new(thumb_x, draw_rect.center().y);
    painter.circle_filled(thumb_center, thumb_radius, thumb_fg);

    if response.has_focus() {
        paint_focus_ring(painter, draw_rect, draw_rect.height() * 0.5, HARBOR_WHITE_PILL);
    }
    if response.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Perceived luminance (`0..=255`) for automatic thumb contrast on bright accent tracks.
#[inline]
fn toggle_track_luminance(c: Color32) -> f32 {
    0.299 * (c.r() as f32) + 0.587 * (c.g() as f32) + 0.114 * (c.b() as f32)
}

/// Harbor accent-colored toggle switch (`44 x 24`): crisp `accent` pill track (e.g. Velvet
/// Crimson `#E50914` or user custom accent) with an automatically contrast-adapted circular thumb
/// (dark charcoal `#101014` on bright tracks like White, pure white on darker tracks) when ON,
/// matte dark `#2a2a32` track with `#9ca3af` thumb when OFF, smooth cubic interpolation, `0.97`
/// active press scale, reduced-motion compliance, and `:focus-visible` keyboard ring.
#[allow(dead_code)]
pub fn harbor_toggle_switch_accent(
    ui: &mut egui::Ui,
    on: &mut bool,
    accent: Color32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(44.0, 24.0), egui::Sense::click());

    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    let reduced = is_reduced_motion(&ctx);
    let anim_time = if reduced { 0.0 } else { 0.16 };
    let linear_t = ctx.animate_bool_with_time(
        response.id.with("harbor_toggle_accent"),
        *on,
        anim_time,
    );
    let t = if reduced {
        if *on { 1.0 } else { 0.0 }
    } else {
        linear_t * linear_t * (3.0 - 2.0 * linear_t)
    };

    let pressed = response.is_pointer_button_down_on();
    let press_e = animate_exp_bool(
        &ctx,
        response.id.with("harbor_toggle_accent_press"),
        pressed,
        28.0,
        22.0,
        dt,
    );
    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let off_track = Color32::from_rgb(0x2a, 0x2a, 0x32);
    let off_thumb = Color32::from_rgb(0x9c, 0xa3, 0xaf);
    let track_bg = lerp_color(off_track, accent, t);
    let light_on_track = toggle_track_luminance(accent) > 160.0;
    let on_thumb = accent_contrast_fg(accent);
    let thumb_fg = lerp_color(off_thumb, on_thumb, t);
    let track_radius = CornerRadius::same((draw_rect.height() * 0.5).round() as u8);

    let painter = ui.painter();
    painter.rect_filled(draw_rect, track_radius, track_bg);

    if t < 0.99 {
        let border = if response.hovered() {
            Color32::from_rgba_premultiplied(42, 42, 42, 42)
        } else {
            HARBOR_HAIRLINE
        };
        painter.rect_stroke(
            draw_rect,
            track_radius,
            Stroke::new(1.0_f32, with_alpha(border, 1.0 - t)),
            egui::StrokeKind::Inside,
        );
    }

    let thumb_inset = 12.0 * scale;
    let thumb_radius = 8.5_f32 * scale;
    let thumb_x = egui::lerp((draw_rect.left() + thumb_inset)..=(draw_rect.right() - thumb_inset), t);
    let thumb_center = Pos2::new(thumb_x, draw_rect.center().y);
    if t > 0.05 && !light_on_track {
        painter.circle_filled(
            thumb_center + Vec2::new(0.0, 1.0),
            thumb_radius + 0.4,
            Color32::from_rgba_unmultiplied(0, 0, 0, (56.0 * t).round() as u8),
        );
    }
    painter.circle_filled(thumb_center, thumb_radius, thumb_fg);

    if response.has_focus() {
        paint_focus_ring(painter, draw_rect, draw_rect.height() * 0.5, accent);
    }
    if response.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Harbor Neutral Matte dropdown selector (`#151519` rounded box, `34px` height, `1px`
/// `HARBOR_HAIRLINE` border, subtle right chevron, `#1e1e24` hover fill). Returns `true` when
/// the selected value changed.
#[allow(dead_code)]
pub fn harbor_dropdown<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    current: &mut T,
    options: &[(T, &str)],
    width: f32,
) -> bool {
    let selected_label = options
        .iter()
        .find(|(v, _)| v == current)
        .map(|(_, label)| *label)
        .unwrap_or("");

    let matte_bg = Color32::from_rgb(0x15, 0x15, 0x19);
    let hover_bg = Color32::from_rgb(0x1e, 0x1e, 0x24);
    let sel_matte = Color32::from_rgb(0x25, 0x25, 0x2d);
    let control_radius = CornerRadius::same(Radius::CONTROL);

    let ctx = ui.ctx().clone();
    let base_id = ui.make_persistent_id(id_salt);
    let active_dd_key = egui::Id::new("harbor_active_dropdown_id");
    let current_open =
        ctx.data(|d| d.get_temp::<Option<egui::Id>>(active_dd_key)) == Some(Some(base_id));

    let (trigger_rect, trigger_resp) =
        ui.allocate_exact_size(Vec2::new(width, 34.0), egui::Sense::click());
    if trigger_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let bg = if current_open || trigger_resp.hovered() {
        hover_bg
    } else {
        matte_bg
    };
    ui.painter().rect_filled(trigger_rect, control_radius, bg);
    if current_open || trigger_resp.hovered() {
        ui.painter().rect_stroke(
            trigger_rect,
            control_radius,
            Stroke::new(1.0_f32, Color32::from_rgb(0x2e, 0x2e, 0x38)),
            egui::StrokeKind::Inside,
        );
    }
    if trigger_resp.has_focus() {
        paint_focus_ring(
            ui.painter(),
            trigger_rect,
            Radius::CONTROL as f32,
            HARBOR_WHITE_PILL,
        );
    }

    let label_g = ui.painter().layout_no_wrap(
        selected_label.to_owned(),
        font_regular(13.0),
        Palette::INK,
    );
    ui.painter().galley(
        Pos2::new(
            trigger_rect.left() + 12.0,
            trigger_rect.center().y - label_g.size().y * 0.5,
        ),
        label_g,
        Palette::INK,
    );

    let chev_cx = trigger_rect.right() - 16.0;
    let chev_cy = trigger_rect.center().y;
    let chev_col = if current_open || trigger_resp.hovered() {
        Palette::INK
    } else {
        Palette::INK_SECONDARY
    };
    let dy = if current_open { -2.2 } else { 2.2 };
    ui.painter().line_segment(
        [
            Pos2::new(chev_cx - 4.0, chev_cy - dy * 0.5),
            Pos2::new(chev_cx, chev_cy + dy * 0.7),
        ],
        Stroke::new(1.5_f32, chev_col),
    );
    ui.painter().line_segment(
        [
            Pos2::new(chev_cx, chev_cy + dy * 0.7),
            Pos2::new(chev_cx + 4.0, chev_cy - dy * 0.5),
        ],
        Stroke::new(1.5_f32, chev_col),
    );

    let mut is_open = current_open;
    if trigger_resp.clicked() {
        is_open = !is_open;
        ctx.data_mut(|d| {
            d.insert_temp(active_dd_key, if is_open { Some(base_id) } else { None });
        });
    }

    let mut changed = false;
    if is_open && !options.is_empty() {
        let row_h = 30.0_f32;
        let row_gap = 2.0_f32;
        let pad_v = 6.0_f32;
        let content_h = (options.len() as f32) * row_h
            + (options.len().saturating_sub(1) as f32) * row_gap;
        let pop_h = (content_h + pad_v * 2.0).min(240.0);
        let screen = ctx.screen_rect();
        let below_y = trigger_rect.bottom() + 4.0;
        let pop_y = if below_y + pop_h <= screen.bottom() - 12.0 {
            below_y
        } else {
            (trigger_rect.top() - 4.0 - pop_h).max(screen.top() + 8.0)
        };
        let pop_x = trigger_rect
            .left()
            .min((screen.right() - 8.0 - width).max(8.0));
        let pop_pos = Pos2::new(pop_x, pop_y);
        let pop_rect = Rect::from_min_size(pop_pos, Vec2::new(width, pop_h));

        let esc_pressed = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let outside_click = ctx.input(|i| {
            i.pointer.primary_clicked()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !pop_rect.contains(p) && !trigger_rect.contains(p))
        });
        if esc_pressed || outside_click {
            ctx.data_mut(|d| {
                d.insert_temp::<Option<egui::Id>>(active_dd_key, None);
            });
            return false;
        }

        let mut picked_idx: Option<usize> = None;
        egui::Area::new(base_id.with("harbor_dd_popup"))
            .fixed_pos(pop_pos)
            .order(egui::Order::Tooltip)
            .fade_in(false)
            .show(&ctx, |ui| {
                paint_elevation_shadow(ui.painter(), pop_rect, Radius::CONTROL, 1.0);
                ui.painter().rect_filled(pop_rect, control_radius, matte_bg);
                let inner_rect = pop_rect.shrink2(Vec2::new(4.0, pad_v));
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                    ui.set_min_size(inner_rect.size());
                    ui.set_max_size(inner_rect.size());
                    egui::ScrollArea::vertical()
                        .id_salt(base_id.with("harbor_dd_scroll"))
                        .max_height(inner_rect.height())
                        .show(ui, |ui| {
                            let opt_w = ui.available_width();
                            for (idx, &(val, label)) in options.iter().enumerate() {
                                let is_selected = *current == val;
                                let (r_rect, r_resp) = ui.allocate_exact_size(
                                    Vec2::new(opt_w, row_h),
                                    egui::Sense::click(),
                                );
                                if r_resp.hovered() {
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                let r_bg = if is_selected {
                                    sel_matte
                                } else if r_resp.hovered() {
                                    hover_bg
                                } else {
                                    Color32::TRANSPARENT
                                };
                                if r_bg != Color32::TRANSPARENT {
                                    ui.painter().rect_filled(
                                        r_rect,
                                        CornerRadius::same(6),
                                        r_bg,
                                    );
                                }
                                let txt_col = if is_selected {
                                    Palette::INK
                                } else {
                                    Palette::INK_SECONDARY
                                };
                                let txt_font = if is_selected {
                                    font_bold(13.0)
                                } else {
                                    font_regular(13.0)
                                };
                                let tg = ui.painter().layout_no_wrap(
                                    label.to_owned(),
                                    txt_font,
                                    txt_col,
                                );
                                ui.painter().galley(
                                    Pos2::new(
                                        r_rect.left() + 8.0,
                                        r_rect.center().y - tg.size().y * 0.5,
                                    ),
                                    tg,
                                    txt_col,
                                );
                                if r_resp.clicked() {
                                    picked_idx = Some(idx);
                                }
                                if idx + 1 < options.len() {
                                    ui.add_space(row_gap);
                                }
                            }
                        });
                });
            });

        if let Some(idx) = picked_idx {
            if *current != options[idx].0 {
                *current = options[idx].0;
                changed = true;
            }
            ctx.data_mut(|d| {
                d.insert_temp::<Option<egui::Id>>(active_dd_key, None);
            });
        }
    }

    changed
}

/// Harbor crisp white primary action button (`#f6f5f3` fill, `#0d0d10` semibold text, `20px`
/// horizontal padding per side, `34px` height, canonical `BTN_RADIUS` (`8px`) corner radius,
/// `0.97` press scale, reduced-motion compliance, and `:focus-visible` keyboard ring).
#[allow(dead_code)]
pub fn harbor_white_pill_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(13.0), HARBOR_WHITE_PILL_TEXT);
    let size = Vec2::new((galley.size().x + 40.0).max(84.0), 34.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());

    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let reduced = is_reduced_motion(&ctx);
    let press_e = animate_exp_bool(&ctx, response.id.with("hwp_p"), pressed, 28.0, 22.0, dt);
    let hover_e = animate_exp_bool(&ctx, response.id.with("hwp_h"), hovered, 18.0, 14.0, dt);

    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    let bg = lerp_color(
        HARBOR_WHITE_PILL,
        Color32::from_rgb(0xe2, 0xe1, 0xde),
        hover_e * 0.55 + press_e * 0.45,
    );

    let btn_cr = CornerRadius::same(BTN_RADIUS as u8);
    let painter = ui.painter();
    painter.rect_filled(draw_rect, btn_cr, bg);
    painter.text(
        draw_rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font_bold(13.0),
        HARBOR_WHITE_PILL_TEXT,
    );

    if response.has_focus() {
        paint_focus_ring(painter, draw_rect, BTN_RADIUS, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Harbor matte ghost secondary action button (`#151519` fill, `1px` `HARBOR_HAIRLINE` border,
/// `#f4f4f5` text, `20px` horizontal padding per side, `34px` height, canonical `BTN_RADIUS`
/// (`8px`) corner radius, `0.97` press scale, reduced-motion compliance, and `:focus-visible`).
#[allow(dead_code)]
pub fn harbor_ghost_pill_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let fg = Color32::from_rgb(0xf4, 0xf4, 0xf5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(13.0), fg);
    let size = Vec2::new((galley.size().x + 40.0).max(84.0), 34.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());

    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let reduced = is_reduced_motion(&ctx);
    let press_e = animate_exp_bool(&ctx, response.id.with("hgp_p"), pressed, 28.0, 22.0, dt);
    let hover_e = animate_exp_bool(&ctx, response.id.with("hgp_h"), hovered, 18.0, 14.0, dt);

    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    let matte_bg = Color32::from_rgb(0x15, 0x15, 0x19);
    let bg = lerp_color(matte_bg, HARBOR_SURFACE_HOVER, hover_e);
    let border = lerp_color(
        HARBOR_HAIRLINE,
        Color32::from_rgb(0x3a, 0x3a, 0x46),
        hover_e,
    );

    let btn_cr = CornerRadius::same(BTN_RADIUS as u8);
    let painter = ui.painter();
    painter.rect_filled(draw_rect, btn_cr, bg);
    painter.rect_stroke(
        draw_rect,
        btn_cr,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    painter.text(
        draw_rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font_bold(13.0),
        fg,
    );

    if response.has_focus() {
        paint_focus_ring(painter, draw_rect, BTN_RADIUS, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Harbor footer ghost action button (e.g. "Reset Defaults"): matte `#151519` fill, `1px`
/// `HARBOR_HAIRLINE` border, `#f4f4f5` text, `18px` horizontal padding per side, `34px` height,
/// canonical `BTN_RADIUS` (`8px`) corner radius, `0.97` active press scale, and `:focus-visible`.
#[allow(dead_code)]
pub fn harbor_footer_ghost_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let fg = Color32::from_rgb(0xf4, 0xf4, 0xf5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(12.5), fg);
    let size = Vec2::new((galley.size().x + 36.0).max(120.0), 34.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());

    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let reduced = is_reduced_motion(&ctx);
    let press_e = animate_exp_bool(&ctx, response.id.with("hfg_p"), pressed, 28.0, 22.0, dt);
    let hover_e = animate_exp_bool(&ctx, response.id.with("hfg_h"), hovered, 18.0, 14.0, dt);

    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    let bg = lerp_color(
        Color32::from_rgb(0x15, 0x15, 0x19),
        HARBOR_SURFACE_HOVER,
        hover_e,
    );
    let border = lerp_color(
        HARBOR_HAIRLINE,
        Color32::from_rgb(0x36, 0x36, 0x42),
        hover_e,
    );

    let btn_cr = CornerRadius::same(BTN_RADIUS as u8);
    let painter = ui.painter();
    painter.rect_filled(draw_rect, btn_cr, bg);
    painter.rect_stroke(
        draw_rect,
        btn_cr,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    painter.text(
        draw_rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font_bold(12.5),
        fg,
    );

    if response.has_focus() {
        paint_focus_ring(painter, draw_rect, BTN_RADIUS, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Refined high-contrast dark crimson-charcoal action button (e.g. "Switch user"):
/// WCAG AAA (>10:1) rose-white text (`#FFE4E6` -> `#FFFFFF` on hover) on deep crimson-charcoal
/// (`#261216` -> `#3A181E` hover -> `#301419` active) with crisp `1px` rose hairline, canonical
/// `BTN_RADIUS` (`8px`), `34px` height, `Align2::CENTER_CENTER`, `0.97` active press scale, and
/// `:focus-visible`.
#[allow(dead_code)]
pub fn harbor_faded_red_button(
    ui: &mut egui::Ui,
    label: &str,
    full_width: bool,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let base_fg = Color32::from_rgb(255, 228, 230);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(13.0), base_fg);
    let w = if full_width {
        ui.available_width().max(120.0)
    } else {
        (galley.size().x + 36.0).max(96.0)
    };
    let size = Vec2::new(w, 34.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());

    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let reduced = is_reduced_motion(&ctx);
    let press_e = animate_exp_bool(&ctx, response.id.with("hfr_p"), pressed, 28.0, 22.0, dt);
    let hover_e = animate_exp_bool(&ctx, response.id.with("hfr_h"), hovered, 18.0, 14.0, dt);

    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let base_bg = Color32::from_rgb(38, 18, 22);
    let hover_bg = Color32::from_rgb(58, 24, 30);
    let active_bg = Color32::from_rgb(48, 20, 25);
    let bg = lerp_color(lerp_color(base_bg, hover_bg, hover_e), active_bg, press_e);

    let border_alpha = (105.0 + 60.0 * hover_e).round() as u8;
    let border = Color32::from_rgba_unmultiplied(248, 113, 113, border_alpha);
    let fg = lerp_color(base_fg, Color32::WHITE, hover_e);

    let btn_cr = CornerRadius::same(BTN_RADIUS as u8);
    let painter = ui.painter();
    painter.rect_filled(draw_rect, btn_cr, bg);
    painter.rect_stroke(
        draw_rect,
        btn_cr,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    painter.text(
        draw_rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font_bold(13.0),
        fg,
    );

    if response.has_focus() {
        paint_focus_ring(painter, draw_rect, BTN_RADIUS, base_fg);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Reusable page/section entry transition helper (`(opacity, y_offset_px)`).
///
/// Tracks `(last_key, start_time)` in `ctx.data_mut`. Whenever `key != last_key` (or on first
/// visit), resets `start_time` to `ctx.input(|i| i.time)` and eases with `ease_out_quint`
/// (`cubic-bezier(0.23, 1, 0.32, 1)`), requesting repaints until settled (`t >= 1.0`).
///
/// - Normal motion: `(eased, (1.0 - eased) * 8.0)` (`0 -> 1` opacity, `8px -> 0px` upward settle).
/// - Reduced motion: `(alpha_gentle, 0.0)` (gentle `0.15s` opacity fade, zero vertical shift).
#[allow(dead_code)]
pub fn page_entry_progress(
    ctx: &egui::Context,
    id: egui::Id,
    key: u64,
    duration_s: f32,
) -> (f32, f32) {
    let now = ctx.input(|i| i.time);
    let start_time = ctx.data_mut(|d| {
        let entry = d.get_temp::<(u64, f64)>(id);
        match entry {
            Some((last_key, t0)) if last_key == key => t0,
            _ => {
                d.insert_temp(id, (key, now));
                now
            }
        }
    });

    let reduced = is_reduced_motion(ctx);
    let effective_dur = if reduced { 0.15_f32 } else { duration_s };
    if effective_dur <= 0.0 {
        return (1.0, 0.0);
    }

    let t = (((now - start_time) as f32) / effective_dur).clamp(0.0, 1.0);
    if t < 1.0 {
        ctx.request_repaint();
    }
    let eased = ease_out_quint(t);
    // Keep a small non-zero opacity floor on frame 0 so `egui`'s `ui.multiply_opacity`
    // never drops to 0.0 (which sets `ui.is_visible() == false` and skips frame-0 widgets).
    let alpha = (0.12 + 0.88 * eased).min(1.0);
    if reduced {
        (alpha, 0.0)
    } else {
        (alpha, (1.0 - eased) * 8.0)
    }
}

pub fn measure_badge(painter: &egui::Painter, text: &str) -> Vec2 {
    let galley = painter.layout_no_wrap(text.to_owned(), font_bold(11.0), Color32::WHITE);
    galley.size() + Vec2::new(16.0, 6.0)
}

/// Compact pill badge (4K, HDR, DV, Atmos, Seeders).
pub fn paint_badge(
    painter: &egui::Painter,
    pos: Pos2,
    text: &str,
    fg: Color32,
    bg: Color32,
    border: Option<Color32>,
) -> f32 {
    let galley = painter.layout_no_wrap(text.to_owned(), font_bold(11.0), fg);
    let pad = Vec2::new(8.0, 3.0);
    let size = galley.size() + pad * 2.0;
    let rect = Rect::from_min_size(pos, size);
    painter.rect_filled(rect, CornerRadius::same(Radius::BADGE), bg);
    if let Some(b) = border {
        painter.rect_stroke(
            rect,
            CornerRadius::same(Radius::BADGE),
            Stroke::new(1.0_f32, b),
            egui::StrokeKind::Inside,
        );
    }
    painter.galley(pos + pad, galley, fg);
    size.x
}

pub fn format_time(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "0:00".to_owned();
    }
    let total = secs.floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Renders `add_contents` inside a pixel-exact horizontal margin (`left = pad_x`, `right = pad_x`)
/// with zero `item_spacing` drift.
pub fn padded_section(
    ui: &mut egui::Ui,
    pad_x: f32,
    add_contents: impl FnOnce(&mut egui::Ui, f32),
) {
    let full_w = ui.available_width();
    let content_w = (full_w - pad_x * 2.0).max(200.0);
    let default_spacing = ui.spacing().item_spacing;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(pad_x);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = default_spacing;
            ui.set_width(content_w);
            ui.set_max_width(content_w);
            add_contents(ui, content_w);
        });
    });
}

/// Skeleton placeholder rectangle with `1200ms` GPU Mesh shimmer sweep.
/// Under reduced motion, renders a calm static muted surface with zero continuous repaints.
pub fn paint_skeleton_rect(ui: &egui::Ui, rect: Rect, radius: u8) {
    let painter = ui.painter();
    let cr = CornerRadius::same(radius);
    painter.rect_filled(rect, cr, Palette::SURFACE);

    if is_reduced_motion(ui.ctx()) {
        painter.rect_stroke(
            rect,
            cr,
            Stroke::new(1.0_f32, Palette::BORDER),
            egui::StrokeKind::Inside,
        );
        return;
    }

    let time = ui.ctx().input(|i| i.time) as f32;
    let phase = (time % DurationToken::SKELETON_SHIMMER) / DurationToken::SKELETON_SHIMMER;
    // Sweep a soft highlight band across the rect width
    let band_w = (rect.width() * 0.42).max(48.0);
    let travel = rect.width() + band_w * 2.0;
    let cx = rect.left() - band_w + phase * travel;
    let left = (cx - band_w * 0.5).max(rect.left());
    let right = (cx + band_w * 0.5).min(rect.right());

    if right > left + 1.0 {
        let mid = ((left + right) * 0.5).clamp(left, right);
        let base = Color32::from_rgba_unmultiplied(38, 38, 46, 0);
        let peak = Color32::from_rgba_unmultiplied(54, 54, 66, 130);
        let left_rect = Rect::from_min_max(Pos2::new(left, rect.top()), Pos2::new(mid, rect.bottom()));
        let right_rect = Rect::from_min_max(Pos2::new(mid, rect.top()), Pos2::new(right, rect.bottom()));
        let clipped = painter.with_clip_rect(rect);
        paint_horizontal_gradient(&clipped, left_rect, base, peak, 8);
        paint_horizontal_gradient(&clipped, right_rect, peak, base, 8);
    }

    painter.rect_stroke(
        rect,
        cr,
        Stroke::new(1.0_f32, Palette::BORDER),
        egui::StrokeKind::Inside,
    );
    ui.ctx().request_repaint();
}

/// Netflix-style Home loading skeleton (hero banner + 2 poster rails) using `LayoutScale`.
pub fn render_home_skeleton(ui: &mut egui::Ui, full_width: f32) {
    let layout = LayoutScale::for_viewport(full_width);
    let hero_h = (ui.ctx().screen_rect().height() * 0.68).clamp(440.0, 620.0);
    let (hero_rect, _) = ui.allocate_exact_size(Vec2::new(full_width, hero_h), egui::Sense::hover());
    paint_skeleton_rect(ui, hero_rect, 0);

    // Subtle title + CTA skeleton bars anchored bottom-left of hero
    let title_rect = Rect::from_min_size(
        Pos2::new(hero_rect.left() + layout.gutter_x, hero_rect.bottom() - 184.0),
        Vec2::new((full_width * 0.32).clamp(240.0, 420.0), 40.0),
    );
    let sub_rect = Rect::from_min_size(
        Pos2::new(hero_rect.left() + layout.gutter_x, hero_rect.bottom() - 132.0),
        Vec2::new((full_width * 0.42).clamp(280.0, 520.0), 16.0),
    );
    let btn_rect = Rect::from_min_size(
        Pos2::new(hero_rect.left() + layout.gutter_x, hero_rect.bottom() - 96.0),
        Vec2::new(136.0, 44.0),
    );
    paint_skeleton_rect(ui, title_rect, Radius::CONTROL);
    paint_skeleton_rect(ui, sub_rect, Radius::BADGE);
    paint_skeleton_rect(ui, btn_rect, Radius::CONTROL);

    ui.add_space(layout.section_gap);

    let cards_per_row = ((full_width - layout.gutter_x * 2.0) / (layout.poster_size.x + layout.rail_gap))
        .floor()
        .clamp(4.0, 9.0) as usize;

    for _ in 0..2 {
        padded_section(ui, layout.gutter_x, |ui, _| {
            let (hdr_rect, _) = ui.allocate_exact_size(Vec2::new(180.0, 20.0), egui::Sense::hover());
            paint_skeleton_rect(ui, hdr_rect, Radius::BADGE);
            ui.add_space(Space::MD);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = layout.rail_gap;
                for _ in 0..cards_per_row {
                    let (crect, _) = ui.allocate_exact_size(layout.poster_size, egui::Sense::hover());
                    paint_skeleton_rect(ui, crect, Radius::CARD);
                }
            });
        });
        ui.add_space(layout.section_gap);
    }
}

/// Applies the zero-width floating transparent-track cinema scrollbar used across Home and Detail
/// so the scrollbar never reserves a solid gutter or blocks cards and edge controls.
pub fn with_floating_cinema_scrollbar<R>(
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.scope(|ui| {
        let prev_extreme_bg = ui.style().visuals.extreme_bg_color;
        {
            let style = ui.style_mut();
            style.spacing.scroll = egui::style::ScrollStyle {
                floating: true,
                bar_width: 5.0,
                floating_width: 3.0,
                floating_allocated_width: 0.0,
                handle_min_length: 32.0,
                bar_inner_margin: 4.0,
                bar_outer_margin: 3.0,
                dormant_background_opacity: 0.0,
                active_background_opacity: 0.0,
                interact_background_opacity: 0.0,
                dormant_handle_opacity: 0.0,
                active_handle_opacity: 0.22,
                interact_handle_opacity: 0.42,
                ..egui::style::ScrollStyle::floating()
            };
            style.visuals.extreme_bg_color = Color32::TRANSPARENT;
        }
        add_contents(ui)
            .tap_restore_bg(ui, prev_extreme_bg)
    })
    .inner
}

trait RestoreVisualBgExt {
    fn tap_restore_bg(self, ui: &mut egui::Ui, prev: Color32) -> Self;
}

impl<T> RestoreVisualBgExt for T {
    fn tap_restore_bg(self, ui: &mut egui::Ui, prev: Color32) -> Self {
        ui.style_mut().visuals.extreme_bg_color = prev;
        self
    }
}

fn lerp_premul_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |u: u8, v: u8| -> u8 {
        (u as f32 + (v as f32 - u as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_premultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

fn active_surface_theme_key(ctx: &egui::Context) -> &'static str {
    if let Some(key) =
        ctx.data(|d| d.get_temp::<&'static str>(egui::Id::new("velvet_live_surface_theme")))
    {
        return normalize_surface_theme(key);
    }
    let panel = ctx.style().visuals.panel_fill;
    if panel == SURFACE_CINEMA_OBSIDIAN {
        "cinema_obsidian"
    } else if panel == SURFACE_GRAPHITE_SLATE {
        "graphite_slate"
    } else {
        "pure_black"
    }
}

fn active_live_accent(ctx: &egui::Context) -> Color32 {
    let c = ctx.style().visuals.widgets.active.bg_fill;
    if c == Color32::TRANSPARENT {
        Palette::ACCENT
    } else {
        c
    }
}

#[derive(Clone, Copy)]
struct GlassDropdownAnimState {
    raw_t: f32,
    last_frame: u64,
}

/// Computes the eased open progress (`0.0..=1.0`) for a frosted-glass dropdown popover
/// using a `160ms` enter / `120ms` exit `ease_out_quint` curve (or instant transition under
/// reduced motion). Callers can pair this with `±4.0 * (1.0 - t)` vertical slide and
/// `ui.multiply_opacity(t)`.
#[allow(dead_code)]
pub fn glass_dropdown_open_t(ctx: &egui::Context, anim_id: egui::Id, open: bool) -> f32 {
    let frame = ctx.cumulative_pass_nr();
    if is_reduced_motion(ctx) {
        let raw_t = if open { 1.0 } else { 0.0 };
        ctx.data_mut(|d| {
            d.insert_temp(
                anim_id,
                GlassDropdownAnimState {
                    raw_t,
                    last_frame: frame,
                },
            );
        });
        return raw_t;
    }

    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let prev = ctx
        .data(|d| d.get_temp::<GlassDropdownAnimState>(anim_id))
        .map(|s| {
            if frame > s.last_frame.saturating_add(1) {
                0.0
            } else {
                s.raw_t
            }
        })
        .unwrap_or(0.0);

    let target = if open { 1.0 } else { 0.0 };
    let next = if open {
        (prev + dt / 0.16).min(1.0)
    } else {
        (prev - dt / 0.12).max(0.0)
    };

    if (next - target).abs() > 0.001 {
        ctx.request_repaint();
    }

    ctx.data_mut(|d| {
        d.insert_temp(
            anim_id,
            GlassDropdownAnimState {
                raw_t: next,
                last_frame: frame,
            },
        );
    });

    if open {
        ease_out_quint(next)
    } else {
        1.0 - ease_out_quint(1.0 - next)
    }
}

/// Immediately snaps a frosted-glass dropdown's animation progress to closed (`0.0`) so
/// keyboard-initiated dismissals (`Esc`) complete with zero transition latency.
#[allow(dead_code)]
pub fn glass_dropdown_snap_closed(ctx: &egui::Context, anim_id: egui::Id) {
    let frame = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        d.insert_temp(
            anim_id,
            GlassDropdownAnimState {
                raw_t: 0.0,
                last_frame: frame,
            },
        );
    });
}

/// Paints the canonical Anime-tab frosted-glass dropdown trigger (`34px` height, `10px` radius,
/// translucent dark glass fill, `1px` hairline rim, `Icon::ChevronDown` on the right, and subtle
/// press scale feedback).
#[allow(dead_code)]
pub fn paint_glass_dropdown_trigger(
    ui: &mut egui::Ui,
    id: egui::Id,
    label: &str,
    open: bool,
    min_width: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let label_galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(13.0), Palette::INK);
    let width = (label_galley.size().x + 44.0).max(min_width);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 34.0), egui::Sense::click());

    let hov = animate_exp_bool(&ctx, id.with("hov"), resp.hovered() || open, 18.0, 14.0, dt);
    let prs = animate_exp_bool(
        &ctx,
        id.with("prs"),
        resp.is_pointer_button_down_on(),
        28.0,
        22.0,
        dt,
    );
    let scale = if is_reduced_motion(&ctx) {
        1.0
    } else {
        1.0 - 0.03 * prs
    };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let surface_key = active_surface_theme_key(&ctx);
    let card_bg = surface_card_color(surface_key);
    let elev_bg = surface_elevated_color(surface_key);
    let fill = lerp_premul_color(
        with_alpha(elev_bg, 0.88),
        with_alpha(card_bg, 0.96),
        hov,
    );
    let rim = lerp_premul_color(
        HARBOR_HAIRLINE,
        Color32::from_rgba_unmultiplied(255, 255, 255, 42),
        hov,
    );
    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(10), fill);
    painter.rect_stroke(
        draw_rect,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, rim),
        egui::StrokeKind::Inside,
    );
    if resp.has_focus() {
        paint_focus_ring(painter, draw_rect, 10.0, active_live_accent(&ctx));
    }

    painter.text(
        Pos2::new(draw_rect.left() + 13.0, draw_rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font_bold(13.0),
        Palette::INK,
    );

    let chevron_rect = Rect::from_center_size(
        Pos2::new(draw_rect.right() - 16.0, draw_rect.center().y),
        Vec2::splat(13.0 * scale),
    );
    let chevron_col = lerp_color(
        Color32::from_rgba_unmultiplied(255, 255, 255, 185),
        Palette::INK,
        hov,
    );
    paint_icon(painter, chevron_rect, Icon::ChevronDown, chevron_col);

    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Builds the canonical frosted-glass popover `egui::Frame` (`14px` corner radius, translucent
/// `surface_elevated_color` scaled by `t`, `1px` `HARBOR_HAIRLINE`, blur-28 shadow, `8px` margin).
#[allow(dead_code)]
pub fn glass_dropdown_frame(ctx: &egui::Context, t: f32) -> egui::Frame {
    let t = t.clamp(0.0, 1.0);
    let surface_key = active_surface_theme_key(ctx);
    egui::Frame::NONE
        .fill(with_alpha(
            surface_elevated_color(surface_key),
            (238.0 / 255.0) * t,
        ))
        .stroke(Stroke::new(1.0_f32, with_alpha(HARBOR_HAIRLINE, t)))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::same(8))
        .shadow(egui::epaint::Shadow {
            offset: [0, 10],
            blur: 28,
            spread: 0,
            color: Color32::from_black_alpha((145.0 * t).round().clamp(0.0, 255.0) as u8),
        })
}

/// Paints a single row inside a frosted-glass dropdown popover (`32px` height, `10px` hover pill,
/// left `Icon::Check` in the live accent color when selected, and optional muted right hint).
#[allow(dead_code)]
pub fn paint_glass_dropdown_row(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    right_hint: Option<&str>,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let id = ui.make_persistent_id(("glass_dd_row", label, right_hint));
    let row_w = ui.available_width().max(120.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, 32.0), egui::Sense::click());
    let hov = animate_exp_bool(&ctx, id, resp.hovered(), 22.0, 16.0, dt);
    let prs = if is_reduced_motion(&ctx) {
        0.0
    } else {
        animate_exp_bool(
            &ctx,
            id.with("prs"),
            resp.is_pointer_button_down_on(),
            30.0,
            22.0,
            dt,
        )
    };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.015 * prs));

    let surface_key = active_surface_theme_key(&ctx);
    if hov > 0.005 {
        let pill_fill = lerp_premul_color(
            Color32::TRANSPARENT,
            surface_card_color(surface_key),
            hov,
        );
        ui.painter()
            .rect_filled(draw_rect, CornerRadius::same(10), pill_fill);
    }

    if selected {
        let check_rect = Rect::from_center_size(
            Pos2::new(draw_rect.left() + 15.0, draw_rect.center().y),
            Vec2::splat(13.0),
        );
        paint_icon(
            ui.painter(),
            check_rect,
            Icon::Check,
            active_live_accent(&ctx),
        );
    }

    let text_col = if selected {
        Palette::INK
    } else {
        lerp_color(
            Color32::from_rgba_unmultiplied(255, 255, 255, 195),
            Palette::INK,
            hov,
        )
    };
    ui.painter().text(
        Pos2::new(draw_rect.left() + 31.0, draw_rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        if selected {
            font_bold(13.0)
        } else {
            font_regular(13.0)
        },
        text_col,
    );

    if let Some(hint) = right_hint
        && !hint.is_empty()
    {
        let hint_col = lerp_color(Palette::INK_MUTED, Palette::INK_SECONDARY, hov);
        ui.painter().text(
            Pos2::new(draw_rect.right() - 12.0, draw_rect.center().y),
            egui::Align2::RIGHT_CENTER,
            hint,
            font_regular(12.0),
            hint_col,
        );
    }

    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hex_color_and_accent_fallback() {
        assert_eq!(parse_hex_color("#3B82F6"), Some(Color32::from_rgb(0x3B, 0x82, 0xF6)));
        assert_eq!(parse_hex_color("10b981"), Some(Color32::from_rgb(0x10, 0xB9, 0x81)));
        assert_eq!(parse_hex_color("  #F6F5F3  "), Some(HARBOR_WHITE_PILL));
        assert_eq!(parse_hex_color("#FFF"), None);
        assert_eq!(parse_hex_color("zzzzzz"), None);

        assert_eq!(accent_color_or_default("#8B5CF6"), Color32::from_rgb(0x8B, 0x5C, 0xF6));
        assert_eq!(accent_color_or_default("invalid"), Palette::ACCENT);
        assert_eq!(ACCENT_SWATCHES.len(), 7);
    }

    #[test]
    fn surface_canvas_color_and_normalization_select_three_themes() {
        assert_eq!(normalize_surface_theme("pure_black"), "pure_black");
        assert_eq!(normalize_surface_theme("oled_black"), "pure_black");
        assert_eq!(normalize_surface_theme("harbor_charcoal"), "cinema_obsidian");
        assert_eq!(normalize_surface_theme("CINEMA_OBSIDIAN"), "cinema_obsidian");
        assert_eq!(normalize_surface_theme("graphite_slate"), "graphite_slate");
        assert_eq!(normalize_surface_theme("unknown"), "pure_black");

        assert_eq!(surface_canvas_color("pure_black"), SURFACE_PURE_BLACK);
        assert_eq!(surface_canvas_color("oled_black"), SURFACE_PURE_BLACK);
        assert_eq!(surface_canvas_color("cinema_obsidian"), SURFACE_CINEMA_OBSIDIAN);
        assert_eq!(surface_canvas_color("harbor_charcoal"), SURFACE_CINEMA_OBSIDIAN);
        assert_eq!(surface_canvas_color("graphite_slate"), SURFACE_GRAPHITE_SLATE);
        assert_eq!(surface_canvas_color("unknown"), SURFACE_PURE_BLACK);

        assert_eq!(surface_scrim_color("pure_black"), Color32::from_rgba_unmultiplied(0, 0, 0, 224));
        assert_ne!(surface_elevated_color("pure_black"), surface_elevated_color("graphite_slate"));
        assert_ne!(surface_card_color("pure_black"), surface_card_color("graphite_slate"));
    }

    #[test]
    fn hero_stage_art_rect_anchors_16_9_on_wide_and_fills_square() {
        let square = Rect::from_min_size(Pos2::ZERO, Vec2::new(1024.0, 590.0));
        assert_eq!(hero_stage_art_rect(square), square);
        assert_eq!(hero_stage_center_rect(square), square);

        let wide = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 740.0));
        let art = hero_stage_art_rect(wide);
        assert_eq!(art.right(), wide.right());
        assert!(art.left() > wide.left());
        assert!((art.width() / art.height() - 1.85).abs() < 0.01);

        let centered = hero_stage_center_rect(wide);
        assert!((centered.center().x - wide.center().x).abs() < 1.0);
        assert!(centered.left() > wide.left() && centered.right() < wide.right());
        assert!((centered.width() / centered.height() - 2.20).abs() < 0.01);
    }
}