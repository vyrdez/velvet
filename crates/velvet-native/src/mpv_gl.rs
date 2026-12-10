use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, anyhow};
use eframe::egui;
use eframe::glow::{self, HasContext};
use libloading::Library;
use serde::Deserialize;

const MPV_FORMAT_STRING: c_int = 1;
const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_INT64: c_int = 4;
const MPV_FORMAT_DOUBLE: c_int = 5;

const MPV_RENDER_PARAM_INVALID: c_int = 0;
const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
const MPV_RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
const MPV_RENDER_PARAM_OPENGL_FBO: c_int = 3;
const MPV_RENDER_PARAM_FLIP_Y: c_int = 4;

const MPV_RENDER_UPDATE_FRAME: u64 = 1;

#[repr(C)]
struct MpvRenderParam {
    param_type: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct MpvOpenGlInitParams {
    get_proc_address: unsafe extern "C" fn(ctx: *mut c_void, name: *const c_char) -> *mut c_void,
    get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
struct MpvOpenGlFbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MediaTrack {
    pub id: i64,
    #[serde(rename = "type")]
    pub kind: String, // "video", "audio", "sub"
    pub title: Option<String>,
    pub lang: Option<String>,
    #[serde(default)]
    pub selected: bool,
    pub codec: Option<String>,
    #[serde(default)]
    pub default: bool,
    #[serde(default)]
    pub forced: bool,
    #[serde(default, rename = "hearing-impaired")]
    pub hearing_impaired: bool,
}

impl MediaTrack {
    pub fn display_label(&self) -> String {
        let mut parts = Vec::new();
        if let Some(t) = self.title.as_deref().filter(|s| !s.trim().is_empty()) {
            parts.push(t.to_owned());
        }
        if let Some(l) = self.lang.as_deref().filter(|s| !s.trim().is_empty()) {
            let up = l.to_uppercase();
            if !parts.iter().any(|p| p.to_uppercase().contains(&up)) {
                parts.push(up);
            }
        }
        if let Some(c) = self.codec.as_deref().filter(|s| !s.trim().is_empty()) {
            parts.push(c.to_uppercase());
        }
        if parts.is_empty() {
            format!("Track {}", self.id)
        } else {
            parts.join(" · ")
        }
    }
}

/// Clean deduplicated subtitle language option for the player menu.
#[derive(Debug, Clone)]
pub struct CleanSubOption {
    pub canonical_code: &'static str,
    pub display_name: &'static str,
    pub best_track_id: i64,
    pub best_score: i32,
    #[allow(dead_code)]
    pub is_selected: bool,
}

/// Normalizes ISO-639-1 / ISO-639-2(T/B) subtitle language codes (and falls back to title keywords)
/// into a canonical `(code, display_name)` pair.
pub fn normalize_sub_lang(lang: Option<&str>, title: Option<&str>) -> (&'static str, &'static str) {
    if let Some(raw) = lang {
        let cleaned = raw.trim().to_lowercase();
        let base = cleaned
            .split(|c: char| c == '-' || c == '_' || c.is_whitespace())
            .next()
            .unwrap_or("");
        if let Some(pair) = match base {
            "en" | "eng" => Some(("en", "English")),
            "id" | "ind" | "in" => Some(("id", "Indonesian")),
            "ja" | "jpn" => Some(("ja", "Japanese")),
            "es" | "spa" => Some(("es", "Spanish")),
            "fr" | "fra" | "fre" => Some(("fr", "French")),
            "ko" | "kor" => Some(("ko", "Korean")),
            "zh" | "zho" | "chi" | "cmn" | "yue" => Some(("zh", "Chinese")),
            "de" | "deu" | "ger" => Some(("de", "German")),
            "it" | "ita" => Some(("it", "Italian")),
            "pt" | "por" => Some(("pt", "Portuguese")),
            "ru" | "rus" => Some(("ru", "Russian")),
            "ar" | "ara" => Some(("ar", "Arabic")),
            "hi" | "hin" => Some(("hi", "Hindi")),
            "th" | "tha" => Some(("th", "Thai")),
            "vi" | "vie" => Some(("vi", "Vietnamese")),
            "ms" | "msa" | "may" => Some(("ms", "Malay")),
            "nl" | "nld" | "dut" => Some(("nl", "Dutch")),
            "pl" | "pol" => Some(("pl", "Polish")),
            "tr" | "tur" => Some(("tr", "Turkish")),
            "sv" | "swe" => Some(("sv", "Swedish")),
            "no" | "nor" | "nob" | "nno" => Some(("no", "Norwegian")),
            "da" | "dan" => Some(("da", "Danish")),
            "fi" | "fin" => Some(("fi", "Finnish")),
            "cs" | "ces" | "cze" => Some(("cs", "Czech")),
            "hu" | "hun" => Some(("hu", "Hungarian")),
            "ro" | "ron" | "rum" => Some(("ro", "Romanian")),
            "el" | "ell" | "gre" => Some(("el", "Greek")),
            "he" | "heb" | "iw" => Some(("he", "Hebrew")),
            "uk" | "ukr" => Some(("uk", "Ukrainian")),
            "tl" | "tgl" | "fil" => Some(("tl", "Filipino")),
            "fa" | "fas" | "per" => Some(("fa", "Persian")),
            _ => None,
        } {
            return pair;
        }
    }

    if let Some(t) = title {
        let low = t.to_lowercase();
        let keywords: &[(&[&str], (&'static str, &'static str))] = &[
            (&["english"], ("en", "English")),
            (&["indonesian", "bahasa indonesia", "indo"], ("id", "Indonesian")),
            (&["japanese", "nihongo"], ("ja", "Japanese")),
            (&["spanish", "español", "espanol", "castellano", "latino"], ("es", "Spanish")),
            (&["french", "français", "francais"], ("fr", "French")),
            (&["korean", "hangul"], ("ko", "Korean")),
            (&["chinese", "mandarin", "cantonese", "simplified", "traditional"], ("zh", "Chinese")),
            (&["german", "deutsch"], ("de", "German")),
            (&["italian", "italiano"], ("it", "Italian")),
            (&["portuguese", "português", "portugues", "brazilian"], ("pt", "Portuguese")),
            (&["russian"], ("ru", "Russian")),
            (&["arabic"], ("ar", "Arabic")),
            (&["hindi"], ("hi", "Hindi")),
            (&["thai"], ("th", "Thai")),
            (&["vietnamese"], ("vi", "Vietnamese")),
            (&["malay", "bahasa melayu"], ("ms", "Malay")),
            (&["dutch", "nederlands"], ("nl", "Dutch")),
            (&["polish", "polski"], ("pl", "Polish")),
            (&["turkish", "türkçe", "turkce"], ("tr", "Turkish")),
            (&["swedish", "svenska"], ("sv", "Swedish")),
            (&["norwegian", "norsk", "bokmål", "bokmal"], ("no", "Norwegian")),
            (&["danish", "dansk"], ("da", "Danish")),
            (&["finnish", "suomi"], ("fi", "Finnish")),
            (&["czech", "čeština", "cestina"], ("cs", "Czech")),
            (&["hungarian", "magyar"], ("hu", "Hungarian")),
            (&["romanian", "română", "romana"], ("ro", "Romanian")),
            (&["greek"], ("el", "Greek")),
            (&["hebrew"], ("he", "Hebrew")),
            (&["ukrainian"], ("uk", "Ukrainian")),
            (&["filipino", "tagalog"], ("tl", "Filipino")),
            (&["persian", "farsi"], ("fa", "Persian")),
        ];
        for (needles, pair) in keywords {
            if needles.iter().any(|n| low.contains(n)) {
                return *pair;
            }
        }
    }

    ("und", "Unknown")
}

/// Scores a subtitle track so the cleanest full text track wins automatically:
/// Full non-forced non-SDH UTF-8/SRT/ASS (500+) > SDH text (400+) > Bitmap PGS/VobSub (250-300)
/// > Forced/signs (50-100) > Commentary (-100). Tie-break: lowest track ID (`-t.id`).
pub fn score_sub_track(t: &MediaTrack) -> (i32, i64) {
    let title_low = t.title.as_deref().unwrap_or("").to_lowercase();
    let codec_low = t.codec.as_deref().unwrap_or("").to_lowercase();

    let is_commentary = title_low.contains("commentary") || title_low.contains("director");
    let is_forced = t.forced
        || title_low.contains("forced")
        || title_low.contains("signs")
        || title_low.contains("songs");
    let is_sdh = t.hearing_impaired
        || title_low.contains("sdh")
        || title_low.contains("hearing")
        || title_low.contains("[cc]")
        || title_low.contains("(cc)")
        || title_low.ends_with(" cc")
        || title_low == "cc"
        || title_low.contains("(hi)")
        || title_low.contains("[hi]");

    let is_bitmap = codec_low.contains("pgs")
        || codec_low.contains("vobsub")
        || codec_low.contains("dvd_subtitle")
        || codec_low.contains("dvb")
        || codec_low.contains("hdmv");
    let is_utf8_srt = codec_low.contains("subrip")
        || codec_low.contains("srt")
        || codec_low.contains("utf8")
        || codec_low.contains("utf-8");
    let is_ass = codec_low.contains("ass") || codec_low.contains("ssa") || codec_low.contains("webvtt");
    let is_text = is_utf8_srt
        || is_ass
        || codec_low.contains("mov_text")
        || codec_low.contains("text")
        || codec_low.is_empty();

    let score = if is_commentary {
        -100
    } else if is_forced {
        if is_bitmap { 50 } else { 90 }
    } else if is_bitmap {
        if is_sdh { 250 } else { 290 }
    } else if is_sdh {
        if is_utf8_srt {
            425
        } else if is_ass {
            415
        } else if is_text {
            405
        } else {
            400
        }
    } else {
        let base = if is_utf8_srt {
            530
        } else if is_ass {
            520
        } else if is_text {
            510
        } else {
            500
        };
        let default_bonus = if t.default { 5 } else { 0 };
        base + default_bonus
    };

    (score, -t.id)
}

/// Deduplicates subtitle tracks by canonical language code, picking the highest-scored track per language.
/// Sorted with `"en"` first, then alphabetical by display name, and `"und"` last.
pub fn dedup_sub_tracks(tracks: &[MediaTrack]) -> Vec<CleanSubOption> {
    type BestSubEntry = (&'static str, (i32, i64), i64, bool);
    let mut best_by_lang: HashMap<&'static str, BestSubEntry> = HashMap::new();

    for t in tracks {
        let (code, name) = normalize_sub_lang(t.lang.as_deref(), t.title.as_deref());
        let sc = score_sub_track(t);
        best_by_lang
            .entry(code)
            .and_modify(|entry| {
                if t.selected {
                    entry.3 = true;
                }
                if sc > entry.1 {
                    entry.1 = sc;
                    entry.2 = t.id;
                }
            })
            .or_insert((name, sc, t.id, t.selected));
    }

    let mut out: Vec<CleanSubOption> = best_by_lang
        .into_iter()
        .map(|(code, (name, sc, best_id, selected))| CleanSubOption {
            canonical_code: code,
            display_name: name,
            best_track_id: best_id,
            best_score: sc.0,
            is_selected: selected,
        })
        .collect();

    out.sort_by(|a, b| {
        let rank = |code: &str| match code {
            "en" => 0u8,
            "und" => 2u8,
            _ => 1u8,
        };
        rank(a.canonical_code)
            .cmp(&rank(b.canonical_code))
            .then_with(|| a.display_name.cmp(b.display_name))
    });

    out
}

#[derive(Debug, Clone, Default)]
pub struct PlaybackSnapshot {
    pub time_pos: f64,
    pub duration: f64,
    pub cache_end: f64,
    pub paused: bool,
    pub buffering: bool,
    pub volume: f64,
    pub muted: bool,
    pub idle: bool,
    pub core_idle: bool,
    pub seeking: bool,
    pub audio_tracks: Vec<MediaTrack>,
    pub sub_tracks: Vec<MediaTrack>,
}

struct GlProcLoader {
    _opengl32: Library,
    _kernel32: Library,
    wgl_get_proc_address: unsafe extern "system" fn(*const c_char) -> *mut c_void,
    get_module_handle_a: unsafe extern "system" fn(*const c_char) -> *mut c_void,
    get_proc_address: unsafe extern "system" fn(*mut c_void, *const c_char) -> *mut c_void,
    opengl32_hmodule: *mut c_void,
}

unsafe impl Send for GlProcLoader {}
unsafe impl Sync for GlProcLoader {}

impl GlProcLoader {
    fn new() -> Result<Box<Self>> {
        unsafe {
            let opengl32 = Library::new("opengl32.dll").context("load opengl32.dll")?;
            let kernel32 = Library::new("kernel32.dll").context("load kernel32.dll")?;
            let wgl_get_proc_address = *opengl32
                .get::<unsafe extern "system" fn(*const c_char) -> *mut c_void>(b"wglGetProcAddress\0")?;
            let get_module_handle_a = *kernel32
                .get::<unsafe extern "system" fn(*const c_char) -> *mut c_void>(b"GetModuleHandleA\0")?;
            let get_proc_address = *kernel32
                .get::<unsafe extern "system" fn(*mut c_void, *const c_char) -> *mut c_void>(b"GetProcAddress\0")?;
            let dll_name = CString::new("opengl32.dll")?;
            let opengl32_hmodule = get_module_handle_a(dll_name.as_ptr());
            Ok(Box::new(Self {
                _opengl32: opengl32,
                _kernel32: kernel32,
                wgl_get_proc_address,
                get_module_handle_a,
                get_proc_address,
                opengl32_hmodule,
            }))
        }
    }

    unsafe fn resolve(&self, name: *const c_char) -> *mut c_void {
        unsafe {
            let p = (self.wgl_get_proc_address)(name);
            let addr = p as isize;
            if addr != 0 && addr != 1 && addr != 2 && addr != 3 && addr != -1 {
                return p;
            }
            if !self.opengl32_hmodule.is_null() {
                return (self.get_proc_address)(self.opengl32_hmodule, name);
            }
            let _ = self.get_module_handle_a;
            std::ptr::null_mut()
        }
    }
}

unsafe extern "C" fn mpv_get_proc_address(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    if ctx.is_null() || name.is_null() {
        return std::ptr::null_mut();
    }
    unsafe {
        let loader = &*(ctx as *const GlProcLoader);
        loader.resolve(name)
    }
}

struct WakeCtx {
    egui_ctx: egui::Context,
    needs_render: Arc<AtomicBool>,
}

unsafe extern "C" fn mpv_wakeup_cb(ctx: *mut c_void) {
    if ctx.is_null() {
        return;
    }
    unsafe {
        let wake = &*(ctx as *const WakeCtx);
        wake.needs_render.store(true, Ordering::Release);
        wake.egui_ctx.request_repaint();
    }
}

struct MpvFns {
    _lib: Library,
    create: unsafe extern "C" fn() -> *mut c_void,
    initialize: unsafe extern "C" fn(*mut c_void) -> c_int,
    terminate_destroy: unsafe extern "C" fn(*mut c_void),
    set_option_string: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int,
    command: unsafe extern "C" fn(*mut c_void, *const *const c_char) -> c_int,
    set_property: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut c_void) -> c_int,
    get_property: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut c_void) -> c_int,
    get_property_string: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_char,
    free: unsafe extern "C" fn(*mut c_void),
    render_context_create:
        unsafe extern "C" fn(*mut *mut c_void, *mut c_void, *mut MpvRenderParam) -> c_int,
    render_context_set_update_callback:
        unsafe extern "C" fn(*mut c_void, unsafe extern "C" fn(*mut c_void), *mut c_void),
    render_context_update: unsafe extern "C" fn(*mut c_void) -> u64,
    render_context_render: unsafe extern "C" fn(*mut c_void, *mut MpvRenderParam) -> c_int,
    render_context_free: unsafe extern "C" fn(*mut c_void),
}

impl MpvFns {
    fn load() -> Result<(Self, PathBuf)> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent() {
                candidates.push(dir.join("libmpv-2.dll"));
                candidates.push(dir.join("mpv-2.dll"));
                for ancestor in dir.ancestors().take(5) {
                    candidates.push(ancestor.join("tools").join("mpv").join("libmpv-2.dll"));
                }
            }
        candidates.push(PathBuf::from(r"D:\AI\velvet\tools\mpv\libmpv-2.dll"));
        candidates.push(PathBuf::from("libmpv-2.dll"));

