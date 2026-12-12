#![allow(dead_code)]

//! Live multi-language UI localization for Velvet Native.
//!
//! Covers 6 languages (`en`, `id`, `es`, `fr`, `de`, `ja`) with automatic
//! English fallback for unknown locales or missing keys.

/// Supported UI languages as `(iso_code, native_display_name)` pairs.
pub const SUPPORTED_LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("id", "Bahasa Indonesia"),
    ("es", "Español"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("ja", "日本語"),
];

/// Normalizes a language tag (e.g. `"id-ID"`, `"JA_jp"`, `" en "`) to its
/// lowercase ISO-639-1 primary subtag.
fn normalize_lang(lang: &str) -> &str {
    let trimmed = lang.trim();
    trimmed
        .split(['-', '_'])
        .next()
        .unwrap_or(trimmed)
}

/// Translates `key` into the requested `lang`, falling back to English when
/// the language is unsupported or a translation is missing, and returning
/// `key` itself if unknown.
pub fn tr(lang: &str, key: &'static str) -> &'static str {
    let code = normalize_lang(lang);
    let translated = if code.eq_ignore_ascii_case("id") {
        tr_id(key)
    } else if code.eq_ignore_ascii_case("es") {
        tr_es(key)
    } else if code.eq_ignore_ascii_case("fr") {
        tr_fr(key)
    } else if code.eq_ignore_ascii_case("de") {
        tr_de(key)
    } else if code.eq_ignore_ascii_case("ja") {
        tr_ja(key)
    } else {
        tr_en(key)
    };

    translated.or_else(|| tr_en(key)).unwrap_or(key)
}

fn tr_en(key: &str) -> Option<&'static str> {
    Some(match key {
        // Navbar
        "nav.home" => "Home",
        "nav.tv_shows" => "TV Shows",
        "nav.movies" => "Movies",
        "nav.anime" => "Anime",
        "nav.my_list" => "My List",
        "nav.genres" => "Genres",
        "nav.search_placeholder" => "Titles, people, genres...",
        "nav.settings" => "Settings",

        // Settings
        "settings.title" => "Settings",
        "settings.search" => "Search settings",
        "settings.save_changes" => "Save Changes",
        "settings.reset_defaults" => "Reset Defaults",
        "settings.saved" => "Settings saved",
        "settings.reset_done" => "Settings reset to defaults",
        "settings.cat.account" => "Account & setup",
        "settings.cat.playback" => "Playback",
        "settings.cat.languages" => "Languages",
        "settings.cat.sources" => "Sources & library",
        "settings.cat.appearance" => "Appearance",
        "settings.cat.controls" => "Controls & shortcuts",
        "settings.cat.system" => "System & cache",
        "settings.cat.updates" => "Updates & diagnostics",
        "settings.app_language" => "App language",
        "settings.app_language_desc" => "Display language for menus, settings, and labels.",
        "settings.audio_language" => "Preferred audio language",
        "settings.subtitle_language" => "Preferred subtitle language",
        "settings.accent_color" => "Accent color",
        "settings.surface_theme" => "Surface theme",
        "settings.reduced_motion" => "Reduced motion",
        "settings.switch_edit" => "Switch / Edit",

        // Profiles & Onboarding
        "profiles.whos_watching" => "Who's watching?",
        "profiles.manage" => "Manage Profiles",
        "profiles.done" => "Done",
        "profiles.stay_signed_in" => "Stay signed in",
        "profiles.add" => "Add Profile",
        "profiles.settings" => "Settings",
        "profiles.sign_out" => "Sign Out",
        "profiles.edit" => "Edit Profile",
        "profiles.delete" => "Delete Profile",
        "profiles.kids" => "Kids",
        "onboarding.title" => "Pick 3+ you love",
        "onboarding.subtitle" => "We'll build your home feed around your taste.",
        "onboarding.skip" => "Skip for now",
        "onboarding.continue" => "Continue",
        "onboarding.ready" => "Ready to personalize",
        "onboarding.pick_more" => "Pick a few more to personalize",

        // Browse & Detail
        "browse.title" => "Browse",
        "browse.sort_by" => "Sort by",
        "browse.all_genres" => "All Genres",
        "browse.no_results" => "No titles found",
        "browse.trending" => "Trending",
        "browse.popular" => "Popular",
        "browse.top_rated" => "Top Rated",
        "browse.newest" => "Newest",
        "detail.play" => "Play",
        "detail.resume" => "Resume",
        "detail.more_info" => "More Info",
        "detail.my_list" => "My List",
        "detail.in_list" => "In My List",
        "detail.back" => "Back",
        "detail.episodes" => "Episodes",
        "detail.cast" => "Cast",
        "detail.similar" => "More Like This",

        _ => return None,
    })
}

