#![cfg(target_os = "android")]

mod app;
mod avatar_catalog;
mod i18n;
mod icons;
mod images;
mod ladder;
mod motion;
mod mpv_gl;
mod storage;
mod subtitle_renderer;
mod telemetry;
mod theme;
mod ui;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use anyhow::{Context, Result};
use eframe::egui;
use winit::platform::android::activity::AndroidApp;

static ANDROID_APP: OnceLock<AndroidApp> = OnceLock::new();
static ANDROID_EGUI_CTX: OnceLock<egui::Context> = OnceLock::new();
static ANDROID_BACK_PRESSED: AtomicBool = AtomicBool::new(false);
static ANDROID_AT_ROOT_HOME: AtomicBool = AtomicBool::new(true);
static ANDROID_WANTS_KEYBOARD: AtomicBool = AtomicBool::new(false);
static ANDROID_KEYBOARD_SHOWN: AtomicBool = AtomicBool::new(false);
static ANDROID_SAFE_TOP_DP: AtomicU32 = AtomicU32::new(0);
static ANDROID_SAFE_BOTTOM_DP: AtomicU32 = AtomicU32::new(0);
static ANDROID_BRIGHTNESS: AtomicU32 = AtomicU32::new(0x3f0ccccd); // 0.55f32
static ANDROID_INPUT_QUEUE: OnceLock<Mutex<Vec<egui::Event>>> = OnceLock::new();

pub fn android_safe_top_dp() -> f32 {
    f32::from_bits(ANDROID_SAFE_TOP_DP.load(Ordering::Acquire))
}

pub fn android_safe_bottom_dp() -> f32 {
    f32::from_bits(ANDROID_SAFE_BOTTOM_DP.load(Ordering::Acquire))
}

pub fn android_screen_brightness() -> f32 {
    f32::from_bits(ANDROID_BRIGHTNESS.load(Ordering::Acquire)).clamp(0.02, 1.0)
}

pub fn set_android_screen_brightness(value: f32) {
    let clamped = value.clamp(0.02, 1.0);
    ANDROID_BRIGHTNESS.store(clamped.to_bits(), Ordering::Release);
    if let Err(err) = set_screen_brightness_via_jni(clamped) {
        log::warn!("setScreenBrightness({clamped:.2}) failed: {err}");
    }
}

pub fn reset_android_screen_brightness() {
    ANDROID_BRIGHTNESS.store(0.65_f32.to_bits(), Ordering::Release);
    if let Err(err) = set_screen_brightness_via_jni(-1.0) {
        log::warn!("setScreenBrightness(-1.0) reset failed: {err}");
    }
}

fn android_input_queue() -> &'static Mutex<Vec<egui::Event>> {
    ANDROID_INPUT_QUEUE.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn take_android_input_events() -> Vec<egui::Event> {
    if let Ok(mut q) = android_input_queue().lock() {
        if q.is_empty() {
            Vec::new()
        } else {
            std::mem::take(&mut *q)
        }
    } else {
        Vec::new()
    }
}

pub fn take_android_back_pressed() -> bool {
    ANDROID_BACK_PRESSED.swap(false, Ordering::AcqRel)
}

pub fn set_android_at_root_home(at_root: bool) {
    ANDROID_AT_ROOT_HOME.store(at_root, Ordering::Release);
}

pub fn set_android_soft_keyboard_visible_if_changed(wants: bool) {
    ANDROID_WANTS_KEYBOARD.store(wants, Ordering::Release);
    let prev = ANDROID_KEYBOARD_SHOWN.swap(wants, Ordering::AcqRel);
    if prev == wants {
        return;
    }
    if let Err(err) = set_soft_keyboard_via_jni(wants) {
        log::warn!("setSoftKeyboardVisible({wants}) failed: {err}");
    }
}

fn set_soft_keyboard_via_jni(visible: bool) -> Result<()> {
    let app = ANDROID_APP
        .get()
        .context("AndroidApp handle not initialized")?;
    let vm = unsafe {
        jni::JavaVM::from_raw(app.vm_as_ptr().cast())
            .context("Failed to attach to Android JavaVM")?
    };
    let mut env = vm
        .attach_current_thread()
        .context("Failed to attach JNI thread")?;
    let activity = unsafe { jni::objects::JObject::from_raw(app.activity_as_ptr().cast()) };
    env.call_method(
        &activity,
        "setSoftKeyboardVisible",
        "(Z)V",
        &[jni::objects::JValue::Bool(u8::from(visible))],
    )
    .context("Failed to invoke MainActivity.setSoftKeyboardVisible(boolean)")?;
    Ok(())
}