        let mut last_err = None;
        for path in candidates {
            if path.is_absolute() && !path.exists() {
                continue;
            }
            match unsafe { Library::new(&path) } {
                Ok(lib) => unsafe {
                    let fns = Self {
                        create: *lib.get(b"mpv_create\0")?,
                        initialize: *lib.get(b"mpv_initialize\0")?,
                        terminate_destroy: *lib.get(b"mpv_terminate_destroy\0")?,
                        set_option_string: *lib.get(b"mpv_set_option_string\0")?,
                        command: *lib.get(b"mpv_command\0")?,
                        set_property: *lib.get(b"mpv_set_property\0")?,
                        get_property: *lib.get(b"mpv_get_property\0")?,
                        get_property_string: *lib.get(b"mpv_get_property_string\0")?,
                        free: *lib.get(b"mpv_free\0")?,
                        render_context_create: *lib.get(b"mpv_render_context_create\0")?,
                        render_context_set_update_callback: *lib
                            .get(b"mpv_render_context_set_update_callback\0")?,
                        render_context_update: *lib.get(b"mpv_render_context_update\0")?,
                        render_context_render: *lib.get(b"mpv_render_context_render\0")?,
                        render_context_free: *lib.get(b"mpv_render_context_free\0")?,
                        _lib: lib,
                    };
                    return Ok((fns, path));
                },
                Err(e) => last_err = Some(e),
            }
        }
        Err(anyhow!(
            "Could not load libmpv-2.dll (expected in D:\\AI\\velvet\\tools\\mpv\\libmpv-2.dll): {:?}",
            last_err
        ))
    }
}