fn tr_id(key: &str) -> Option<&'static str> {
    Some(match key {
        // Navbar
        "nav.home" => "Beranda",
        "nav.tv_shows" => "Acara TV",
        "nav.movies" => "Film",
        "nav.anime" => "Anime",
        "nav.my_list" => "Daftar Saya",
        "nav.genres" => "Genre",
        "nav.search_placeholder" => "Judul, pemeran, genre...",
        "nav.settings" => "Pengaturan",

        // Settings
        "settings.title" => "Pengaturan",
        "settings.search" => "Cari pengaturan",
        "settings.save_changes" => "Simpan Perubahan",
        "settings.reset_defaults" => "Kembalikan Bawaan",
        "settings.saved" => "Pengaturan disimpan",
        "settings.reset_done" => "Pengaturan dikembalikan ke bawaan",
        "settings.cat.account" => "Akun & profil",
        "settings.cat.playback" => "Pemutaran",
        "settings.cat.languages" => "Bahasa",
        "settings.cat.sources" => "Sumber & pustaka",
        "settings.cat.appearance" => "Tampilan",
        "settings.cat.controls" => "Kontrol & pintasan",
        "settings.cat.system" => "Sistem & tembolok",
        "settings.cat.updates" => "Pembaruan & diagnostik",
        "settings.app_language" => "Bahasa aplikasi",
        "settings.app_language_desc" => "Bahasa tampilan untuk menu, pengaturan, dan label.",
        "settings.audio_language" => "Bahasa audio utama",
        "settings.subtitle_language" => "Bahasa takarir utama",
        "settings.accent_color" => "Warna aksen",
        "settings.surface_theme" => "Tema latar",
        "settings.reduced_motion" => "Kurangi animasi",
        "settings.switch_edit" => "Ganti / Ubah",

        // Profiles & Onboarding
        "profiles.whos_watching" => "Siapa yang menonton?",
        "profiles.manage" => "Kelola Profil",
        "profiles.done" => "Selesai",
        "profiles.stay_signed_in" => "Tetap masuk",
        "profiles.add" => "Tambah Profil",
        "profiles.settings" => "Pengaturan",
        "profiles.sign_out" => "Keluar",
        "profiles.edit" => "Ubah Profil",
        "profiles.delete" => "Hapus Profil",
        "profiles.kids" => "Anak",
        "onboarding.title" => "Pilih 3+ yang kamu suka",
        "onboarding.subtitle" => "Kami akan menyusun berandamu sesuai seleramu.",
        "onboarding.skip" => "Lewati dulu",
        "onboarding.continue" => "Lanjutkan",
        "onboarding.ready" => "Siap dipersonalisasi",
        "onboarding.pick_more" => "Pilih beberapa lagi untuk personalisasi",

        // Browse & Detail
        "browse.title" => "Jelajahi",
        "browse.sort_by" => "Urutkan",
        "browse.all_genres" => "Semua Genre",
        "browse.no_results" => "Judul tidak ditemukan",
        "browse.trending" => "Sedang Tren",
        "browse.popular" => "Populer",
        "browse.top_rated" => "Rating Tertinggi",
        "browse.newest" => "Terbaru",
        "detail.play" => "Putar",
        "detail.resume" => "Lanjutkan",
        "detail.more_info" => "Info Lengkap",
        "detail.my_list" => "Daftar Saya",
        "detail.in_list" => "Di Daftar Saya",
        "detail.back" => "Kembali",
        "detail.episodes" => "Episode",
        "detail.cast" => "Pemeran",
        "detail.similar" => "Serupa Lainnya",

        _ => return None,
    })
}

