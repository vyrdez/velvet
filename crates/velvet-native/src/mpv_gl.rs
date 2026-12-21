use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(windows)]
use anyhow::Context;
use anyhow::{Result, anyhow};
use eframe::egui;
use eframe::glow::{self, HasContext};
use libloading::Library;
use serde::Deserialize;
#[cfg(test)]
use velvet_core::models::resolve_auto_shader_preset;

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

const MPV_EVENT_NONE: c_int = 0;
const MPV_EVENT_START_FILE: c_int = 6;
const MPV_EVENT_END_FILE: c_int = 7;
const MPV_END_FILE_REASON_ERROR: c_int = 4;

#[repr(C)]
struct MpvEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct MpvEventEndFile {
    reason: c_int,
    error: c_int,
}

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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaTrack {
    pub id: i64,
    pub kind: String, // "video", "audio", "sub"
    pub title: Option<String>,
    pub lang: Option<String>,
    pub selected: bool,
    pub codec: Option<String>,
    pub default: bool,
    pub forced: bool,
    pub hearing_impaired: bool,
    pub channels: Option<String>,
}

#[derive(Deserialize)]
struct MediaTrackRaw {
    id: i64,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    lang: Option<String>,
    #[serde(default)]
    selected: bool,
    #[serde(default)]
    codec: Option<String>,
    #[serde(default)]
    default: bool,
    #[serde(default)]
    forced: bool,
    #[serde(default, rename = "hearing-impaired")]
    hearing_impaired: bool,
    #[serde(default)]
    channels: Option<serde_json::Value>,
    #[serde(default, rename = "audio-channels")]
    audio_channels: Option<serde_json::Value>,
    #[serde(default, rename = "demux-channels")]
    demux_channels: Option<serde_json::Value>,
    #[serde(default, rename = "demux-channel-count")]
    demux_channel_count: Option<serde_json::Value>,
}

fn json_val_to_channel_string(v: Option<&serde_json::Value>) -> Option<String> {
    match v? {
        serde_json::Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() { None } else { Some(trimmed.to_owned()) }
        }
        serde_json::Value::Number(n) => {
            if let Some(u) = n.as_u64() {
                if u > 0 { Some(u.to_string()) } else { None }
            } else {
                n.as_f64().filter(|f| *f > 0.0).map(|f| f.to_string())
            }
        }
        _ => None,
    }
}

impl<'de> Deserialize<'de> for MediaTrack {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = MediaTrackRaw::deserialize(deserializer)?;
        let channels = json_val_to_channel_string(raw.audio_channels.as_ref())
            .or_else(|| json_val_to_channel_string(raw.demux_channels.as_ref()))
            .or_else(|| json_val_to_channel_string(raw.channels.as_ref()))
            .or_else(|| json_val_to_channel_string(raw.demux_channel_count.as_ref()));
        Ok(Self {
            id: raw.id,
            kind: raw.kind,
            title: raw.title,
            lang: raw.lang,
            selected: raw.selected,
            codec: raw.codec,
            default: raw.default,
            forced: raw.forced,
            hearing_impaired: raw.hearing_impaired,
            channels,
        })
    }
}

fn normalize_codec_label(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "eac3" | "e-ac-3" | "ec-3" | "ddp" => "DDP".to_owned(),
        "ac3" | "ac-3" => "AC3".to_owned(),
        "dts-hd" | "dtshd" | "dts_hd" => "DTS-HD".to_owned(),
        "truehd" | "mlp" => "TrueHD".to_owned(),
        "opus" => "Opus".to_owned(),
        "vorbis" => "Vorbis".to_owned(),
        "subrip" | "srt" => "SRT".to_owned(),
        "hdmv_pgs_subtitle" | "pgs" => "PGS".to_owned(),
        "dvd_subtitle" | "vobsub" => "VobSub".to_owned(),
        "webvtt" => "VTT".to_owned(),
        _ => trimmed.to_uppercase(),
    }
}

fn normalize_channels_label(raw: &str) -> String {
    let base = raw.split('(').next().unwrap_or(raw).trim();
    match base.to_ascii_lowercase().as_str() {
        "1" | "1ch" | "1.0" | "mono" => "1.0".to_owned(),
        "2" | "2ch" | "2.0" | "stereo" => "2.0".to_owned(),
        "4" | "4ch" | "4.0" | "quad" => "4.0".to_owned(),
        "6" | "6ch" | "5.1" => "5.1".to_owned(),
        "8" | "8ch" | "7.1" => "7.1".to_owned(),
        _ => base.to_owned(),
    }
}

fn title_adds_new_info(
    title: &str,
    track: &MediaTrack,
    lang_label: Option<&str>,
    codec_label: Option<&str>,
    ch_label: Option<&str>,
) -> bool {
    let id_str = track.id.to_string();
    let known: Vec<String> = [
        track.lang.as_deref(),
        lang_label,
        track.codec.as_deref(),
        codec_label,
        track.channels.as_deref(),
        ch_label,
        Some(id_str.as_str()),
    ]
    .into_iter()
    .flatten()
    .map(|s| s.trim().to_ascii_lowercase())
    .filter(|s| !s.is_empty())
    .collect();

    for word in title.split(|c: char| !c.is_alphanumeric() && c != '.' && c != '\'') {
        let w = word.trim().to_ascii_lowercase();
        if w.is_empty() {
            continue;
        }
        let is_generic = matches!(
            w.as_str(),
            "audio" | "track" | "stereo" | "mono" | "surround" | "dolby" | "digital" | "plus" | "ch"
        );
        if is_generic {
            continue;
        }
        if known.iter().any(|k| k == &w) {
            continue;
        }
        return true;
    }
    false
}

impl MediaTrack {
    pub fn display_label(&self) -> String {
        let lang_label = self
            .lang
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|l| {
                let (code, name) = normalize_sub_lang(Some(l), None);
                if code != "und" {
                    name.to_owned()
                } else {
                    l.to_uppercase()
                }
            })
            .or_else(|| {
                self.title.as_deref().and_then(|t| {
                    let (code, name) = normalize_sub_lang(None, Some(t));
                    (code != "und").then(|| name.to_owned())
                })
            });

        let codec_label = self
            .codec
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(normalize_codec_label);

        let ch_label = self
            .channels
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(normalize_channels_label);

        let extra_title = self
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .filter(|t| {
                title_adds_new_info(
                    t,
                    self,
                    lang_label.as_deref(),
                    codec_label.as_deref(),
                    ch_label.as_deref(),
                )
            })
            .map(str::to_owned);

        let mut parts: Vec<String> = Vec::new();
        let mut push_unique = |val: String| {
            let low = val.to_ascii_lowercase();
            if !parts.iter().any(|p| p.to_ascii_lowercase() == low) {
                parts.push(val);
            }
        };

        if let Some(l) = lang_label {
            push_unique(l);
            if let Some(c) = codec_label {
                push_unique(c);
            }
            if let Some(ch) = ch_label {
                push_unique(ch);
            }
            if let Some(t) = extra_title {
                push_unique(t);
            }
        } else {
            if let Some(t) = extra_title {
                push_unique(t);
            }
            if let Some(c) = codec_label {
                push_unique(c);
            }
            if let Some(ch) = ch_label {
                push_unique(ch);
            }
        }

        if parts.is_empty() {
            format!("Track {}", self.id)
        } else {
            parts.join(" · ")
        }
    }
}

/// Variant category for embedded audio tracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AudioTrackVariant {
    Main,
    AudioDescription,
    Commentary,
}

/// Clean deduplicated audio language option for the player menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanAudioOption {
    pub canonical_code: &'static str,
    pub language_name: &'static str,
    pub display_label: String,
    pub spec_hint: String,
    pub pref_value: String,
    pub best_track_id: i64,
    pub is_original: bool,
    pub variant: AudioTrackVariant,
    pub is_selected: bool,
}

fn audio_track_variant(t: &MediaTrack) -> AudioTrackVariant {
    let title_low = t.title.as_deref().unwrap_or("").to_ascii_lowercase();
    if title_low.contains("audio description")
        || title_low.contains("visual description")
        || title_low.contains("descriptive")
        || title_low.contains("[ad]")
        || title_low.contains("(ad)")
        || title_low.ends_with(" ad")
    {
        AudioTrackVariant::AudioDescription
    } else if title_low.contains("commentary") || title_low.contains("director") {
        AudioTrackVariant::Commentary
    } else {
        AudioTrackVariant::Main
    }
}