fn set_screen_brightness_via_jni(value: f32) -> Result<()> {
    let app = ANDROID_APP
        .get()
        .context("AndroidApp handle not initialized")?;
    let vm = unsafe {
        jni::JavaVM::from_raw(app.vm_as_ptr().cast())
            .context("Failed to attach to Android JavaVM")?
    };
    let mut env = vm
        .attach_current_thread()
        .context("Failed to attach JNI thread")?;
    let activity = unsafe { jni::objects::JObject::from_raw(app.activity_as_ptr().cast()) };
    env.call_method(
        &activity,
        "setScreenBrightness",
        "(F)V",
        &[jni::objects::JValue::Float(value)],
    )
    .context("Failed to invoke MainActivity.setScreenBrightness(float)")?;
    Ok(())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_vyrdez_velvet_MainActivity_nativeOnSafeInsets(
    _env: jni::JNIEnv<'_>,
    _class: jni::objects::JObject<'_>,
    top_dp: jni::sys::jfloat,
    bottom_dp: jni::sys::jfloat,
    _left_dp: jni::sys::jfloat,
    _right_dp: jni::sys::jfloat,
) {
    let top = if top_dp.is_finite() && top_dp >= 0.0 {
        top_dp.min(96.0)
    } else {
        0.0
    };
    let bottom = if bottom_dp.is_finite() && bottom_dp >= 0.0 {
        bottom_dp.min(80.0)
    } else {
        0.0
    };
    ANDROID_SAFE_TOP_DP.store(top.to_bits(), Ordering::Release);
    ANDROID_SAFE_BOTTOM_DP.store(bottom.to_bits(), Ordering::Release);
    if let Some(ctx) = ANDROID_EGUI_CTX.get() {
        ctx.request_repaint();
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_vyrdez_velvet_MainActivity_nativeOnBackPressed(
    _env: jni::JNIEnv<'_>,
    _class: jni::objects::JObject<'_>,
) -> jni::sys::jboolean {
    if ANDROID_AT_ROOT_HOME.load(Ordering::Acquire) {
        return 0;
    }
    ANDROID_BACK_PRESSED.store(true, Ordering::Release);
    if let Some(ctx) = ANDROID_EGUI_CTX.get() {
        ctx.request_repaint();
    }
    1
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_vyrdez_velvet_MainActivity_nativeOnTextInput(
    mut env: jni::JNIEnv<'_>,
    _class: jni::objects::JObject<'_>,
    text: jni::objects::JString<'_>,
) -> jni::sys::jboolean {
    if !ANDROID_WANTS_KEYBOARD.load(Ordering::Acquire)
        && !ANDROID_KEYBOARD_SHOWN.load(Ordering::Acquire)
    {
        return 0;
    }
    let Ok(jstr) = env.get_string(&text) else {
        return 0;
    };
    let s: String = jstr.into();
    if s.is_empty() {
        return 0;
    }
    if let Ok(mut q) = android_input_queue().lock() {
        q.push(egui::Event::Text(s));
    }
    if let Some(ctx) = ANDROID_EGUI_CTX.get() {
        ctx.request_repaint();
    }
    1
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_vyrdez_velvet_MainActivity_nativeOnKeyCode(
    _env: jni::JNIEnv<'_>,
    _class: jni::objects::JObject<'_>,
    key_code: jni::sys::jint,
) -> jni::sys::jboolean {
    if !ANDROID_WANTS_KEYBOARD.load(Ordering::Acquire)
        && !ANDROID_KEYBOARD_SHOWN.load(Ordering::Acquire)
    {
        return 0;
    }
    let key = match key_code {
        67 => egui::Key::Backspace,     // KEYCODE_DEL
        112 => egui::Key::Delete,       // KEYCODE_FORWARD_DEL
        66 | 160 => egui::Key::Enter,   // KEYCODE_ENTER | KEYCODE_NUMPAD_ENTER
        111 => egui::Key::Escape,       // KEYCODE_ESCAPE
        21 => egui::Key::ArrowLeft,     // KEYCODE_DPAD_LEFT
        22 => egui::Key::ArrowRight,    // KEYCODE_DPAD_RIGHT
        19 => egui::Key::ArrowUp,       // KEYCODE_DPAD_UP
        20 => egui::Key::ArrowDown,     // KEYCODE_DPAD_DOWN
        _ => return 0,
    };
    if let Ok(mut q) = android_input_queue().lock() {
        q.push(egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        q.push(egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
    }
    if let Some(ctx) = ANDROID_EGUI_CTX.get() {
        ctx.request_repaint();
    }
    1
}

const SHADER_ANIME4K_FAST: &str = include_str!("../../../assets/shaders/anime4k-fast.glsl");
const SHADER_ANIME4K_HIGH: &str = include_str!("../../../assets/shaders/anime4k-high.glsl");
const SHADER_CINEMA_UPSCALE: &str = include_str!("../../../assets/shaders/cinema-upscale.glsl");

fn extract_bundled_shaders(data_dir: &Path) {
    let shader_dir = data_dir.join("shaders");
    if std::fs::create_dir_all(&shader_dir).is_err() {
        return;
    }
    for (name, content) in [
        ("anime4k-fast.glsl", SHADER_ANIME4K_FAST),
        ("anime4k-high.glsl", SHADER_ANIME4K_HIGH),
        ("cinema-upscale.glsl", SHADER_CINEMA_UPSCALE),
    ] {
        let dest = shader_dir.join(name);
        if !dest.is_file() {
            let _ = std::fs::write(&dest, content);
        }
    }
}

fn resolve_tmdb_api_key() -> String {
    std::env::var("TMDB_API_KEY")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            option_env!("VELVET_BUNDLED_TMDB_KEY")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

fn install_apk_via_jni(apk_path: &Path) -> Result<()> {
    let app = ANDROID_APP
        .get()
        .context("AndroidApp handle not initialized")?;
    let vm = unsafe {
        jni::JavaVM::from_raw(app.vm_as_ptr().cast())
            .context("Failed to attach to Android JavaVM")?
    };
    let mut env = vm
        .attach_current_thread()
        .context("Failed to attach JNI thread")?;
    let activity = unsafe { jni::objects::JObject::from_raw(app.activity_as_ptr().cast()) };
    let jpath = env
        .new_string(apk_path.to_string_lossy().as_ref())
        .context("Failed to allocate JNI path string")?;
    env.call_method(
        &activity,
        "installApk",
        "(Ljava/lang/String;)V",
        &[jni::objects::JValue::Object(&jpath)],
    )
    .context("Failed to invoke MainActivity.installApk(String)")?;
    Ok(())
}

fn init_libmpv_java_vm(vm_ptr: *mut std::ffi::c_void) {
    if vm_ptr.is_null() {
        return;
    }
    // SAFETY: `libmpv.so` is preloaded by MainActivity and exports FFmpeg/mpv's
    // Android JavaVM registration hooks needed by MediaCodec / AImageReader hwdec.
    unsafe {
        if let Ok(lib) = libloading::Library::new("libmpv.so") {
            if let Ok(f) = lib.get::<unsafe extern "C" fn(*mut std::ffi::c_void) -> std::ffi::c_int>(
                b"mpv_lavc_set_java_vm\0",
            ) {
                let rc = f(vm_ptr);
                log::info!("mpv_lavc_set_java_vm rc={rc}");
            }
            if let Ok(f) = lib.get::<unsafe extern "C" fn(
                *mut std::ffi::c_void,
                *mut std::ffi::c_void,
            ) -> std::ffi::c_int>(b"av_jni_set_java_vm\0")
            {
                let rc = f(vm_ptr, std::ptr::null_mut());
                log::info!("av_jni_set_java_vm rc={rc}");
            }
        }
    }
}

#[unsafe(no_mangle)]
pub fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("Velvet"),
    );

    init_libmpv_java_vm(app.vm_as_ptr());

    let base_data = app
        .internal_data_path()
        .unwrap_or_else(|| PathBuf::from("/data/local/tmp"));
    let data_dir = base_data.join("Velvet");
    let cache_dir = base_data
        .parent()
        .map(|p| p.join("cache").join("Velvet"))
        .unwrap_or_else(|| data_dir.join("cache"));
    let _ = std::fs::create_dir_all(&data_dir);
    let _ = std::fs::create_dir_all(&cache_dir);

    // SAFETY: Called once at process startup in android_main before spawning worker threads.
    unsafe {
        std::env::set_var("HOME", &data_dir);
        std::env::set_var("XDG_DATA_HOME", &data_dir);
        std::env::set_var("XDG_CACHE_HOME", &cache_dir);
    }

    storage::set_android_dirs(data_dir.clone(), cache_dir.clone());
    extract_bundled_shaders(&data_dir);

    let _ = ANDROID_APP.set(app.clone());
    velvet_core::updater::register_android_apk_installer(install_apk_via_jni);

    // Load optional .env in app internal storage if present
    let env_path = data_dir.join(".env");
    if env_path.is_file() {
        let _ = dotenvy::from_path(&env_path);
    }

    telemetry::init_logging();

    let tmdb_api_key = resolve_tmdb_api_key();
    let streams_cache = cache_dir.join("streams");
    let _ = std::fs::create_dir_all(&streams_cache);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("tokio runtime");
    let handle = rt.handle().clone();

    let options = eframe::NativeOptions {
        android_app: Some(app),
        viewport: egui::ViewportBuilder::default().with_title("Velvet"),
        renderer: eframe::Renderer::Glow,
        vsync: true,
        ..Default::default()
    };

    if let Err(e) = eframe::run_native(
        "Velvet",
        options,
        Box::new(move |cc| {
            let _ = ANDROID_EGUI_CTX.set(cc.egui_ctx.clone());
            Ok(Box::new(app::VelvetApp::new(
                cc,
                handle,
                tmdb_api_key,
                streams_cache,
            )))
        }),
    ) {
        tracing::error!(error = %e, "Velvet Android eframe exited with error");
    }
}