fn tr_es(key: &str) -> Option<&'static str> {
    Some(match key {
        // Navbar
        "nav.home" => "Inicio",
        "nav.tv_shows" => "Series",
        "nav.movies" => "Películas",
        "nav.anime" => "Anime",
        "nav.my_list" => "Mi lista",
        "nav.genres" => "Géneros",
        "nav.search_placeholder" => "Títulos, personas, géneros...",
        "nav.settings" => "Configuración",

        // Settings
        "settings.title" => "Configuración",
        "settings.search" => "Buscar configuración",
        "settings.save_changes" => "Guardar cambios",
        "settings.reset_defaults" => "Restablecer valores",
        "settings.saved" => "Configuración guardada",
        "settings.reset_done" => "Valores predeterminados restablecidos",
        "settings.cat.account" => "Cuenta y perfil",
        "settings.cat.playback" => "Reproducción",
        "settings.cat.languages" => "Idiomas",
        "settings.cat.sources" => "Fuentes y biblioteca",
        "settings.cat.appearance" => "Apariencia",
        "settings.cat.controls" => "Controles y atajos",
        "settings.cat.system" => "Sistema y caché",
        "settings.cat.updates" => "Actualizaciones y diagnóstico",
        "settings.app_language" => "Idioma de la aplicación",
        "settings.app_language_desc" => "Idioma de visualización para menús y ajustes.",
        "settings.audio_language" => "Idioma de audio preferido",
        "settings.subtitle_language" => "Idioma de subtítulos preferido",
        "settings.accent_color" => "Color de énfasis",
        "settings.surface_theme" => "Tema de fondo",
        "settings.reduced_motion" => "Movimiento reducido",
        "settings.switch_edit" => "Cambiar / Editar",

        // Profiles & Onboarding
        "profiles.whos_watching" => "¿Quién está viendo?",
        "profiles.manage" => "Administrar perfiles",
        "profiles.done" => "Listo",
        "profiles.stay_signed_in" => "Mantener sesión iniciada",
        "profiles.add" => "Agregar perfil",
        "profiles.settings" => "Configuración",
        "profiles.sign_out" => "Cerrar sesión",
        "profiles.edit" => "Editar perfil",
        "profiles.delete" => "Eliminar perfil",
        "profiles.kids" => "Infantil",
        "onboarding.title" => "Elige 3+ que te encanten",
        "onboarding.subtitle" => "Crearemos tu inicio según tus gustos.",
        "onboarding.skip" => "Omitir por ahora",
        "onboarding.continue" => "Continuar",
        "onboarding.ready" => "Listo para personalizar",
        "onboarding.pick_more" => "Elige algunos más para personalizar",

        // Browse & Detail
        "browse.title" => "Explorar",
        "browse.sort_by" => "Ordenar por",
        "browse.all_genres" => "Todos los géneros",
        "browse.no_results" => "No se encontraron títulos",
        "browse.trending" => "Tendencias",
        "browse.popular" => "Populares",
        "browse.top_rated" => "Mejor valorados",
        "browse.newest" => "Más recientes",
        "detail.play" => "Reproducir",
        "detail.resume" => "Reanudar",
        "detail.more_info" => "Más información",
        "detail.my_list" => "Mi lista",
        "detail.in_list" => "En mi lista",
        "detail.back" => "Volver",
        "detail.episodes" => "Episodios",
        "detail.cast" => "Reparto",
        "detail.similar" => "Títulos similares",

        _ => return None,
    })
}