fn format_audio_spec_hint(t: &MediaTrack) -> String {
    let title_low = t.title.as_deref().unwrap_or("").to_ascii_lowercase();
    let codec = t
        .codec
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_codec_label);
    let ch = t
        .channels
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_channels_label);

    if title_low.contains("atmos") || codec.as_deref().is_some_and(|c| c.eq_ignore_ascii_case("atmos")) {
        return "Atmos".to_owned();
    }
    match (codec.as_deref(), ch.as_deref()) {
        (Some(c), Some(ch_s)) if matches!(c, "TrueHD" | "DTS-HD") => format!("{c} {ch_s}"),
        (_, Some(ch_s)) => ch_s.to_owned(),
        (Some(c), None) => c.to_owned(),
        (None, None) => String::new(),
    }
}

fn score_audio_track(t: &MediaTrack) -> (i32, i64) {
    let title_low = t.title.as_deref().unwrap_or("").to_ascii_lowercase();
    let codec_low = t.codec.as_deref().unwrap_or("").to_ascii_lowercase();
    let ch_norm = t
        .channels
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_channels_label)
        .unwrap_or_default();

    let codec_pts = if title_low.contains("atmos") || codec_low.contains("atmos") {
        500
    } else if codec_low.contains("truehd") || codec_low.contains("mlp") || codec_low.contains("dts-hd") || title_low.contains("truehd") {
        450
    } else if codec_low.contains("dts") {
        380
    } else if codec_low.contains("eac3") || codec_low.contains("e-ac-3") || codec_low.contains("ec-3") || codec_low.contains("ddp") {
        340
    } else if codec_low.contains("ac3") || codec_low.contains("ac-3") || codec_low.contains("flac") || codec_low.contains("opus") {
        290
    } else {
        220
    };

    let ch_pts = match ch_norm.as_str() {
        "7.1" => 60,
        "5.1" => 45,
        "4.0" => 20,
        "2.0" => 10,
        _ => 0,
    };
    let default_pts = if t.default { 15 } else { 0 };
    let non_forced_pts = if t.forced { 0 } else { 10 };

    (codec_pts + ch_pts + default_pts + non_forced_pts, -t.id)
}

/// Deduplicates embedded audio tracks into clean language rows (`Korean [Original]`, `English`),
/// keeping the best encode per `(language, variant)` and exposing a subtle right-side `spec_hint`.
pub fn dedup_audio_tracks(
    tracks: &[MediaTrack],
    original_lang: Option<&str>,
) -> Vec<CleanAudioOption> {
    let orig_code = original_lang.and_then(|raw| {
        let (code, _) = normalize_sub_lang(Some(raw), None);
        (code != "und").then_some(code)
    });

    type GroupKey = (&'static str, AudioTrackVariant, i64);
    type BestAudioEntry<'a> = (&'static str, &'a MediaTrack, (i32, i64), bool);
    let mut best: HashMap<GroupKey, BestAudioEntry<'_>> = HashMap::new();

    for t in tracks {
        let (code, name) = normalize_sub_lang(t.lang.as_deref(), t.title.as_deref());
        let variant = audio_track_variant(t);
        // Never collapse unrelated untagged ("und") audio streams onto one row
        let und_bucket = if code == "und" { t.id } else { 0 };
        let key = (code, variant, und_bucket);
        let sc = score_audio_track(t);
        best.entry(key)
            .and_modify(|entry| {
                if t.selected {
                    entry.3 = true;
                }
                if sc > entry.2 {
                    entry.1 = t;
                    entry.2 = sc;
                }
            })
            .or_insert((name, t, sc, t.selected));
    }

    let mut out: Vec<CleanAudioOption> = best
        .into_iter()
        .map(|((code, variant, _), (name, track, _, selected))| {
            let is_original = variant == AudioTrackVariant::Main && orig_code == Some(code);
            let display_label = if code == "und" {
                match variant {
                    AudioTrackVariant::AudioDescription => "Audio Description".to_owned(),
                    AudioTrackVariant::Commentary => "Commentary".to_owned(),
                    AudioTrackVariant::Main => format!("Track {}", track.id),
                }
            } else {
                match variant {
                    AudioTrackVariant::Main if is_original => format!("{name} [Original]"),
                    AudioTrackVariant::Main => name.to_owned(),
                    AudioTrackVariant::AudioDescription => format!("{name} · Audio Description"),
                    AudioTrackVariant::Commentary => format!("{name} · Commentary"),
                }
            };
            let pref_value = if code != "und" {
                name.to_owned()
            } else {
                display_label.clone()
            };
            CleanAudioOption {
                canonical_code: code,
                language_name: if code == "und" { "Unknown" } else { name },
                display_label,
                spec_hint: format_audio_spec_hint(track),
                pref_value,
                best_track_id: track.id,
                is_original,
                variant,
                is_selected: selected,
            }
        })
        .collect();

    out.sort_by(|a, b| {
        a.variant
            .cmp(&b.variant)
            .then_with(|| b.is_original.cmp(&a.is_original))
            .then_with(|| {
                let rank = |c: &str| match c {
                    "en" => 0u8,
                    "und" => 2u8,
                    _ => 1u8,
                };
                rank(a.canonical_code).cmp(&rank(b.canonical_code))
            })
            .then_with(|| a.language_name.cmp(b.language_name))
            .then_with(|| a.best_track_id.cmp(&b.best_track_id))
    });

    out
}

/// Picks the embedded audio track ID to activate on playback start:
/// honors explicit `pref_lang` first, otherwise selects the best non-commentary
/// track matching the title's `original_language` so MULTI rips with a foreign dub
/// as stream #1 start in the original language.
pub fn pick_initial_audio_track(
    tracks: &[MediaTrack],
    pref_lang: Option<&str>,
    original_lang: Option<&str>,
) -> Option<i64> {
    if tracks.is_empty() {
        return None;
    }
    let clean = dedup_audio_tracks(tracks, original_lang);
    if let Some(pref) = pref_lang
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("Original"))
    {
        let (pref_code, _) = normalize_sub_lang(Some(pref), Some(pref));
        if pref_code != "und"
            && let Some(found) = clean
                .iter()
                .find(|o| o.variant == AudioTrackVariant::Main && o.canonical_code == pref_code)
        {
            return (!found.is_selected).then_some(found.best_track_id);
        }
        let low_pref = pref.to_ascii_lowercase();
        if let Some(found) = tracks.iter().find(|t| {
            t.lang
                .as_deref()
                .is_some_and(|l| l.trim().eq_ignore_ascii_case(&low_pref))
                || t.title
                    .as_deref()
                    .is_some_and(|s| s.to_ascii_lowercase().contains(&low_pref))
        }) {
            return (!found.selected).then_some(found.id);
        }
    } else if let Some(orig) = clean
        .iter()
        .find(|o| o.variant == AudioTrackVariant::Main && o.is_original)
    {
        return (!orig.is_selected).then_some(orig.best_track_id);
    }
    None
}

/// Clean deduplicated subtitle language option for the player menu.
#[derive(Debug, Clone)]
pub struct CleanSubOption {
    pub canonical_code: &'static str,
    pub display_name: &'static str,
    pub best_track_id: i64,
    pub best_score: i32,
    pub is_bitmap: bool,
    #[allow(dead_code)]
    pub is_selected: bool,
}