/// Embedded native OpenGL `libmpv` player that renders directly into an `egui::TextureId`.
pub struct EmbeddedMpvPlayer {
    fns: MpvFns,
    mpv: *mut c_void,
    render_ctx: *mut c_void,
    _proc_loader: Box<GlProcLoader>,
    _wake_ctx: Box<WakeCtx>,
    needs_render: Arc<AtomicBool>,
    fbo: glow::Framebuffer,
    gl_tex: glow::Texture,
    pub texture_id: egui::TextureId,
    pub fbo_size: (i32, i32),
    pub detected_letterbox: (f32, f32),
    letterbox_samples: u8,
    last_letterbox_scan: std::time::Instant,
    #[allow(dead_code)]
    pub dll_path: PathBuf,
    gl: Arc<glow::Context>,
}

impl EmbeddedMpvPlayer {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Result<Self> {
        let gl = cc
            .gl
            .clone()
            .ok_or_else(|| anyhow!("OpenGL (glow) context unavailable"))?;
        let (fns, dll_path) = MpvFns::load()?;
        let proc_loader = GlProcLoader::new()?;

        unsafe {
            let mpv = (fns.create)();
            if mpv.is_null() {
                return Err(anyhow!("mpv_create failed"));
            }

            let opts = [
                ("vo", "libmpv"),
                ("force-window", "no"),
                ("terminal", "no"),
                ("hwdec", "auto-safe"),
                ("keep-open", "yes"),
                ("cache", "yes"),
                ("demuxer-max-bytes", "150MiB"),
                ("demuxer-max-back-bytes", "50MiB"),
                ("network-timeout", "10"),
                ("cache-pause-initial", "yes"),
                ("cache-pause-wait", "0.5"),
                ("demuxer-readahead-secs", "20"),
                ("demuxer-lavf-probesize", "1572864"),
                ("demuxer-lavf-analyzeduration", "1.2"),
                ("stream-lavf-o", "rw_timeout=10000000"),
                ("hr-seek", "no"),
                ("ytdl", "no"),
                ("osc", "no"),
                ("osd-level", "0"),
                ("audio-display", "no"),
                ("sid", "no"),
                ("sub-auto", "no"),
                ("volume", "100"),
                ("volume-max", "200"),
                ("video-output-levels", "full"),
                ("target-prim", "bt.709"),
                ("target-trc", "srgb"),
                ("tone-mapping", "bt.2446a"),
                ("hdr-compute-peak", "yes"),
            ];
            for (k, v) in opts {
                let ck = CString::new(k)?;
                let cv = CString::new(v)?;
                (fns.set_option_string)(mpv, ck.as_ptr(), cv.as_ptr());
            }

            let rc = (fns.initialize)(mpv);
            if rc < 0 {
                (fns.terminate_destroy)(mpv);
                return Err(anyhow!("mpv_initialize failed with code {rc}"));
            }

            let mut api_type = CString::new("opengl")?;
            let mut gl_init = MpvOpenGlInitParams {
                get_proc_address: mpv_get_proc_address,
                get_proc_address_ctx: (&*proc_loader as *const GlProcLoader) as *mut c_void,
            };
            let mut params = [
                MpvRenderParam {
                    param_type: MPV_RENDER_PARAM_API_TYPE,
                    data: api_type.as_ptr() as *mut c_void,
                },
                MpvRenderParam {
                    param_type: MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                    data: (&mut gl_init as *mut MpvOpenGlInitParams) as *mut c_void,
                },
                MpvRenderParam {
                    param_type: MPV_RENDER_PARAM_INVALID,
                    data: std::ptr::null_mut(),
                },
            ];

            let mut render_ctx: *mut c_void = std::ptr::null_mut();
            let rrc = (fns.render_context_create)(&mut render_ctx, mpv, params.as_mut_ptr());
            let _ = &mut api_type;
            if rrc < 0 || render_ctx.is_null() {
                (fns.terminate_destroy)(mpv);
                return Err(anyhow!("mpv_render_context_create failed with code {rrc}"));
            }

            let needs_render = Arc::new(AtomicBool::new(false));
            let wake_ctx = Box::new(WakeCtx {
                egui_ctx: cc.egui_ctx.clone(),
                needs_render: needs_render.clone(),
            });
            (fns.render_context_set_update_callback)(
                render_ctx,
                mpv_wakeup_cb,
                (&*wake_ctx as *const WakeCtx) as *mut c_void,
            );

            // Create initial FBO + SRGB8_ALPHA8 texture so egui_glow's SRGB_TEXTURES shader
            // samples sRGB frames accurately without double-gamma washout.
            let init_w = 1280;
            let init_h = 720;
            let fbo = gl
                .create_framebuffer()
                .map_err(|e| anyhow!("create_framebuffer: {e}"))?;
            let gl_tex = gl
                .create_texture()
                .map_err(|e| anyhow!("create_texture: {e}"))?;

            gl.bind_texture(glow::TEXTURE_2D, Some(gl_tex));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::SRGB8_ALPHA8 as i32,
                init_w,
                init_h,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(gl_tex),
                0,
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.bind_texture(glow::TEXTURE_2D, None);

            Ok(Self {
                fns,
                mpv,
                render_ctx,
                _proc_loader: proc_loader,
                _wake_ctx: wake_ctx,
                needs_render,
                fbo,
                gl_tex,
                texture_id: egui::TextureId::User(0),
                fbo_size: (init_w, init_h),
                detected_letterbox: (0.0, 0.0),
                letterbox_samples: 0,
                last_letterbox_scan: std::time::Instant::now(),
                dll_path,
                gl,
            })
        }
    }