fn tr_fr(key: &str) -> Option<&'static str> {
    Some(match key {
        // Navbar
        "nav.home" => "Accueil",
        "nav.tv_shows" => "Séries",
        "nav.movies" => "Films",
        "nav.anime" => "Anime",
        "nav.my_list" => "Ma liste",
        "nav.genres" => "Genres",
        "nav.search_placeholder" => "Titres, personnes, genres...",
        "nav.settings" => "Paramètres",

        // Settings
        "settings.title" => "Paramètres",
        "settings.search" => "Rechercher dans les paramètres",
        "settings.save_changes" => "Enregistrer",
        "settings.reset_defaults" => "Réinitialiser",
        "settings.saved" => "Paramètres enregistrés",
        "settings.reset_done" => "Paramètres réinitialisés par défaut",
        "settings.cat.account" => "Compte et configuration",
        "settings.cat.playback" => "Lecture",
        "settings.cat.languages" => "Langues",
        "settings.cat.sources" => "Sources et bibliothèque",
        "settings.cat.appearance" => "Apparence",
        "settings.cat.controls" => "Contrôles et raccourcis",
        "settings.cat.system" => "Système et cache",
        "settings.cat.updates" => "Mises à jour et diagnostics",
        "settings.app_language" => "Langue de l'application",
        "settings.app_language_desc" => "Langue d'affichage des menus et paramètres.",
        "settings.audio_language" => "Langue audio préférée",
        "settings.subtitle_language" => "Langue de sous-titres préférée",
        "settings.accent_color" => "Couleur d'accent",
        "settings.surface_theme" => "Thème de surface",
        "settings.reduced_motion" => "Mouvement réduit",
        "settings.switch_edit" => "Changer / Modifier",

        // Profiles & Onboarding
        "profiles.whos_watching" => "Qui est-ce ?",
        "profiles.manage" => "Gérer les profils",
        "profiles.done" => "Terminé",
        "profiles.stay_signed_in" => "Rester connecté",
        "profiles.add" => "Ajouter un profil",
        "profiles.settings" => "Paramètres",
        "profiles.sign_out" => "Déconnexion",
        "profiles.edit" => "Modifier le profil",
        "profiles.delete" => "Supprimer le profil",
        "profiles.kids" => "Enfants",
        "onboarding.title" => "Choisissez 3+ coups de cœur",
        "onboarding.subtitle" => "Nous personnaliserons votre accueil selon vos goûts.",
        "onboarding.skip" => "Ignorer pour l'instant",
        "onboarding.continue" => "Continuer",
        "onboarding.ready" => "Prêt à personnaliser",
        "onboarding.pick_more" => "Sélectionnez-en d'autres pour personnaliser",

        // Browse & Detail
        "browse.title" => "Parcourir",
        "browse.sort_by" => "Trier par",
        "browse.all_genres" => "Tous les genres",
        "browse.no_results" => "Aucun titre trouvé",
        "browse.trending" => "Tendances",
        "browse.popular" => "Populaires",
        "browse.top_rated" => "Mieux notés",
        "browse.newest" => "Nouveautés",
        "detail.play" => "Lecture",
        "detail.resume" => "Reprendre",
        "detail.more_info" => "Plus d'infos",
        "detail.my_list" => "Ma liste",
        "detail.in_list" => "Dans ma liste",
        "detail.back" => "Retour",
        "detail.episodes" => "Épisodes",
        "detail.cast" => "Distribution",
        "detail.similar" => "Titres similaires",

        _ => return None,
    })
}

fn tr_de(key: &str) -> Option<&'static str> {
    Some(match key {
        // Navbar
        "nav.home" => "Startseite",
        "nav.tv_shows" => "Serien",
        "nav.movies" => "Filme",
        "nav.anime" => "Anime",
        "nav.my_list" => "Meine Liste",
        "nav.genres" => "Genres",
        "nav.search_placeholder" => "Titel, Personen, Genres...",
        "nav.settings" => "Einstellungen",

        // Settings
        "settings.title" => "Einstellungen",
        "settings.search" => "Einstellungen durchsuchen",
        "settings.save_changes" => "Änderungen speichern",
        "settings.reset_defaults" => "Zurücksetzen",
        "settings.saved" => "Einstellungen gespeichert",
        "settings.reset_done" => "Standardeinstellungen wiederhergestellt",
        "settings.cat.account" => "Konto & Einrichtung",
        "settings.cat.playback" => "Wiedergabe",
        "settings.cat.languages" => "Sprachen",
        "settings.cat.sources" => "Quellen & Mediathek",
        "settings.cat.appearance" => "Erscheinungsbild",
        "settings.cat.controls" => "Steuerung & Kürzel",
        "settings.cat.system" => "System & Cache",
        "settings.cat.updates" => "Updates & Diagnose",
        "settings.app_language" => "App-Sprache",
        "settings.app_language_desc" => "Anzeigesprache für Menüs und Einstellungen.",
        "settings.audio_language" => "Bevorzugte Audiosprache",
        "settings.subtitle_language" => "Bevorzugte Untertitelsprache",
        "settings.accent_color" => "Akzentfarbe",
        "settings.surface_theme" => "Oberflächen-Design",
        "settings.reduced_motion" => "Bewegung reduzieren",
        "settings.switch_edit" => "Wechseln / Bearbeiten",

        // Profiles & Onboarding
        "profiles.whos_watching" => "Wer schaut gerade?",
        "profiles.manage" => "Profile verwalten",
        "profiles.done" => "Fertig",
        "profiles.stay_signed_in" => "Angemeldet bleiben",
        "profiles.add" => "Profil hinzufügen",
        "profiles.settings" => "Einstellungen",
        "profiles.sign_out" => "Abmelden",
        "profiles.edit" => "Profil bearbeiten",
        "profiles.delete" => "Profil löschen",
        "profiles.kids" => "Kinder",
        "onboarding.title" => "Wähle 3+ Favoriten",
        "onboarding.subtitle" => "Wir stellen deine Startseite nach deinem Geschmack zusammen.",
        "onboarding.skip" => "Vorerst überspringen",
        "onboarding.continue" => "Weiter",
        "onboarding.ready" => "Bereit zur Personalisierung",
        "onboarding.pick_more" => "Wähle noch ein paar Titel aus",

        // Browse & Detail
        "browse.title" => "Entdecken",
        "browse.sort_by" => "Sortieren nach",
        "browse.all_genres" => "Alle Genres",
        "browse.no_results" => "Keine Titel gefunden",
        "browse.trending" => "Im Trend",
        "browse.popular" => "Beliebt",
        "browse.top_rated" => "Bestbewertet",
        "browse.newest" => "Neueste",
        "detail.play" => "Abspielen",
        "detail.resume" => "Fortsetzen",
        "detail.more_info" => "Weitere Infos",
        "detail.my_list" => "Meine Liste",
        "detail.in_list" => "Auf meiner Liste",
        "detail.back" => "Zurück",
        "detail.episodes" => "Folgen",
        "detail.cast" => "Besetzung",
        "detail.similar" => "Ähnliche Titel",

        _ => return None,
    })
}