/// Returns `true` when the embedded subtitle track uses a bitmap codec (PGS / VOBSUB / DVD / DVB / HDMV).
pub fn is_bitmap_sub_track(t: &MediaTrack) -> bool {
    let codec_low = t.codec.as_deref().unwrap_or("").to_ascii_lowercase();
    codec_low.contains("pgs")
        || codec_low.contains("vobsub")
        || codec_low.contains("dvd_subtitle")
        || codec_low.contains("dvb")
        || codec_low.contains("hdmv")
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
    type BestSubEntry = (&'static str, (i32, i64), i64, bool, bool);
    let mut best_by_lang: HashMap<&'static str, BestSubEntry> = HashMap::new();

    for t in tracks {
        let (code, name) = normalize_sub_lang(t.lang.as_deref(), t.title.as_deref());
        let sc = score_sub_track(t);
        let bitmap = is_bitmap_sub_track(t);
        best_by_lang
            .entry(code)
            .and_modify(|entry| {
                if t.selected {
                    entry.4 = true;
                }
                if sc > entry.1 {
                    entry.1 = sc;
                    entry.2 = t.id;
                    entry.3 = bitmap;
                }
            })
            .or_insert((name, sc, t.id, bitmap, t.selected));
    }

    let mut out: Vec<CleanSubOption> = best_by_lang
        .into_iter()
        .map(|(code, (name, sc, best_id, is_bitmap, selected))| CleanSubOption {
            canonical_code: code,
            display_name: name,
            best_track_id: best_id,
            best_score: sc.0,
            is_bitmap,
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

#[derive(Debug, Clone, PartialEq)]
pub struct ChapterInfo {
    pub title: String,
    pub time_secs: f64,
}

#[derive(Deserialize)]
struct RawChapter {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    time: f64,
}

pub fn parse_chapter_list(json: &str) -> Vec<ChapterInfo> {
    let Ok(raw) = serde_json::from_str::<Vec<RawChapter>>(json) else {
        return Vec::new();
    };
    raw.into_iter()
        .enumerate()
        .filter(|(_, c)| c.time.is_finite())
        .map(|(idx, c)| {
            let title = c
                .title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Chapter {}", idx + 1));
            ChapterInfo {
                title,
                time_secs: c.time.max(0.0),
            }
        })
        .collect()
}

#[derive(Debug, Clone)]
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
    #[allow(dead_code)]
    pub speed: f64,
    #[allow(dead_code)]
    pub chapters: Vec<ChapterInfo>,
    pub audio_tracks: Vec<MediaTrack>,
    pub sub_tracks: Vec<MediaTrack>,
}

impl Default for PlaybackSnapshot {
    fn default() -> Self {
        Self {
            time_pos: 0.0,
            duration: 0.0,
            cache_end: 0.0,
            paused: false,
            buffering: false,
            volume: 0.0,
            muted: false,
            idle: false,
            core_idle: false,
            seeking: false,
            speed: 1.0,
            chapters: Vec::new(),
            audio_tracks: Vec::new(),
            sub_tracks: Vec::new(),
        }
    }
}

#[cfg(windows)]
struct GlProcLoader {
    _opengl32: Library,
    _kernel32: Library,
    wgl_get_proc_address: unsafe extern "system" fn(*const c_char) -> *mut c_void,
    get_module_handle_a: unsafe extern "system" fn(*const c_char) -> *mut c_void,
    get_proc_address: unsafe extern "system" fn(*mut c_void, *const c_char) -> *mut c_void,
    opengl32_hmodule: *mut c_void,
}

#[cfg(target_os = "linux")]
struct GlProcLoader {
    _egl: Option<Library>,
    _gl: Option<Library>,
    _glx: Option<Library>,
    egl_get_proc_address: Option<unsafe extern "C" fn(*const c_char) -> *mut c_void>,
    egl_get_current_context: Option<unsafe extern "C" fn() -> *mut c_void>,
    glx_get_proc_address_arb: Option<unsafe extern "C" fn(*const c_char) -> *mut c_void>,
    glx_get_proc_address: Option<unsafe extern "C" fn(*const c_char) -> *mut c_void>,
}

#[cfg(target_os = "android")]
struct GlProcLoader {
    _egl: Option<Library>,
    _gles: Option<Library>,
    egl_get_proc_address: Option<unsafe extern "C" fn(*const c_char) -> *mut c_void>,
}

unsafe impl Send for GlProcLoader {}
unsafe impl Sync for GlProcLoader {}

#[cfg(windows)]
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

#[cfg(target_os = "linux")]
impl GlProcLoader {
    fn new() -> Result<Box<Self>> {
        unsafe {
            let egl = Library::new("libEGL.so.1").ok();
            let gl = Library::new("libGL.so.1").ok();
            let glx = Library::new("libGLX.so.0").ok();

            let egl_get_proc_address = egl
                .as_ref()
                .and_then(|l| {
                    l.get::<unsafe extern "C" fn(*const c_char) -> *mut c_void>(
                        b"eglGetProcAddress\0",
                    )
                    .ok()
                })
                .map(|s| *s);
            let egl_get_current_context = egl
                .as_ref()
                .and_then(|l| {
                    l.get::<unsafe extern "C" fn() -> *mut c_void>(b"eglGetCurrentContext\0")
                        .ok()
                })
                .map(|s| *s);

            let glx_get_proc_address_arb = glx
                .as_ref()
                .and_then(|l| {
                    l.get::<unsafe extern "C" fn(*const c_char) -> *mut c_void>(
                        b"glXGetProcAddressARB\0",
                    )
                    .ok()
                })
                .or_else(|| {
                    gl.as_ref().and_then(|l| {
                        l.get::<unsafe extern "C" fn(*const c_char) -> *mut c_void>(
                            b"glXGetProcAddressARB\0",
                        )
                        .ok()
                    })
                })
                .map(|s| *s);
            let glx_get_proc_address = glx
                .as_ref()
                .and_then(|l| {
                    l.get::<unsafe extern "C" fn(*const c_char) -> *mut c_void>(
                        b"glXGetProcAddress\0",
                    )
                    .ok()
                })
                .or_else(|| {
                    gl.as_ref().and_then(|l| {
                        l.get::<unsafe extern "C" fn(*const c_char) -> *mut c_void>(
                            b"glXGetProcAddress\0",
                        )
                        .ok()
                    })
                })
                .map(|s| *s);

            Ok(Box::new(Self {
                _egl: egl,
                _gl: gl,
                _glx: glx,
                egl_get_proc_address,
                egl_get_current_context,
                glx_get_proc_address_arb,
                glx_get_proc_address,
            }))
        }
    }

    unsafe fn resolve(&self, name: *const c_char) -> *mut c_void {
        unsafe {
            // 1. Prefer EGL when an EGL context is current (Wayland / X11-EGL).
            if let (Some(get_ctx), Some(egl_proc)) =
                (self.egl_get_current_context, self.egl_get_proc_address)
                && !get_ctx().is_null()
            {
                let p = egl_proc(name);
                if !p.is_null() {
                    return p;
                }
            }
            // 2. Try GLX (X11).
            if let Some(glx_proc) = self.glx_get_proc_address_arb {
                let p = glx_proc(name);
                if !p.is_null() {
                    return p;
                }
            }
            if let Some(glx_proc) = self.glx_get_proc_address {
                let p = glx_proc(name);
                if !p.is_null() {
                    return p;
                }
            }
            // 3. Fallback to EGL even if eglGetCurrentContext was unavailable.
            if let Some(egl_proc) = self.egl_get_proc_address {
                let p = egl_proc(name);
                if !p.is_null() {
                    return p;
                }
            }
            // 4. Final fallback: dlsym via libGL.so.1.
            if let Some(gl) = &self._gl {
                let sym = CStr::from_ptr(name).to_bytes_with_nul();
                if let Ok(s) = gl.get::<unsafe extern "C" fn()>(sym) {
                    return *s as *mut c_void;
                }
            }
            std::ptr::null_mut()
        }
    }
}

#[cfg(target_os = "android")]
impl GlProcLoader {
    fn new() -> Result<Box<Self>> {
        unsafe {
            let egl = Library::new("libEGL.so").ok();
            let gles = Library::new("libGLESv3.so")
                .or_else(|_| Library::new("libGLESv2.so"))
                .ok();
            let egl_get_proc_address = egl
                .as_ref()
                .and_then(|l| {
                    l.get::<unsafe extern "C" fn(*const c_char) -> *mut c_void>(
                        b"eglGetProcAddress\0",
                    )
                    .ok()
                })
                .map(|s| *s);
            Ok(Box::new(Self {
                _egl: egl,
                _gles: gles,
                egl_get_proc_address,
            }))
        }
    }

    unsafe fn resolve(&self, name: *const c_char) -> *mut c_void {
        unsafe {
            if let Some(egl_proc) = self.egl_get_proc_address {
                let p = egl_proc(name);
                if !p.is_null() {
                    return p;
                }
            }
            if let Some(gles) = &self._gles {
                let sym = CStr::from_ptr(name).to_bytes_with_nul();
                if let Ok(s) = gles.get::<unsafe extern "C" fn()>(sym) {
                    return *s as *mut c_void;
                }
            }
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
    command_async: Option<unsafe extern "C" fn(*mut c_void, u64, *const *const c_char) -> c_int>,
    wait_event: Option<unsafe extern "C" fn(*mut c_void, c_double) -> *const MpvEvent>,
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
        #[cfg(windows)]
        {
            if let Ok(exe) = std::env::current_exe()
                && let Some(dir) = exe.parent()
            {
                candidates.push(dir.join("libmpv-2.dll"));
                candidates.push(dir.join("mpv-2.dll"));
                for ancestor in dir.ancestors().take(5) {
                    candidates.push(ancestor.join("tools").join("mpv").join("libmpv-2.dll"));
                }
            }
            candidates.push(PathBuf::from(r"D:\AI\velvet\tools\mpv\libmpv-2.dll"));
            candidates.push(PathBuf::from("libmpv-2.dll"));
        }
        #[cfg(target_os = "linux")]
        {
            if let Ok(appdir) = std::env::var("APPDIR") {
                let lib_dir = PathBuf::from(appdir).join("usr").join("lib");
                candidates.push(lib_dir.join("libmpv.so.2"));
                candidates.push(lib_dir.join("libmpv.so.1"));
            }
            if let Ok(exe) = std::env::current_exe()
                && let Some(dir) = exe.parent()
            {
                candidates.push(dir.join("libmpv.so.2"));
                candidates.push(dir.join("..").join("lib").join("libmpv.so.2"));
            }
            candidates.push(PathBuf::from("libmpv.so.2"));
            candidates.push(PathBuf::from("libmpv.so.1"));
            candidates.push(PathBuf::from("libmpv.so"));
        }
        #[cfg(target_os = "android")]
        {
            candidates.push(PathBuf::from("libmpv.so"));
        }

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
                        command_async: lib.get(b"mpv_command_async\0").ok().map(|s| *s),
                        wait_event: lib.get(b"mpv_wait_event\0").ok().map(|s| *s),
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
        #[cfg(windows)]
        {
            Err(anyhow!(
                "Could not load libmpv-2.dll (expected in D:\\AI\\velvet\\tools\\mpv\\libmpv-2.dll): {:?}",
                last_err
            ))
        }
        #[cfg(not(windows))]
        {
            Err(anyhow!(
                "Could not load libmpv (tried APPDIR/usr/lib, exe directory, and system libmpv.so.2/.1/.so): {:?}",
                last_err
            ))
        }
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
    last_end_file_error: AtomicBool,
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
        Self::from_gl(gl, cc.egui_ctx.clone())
    }

    pub fn from_gl(gl: Arc<glow::Context>, egui_ctx: egui::Context) -> Result<Self> {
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
                #[cfg(target_os = "android")]
                ("ao", "opensles"),
                #[cfg(target_os = "android")]
                ("gpu-dumb-mode", "yes"),
                #[cfg(target_os = "android")]
                ("opengl-pbo", "no"),
                #[cfg(target_os = "android")]
                ("fbo-format", "rgba8"),
                #[cfg(target_os = "android")]
                ("dither-depth", "no"),
                #[cfg(target_os = "android")]
                ("scale", "bilinear"),
                #[cfg(target_os = "android")]
                ("cscale", "bilinear"),
                #[cfg(target_os = "android")]
                ("dscale", "bilinear"),
                #[cfg(target_os = "android")]
                ("interpolation", "no"),
                ("keep-open", "yes"),
                ("cache", "yes"),
                #[cfg(not(target_os = "android"))]
                ("demuxer-max-bytes", "150MiB"),
                #[cfg(target_os = "android")]
                ("demuxer-max-bytes", "48MiB"),
                #[cfg(not(target_os = "android"))]
                ("demuxer-max-back-bytes", "50MiB"),
                #[cfg(target_os = "android")]
                ("demuxer-max-back-bytes", "16MiB"),
                ("network-timeout", "25"),
                ("cache-pause-initial", "yes"),
                ("cache-pause-wait", "0.5"),
                ("demuxer-seekable-cache", "yes"),
                #[cfg(not(target_os = "android"))]
                ("demuxer-readahead-secs", "25"),
                #[cfg(target_os = "android")]
                ("demuxer-readahead-secs", "12"),
                ("demuxer-lavf-probesize", "2097152"),
                ("demuxer-lavf-analyzeduration", "1.5"),
                ("demuxer-lavf-o", "fflags=+fastseek"),
                (
                    "stream-lavf-o",
                    "rw_timeout=25000000,reconnect=1,reconnect_streamed=1,reconnect_delay_max=2",
                ),
                ("hr-seek", "no"),
                ("ytdl", "no"),
                ("osc", "no"),
                ("osd-level", "0"),
                ("audio-display", "no"),
                ("sid", "no"),
                ("sub-auto", "no"),
                ("volume", "100"),
                ("volume-max", "200"),
                ("audio-normalize-downmix", "no"),
                ("audio-channels", "auto-safe"),
                ("video-output-levels", "full"),
                ("target-prim", "bt.709"),
                #[cfg(not(target_os = "android"))]
                ("target-trc", "srgb"),
                // GLES 3.0 has no GL_FRAMEBUFFER_SRGB disable toggle, so writing to an
                // SRGB8_ALPHA8 FBO always applies linear->sRGB hardware encoding. Outputting
                // linear from mpv avoids double-gamma washout/brightened shadows on Android.
                #[cfg(target_os = "android")]
                ("target-trc", "linear"),
                ("tone-mapping", "bt.2446a"),
                #[cfg(not(target_os = "android"))]
                ("hdr-compute-peak", "yes"),
                #[cfg(target_os = "android")]
                ("hdr-compute-peak", "no"),
                #[cfg(target_os = "android")]
                ("sub-visibility", "yes"),
                #[cfg(target_os = "android")]
                ("sub-fonts-dir", "/system/fonts"),
                #[cfg(target_os = "android")]
                ("sub-ass-override", "strip"),
                #[cfg(target_os = "android")]
                ("sub-color", "#00000000"),
                #[cfg(target_os = "android")]
                ("sub-border-size", "0"),
                #[cfg(target_os = "android")]
                ("sub-shadow-offset", "0"),
                #[cfg(target_os = "android")]
                ("sub-back-color", "#00000000"),
            ];
            for (k, v) in opts {
                let ck = CString::new(k)?;
                let cv = CString::new(v)?;
                (fns.set_option_string)(mpv, ck.as_ptr(), cv.as_ptr());
            }
            if let Ok(log_path) = std::env::var("VELVET_MPV_LOG")
                && !log_path.trim().is_empty()
            {
                let ck = CString::new("log-file")?;
                let cv = CString::new(log_path.trim())?;
                (fns.set_option_string)(mpv, ck.as_ptr(), cv.as_ptr());
                let mk = CString::new("msg-level")?;
                let mv = CString::new("all=v")?;
                (fns.set_option_string)(mpv, mk.as_ptr(), mv.as_ptr());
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
                egui_ctx,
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
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.bind_texture(glow::TEXTURE_2D, None);

            Ok(Self {
                fns,
                mpv,
                render_ctx,
                _proc_loader: proc_loader,
                _wake_ctx: wake_ctx,
                needs_render,
                last_end_file_error: AtomicBool::new(false),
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
        self.drain_events();
        // Preserve exact viewport aspect ratio in both landscape and portrait (clamping
        // height independently to 2160 stretched portrait phone screens like 1080x2400).
        let raw_w = target_w.max(180) as f32;
        let raw_h = target_h.max(180) as f32;
        let max_edge: f32 = if cfg!(target_os = "android") {
            if raw_h > raw_w {
                1920.0
            } else {
                2160.0
            }
        } else {
            3840.0
        };
        let scale = (max_edge / raw_w.max(raw_h)).min(1.0);
        let target_w = (raw_w * scale).round().max(180.0) as i32;
        let target_h = (raw_h * scale).round().max(180.0) as i32;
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
                self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
                self.gl.viewport(0, 0, target_w, target_h);
                self.gl.disable(glow::SCISSOR_TEST);
                self.gl.clear_color(0.0, 0.0, 0.0, 1.0);
                self.gl.clear(glow::COLOR_BUFFER_BIT);
                self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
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

            #[cfg(not(target_os = "android"))]
            self.gl.disable(glow::FRAMEBUFFER_SRGB);
            #[cfg(target_os = "android")]
            {
                self.gl.disable(glow::SCISSOR_TEST);
                self.gl.disable(glow::BLEND);
                self.gl.disable(glow::DEPTH_TEST);
                self.gl.disable(glow::CULL_FACE);
                self.gl.active_texture(glow::TEXTURE0);
                self.gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
                self.gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
                self.gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
            }
            (self.fns.render_context_render)(self.render_ctx, params.as_mut_ptr());
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            #[cfg(target_os = "android")]
            self.gl.flush();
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

    /// Applies sanitized `http-header-fields` to `libmpv`, clearing the property to `""`
    /// when `headers` is empty or contains no valid header entries.
    #[allow(dead_code)]
    pub fn set_http_headers(&self, headers: &[(String, String)]) {
        let formatted = sanitize_http_header_fields(headers);
        if formatted.is_empty() {
            self.set_string("http-header-fields", "");
        } else {
            tracing::debug!(header_count = headers.len(), "mpv set http-header-fields");
            self.set_string("http-header-fields", &formatted);
        }
    }

    /// Explicitly resets `http-header-fields` to `""` so custom HTTP/CDN headers never leak
    /// onto subsequent non-HTTP, Debrid, local, or trailer loads.
    pub fn clear_http_headers(&self) {
        self.set_string("http-header-fields", "");
    }

    #[allow(dead_code)]
    pub fn load_file(&self, url_or_path: &str) {
        self.load_file_at(url_or_path, None);
    }

    /// Loads a URL or local file, setting `start=+<secs>` before `loadfile` when resuming past
    /// 1 second so mpv/ffmpeg issues a direct HTTP Range / container index jump on open instead
    /// of buffering from 0:00 and performing a slow post-load seek. Always resets
    /// `http-header-fields` to `""` before loading.
    pub fn load_file_at(&self, url_or_path: &str, start_secs: Option<f64>) {
        self.load_file_inner(url_or_path, start_secs, false, &[]);
    }

    pub fn load_file_at_with_headers(
        &self,
        url_or_path: &str,
        start_secs: Option<f64>,
        headers: &[(String, String)],
    ) {
        self.load_file_inner(url_or_path, start_secs, false, headers);
    }

    /// Loads a URL silently in paused background mode (`pause=yes`, `mute=yes`) so libmpv
    /// probes the container, initializes `hwdec`, decodes the initial frame, and buffers ahead
    /// before the user clicks Play / Resume. Always resets `http-header-fields` to `""`.
    pub fn load_file_paused(&self, url_or_path: &str, start_secs: Option<f64>) {
        self.load_file_inner(url_or_path, start_secs, true, &[]);
    }

    /// Loads a URL silently in paused background mode with sanitized `http-header-fields`.
    #[allow(dead_code)]
    pub fn load_file_paused_with_headers(
        &self,
        url_or_path: &str,
        start_secs: Option<f64>,
        headers: &[(String, String)],
    ) {
        self.load_file_inner(url_or_path, start_secs, true, headers);
    }

    /// Promotes a background-preloaded paused stream into active audible playback.
    pub fn resume_preloaded(&self) {
        self.set_flag("mute", false);
        self.set_flag("pause", false);
    }

    /// Returns `true` while a background-preloaded stream is still open/active (not dropped to `idle`).
    pub fn is_preloaded_alive(&self) -> bool {
        self.drain_events();
        !self.last_end_file_error.load(Ordering::Acquire)
            && !self.get_flag("idle-active").unwrap_or(true)
    }

    /// Returns `true` when libmpv emitted an `END_FILE` error on the active/preloaded file.
    pub fn has_error_ended(&self) -> bool {
        self.drain_events();
        self.last_end_file_error.load(Ordering::Acquire)
    }

    /// Returns `true` once the preloaded file has probed its duration and is no longer idle/buffering.
    pub fn is_preloaded_ready(&self) -> bool {
        self.drain_events();
        if self.last_end_file_error.load(Ordering::Acquire) {
            return false;
        }
        let idle = self.get_flag("idle-active").unwrap_or(true);
        let pfc = self.get_flag("paused-for-cache").unwrap_or(false);
        let dur = self.get_double("duration").unwrap_or(0.0);
        !idle && !pfc && dur > 1.0
    }

    fn load_file_inner(
        &self,
        url_or_path: &str,
        start_secs: Option<f64>,
        paused: bool,
        http_headers: &[(String, String)],
    ) {
        self.load_file_inner_mode(url_or_path, start_secs, paused, http_headers, false);
    }

    fn load_file_inner_mode(
        &self,
        url_or_path: &str,
        start_secs: Option<f64>,
        paused: bool,
        http_headers: &[(String, String)],
        async_cmd: bool,
    ) {
        tracing::info!(
            url_or_path = %url_or_path,
            start_secs = ?start_secs,
            paused,
            async_cmd,
            http_header_count = http_headers.len(),
            "mpv load_file"
        );
        self.last_end_file_error.store(false, Ordering::Release);
        self.set_http_headers(http_headers);
        if let Some(secs) = start_secs.filter(|s| s.is_finite() && *s > 1.0) {
            self.set_string("start", &format!("+{secs:.1}"));
        } else {
            self.set_string("start", "none");
        }
        // Reset any trailer-only options (external audio, loop, panscan, mute, sync, speed) and subtitles
        self.set_string("audio-files", "");
        self.set_string("loop-file", "no");
        self.set_double("panscan", 0.0);
        self.set_flag("mute", paused);
        self.set_double("speed", 1.0);
        self.set_double("audio-delay", 0.0);
        self.set_sub_track(None);
        self.set_sub_delay(0.0);
        self.set_flag("pause", paused);
        if async_cmd {
            self.command_async(&["loadfile", url_or_path, "replace"]);
        } else {
            self.command(&["loadfile", url_or_path, "replace"]);
        }
    }

    /// Non-blocking variant of `load_file_at` that dispatches `loadfile` via `mpv_command_async`.
    pub fn load_file_at_async(&self, url_or_path: &str, start_secs: Option<f64>) {
        self.load_file_inner_mode(url_or_path, start_secs, false, &[], true);
    }

    /// Non-blocking variant of `load_url_with_headers` that dispatches `loadfile` via `mpv_command_async`.
    pub fn load_url_with_headers_async(
        &self,
        url: &str,
        headers: &[(String, String)],
        start_secs: Option<f64>,
    ) {
        self.load_file_inner_mode(url, start_secs, false, headers, true);
    }

    #[allow(dead_code)]
    pub fn load_url(&self, url: &str) {
        self.load_file_at(url, None);
    }

    #[allow(dead_code)]
    pub fn load_url_at(&self, url: &str, start_secs: Option<f64>) {
        self.load_file_at(url, start_secs);
    }

    /// Loads an HTTP/CDN stream URL with sanitized `http-header-fields` and optional start offset.
    /// If `headers` is empty, `http-header-fields` is cleared to `""` before loading.
    #[allow(dead_code)]
    pub fn load_url_with_headers(
        &self,
        url: &str,
        headers: &[(String, String)],
        start_secs: Option<f64>,
    ) {
        self.load_file_inner(url, start_secs, false, headers);
    }

    /// Loads a YouTube/external trailer stream into the hero FBO with optional separate audio URL,
    /// full-bleed cover crop (`panscan=1.0`), and seamless looping. Always clears
    /// `http-header-fields` so prior HTTP/CDN stream headers never leak onto trailer requests.
    pub fn load_trailer(&self, video_url: &str, audio_url: Option<&str>, muted: bool) {
        tracing::info!(has_audio = audio_url.is_some(), muted = muted, "mpv load_trailer");
        self.clear_http_headers();
        #[cfg(target_os = "android")]
        if video_url.contains("googlevideo.com") {
            let ua = if video_url.contains("c=IOS") {
                "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)"
            } else {
                "com.google.android.youtube/20.10.38 (Linux; U; Android 11) gzip"
            };
            self.set_string("user-agent", ua);
        }
        self.set_string("start", "none");
        self.set_sub_track(None);
        self.set_sub_delay(0.0);
        self.set_double("speed", 1.0);
        self.set_double("audio-delay", 0.0);
        self.set_string("loop-file", "inf");
        self.set_double("panscan", 0.0);
        self.set_flag("mute", muted);
        // Use `change-list` so Unix/Android mpv never splits `https://...` on `:`.
        self.command(&["change-list", "audio-files", "clr", ""]);
        if let Some(a_url) = audio_url.filter(|u| !u.is_empty()) {
            self.command(&["change-list", "audio-files", "append", a_url]);
        }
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
        self.clear_http_headers();
        self.command(&["stop"]);
    }

    /// Non-blocking `stop` dispatched via `mpv_command_async` so UI frames never block on demuxer teardown.
    pub fn stop_async(&self) {
        self.clear_http_headers();
        self.command_async(&["stop"]);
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
        self.seek_fast_resume(secs);
    }

    /// Instant keyframe-aligned absolute seek (`absolute+keyframes`) so resuming or scrubbing
    /// does not stall decoding frames from a distant prior keyframe.
    pub fn seek_fast_resume(&self, secs: f64) {
        let s = format!("{:.2}", secs.max(0.0));
        self.command(&["seek", &s, "absolute+keyframes"]);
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

    /// Sets mpv's `sid` property by string (`"no"`, `"auto"`, or numeric track ID) without
    /// altering native subtitle cues.
    pub fn set_subtitle_id(&self, id: &str) {
        if let Ok(parsed) = id.trim().parse::<i64>() {
            self.set_sub_track(Some(parsed));
        } else {
            self.set_string("sid", id.trim());
        }
    }

    /// Disables mpv's internal subtitle rendering (`sid=no`) so native egui text subtitles
    /// render with zero demuxer buffering or track-switch pauses.
    pub fn clear_subtitles(&self) {
        self.set_subtitle_id("no");
    }

    /// Reads mpv's currently displayed subtitle text (`sub-text`), if any.
    pub fn current_sub_text(&self) -> Option<String> {
        self.get_string("sub-text")
    }

    pub fn add_external_sub(&self, path: &str) {
        tracing::info!(path = %path, "mpv sub-add external subtitle");
        self.command(&["sub-add", path, "select"]);
    }

    pub fn set_sub_delay(&self, secs: f64) {
        let mut v: c_double = secs.clamp(-60.0, 60.0);
        self.set_prop("sub-delay", MPV_FORMAT_DOUBLE, (&mut v as *mut c_double) as *mut c_void);
    }

    #[allow(dead_code)]
    pub fn set_speed(&self, speed: f64) {
        self.set_double("speed", speed.clamp(0.5, 2.0));
    }

    #[allow(dead_code)]
    pub fn frame_step(&self) {
        self.command(&["frame-step"]);
    }

    #[allow(dead_code)]
    pub fn frame_back_step(&self) {
        self.command(&["frame-back-step"]);
    }

    #[allow(dead_code)]
    pub fn add_external_audio(&self, path: &str) {
        tracing::info!(path = %path, "mpv audio-add external audio");
        self.command(&["audio-add", path, "select"]);
    }

    #[allow(dead_code)]
    pub fn set_audio_delay(&self, secs: f64) {
        self.set_double("audio-delay", secs.clamp(-60.0, 60.0));
    }

    #[allow(dead_code)]
    pub fn set_cache_bytes(&self, max_bytes: u64) {
        let forward = max_bytes.max(1024 * 1024).min(i64::MAX as u64) as i64;
        let back = (forward / 4).max(1024 * 1024);
        self.set_i64("demuxer-max-bytes", forward);
        self.set_i64("demuxer-max-back-bytes", back);
    }

    /// Applies an ordered list of existing GLSL shader files to `glsl-shaders`,
    /// normalizing Windows backslashes to forward slashes so libmpv's option parser does not
    /// interpret them as escape sequences. Also dispatches `change-list glsl-shaders set/clr`
    /// when a file is already loaded so shader changes take effect immediately mid-playback.
    #[allow(dead_code)]
    pub fn apply_glsl_shaders(&self, paths: &[PathBuf]) {
        let sep = if cfg!(windows) { ";" } else { ":" };
        let mut normalized = Vec::with_capacity(paths.len());
        for p in paths {
            if !p.exists() {
                tracing::warn!(path = %p.display(), "mpv glsl shader file not found; skipping");
                continue;
            }
            let s = normalize_glsl_shader_path(p);
            if !s.trim().is_empty() {
                normalized.push(s);
            }
        }
        let joined = normalized.join(sep);
        let rc = self.set_string("glsl-shaders", &joined);
        if rc < 0 {
            tracing::warn!(
                glsl_shaders = %joined,
                rc,
                "mpv set_property glsl-shaders failed"
            );
        } else {
            tracing::info!(
                glsl_shaders = %joined,
                count = normalized.len(),
                rc,
                "mpv set_property glsl-shaders applied"
            );
        }

        let file_loaded = !self.get_flag("idle-active").unwrap_or(true);
        if file_loaded {
            let cmd_rc = if joined.is_empty() {
                self.command(&["change-list", "glsl-shaders", "clr", ""])
            } else {
                self.command(&["change-list", "glsl-shaders", "set", &joined])
            };
            if cmd_rc < 0 {
                tracing::warn!(
                    glsl_shaders = %joined,
                    rc = cmd_rc,
                    "mpv change-list glsl-shaders mid-playback failed"
                );
            } else {
                tracing::info!(
                    glsl_shaders = %joined,
                    rc = cmd_rc,
                    "mpv change-list glsl-shaders applied mid-playback"
                );
            }
        }
    }

    /// Parses newline-separated `key=value` custom mpv flags and applies all safe entries,
    /// hard-blocking protected sRGB/HDR color-pipeline invariant keys.
    #[allow(dead_code)]
    pub fn apply_custom_mpv_flags(&self, flags: &str) {
        for (key, value) in parse_safe_mpv_flags(flags) {
            self.set_string(&key, &value);
        }
    }

    /// Applies live picture adjustments (`brightness`, `contrast`, `saturation`, `gamma`),
    /// each clamped to `-50..=50`.
    #[allow(dead_code)]
    pub fn apply_picture_adjustments(
        &self,
        brightness: i32,
        contrast: i32,
        saturation: i32,
        gamma: i32,
    ) {
        self.set_i64("brightness", brightness.clamp(-50, 50) as i64);
        self.set_i64("contrast", contrast.clamp(-50, 50) as i64);
        self.set_i64("saturation", saturation.clamp(-50, 50) as i64);
        self.set_i64("gamma", gamma.clamp(-50, 50) as i64);
    }

    /// Applies live subtitle rendering style (`sub-font-size`, `sub-color`, `sub-back-color`,
    /// `sub-border-size`, `sub-margin-y`) with default font style, alignment, and edge style.
    #[allow(dead_code)]
    pub fn apply_subtitle_style(
        &self,
        font_size: u32,
        color_hex: &str,
        bg_opacity_pct: u8,
        outline_size: u8,
        margin_y: u32,
    ) {
        self.apply_subtitle_style_full(
            font_size,
            color_hex,
            bg_opacity_pct,
            outline_size,
            margin_y,
            "sans",
            "center",
            "outline",
        );
    }

    /// Applies full live subtitle rendering style including font style, horizontal alignment,
    /// and edge/shadow style.
    #[allow(dead_code, clippy::too_many_arguments)]
    pub fn apply_subtitle_style_full(
        &self,
        font_size: u32,
        color_hex: &str,
        bg_opacity_pct: u8,
        outline_size: u8,
        vertical_margin: u32,
        font_style: &str,
        alignment: &str,
        edge_style: &str,
    ) {
        #[cfg(target_os = "android")]
        {
            // Android renders embedded & external text cues via the native egui overlay;
            // keep libmpv's text draw transparent so subtitles never double-render.
            let _ = (
                font_size,
                color_hex,
                bg_opacity_pct,
                outline_size,
                vertical_margin,
                font_style,
                alignment,
                edge_style,
            );
            self.set_string("sub-ass-override", "strip");
            self.set_string("sub-color", "#00000000");
            self.set_string("sub-back-color", "#00000000");
            self.set_double("sub-border-size", 0.0);
            self.set_double("sub-shadow-offset", 0.0);
            self.set_string("sub-shadow-color", "#00000000");
            return;
        }
        #[allow(unreachable_code)]
        self.set_i64("sub-font-size", font_size.clamp(12, 120) as i64);
        self.set_string("sub-color", &normalize_sub_color_hex(color_hex));
        self.set_string("sub-back-color", &sub_back_color_argb(bg_opacity_pct));
        self.set_i64("sub-margin-y", vertical_margin.min(300) as i64);

        #[cfg(windows)]
        let (sub_font, sub_bold) = match font_style {
            "serif" => ("Georgia", "no"),
            "mono" => ("Consolas", "no"),
            "rounded" => ("Trebuchet MS", "no"),
            "bold_sans" => ("Segoe UI", "yes"),
            _ => ("Segoe UI", "no"),
        };
        #[cfg(not(windows))]
        let (sub_font, sub_bold) = match font_style {
            "serif" => ("Serif", "no"),
            "mono" => ("Monospace", "no"),
            "rounded" => ("Sans", "no"),
            "bold_sans" => ("Sans", "yes"),
            _ => ("Sans", "no"),
        };
        self.set_string("sub-font", sub_font);
        self.set_string("sub-bold", sub_bold);

        let sub_justify = match alignment {
            "left" => "left",
            "right" => "right",
            _ => "center",
        };
        // Always keep the subtitle block horizontally centered on screen;
        // `sub-justify` aligns the text lines inside the centered block.
        self.set_string("sub-align-x", "center");
        self.set_string("sub-justify", sub_justify);

        match edge_style {
            "none" => {
                self.set_double("sub-border-size", 0.0);
                self.set_double("sub-shadow-offset", 0.0);
                self.set_string("sub-shadow-color", "#00000000");
            }
            "drop_shadow" => {
                self.set_double("sub-border-size", 0.0);
                self.set_double("sub-shadow-offset", 2.5);
                self.set_string("sub-shadow-color", "#B8000000");
            }
            "raised" => {
                self.set_double("sub-border-size", 1.0);
                self.set_double("sub-shadow-offset", 2.0);
                self.set_string("sub-shadow-color", "#CC000000");
            }
            "depressed" => {
                // libmpv rejects negative `sub-shadow-offset` values (>= 0 only).
                self.set_double("sub-border-size", 1.5);
                self.set_double("sub-shadow-offset", 1.5);
                self.set_string("sub-shadow-color", "#99000000");
            }
            _ => {
                self.set_double("sub-border-size", outline_size.min(10) as f64);
                self.set_double("sub-shadow-offset", 0.0);
                self.set_string("sub-shadow-color", "#00000000");
            }
        }
    }

    /// Applies audio passthrough (`audio-spdif`) and dynamic-range-compression night mode (`af`).
    #[allow(dead_code)]
    pub fn apply_audio_options(&self, passthrough: bool, night_mode: bool) {
        let spdif = if passthrough {
            "ac3,eac3,dts,dts-hd,truehd"
        } else {
            ""
        };
        let af = if night_mode {
            "lavfi=[dynaudnorm=f=250:g=31:p=0.95:m=5:c=1]"
        } else {
            ""
        };
        self.set_string("audio-spdif", spdif);
        self.set_string("af", af);
    }

    #[allow(dead_code)]
    pub fn fbo_texture_id(&self) -> Option<(egui::TextureId, [i32; 2])> {
        if self.texture_id == egui::TextureId::User(0)
            || self.fbo_size.0 <= 0
            || self.fbo_size.1 <= 0
        {
            return None;
        }
        Some((self.texture_id, [self.fbo_size.0, self.fbo_size.1]))
    }

    /// Returns a compact diagnostic string of libmpv's cache/decoder state for freeze logs.
    pub fn debug_stall_state(&self) -> String {
        format!(
            "pfc={:?} ci={:?} buf_pct={:?} dc_dur={:.2?} dc_time={:.2?} aid={:?} vid={:?} apts={:.2?} vpts={:.2?} hwdec={:?} ao={:?} eof={:?}",
            self.get_flag("paused-for-cache"),
            self.get_flag("core-idle"),
            self.get_double("cache-buffering-state"),
            self.get_double("demuxer-cache-duration"),
            self.get_double("demuxer-cache-time"),
            self.get_string("aid"),
            self.get_string("vid"),
            self.get_double("audio-pts"),
            self.get_double("video-pts"),
            self.get_string("hwdec-current"),
            self.get_string("current-ao"),
            self.get_flag("eof-reached"),
        )
    }

    pub fn snapshot(&self, include_tracks: bool) -> PlaybackSnapshot {
        self.drain_events();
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
        let speed = self.get_double("speed").unwrap_or(1.0);
        let chapters = if !idle {
            self.get_string("chapter-list")
                .as_deref()
                .map(parse_chapter_list)
                .unwrap_or_default()
        } else {
            Vec::new()
        };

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
            speed,
            chapters,
            audio_tracks,
            sub_tracks,
        }
    }

    fn command(&self, args: &[&str]) -> c_int {
        let cstrings: Vec<CString> = args
            .iter()
            .filter_map(|s| CString::new(*s).ok())
            .collect();
        let mut ptrs: Vec<*const c_char> = cstrings.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        unsafe { (self.fns.command)(self.mpv, ptrs.as_ptr()) }
    }

    pub fn command_async(&self, args: &[&str]) -> c_int {
        let Some(cmd_async) = self.fns.command_async else {
            return self.command(args);
        };
        let cstrings: Vec<CString> = args
            .iter()
            .filter_map(|s| CString::new(*s).ok())
            .collect();
        let mut ptrs: Vec<*const c_char> = cstrings.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        unsafe { cmd_async(self.mpv, 0, ptrs.as_ptr()) }
    }

    fn drain_events(&self) {
        let Some(wait_event) = self.fns.wait_event else {
            return;
        };
        for _ in 0..64 {
            let ev = unsafe { wait_event(self.mpv, 0.0) };
            if ev.is_null() {
                break;
            }
            let event_id = unsafe { (*ev).event_id };
            if event_id == MPV_EVENT_NONE {
                break;
            }
            if event_id == MPV_EVENT_START_FILE {
                self.last_end_file_error.store(false, Ordering::Release);
            } else if event_id == MPV_EVENT_END_FILE {
                let data = unsafe { (*ev).data };
                if !data.is_null() {
                    let end = unsafe { &*(data as *const MpvEventEndFile) };
                    if end.reason == MPV_END_FILE_REASON_ERROR || end.error < 0 {
                        self.last_end_file_error.store(true, Ordering::Release);
                    }
                }
            }
        }
    }

    fn set_flag(&self, name: &str, value: bool) {
        let mut v: c_int = if value { 1 } else { 0 };
        self.set_prop(name, MPV_FORMAT_FLAG, (&mut v as *mut c_int) as *mut c_void);
    }

    fn set_i64(&self, name: &str, value: i64) {
        let mut v: i64 = value;
        self.set_prop(name, MPV_FORMAT_INT64, (&mut v as *mut i64) as *mut c_void);
    }

    fn set_double(&self, name: &str, value: f64) {
        let mut v: c_double = value;
        self.set_prop(name, MPV_FORMAT_DOUBLE, (&mut v as *mut c_double) as *mut c_void);
    }

    fn set_string(&self, name: &str, value: &str) -> c_int {
        let Ok(cval) = CString::new(value) else { return -1; };
        let mut ptr = cval.as_ptr();
        self.set_prop(
            name,
            MPV_FORMAT_STRING,
            (&mut ptr as *mut *const c_char) as *mut c_void,
        )
    }

    fn set_prop(&self, name: &str, format: c_int, data: *mut c_void) -> c_int {
        let Ok(cname) = CString::new(name) else { return -1; };
        unsafe { (self.fns.set_property)(self.mpv, cname.as_ptr(), format, data) }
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

/// Sanitizes HTTP request headers for libmpv's `http-header-fields` property.
/// Strips `\r`, `\n`, and `\0` from header names and values to prevent CR/LF header injection,
/// drops entries with empty names, and formats them as comma-separated `"Name: Value"` entries.
/// Returns `""` when `headers` is empty or contains no valid entries.
pub fn sanitize_http_header_fields(headers: &[(String, String)]) -> String {
    let mut entries = Vec::with_capacity(headers.len());
    for (raw_name, raw_value) in headers {
        let clean_name = raw_name.replace(['\r', '\n', '\0'], "");
        let name = clean_name.trim();
        if name.is_empty() {
            continue;
        }
        let clean_value = raw_value.replace(['\r', '\n', '\0'], "");
        let value = clean_value.trim();
        entries.push(format!("{name}: {value}"));
    }
    entries.join(",")
}

/// Normalizes a GLSL shader path to forward slashes so libmpv's `glsl-shaders` option parser
/// does not treat Windows backslashes as escape sequences.
pub fn normalize_glsl_shader_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Color-pipeline invariant keys that user-supplied custom mpv flags must never override.
const PROTECTED_MPV_KEYS: &[&str] = &[
    "target-prim",
    "target-trc",
    "tone-mapping",
    "hdr-compute-peak",
    "icc-profile-auto",
    "vo",
];

/// Parses newline-separated `key=value` custom mpv flags, skipping empty lines, `#` comments,
/// malformed lines, and protected sRGB/HDR color-invariant keys.
#[allow(dead_code)]
pub fn parse_safe_mpv_flags(flags: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for raw_line in flags.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((raw_key, raw_val)) = line.split_once('=') else {
            continue;
        };
        let key = raw_key
            .trim()
            .trim_start_matches("--")
            .to_ascii_lowercase();
        if key.is_empty() || PROTECTED_MPV_KEYS.contains(&key.as_str()) {
            continue;
        }
        let val = raw_val.trim();
        if val.is_empty() {
            continue;
        }
        out.push((key, val.to_owned()));
    }
    out
}

/// Computes mpv `#AARRGGBB` black subtitle background color from an opacity percentage (`0..=100`).
#[allow(dead_code)]
pub fn sub_back_color_argb(bg_opacity_pct: u8) -> String {
    let pct = bg_opacity_pct.min(100) as f32;
    let alpha = ((pct / 100.0) * 255.0).round().clamp(0.0, 255.0) as u8;
    format!("#{alpha:02X}000000")
}

fn normalize_sub_color_hex(color_hex: &str) -> String {
    let trimmed = color_hex.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    let valid_hex = hex.bytes().all(|b| b.is_ascii_hexdigit());
    if valid_hex && hex.len() == 6 {
        format!("#FF{}", hex.to_ascii_uppercase())
    } else if valid_hex && hex.len() == 8 {
        format!("#{}", hex.to_ascii_uppercase())
    } else {
        "#FFFFFFFF".to_owned()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_track_deserializes_channel_variants_and_formats_clean_labels() {
        let json = r#"[
            {"id":1,"type":"audio","lang":"eng","title":"English","codec":"eac3","demux-channel-count":6,"selected":true},
            {"id":2,"type":"audio","lang":"jpn","title":"Japanese (Original)","codec":"aac","audio-channels":"stereo"},
            {"id":3,"type":"audio","lang":"eng","title":"Director's Commentary","codec":"ac3","demux-channels":"2.0"},
            {"id":4,"type":"audio","title":"DDP 5.1","lang":"fre","codec":"eac3","audio-channels":"5.1(side)"}
        ]"#;
        let tracks: Vec<MediaTrack> = serde_json::from_str(json).expect("parse track-list");
        assert_eq!(tracks[0].channels.as_deref(), Some("6"));
        assert_eq!(tracks[0].display_label(), "English · DDP · 5.1");
        assert_eq!(tracks[1].display_label(), "Japanese · AAC · 2.0 · Japanese (Original)");
        assert_eq!(
            tracks[2].display_label(),
            "English · AC3 · 2.0 · Director's Commentary"
        );
        assert_eq!(tracks[3].display_label(), "French · DDP · 5.1");
    }

    #[test]
    fn media_track_display_label_falls_back_cleanly_without_duplicates() {
        let track = MediaTrack {
            id: 7,
            kind: "audio".into(),
            title: Some("Track 7".into()),
            lang: Some("eng".into()),
            codec: Some("eac3".into()),
            channels: Some("5.1".into()),
            ..Default::default()
        };
        assert_eq!(track.display_label(), "English · DDP · 5.1");

        let bare = MediaTrack {
            id: 9,
            kind: "audio".into(),
            ..Default::default()
        };
        assert_eq!(bare.display_label(), "Track 9");
    }

    #[test]
    fn parse_chapter_list_handles_named_and_untitled_chapters() {
        let json = r#"[
            {"title":"Recap","time":0.0},
            {"title":"  Opening  ","time":42.5},
            {"title":"","time":132.25},
            {"time":-3.0}
        ]"#;
        let chapters = parse_chapter_list(json);
        assert_eq!(
            chapters,
            vec![
                ChapterInfo { title: "Recap".into(), time_secs: 0.0 },
                ChapterInfo { title: "Opening".into(), time_secs: 42.5 },
                ChapterInfo { title: "Chapter 3".into(), time_secs: 132.25 },
                ChapterInfo { title: "Chapter 4".into(), time_secs: 0.0 },
            ]
        );
        assert!(parse_chapter_list("not json").is_empty());
    }

    #[test]
    fn playback_snapshot_default_has_normal_speed() {
        let snap = PlaybackSnapshot::default();
        assert!((snap.speed - 1.0).abs() < f64::EPSILON);
        assert!(snap.chapters.is_empty());
    }

    #[test]
    fn dedup_audio_tracks_keeps_best_encode_per_language_with_original_and_commentary() {
        let tracks = vec![
            MediaTrack {
                id: 1,
                kind: "audio".into(),
                lang: Some("kor".into()),
                codec: Some("ac3".into()),
                channels: Some("5.1".into()),
                ..Default::default()
            },
            MediaTrack {
                id: 2,
                kind: "audio".into(),
                lang: Some("kor".into()),
                title: Some("Korean Atmos".into()),
                codec: Some("eac3".into()),
                channels: Some("5.1".into()),
                selected: true,
                ..Default::default()
            },
            MediaTrack {
                id: 3,
                kind: "audio".into(),
                lang: Some("eng".into()),
                codec: Some("aac".into()),
                channels: Some("2.0".into()),
                ..Default::default()
            },
            MediaTrack {
                id: 4,
                kind: "audio".into(),
                lang: Some("eng".into()),
                title: Some("Director's Commentary".into()),
                codec: Some("ac3".into()),
                channels: Some("2.0".into()),
                ..Default::default()
            },
            MediaTrack {
                id: 5,
                kind: "audio".into(),
                lang: Some("eng".into()),
                title: Some("English [AD]".into()),
                codec: Some("eac3".into()),
                channels: Some("5.1".into()),
                ..Default::default()
            },
        ];

        let deduped = dedup_audio_tracks(&tracks, Some("ko"));
        assert_eq!(deduped.len(), 4);
        assert_eq!(deduped[0].display_label, "Korean [Original]");
        assert_eq!(deduped[0].best_track_id, 2);
        assert_eq!(deduped[0].spec_hint, "Atmos");
        assert!(deduped[0].is_selected);

        assert_eq!(deduped[1].display_label, "English");
        assert_eq!(deduped[1].best_track_id, 3);
        assert_eq!(deduped[1].spec_hint, "2.0");

        assert_eq!(deduped[2].display_label, "English · Audio Description");
        assert_eq!(deduped[3].display_label, "English · Commentary");

        // Multi rip with Italian dub as track 1 still auto-picks Original English when no dub pref is set
        let ita_default = vec![
            MediaTrack {
                id: 1,
                kind: "audio".into(),
                lang: Some("ita".into()),
                channels: Some("5.1".into()),
                selected: true,
                ..Default::default()
            },
            MediaTrack {
                id: 2,
                kind: "audio".into(),
                lang: Some("eng".into()),
                channels: Some("5.1".into()),
                ..Default::default()
            },
        ];
        assert_eq!(pick_initial_audio_track(&ita_default, None, Some("en")), Some(2));
        assert_eq!(
            pick_initial_audio_track(&ita_default, Some("Italian"), Some("en")),
            None // already selected
        );

        let jp_anime = vec![
            MediaTrack {
                id: 1,
                kind: "audio".into(),
                lang: Some("eng".into()),
                title: Some("English".into()),
                selected: true,
                channels: Some("5.1".into()),
                ..Default::default()
            },
            MediaTrack {
                id: 2,
                kind: "audio".into(),
                lang: Some("jpn".into()),
                title: Some("Japanese".into()),
                selected: false,
                channels: Some("5.1".into()),
                ..Default::default()
            },
        ];
        assert_eq!(pick_initial_audio_track(&jp_anime, None, Some("ja")), Some(2));
        assert_eq!(pick_initial_audio_track(&jp_anime, Some("en"), Some("ja")), None);
    }

    #[test]
    fn parse_safe_mpv_flags_blocks_color_invariants_and_allows_safe_flags() {
        let input = "\
# Comment line
deband=yes
interpolation=yes
target-prim=bt.2020
--target-trc=pq
TONE-MAPPING=clip
hdr-compute-peak=no
icc-profile-auto=yes
vo=gpu-next
scale=ewa_lanczossharp
malformed_without_equals
empty_val=
";
        let parsed = parse_safe_mpv_flags(input);
        assert_eq!(
            parsed,
            vec![
                ("deband".to_owned(), "yes".to_owned()),
                ("interpolation".to_owned(), "yes".to_owned()),
                ("scale".to_owned(), "ewa_lanczossharp".to_owned()),
            ]
        );
    }

    #[test]
    fn sub_back_color_argb_computes_alpha_accurately() {
        assert_eq!(sub_back_color_argb(0), "#00000000");
        assert_eq!(sub_back_color_argb(50), "#80000000");
        assert_eq!(sub_back_color_argb(75), "#BF000000");
        assert_eq!(sub_back_color_argb(100), "#FF000000");
        assert_eq!(sub_back_color_argb(150), "#FF000000");
    }

    #[test]
    fn normalize_glsl_shader_path_replaces_windows_backslashes() {
        let win_path = Path::new(r"D:\AI\velvet\assets\shaders\anime4k-high.glsl");
        assert_eq!(
            normalize_glsl_shader_path(win_path),
            "D:/AI/velvet/assets/shaders/anime4k-high.glsl"
        );
    }

    #[test]
    fn resolve_auto_shader_preset_handles_anime_and_live_action_resolutions() {
        assert_eq!(resolve_auto_shader_preset(true, 720), "anime4k_high");
        assert_eq!(resolve_auto_shader_preset(true, 1080), "anime4k_high");
        assert_eq!(resolve_auto_shader_preset(true, 1440), "anime4k_fast");
        assert_eq!(resolve_auto_shader_preset(true, 2160), "anime4k_fast");
        assert_eq!(resolve_auto_shader_preset(false, 720), "cinema_upscale");
        assert_eq!(resolve_auto_shader_preset(false, 1080), "cinema_upscale");
        assert_eq!(resolve_auto_shader_preset(false, 1440), "cinema_upscale");
        assert_eq!(resolve_auto_shader_preset(false, 2160), "off");
    }

    #[test]
    fn sanitize_http_header_fields_formats_standard_headers_and_returns_empty_for_empty_input() {
        assert_eq!(sanitize_http_header_fields(&[]), "");

        let headers = vec![
            ("Referer".to_owned(), "https://cdn.example.com/watch".to_owned()),
            ("Origin".to_owned(), "https://cdn.example.com".to_owned()),
            ("User-Agent".to_owned(), "Velvet/1.0".to_owned()),
        ];
        assert_eq!(
            sanitize_http_header_fields(&headers),
            "Referer: https://cdn.example.com/watch,Origin: https://cdn.example.com,User-Agent: Velvet/1.0"
        );
    }

    #[test]
    fn sanitize_http_header_fields_strips_crlf_nulls_and_drops_empty_names() {
        let headers = vec![
            ("".to_owned(), "ignored".to_owned()),
            ("  \r\n\0  ".to_owned(), "also-ignored".to_owned()),
            (
                "Referer\r\nX-Injected: bad".to_owned(),
                "https://example.com\r\nCookie: stolen\0".to_owned(),
            ),
            ("  Origin\0 ".to_owned(), "  https://example.com\n ".to_owned()),
        ];
        assert_eq!(
            sanitize_http_header_fields(&headers),
            "RefererX-Injected: bad: https://example.comCookie: stolen,Origin: https://example.com"
        );
    }
}