    pub fn ensure_registered(&mut self, frame: &mut eframe::Frame) {
        if self.texture_id == egui::TextureId::User(0) {
            self.texture_id = frame.register_native_glow_texture(self.gl_tex);
        }
    }

    pub fn render_if_needed(&mut self, target_w: i32, target_h: i32) {
        let target_w = target_w.clamp(320, 3840);
        let target_h = target_h.clamp(180, 2160);
        let resized = target_w != self.fbo_size.0 || target_h != self.fbo_size.1;

        if resized {
            unsafe {
                self.gl.bind_texture(glow::TEXTURE_2D, Some(self.gl_tex));
                self.gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::SRGB8_ALPHA8 as i32,
                    target_w,
                    target_h,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(None),
                );
                self.gl.bind_texture(glow::TEXTURE_2D, None);
            }
            self.fbo_size = (target_w, target_h);
        }

        let flagged = self.needs_render.swap(false, Ordering::AcqRel);
        let flags = unsafe { (self.fns.render_context_update)(self.render_ctx) };
        if !flagged && !resized && (flags & MPV_RENDER_UPDATE_FRAME) == 0 {
            return;
        }

        unsafe {
            let mut fbo_param = MpvOpenGlFbo {
                fbo: self.fbo.0.get() as c_int,
                w: self.fbo_size.0,
                h: self.fbo_size.1,
                internal_format: 0,
            };
            let mut flip_y: c_int = 0;
            let mut params = [
                MpvRenderParam {
                    param_type: MPV_RENDER_PARAM_OPENGL_FBO,
                    data: (&mut fbo_param as *mut MpvOpenGlFbo) as *mut c_void,
                },
                MpvRenderParam {
                    param_type: MPV_RENDER_PARAM_FLIP_Y,
                    data: (&mut flip_y as *mut c_int) as *mut c_void,
                },
                MpvRenderParam {
                    param_type: MPV_RENDER_PARAM_INVALID,
                    data: std::ptr::null_mut(),
                },
            ];

            self.gl.disable(glow::FRAMEBUFFER_SRGB);
            (self.fns.render_context_render)(self.render_ctx, params.as_mut_ptr());
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
    }