fn tr_ja(key: &str) -> Option<&'static str> {
    Some(match key {
        // Navbar
        "nav.home" => "ホーム",
        "nav.tv_shows" => "TV番組",
        "nav.movies" => "映画",
        "nav.anime" => "アニメ",
        "nav.my_list" => "マイリスト",
        "nav.genres" => "ジャンル",
        "nav.search_placeholder" => "タイトル、出演者、ジャンル...",
        "nav.settings" => "設定",

        // Settings
        "settings.title" => "設定",
        "settings.search" => "設定を検索",
        "settings.save_changes" => "変更を保存",
        "settings.reset_defaults" => "初期設定に戻す",
        "settings.saved" => "設定を保存しました",
        "settings.reset_done" => "初期設定に戻しました",
        "settings.cat.account" => "アカウントと設定",
        "settings.cat.playback" => "再生",
        "settings.cat.languages" => "言語",
        "settings.cat.sources" => "ソースとライブラリ",
        "settings.cat.appearance" => "外観",
        "settings.cat.controls" => "操作とショートカット",
        "settings.cat.system" => "システムとキャッシュ",
        "settings.cat.updates" => "アップデートと診断",
        "settings.app_language" => "アプリの言語",
        "settings.app_language_desc" => "メニューや設定の表示言語を選択します。",
        "settings.audio_language" => "優先音声言語",
        "settings.subtitle_language" => "優先字幕言語",
        "settings.accent_color" => "アクセントカラー",
        "settings.surface_theme" => "サーフェステーマ",
        "settings.reduced_motion" => "視差効果を減らす",
        "settings.switch_edit" => "切替 / 編集",

        // Profiles & Onboarding
        "profiles.whos_watching" => "どなたが観ますか？",
        "profiles.manage" => "プロフィールの管理",
        "profiles.done" => "完了",
        "profiles.stay_signed_in" => "サインインしたままにする",
        "profiles.add" => "プロフィールを追加",
        "profiles.settings" => "設定",
        "profiles.sign_out" => "サインアウト",
        "profiles.edit" => "プロフィールを編集",
        "profiles.delete" => "プロフィールを削除",
        "profiles.kids" => "キッズ",
        "onboarding.title" => "好きな作品を3つ以上選択",
        "onboarding.subtitle" => "好みに合わせてホーム画面を作成します。",
        "onboarding.skip" => "今はスキップ",
        "onboarding.continue" => "続ける",
        "onboarding.ready" => "パーソナライズ準備完了",
        "onboarding.pick_more" => "もう少し選んでください",

        // Browse & Detail
        "browse.title" => "探す",
        "browse.sort_by" => "並び替え",
        "browse.all_genres" => "すべてのジャンル",
        "browse.no_results" => "タイトルが見つかりません",
        "browse.trending" => "トレンド",
        "browse.popular" => "人気",
        "browse.top_rated" => "高評価",
        "browse.newest" => "新着",
        "detail.play" => "再生",
        "detail.resume" => "続きから再生",
        "detail.more_info" => "詳細情報",
        "detail.my_list" => "マイリスト",
        "detail.in_list" => "マイリスト済み",
        "detail.back" => "戻る",
        "detail.episodes" => "エピソード",
        "detail.cast" => "キャスト",
        "detail.similar" => "関連作品",

        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CORE_KEYS: &[&str] = &[
        "nav.home",
        "nav.tv_shows",
        "nav.movies",
        "nav.anime",
        "nav.my_list",
        "nav.genres",
        "nav.search_placeholder",
        "nav.settings",
        "settings.title",
        "settings.search",
        "settings.save_changes",
        "settings.reset_defaults",
        "settings.saved",
        "settings.reset_done",
        "settings.cat.account",
        "settings.cat.playback",
        "settings.cat.languages",
        "settings.cat.sources",
        "settings.cat.appearance",
        "settings.cat.controls",
        "settings.cat.system",
        "settings.cat.updates",
        "settings.app_language",
        "settings.app_language_desc",
        "settings.audio_language",
        "settings.subtitle_language",
        "settings.accent_color",
        "settings.surface_theme",
        "settings.reduced_motion",
        "settings.switch_edit",
        "profiles.whos_watching",
        "profiles.manage",
        "profiles.done",
        "profiles.stay_signed_in",
        "profiles.add",
        "profiles.settings",
        "profiles.sign_out",
        "profiles.edit",
        "profiles.delete",
        "profiles.kids",
        "onboarding.title",
        "onboarding.subtitle",
        "onboarding.skip",
        "onboarding.continue",
        "onboarding.ready",
        "onboarding.pick_more",
        "browse.title",
        "browse.sort_by",
        "browse.all_genres",
        "browse.no_results",
        "browse.trending",
        "browse.popular",
        "browse.top_rated",
        "browse.newest",
        "detail.play",
        "detail.resume",
        "detail.more_info",
        "detail.my_list",
        "detail.in_list",
        "detail.back",
        "detail.episodes",
        "detail.cast",
        "detail.similar",
    ];

    #[test]
    fn supported_languages_translate_all_core_keys() {
        assert_eq!(SUPPORTED_LANGUAGES.len(), 6);
        assert!(CORE_KEYS.len() >= 55);

        for &(code, native_name) in SUPPORTED_LANGUAGES {
            assert!(!native_name.is_empty());
            for &key in CORE_KEYS {
                let value = tr(code, key);
                assert!(!value.is_empty(), "empty translation for {code}:{key}");
                assert_ne!(value, key, "missing translation for {code}:{key}");
            }
        }
    }

    #[test]
    fn non_english_languages_provide_distinct_translations() {
        assert_eq!(tr("en", "nav.home"), "Home");
        assert_eq!(tr("id", "nav.home"), "Beranda");
        assert_eq!(tr("es", "nav.home"), "Inicio");
        assert_eq!(tr("fr", "nav.home"), "Accueil");
        assert_eq!(tr("de", "nav.home"), "Startseite");
        assert_eq!(tr("ja", "nav.home"), "ホーム");

        assert_eq!(tr("id", "settings.save_changes"), "Simpan Perubahan");
        assert_eq!(tr("es", "profiles.whos_watching"), "¿Quién está viendo?");
        assert_eq!(tr("fr", "detail.play"), "Lecture");
        assert_eq!(tr("de", "onboarding.continue"), "Weiter");
        assert_eq!(tr("ja", "settings.title"), "設定");
    }

    #[test]
    fn unknown_language_and_locale_variants_fallback_cleanly() {
        assert_eq!(tr("xx", "nav.home"), "Home");
        assert_eq!(tr("", "settings.title"), "Settings");
        assert_eq!(tr("id-ID", "nav.home"), "Beranda");
        assert_eq!(tr("JA_jp", "detail.play"), "再生");
        assert_eq!(tr("en", "nonexistent.key"), "nonexistent.key");
        assert_eq!(tr("ja", "nonexistent.key"), "nonexistent.key");
    }
}