    /// Scans 3 thin vertical 1px columns of the rendered FBO to detect baked-in or mpv-added
    /// top/bottom letterbox bars (e.g. 2.39:1 trailers inside 16:9 YouTube streams).
    pub fn scan_trailer_letterbox(&mut self) {
        if self.letterbox_samples >= 12
            || self.last_letterbox_scan.elapsed() < std::time::Duration::from_millis(350)
        {
            return;
        }
        let (w, h) = self.fbo_size;
        if w < 160 || h < 120 {
            return;
        }
        self.last_letterbox_scan = std::time::Instant::now();

        let xs = [w / 4, w / 2, (w * 3) / 4];
        let mut col_buf = vec![0u8; (h as usize) * 4];
        let mut row_max = vec![0u8; h as usize];

        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
            for &x in &xs {
                self.gl.read_pixels(
                    x,
                    0,
                    1,
                    h,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelPackData::Slice(Some(&mut col_buf)),
                );
                for (y, max_lum) in row_max.iter_mut().enumerate().take(h as usize) {
                    let base = y * 4;
                    let lum = col_buf[base].max(col_buf[base + 1]).max(col_buf[base + 2]);
                    if lum > *max_lum {
                        *max_lum = lum;
                    }
                }
            }
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }

        let thresh: u8 = 24;
        let max_bar = (h as usize) / 4; // cap at 25% per edge
        let top_px = row_max.iter().take(max_bar).position(|&v| v > thresh).unwrap_or(max_bar);
        let bot_px = row_max
            .iter()
            .rev()
            .take(max_bar)
            .position(|&v| v > thresh)
            .unwrap_or(max_bar);

        // Ignore pure-black fade-in frames where the center itself is still dark
        let center_bright = row_max[(h as usize) / 3..(h as usize) * 2 / 3]
            .iter()
            .any(|&v| v > 36);
        if !center_bright {
            return;
        }

        let top_f = (top_px as f32 / h as f32).clamp(0.0, 0.22);
        let bot_f = (bot_px as f32 / h as f32).clamp(0.0, 0.22);

        if self.letterbox_samples == 0 {
            self.detected_letterbox = (top_f, bot_f);
        } else {
            // Keep the minimum bar seen across bright frames so dark night scenes never over-crop
            self.detected_letterbox.0 = self.detected_letterbox.0.min(top_f);
            self.detected_letterbox.1 = self.detected_letterbox.1.min(bot_f);
        }
        self.letterbox_samples = self.letterbox_samples.saturating_add(1);
    }

    pub fn reset_letterbox_scan(&mut self) {
        self.detected_letterbox = (0.0, 0.0);
        self.letterbox_samples = 0;
        self.last_letterbox_scan = std::time::Instant::now()
            .checked_sub(std::time::Duration::from_secs(1))
            .unwrap_or_else(std::time::Instant::now);
    }

    #[allow(dead_code)]
    pub fn load_url(&self, url: &str) {
        self.load_url_at(url, None);
    }

    pub fn load_url_at(&self, url: &str, start_secs: Option<f64>) {
        tracing::info!(url = %url, start_secs = ?start_secs, "mpv load_url_at");
        if let Some(secs) = start_secs.filter(|s| s.is_finite() && *s > 0.5) {
            self.set_string("start", &format!("+{secs:.2}"));
        } else {
            self.set_string("start", "none");
        }
        // Reset any trailer-only options (external audio, loop, panscan, mute) and subtitles
        self.set_string("audio-files", "");
        self.set_string("loop-file", "no");
        self.set_double("panscan", 0.0);
        self.set_flag("mute", false);
        self.set_sub_track(None);
        self.set_sub_delay(0.0);
        self.command(&["loadfile", url, "replace"]);
        self.set_flag("pause", false);
    }

    /// Loads a YouTube/external trailer stream into the hero FBO with optional separate audio URL,
    /// full-bleed cover crop (`panscan=1.0`), and seamless looping.
    pub fn load_trailer(&self, video_url: &str, audio_url: Option<&str>, muted: bool) {
        tracing::info!(has_audio = audio_url.is_some(), muted = muted, "mpv load_trailer");
        self.set_string("start", "none");
        self.set_sub_track(None);
        self.set_sub_delay(0.0);
        self.set_string("loop-file", "inf");
        self.set_double("panscan", 0.0);
        self.set_flag("mute", muted);
        self.set_string("audio-files", audio_url.unwrap_or(""));
        self.command(&["loadfile", video_url, "replace"]);
        self.set_flag("pause", false);
    }

    pub fn set_mute(&self, muted: bool) {
        self.set_flag("mute", muted);
    }

    pub fn is_video_ready(&self) -> bool {
        let idle = self.get_flag("idle-active").unwrap_or(true);
        let time_pos = self.get_double("time-pos").unwrap_or(0.0);
        !idle && time_pos > 0.05
    }

    pub fn set_hwdec(&self, enabled: bool) {
        self.set_string("hwdec", if enabled { "auto-safe" } else { "no" });
    }

    pub fn stop(&self) {
        self.command(&["stop"]);
    }

    pub fn toggle_pause(&self) {
        self.command(&["cycle", "pause"]);
    }

    #[allow(dead_code)]
    pub fn set_pause(&self, paused: bool) {
        self.set_flag("pause", paused);
    }

    pub fn seek_relative(&self, secs: f64) {
        let s = format!("{secs:.1}");
        self.command(&["seek", &s, "relative"]);
    }

    pub fn seek_absolute(&self, secs: f64) {
        let s = format!("{:.2}", secs.max(0.0));
        self.command(&["seek", &s, "absolute"]);
    }

    pub fn set_volume(&self, vol: f64) {
        let mut v: c_double = vol.clamp(0.0, 200.0);
        self.set_prop("volume", MPV_FORMAT_DOUBLE, (&mut v as *mut c_double) as *mut c_void);
    }

    pub fn toggle_mute(&self) {
        self.command(&["cycle", "mute"]);
    }

    pub fn set_audio_track(&self, id: i64) {
        let mut v = id;
        self.set_prop("aid", MPV_FORMAT_INT64, (&mut v as *mut i64) as *mut c_void);
    }

    pub fn set_sub_track(&self, id: Option<i64>) {
        match id {
            Some(tid) => {
                let mut v = tid;
                self.set_prop("sid", MPV_FORMAT_INT64, (&mut v as *mut i64) as *mut c_void);
            }
            None => {
                let Ok(val) = CString::new("no") else { return; };
                let mut ptr = val.as_ptr();
                self.set_prop("sid", MPV_FORMAT_STRING, (&mut ptr as *mut *const c_char) as *mut c_void);
            }
        }
    }

    pub fn add_external_sub(&self, path: &str) {
        tracing::info!(path = %path, "mpv sub-add external subtitle");
        self.command(&["sub-add", path, "select"]);
    }

    pub fn set_sub_delay(&self, secs: f64) {
        let mut v: c_double = secs.clamp(-60.0, 60.0);
        self.set_prop("sub-delay", MPV_FORMAT_DOUBLE, (&mut v as *mut c_double) as *mut c_void);
    }

    pub fn snapshot(&self, include_tracks: bool) -> PlaybackSnapshot {
        let time_pos = self.get_double("time-pos").unwrap_or(0.0);
        let duration = self.get_double("duration").unwrap_or(0.0);
        let cache_end = self.get_double("demuxer-cache-time").unwrap_or(time_pos);
        let paused = self.get_flag("pause").unwrap_or(false);
        let paused_for_cache = self.get_flag("paused-for-cache").unwrap_or(false);
        let core_idle = self.get_flag("core-idle").unwrap_or(false);
        let seeking = self.get_flag("seeking").unwrap_or(false);
        let buffering = paused_for_cache || (!paused && (core_idle || seeking));
        let volume = self.get_double("volume").unwrap_or(100.0);
        let muted = self.get_flag("mute").unwrap_or(false);
        let idle = self.get_flag("idle-active").unwrap_or(true);

        let mut audio_tracks = Vec::new();
        let mut sub_tracks = Vec::new();
        if include_tracks
            && let Some(json) = self.get_string("track-list")
                && let Ok(tracks) = serde_json::from_str::<Vec<MediaTrack>>(&json) {
                    for t in tracks {
                        match t.kind.as_str() {
                            "audio" => audio_tracks.push(t),
                            "sub" => sub_tracks.push(t),
                            _ => {}
                        }
                    }
                }

        PlaybackSnapshot {
            time_pos,
            duration,
            cache_end,
            paused,
            buffering,
            volume,
            muted,
            idle,
            core_idle,
            seeking,
            audio_tracks,
            sub_tracks,
        }
    }

    fn command(&self, args: &[&str]) {
        let cstrings: Vec<CString> = args
            .iter()
            .filter_map(|s| CString::new(*s).ok())
            .collect();
        let mut ptrs: Vec<*const c_char> = cstrings.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        unsafe {
            (self.fns.command)(self.mpv, ptrs.as_ptr());
        }
    }

    fn set_flag(&self, name: &str, value: bool) {
        let mut v: c_int = if value { 1 } else { 0 };
        self.set_prop(name, MPV_FORMAT_FLAG, (&mut v as *mut c_int) as *mut c_void);
    }

    fn set_double(&self, name: &str, value: f64) {
        let mut v: c_double = value;
        self.set_prop(name, MPV_FORMAT_DOUBLE, (&mut v as *mut c_double) as *mut c_void);
    }

    fn set_string(&self, name: &str, value: &str) {
        let Ok(cval) = CString::new(value) else { return; };
        let mut ptr = cval.as_ptr();
        self.set_prop(
            name,
            MPV_FORMAT_STRING,
            (&mut ptr as *mut *const c_char) as *mut c_void,
        );
    }

    fn set_prop(&self, name: &str, format: c_int, data: *mut c_void) {
        let Ok(cname) = CString::new(name) else { return; };
        unsafe {
            (self.fns.set_property)(self.mpv, cname.as_ptr(), format, data);
        }
    }

    fn get_double(&self, name: &str) -> Option<f64> {
        let cname = CString::new(name).ok()?;
        let mut out: c_double = 0.0;
        let rc = unsafe {
            (self.fns.get_property)(
                self.mpv,
                cname.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&mut out as *mut c_double) as *mut c_void,
            )
        };
        if rc >= 0 { Some(out) } else { None }
    }

    fn get_flag(&self, name: &str) -> Option<bool> {
        let cname = CString::new(name).ok()?;
        let mut out: c_int = 0;
        let rc = unsafe {
            (self.fns.get_property)(
                self.mpv,
                cname.as_ptr(),
                MPV_FORMAT_FLAG,
                (&mut out as *mut c_int) as *mut c_void,
            )
        };
        if rc >= 0 { Some(out != 0) } else { None }
    }

    fn get_string(&self, name: &str) -> Option<String> {
        let cname = CString::new(name).ok()?;
        unsafe {
            let ptr = (self.fns.get_property_string)(self.mpv, cname.as_ptr());
            if ptr.is_null() {
                return None;
            }
            let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
            (self.fns.free)(ptr as *mut c_void);
            Some(s)
        }
    }
}

impl Drop for EmbeddedMpvPlayer {
    fn drop(&mut self) {
        unsafe {
            if !self.render_ctx.is_null() {
                (self.fns.render_context_free)(self.render_ctx);
                self.render_ctx = std::ptr::null_mut();
            }
            if !self.mpv.is_null() {
                (self.fns.terminate_destroy)(self.mpv);
                self.mpv = std::ptr::null_mut();
            }
            self.gl.delete_framebuffer(self.fbo);
            self.gl.delete_texture(self.gl_tex);
        }
    }
}