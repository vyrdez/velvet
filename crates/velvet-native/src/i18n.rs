#![allow(dead_code)]

//! Live multi-language UI localization for Velvet Native.
//!
//! Covers exactly 7 languages (`en`, `es`, `fr`, `id`, `ko`, `ja`, `zh`) with
//! automatic English fallback for unknown or legacy locales (such as `"de"`)
//! and missing keys.

/// Supported Velvet application UI languages (exact 7-language catalog).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AppLanguage {
    #[default]
    En,
    Es,
    Fr,
    Id,
    Ko,
    Ja,
    Zh,
}

impl AppLanguage {
    /// All 7 supported app languages in display order.
    pub const ALL: &'static [AppLanguage] = &[
        Self::En,
        Self::Es,
        Self::Fr,
        Self::Id,
        Self::Ko,
        Self::Ja,
        Self::Zh,
    ];

    /// ISO-639-1 two-letter language code.
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Es => "es",
            Self::Fr => "fr",
            Self::Id => "id",
            Self::Ko => "ko",
            Self::Ja => "ja",
            Self::Zh => "zh",
        }
    }

    /// Native display name for language selectors and dropdowns.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Es => "Español",
            Self::Fr => "Français",
            Self::Id => "Bahasa Indonesia",
            Self::Ko => "한국어",
            Self::Ja => "日本語",
            Self::Zh => "中文",
        }
    }

    /// Parses an ISO language code or locale tag (e.g. `"id-ID"`, `"JA_jp"`, `"zh-CN"`).
    /// Unknown or legacy codes (such as `"de"`) fall back cleanly to `AppLanguage::En`.
    pub fn from_code(code: &str) -> Self {
        let primary = normalize_lang(code);
        if primary.eq_ignore_ascii_case("es") {
            Self::Es
        } else if primary.eq_ignore_ascii_case("fr") {
            Self::Fr
        } else if primary.eq_ignore_ascii_case("id") {
            Self::Id
        } else if primary.eq_ignore_ascii_case("ko") {
            Self::Ko
        } else if primary.eq_ignore_ascii_case("ja") {
            Self::Ja
        } else if primary.eq_ignore_ascii_case("zh") {
            Self::Zh
        } else {
            Self::En
        }
    }

    /// Translates `key` into this language, falling back to English or `key`.
    pub fn tr(self, key: &'static str) -> &'static str {
        tr_lang(self, key)
    }
}

/// Supported UI languages as `(iso_code, native_display_name)` pairs.
pub const SUPPORTED_LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("es", "Español"),
    ("fr", "Français"),
    ("id", "Bahasa Indonesia"),
    ("ko", "한국어"),
    ("ja", "日本語"),
    ("zh", "中文"),
];

/// Normalizes a language tag (e.g. `"id-ID"`, `"JA_jp"`, `" en "`) to its
/// primary ISO-639-1 subtag.
fn normalize_lang(lang: &str) -> &str {
    let trimmed = lang.trim();
    trimmed.split(['-', '_']).next().unwrap_or(trimmed)
}

/// Translates `key` for a resolved [`AppLanguage`], falling back to English
/// when a translation is missing, and returning `key` itself if unknown.
pub fn tr_lang(lang: AppLanguage, key: &'static str) -> &'static str {
    let translated = match lang {
        AppLanguage::En => tr_en(key),
        AppLanguage::Es => tr_es(key),
        AppLanguage::Fr => tr_fr(key),
        AppLanguage::Id => tr_id(key),
        AppLanguage::Ko => tr_ko(key),
        AppLanguage::Ja => tr_ja(key),
        AppLanguage::Zh => tr_zh(key),
    };
    translated.or_else(|| tr_en(key)).unwrap_or(key)
}

/// Translates `key` into the requested `lang`, falling back to English when
/// the language is unsupported or a translation is missing, and returning
/// `key` itself if unknown.
pub fn tr(lang: &str, key: &'static str) -> &'static str {
    tr_lang(AppLanguage::from_code(lang), key)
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

        // Home rows & hero
        "home.continue_watching" => "Continue Watching",
        "home.trending_now" => "Trending Now",
        "home.latest_releases" => "Latest Releases",
        "home.popular_movies" => "Popular Movies",
        "home.popular_tv_shows" => "Popular TV Shows",
        "home.top_rated" => "Top Rated",
        "home.because_you_watched" => "Because You Watched",
        "home.top_picks" => "Top Picks for You",
        "home.my_list" => "My List",

        // Anime filters
        "anime.seasons" => "Seasons",
        "anime.movies" => "Movies",
        "anime.all_years" => "All Years",
        "anime.all_seasons" => "All Seasons",
        "anime.winter" => "Winter",
        "anime.spring" => "Spring",
        "anime.summer" => "Summer",
        "anime.fall" => "Fall",

        // Settings
        "settings.title" => "Settings",
        "settings.search" => "Search settings",
        "settings.save_changes" => "Save Changes",
        "settings.reset_defaults" => "Reset Defaults",
        "settings.saved" => "Settings saved",
        "settings.reset_done" => "Settings reset to defaults",
        "settings.edit_profile" => "Edit profile",
        "settings.switch_user" => "Switch user",
        "settings.active_profile" => "Active profile",
        "settings.cat.account" => "Account & setup",
        "settings.cat.playback" => "Playback",
        "settings.cat.languages" => "Languages",
        "settings.cat.sources" => "Sources & library",
        "settings.cat.appearance" => "Appearance",
        "settings.cat.controls" => "Controls & shortcuts",
        "settings.cat.system" => "System & cache",
        "settings.cat.updates" => "Updates & diagnostics",
        "settings.sub.active_profile" => "Active profile",
        "settings.sub.parental_pin" => "Parental & PIN",
        "settings.sub.taste_onboarding" => "Taste onboarding",
        "settings.sub.when_press_play" => "When you press Play",
        "settings.sub.intros_up_next" => "Intros & Up Next",
        "settings.sub.trailers" => "Trailers",
        "settings.sub.shaders_mpv" => "Shaders & mpv.conf",
        "settings.sub.picture_adjustments" => "Picture adjustments",
        "settings.sub.audio" => "Audio",
        "settings.sub.on_screen_controls" => "On-screen controls",
        "settings.sub.app_track_languages" => "App & track languages",
        "settings.sub.subtitle_priority_sync" => "Subtitle priority & sync",
        "settings.sub.subtitle_style_preview" => "Subtitle style preview",
        "settings.app_language" => "App language",
        "settings.app_language_desc" => "Display language for menus, settings, and labels.",
        "settings.audio_language" => "Preferred audio language",
        "settings.audio_language_desc" => "Configured per profile in Profile Manager.",
        "settings.subtitle_language" => "Preferred subtitle language",
        "settings.subtitle_language_desc" => "Default subtitle language selected automatically when available.",
        "settings.accent_color" => "Accent color",
        "settings.surface_theme" => "Surface theme",
        "settings.reduced_motion" => "Reduced motion",
        "settings.show_anime_tab" => "Show Anime tab",
        "settings.hardware_decoding" => "Hardware Video Decoding",
        "settings.auto_play_next" => "Auto-play Next Episode",
        "settings.switch_edit" => "Switch / Edit",

        // Profiles, Profile Studio & Onboarding
        "profiles.whos_watching" => "Who's watching?",
        "profiles.manage" => "Manage Profiles",
        "profiles.done" => "Done",
        "profiles.cancel" => "Cancel",
        "profiles.save" => "Save",
        "profiles.stay_signed_in" => "Stay signed in",
        "profiles.add" => "Add Profile",
        "profiles.settings" => "Settings",
        "profiles.sign_out" => "Sign Out",
        "profiles.edit" => "Edit Profile",
        "profiles.delete" => "Delete Profile",
        "profiles.security_preferences" => "Security & Preferences",
        "profiles.maturity_rating" => "Maturity Rating",
        "profiles.kids" => "Kids",
        "profiles.adults" => "Adults",
        "profiles.pin_optional" => "Profile PIN (optional)",
        "profiles.interface_language" => "Interface language",
        "profiles.subtitles" => "Subtitles",
        "profiles.audio_track" => "Audio track",
        "profiles.back_to_profile" => "Back to profile",
        "profiles.enter_pin" => "Enter your PIN",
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
        "detail.season" => "Season",
        "detail.now_playing" => "Now Playing",
        "detail.trailer_playing" => "Trailer · Click to pause",
        "detail.trailer_paused" => "Trailer paused · Click to resume",
        "detail.rate_dislike" => "Not for me",
        "detail.rate_like" => "I like this",
        "detail.rate_love" => "Love this!",
        "detail.cast" => "Cast",
        "detail.similar" => "More Like This",

        // Player
        "player.skip_intro" => "Skip Intro",
        "player.up_next" => "Up Next",
        "player.next_episode" => "Next Episode",
        "player.cancel" => "Cancel",
        "player.audio_subtitles" => "Audio & Subtitles",
        "player.paused" => "Paused",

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

        // Home rows & hero
        "home.continue_watching" => "Seguir viendo",
        "home.trending_now" => "Tendencias ahora",
        "home.latest_releases" => "Estrenos recientes",
        "home.popular_movies" => "Películas populares",
        "home.popular_tv_shows" => "Series populares",
        "home.top_rated" => "Mejor valorados",
        "home.because_you_watched" => "Porque viste",
        "home.top_picks" => "Recomendados para ti",
        "home.my_list" => "Mi lista",

        // Anime filters
        "anime.seasons" => "Temporadas",
        "anime.movies" => "Películas",
        "anime.all_years" => "Todos los años",
        "anime.all_seasons" => "Todas las temporadas",
        "anime.winter" => "Invierno",
        "anime.spring" => "Primavera",
        "anime.summer" => "Verano",
        "anime.fall" => "Otoño",

        // Settings
        "settings.title" => "Configuración",
        "settings.search" => "Buscar configuración",
        "settings.save_changes" => "Guardar cambios",
        "settings.reset_defaults" => "Restablecer valores",
        "settings.saved" => "Configuración guardada",
        "settings.reset_done" => "Valores predeterminados restablecidos",
        "settings.edit_profile" => "Editar perfil",
        "settings.switch_user" => "Cambiar de perfil",
        "settings.active_profile" => "Perfil activo",
        "settings.cat.account" => "Cuenta y perfil",
        "settings.cat.playback" => "Reproducción",
        "settings.cat.languages" => "Idiomas",
        "settings.cat.sources" => "Fuentes y biblioteca",
        "settings.cat.appearance" => "Apariencia",
        "settings.cat.controls" => "Controles y atajos",
        "settings.cat.system" => "Sistema y caché",
        "settings.cat.updates" => "Actualizaciones y diagnóstico",
        "settings.sub.active_profile" => "Perfil activo",
        "settings.sub.parental_pin" => "Control parental y PIN",
        "settings.sub.taste_onboarding" => "Preferencias de contenido",
        "settings.sub.when_press_play" => "Al pulsar Reproducir",
        "settings.sub.intros_up_next" => "Intros y A continuación",
        "settings.sub.trailers" => "Tráileres",
        "settings.sub.shaders_mpv" => "Shaders y mpv.conf",
        "settings.sub.picture_adjustments" => "Ajustes de imagen",
        "settings.sub.audio" => "Audio",
        "settings.sub.on_screen_controls" => "Controles en pantalla",
        "settings.sub.app_track_languages" => "Idioma de app y pistas",
        "settings.sub.subtitle_priority_sync" => "Prioridad y sincronización de subtítulos",
        "settings.sub.subtitle_style_preview" => "Estilo de subtítulos",
        "settings.app_language" => "Idioma de la aplicación",
        "settings.app_language_desc" => "Idioma de visualización para menús, ajustes y etiquetas.",
        "settings.audio_language" => "Idioma de audio preferido",
        "settings.audio_language_desc" => "Se configura por perfil en el Administrador de perfiles.",
        "settings.subtitle_language" => "Idioma de subtítulos preferido",
        "settings.subtitle_language_desc" => "Idioma de subtítulos seleccionado automáticamente cuando esté disponible.",
        "settings.accent_color" => "Color de énfasis",
        "settings.surface_theme" => "Tema de fondo",
        "settings.reduced_motion" => "Movimiento reducido",
        "settings.show_anime_tab" => "Mostrar pestaña Anime",
        "settings.hardware_decoding" => "Decodificación de video por hardware",
        "settings.auto_play_next" => "Reproducir siguiente episodio automáticamente",
        "settings.switch_edit" => "Cambiar / Editar",

        // Profiles, Profile Studio & Onboarding
        "profiles.whos_watching" => "¿Quién está viendo?",
        "profiles.manage" => "Administrar perfiles",
        "profiles.done" => "Listo",
        "profiles.cancel" => "Cancelar",
        "profiles.save" => "Guardar",
        "profiles.stay_signed_in" => "Mantener sesión iniciada",
        "profiles.add" => "Agregar perfil",
        "profiles.settings" => "Configuración",
        "profiles.sign_out" => "Cerrar sesión",
        "profiles.edit" => "Editar perfil",
        "profiles.delete" => "Eliminar perfil",
        "profiles.security_preferences" => "Seguridad y preferencias",
        "profiles.maturity_rating" => "Clasificación por edad",
        "profiles.kids" => "Infantil",
        "profiles.adults" => "Adultos",
        "profiles.pin_optional" => "PIN del perfil (opcional)",
        "profiles.interface_language" => "Idioma de la interfaz",
        "profiles.subtitles" => "Subtítulos",
        "profiles.audio_track" => "Pista de audio",
        "profiles.back_to_profile" => "Volver al perfil",
        "profiles.enter_pin" => "Ingresa tu PIN",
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
        "detail.season" => "Temporada",
        "detail.now_playing" => "Reproduciendo ahora",
        "detail.trailer_playing" => "Tráiler · Clic para pausar",
        "detail.trailer_paused" => "Tráiler en pausa · Clic para reanudar",
        "detail.rate_dislike" => "No es para mí",
        "detail.rate_like" => "Me gusta",
        "detail.rate_love" => "¡Me encanta!",
        "detail.cast" => "Reparto",
        "detail.similar" => "Títulos similares",

        // Player
        "player.skip_intro" => "Omitir intro",
        "player.up_next" => "A continuación",
        "player.next_episode" => "Siguiente episodio",
        "player.cancel" => "Cancelar",
        "player.audio_subtitles" => "Audio y subtítulos",
        "player.paused" => "En pausa",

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

        // Home rows & hero
        "home.continue_watching" => "Reprendre la lecture",
        "home.trending_now" => "Tendances actuelles",
        "home.latest_releases" => "Dernières sorties",
        "home.popular_movies" => "Films populaires",
        "home.popular_tv_shows" => "Séries populaires",
        "home.top_rated" => "Les mieux notés",
        "home.because_you_watched" => "Parce que vous avez regardé",
        "home.top_picks" => "Sélection pour vous",
        "home.my_list" => "Ma liste",

        // Anime filters
        "anime.seasons" => "Saisons",
        "anime.movies" => "Films",
        "anime.all_years" => "Toutes les années",
        "anime.all_seasons" => "Toutes les saisons",
        "anime.winter" => "Hiver",
        "anime.spring" => "Printemps",
        "anime.summer" => "Été",
        "anime.fall" => "Automne",

        // Settings
        "settings.title" => "Paramètres",
        "settings.search" => "Rechercher dans les paramètres",
        "settings.save_changes" => "Enregistrer",
        "settings.reset_defaults" => "Réinitialiser",
        "settings.saved" => "Paramètres enregistrés",
        "settings.reset_done" => "Paramètres réinitialisés par défaut",
        "settings.edit_profile" => "Modifier le profil",
        "settings.switch_user" => "Changer de profil",
        "settings.active_profile" => "Profil actif",
        "settings.cat.account" => "Compte et configuration",
        "settings.cat.playback" => "Lecture",
        "settings.cat.languages" => "Langues",
        "settings.cat.sources" => "Sources et bibliothèque",
        "settings.cat.appearance" => "Apparence",
        "settings.cat.controls" => "Contrôles et raccourcis",
        "settings.cat.system" => "Système et cache",
        "settings.cat.updates" => "Mises à jour et diagnostics",
        "settings.sub.active_profile" => "Profil actif",
        "settings.sub.parental_pin" => "Contrôle parental et PIN",
        "settings.sub.taste_onboarding" => "Préférences de contenu",
        "settings.sub.when_press_play" => "Au lancement de la lecture",
        "settings.sub.intros_up_next" => "Intros et À suivre",
        "settings.sub.trailers" => "Bandes-annonces",
        "settings.sub.shaders_mpv" => "Shaders et mpv.conf",
        "settings.sub.picture_adjustments" => "Réglages de l'image",
        "settings.sub.audio" => "Audio",
        "settings.sub.on_screen_controls" => "Contrôles à l'écran",
        "settings.sub.app_track_languages" => "Langues de l'app et pistes",
        "settings.sub.subtitle_priority_sync" => "Priorité et synchro des sous-titres",
        "settings.sub.subtitle_style_preview" => "Style des sous-titres",
        "settings.app_language" => "Langue de l'application",
        "settings.app_language_desc" => "Langue d'affichage des menus, paramètres et libellés.",
        "settings.audio_language" => "Langue audio préférée",
        "settings.audio_language_desc" => "Configurée par profil dans le gestionnaire de profils.",
        "settings.subtitle_language" => "Langue de sous-titres préférée",
        "settings.subtitle_language_desc" => "Langue de sous-titres sélectionnée automatiquement si disponible.",
        "settings.accent_color" => "Couleur d'accent",
        "settings.surface_theme" => "Thème de surface",
        "settings.reduced_motion" => "Mouvement réduit",
        "settings.show_anime_tab" => "Afficher l'onglet Anime",
        "settings.hardware_decoding" => "Décodage vidéo matériel",
        "settings.auto_play_next" => "Lecture automatique de l'épisode suivant",
        "settings.switch_edit" => "Changer / Modifier",

        // Profiles, Profile Studio & Onboarding
        "profiles.whos_watching" => "Qui est-ce ?",
        "profiles.manage" => "Gérer les profils",
        "profiles.done" => "Terminé",
        "profiles.cancel" => "Annuler",
        "profiles.save" => "Enregistrer",
        "profiles.stay_signed_in" => "Rester connecté",
        "profiles.add" => "Ajouter un profil",
        "profiles.settings" => "Paramètres",
        "profiles.sign_out" => "Déconnexion",
        "profiles.edit" => "Modifier le profil",
        "profiles.delete" => "Supprimer le profil",
        "profiles.security_preferences" => "Sécurité et préférences",
        "profiles.maturity_rating" => "Classification d'âge",
        "profiles.kids" => "Enfants",
        "profiles.adults" => "Adultes",
        "profiles.pin_optional" => "Code PIN du profil (facultatif)",
        "profiles.interface_language" => "Langue de l'interface",
        "profiles.subtitles" => "Sous-titres",
        "profiles.audio_track" => "Piste audio",
        "profiles.back_to_profile" => "Retour au profil",
        "profiles.enter_pin" => "Saisissez votre code PIN",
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
        "detail.season" => "Saison",
        "detail.now_playing" => "Lecture en cours",
        "detail.trailer_playing" => "Bande-annonce · Cliquer pour mettre en pause",
        "detail.trailer_paused" => "Bande-annonce en pause · Cliquer pour reprendre",
        "detail.rate_dislike" => "Pas pour moi",
        "detail.rate_like" => "J'aime",
        "detail.rate_love" => "J'adore !",
        "detail.cast" => "Distribution",
        "detail.similar" => "Titres similaires",

        // Player
        "player.skip_intro" => "Ignorer l'intro",
        "player.up_next" => "À suivre",
        "player.next_episode" => "Épisode suivant",
        "player.cancel" => "Annuler",
        "player.audio_subtitles" => "Audio et sous-titres",
        "player.paused" => "En pause",

        _ => return None,
    })
}

fn tr_id(key: &str) -> Option<&'static str> {
    Some(match key {
        // Navbar (natural Indonesian: keep familiar streaming terms)
        "nav.home" => "Home",
        "nav.tv_shows" => "Serial TV",
        "nav.movies" => "Movies",
        "nav.anime" => "Anime",
        "nav.my_list" => "My List",
        "nav.genres" => "Genre",
        "nav.search_placeholder" => "Cari judul, pemeran, genre...",
        "nav.settings" => "Pengaturan",

        // Home rows & hero
        "home.continue_watching" => "Lanjut Nonton",
        "home.trending_now" => "Sedang Tren",
        "home.latest_releases" => "Rilis Terbaru",
        "home.popular_movies" => "Movies Populer",
        "home.popular_tv_shows" => "Serial TV Populer",
        "home.top_rated" => "Rating Tertinggi",
        "home.because_you_watched" => "Karena Kamu Menonton",
        "home.top_picks" => "Pilihan Terbaik untukmu",
        "home.my_list" => "My List",

        // Anime filters
        "anime.seasons" => "Musiman",
        "anime.movies" => "Movies",
        "anime.all_years" => "Semua Tahun",
        "anime.all_seasons" => "Semua Musim",
        "anime.winter" => "Musim Dingin",
        "anime.spring" => "Musim Semi",
        "anime.summer" => "Musim Panas",
        "anime.fall" => "Musim Gugur",

        // Settings
        "settings.title" => "Pengaturan",
        "settings.search" => "Cari pengaturan",
        "settings.save_changes" => "Simpan Perubahan",
        "settings.reset_defaults" => "Reset Default",
        "settings.saved" => "Pengaturan disimpan",
        "settings.reset_done" => "Pengaturan dikembalikan ke default",
        "settings.edit_profile" => "Edit Profil",
        "settings.switch_user" => "Ganti Profil",
        "settings.active_profile" => "Profil Aktif",
        "settings.cat.account" => "Akun & Pengaturan",
        "settings.cat.playback" => "Pemutaran",
        "settings.cat.languages" => "Bahasa",
        "settings.cat.sources" => "Sumber & Library",
        "settings.cat.appearance" => "Tampilan",
        "settings.cat.controls" => "Kontrol & Shortcut",
        "settings.cat.system" => "Sistem & Cache",
        "settings.cat.updates" => "Update & Diagnostik",
        "settings.sub.active_profile" => "Profil Aktif",
        "settings.sub.parental_pin" => "Kontrol Orang Tua & PIN",
        "settings.sub.taste_onboarding" => "Preferensi Tontonan",
        "settings.sub.when_press_play" => "Saat Menekan Putar",
        "settings.sub.intros_up_next" => "Intro & Up Next",
        "settings.sub.trailers" => "Trailer",
        "settings.sub.shaders_mpv" => "Shader & mpv.conf",
        "settings.sub.picture_adjustments" => "Pengaturan Gambar",
        "settings.sub.audio" => "Audio",
        "settings.sub.on_screen_controls" => "Kontrol di Layar",
        "settings.sub.app_track_languages" => "Bahasa Aplikasi & Track",
        "settings.sub.subtitle_priority_sync" => "Prioritas & Sinkronisasi Subtitle",
        "settings.sub.subtitle_style_preview" => "Gaya & Preview Subtitle",
        "settings.app_language" => "Bahasa Aplikasi",
        "settings.app_language_desc" => "Bahasa tampilan untuk menu, pengaturan, dan label.",
        "settings.audio_language" => "Bahasa Audio Utama",
        "settings.audio_language_desc" => "Diatur per profil di Kelola Profil.",
        "settings.subtitle_language" => "Bahasa Subtitle Utama",
        "settings.subtitle_language_desc" => "Bahasa subtitle yang dipilih otomatis saat tersedia.",
        "settings.accent_color" => "Warna Aksen",
        "settings.surface_theme" => "Tema Tampilan",
        "settings.reduced_motion" => "Kurangi Animasi",
        "settings.show_anime_tab" => "Tampilkan Tab Anime",
        "settings.hardware_decoding" => "Hardware Decoding",
        "settings.auto_play_next" => "Auto-play Episode Berikutnya",
        "settings.switch_edit" => "Ganti / Edit",

        // Profiles, Profile Studio & Onboarding
        "profiles.whos_watching" => "Siapa yang menonton?",
        "profiles.manage" => "Kelola Profil",
        "profiles.done" => "Selesai",
        "profiles.cancel" => "Batal",
        "profiles.save" => "Simpan",
        "profiles.stay_signed_in" => "Tetap masuk",
        "profiles.add" => "Tambah Profil",
        "profiles.settings" => "Pengaturan",
        "profiles.sign_out" => "Keluar",
        "profiles.edit" => "Edit Profil",
        "profiles.delete" => "Hapus Profil",
        "profiles.security_preferences" => "Keamanan & Preferensi",
        "profiles.maturity_rating" => "Batas Usia",
        "profiles.kids" => "Anak-anak",
        "profiles.adults" => "Dewasa",
        "profiles.pin_optional" => "PIN Profil (opsional)",
        "profiles.interface_language" => "Bahasa Aplikasi",
        "profiles.subtitles" => "Subtitle",
        "profiles.audio_track" => "Audio",
        "profiles.back_to_profile" => "Kembali ke Profil",
        "profiles.enter_pin" => "Masukkan PIN kamu",
        "onboarding.title" => "Pilih 3+ yang kamu suka",
        "onboarding.subtitle" => "Kami akan menyusun halaman Home sesuai seleramu.",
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
        "detail.resume" => "Lanjut Nonton",
        "detail.more_info" => "Info Selengkapnya",
        "detail.my_list" => "My List",
        "detail.in_list" => "Di My List",
        "detail.back" => "Kembali",
        "detail.episodes" => "Episode",
        "detail.season" => "Season",
        "detail.now_playing" => "Sedang Diputar",
        "detail.trailer_playing" => "Trailer · Klik untuk jeda",
        "detail.trailer_paused" => "Trailer dijeda · Klik untuk lanjut",
        "detail.rate_dislike" => "Kurang cocok",
        "detail.rate_like" => "Suka ini",
        "detail.rate_love" => "Suka banget!",
        "detail.cast" => "Pemeran",
        "detail.similar" => "Mirip dengan Ini",

        // Player
        "player.skip_intro" => "Skip Intro",
        "player.up_next" => "Up Next",
        "player.next_episode" => "Episode Berikutnya",
        "player.cancel" => "Batal",
        "player.audio_subtitles" => "Audio & Subtitle",
        "player.paused" => "Dijeda",

        _ => return None,
    })
}

fn tr_ko(key: &str) -> Option<&'static str> {
    Some(match key {
        // Navbar
        "nav.home" => "홈",
        "nav.tv_shows" => "시리즈",
        "nav.movies" => "영화",
        "nav.anime" => "애니메이션",
        "nav.my_list" => "내가 찜한 리스트",
        "nav.genres" => "장르",
        "nav.search_placeholder" => "제목, 인물, 장르 검색...",
        "nav.settings" => "설정",

        // Home rows & hero
        "home.continue_watching" => "시청 중인 콘텐츠",
        "home.trending_now" => "지금 뜨는 콘텐츠",
        "home.latest_releases" => "최신 공개작",
        "home.popular_movies" => "인기 영화",
        "home.popular_tv_shows" => "인기 시리즈",
        "home.top_rated" => "평점 높은 콘텐츠",
        "home.because_you_watched" => "최근 시청한 작품과 비슷한 콘텐츠",
        "home.top_picks" => "취향 저격 추천작",
        "home.my_list" => "내가 찜한 리스트",

        // Anime filters
        "anime.seasons" => "시즌별",
        "anime.movies" => "극장판",
        "anime.all_years" => "전체 연도",
        "anime.all_seasons" => "전체 분기",
        "anime.winter" => "겨울",
        "anime.spring" => "봄",
        "anime.summer" => "여름",
        "anime.fall" => "가을",

        // Settings
        "settings.title" => "설정",
        "settings.search" => "설정 검색",
        "settings.save_changes" => "변경 사항 저장",
        "settings.reset_defaults" => "기본값으로 재설정",
        "settings.saved" => "설정이 저장되었습니다",
        "settings.reset_done" => "기본 설정으로 복원되었습니다",
        "settings.edit_profile" => "프로필 편집",
        "settings.switch_user" => "프로필 전환",
        "settings.active_profile" => "현재 프로필",
        "settings.cat.account" => "계정 및 설정",
        "settings.cat.playback" => "재생",
        "settings.cat.languages" => "언어",
        "settings.cat.sources" => "소스 및 라이브러리",
        "settings.cat.appearance" => "화면 및 테마",
        "settings.cat.controls" => "컨트롤 및 단축키",
        "settings.cat.system" => "시스템 및 캐시",
        "settings.cat.updates" => "업데이트 및 진단",
        "settings.sub.active_profile" => "현재 프로필",
        "settings.sub.parental_pin" => "자녀 보호 및 PIN",
        "settings.sub.taste_onboarding" => "취향 설정",
        "settings.sub.when_press_play" => "재생 시작 시",
        "settings.sub.intros_up_next" => "오프닝 건너뛰기 및 다음 화",
        "settings.sub.trailers" => "예고편",
        "settings.sub.shaders_mpv" => "셰이더 및 mpv.conf",
        "settings.sub.picture_adjustments" => "화면 조정",
        "settings.sub.audio" => "오디오",
        "settings.sub.on_screen_controls" => "화면 컨트롤",
        "settings.sub.app_track_languages" => "앱 및 트랙 언어",
        "settings.sub.subtitle_priority_sync" => "자막 우선순위 및 싱크",
        "settings.sub.subtitle_style_preview" => "자막 스타일 미리보기",
        "settings.app_language" => "앱 언어",
        "settings.app_language_desc" => "메뉴, 설정 및 레이블에 표시되는 언어입니다.",
        "settings.audio_language" => "선호 오디오 언어",
        "settings.audio_language_desc" => "프로필 관리에서 프로필별로 설정할 수 있습니다.",
        "settings.subtitle_language" => "선호 자막 언어",
        "settings.subtitle_language_desc" => "사용 가능할 때 자동으로 선택되는 기본 자막 언어입니다.",
        "settings.accent_color" => "강조 색상",
        "settings.surface_theme" => "배경 테마",
        "settings.reduced_motion" => "동작 줄이기",
        "settings.show_anime_tab" => "애니메이션 탭 표시",
        "settings.hardware_decoding" => "하드웨어 비디오 디코딩",
        "settings.auto_play_next" => "다음 화 자동 재생",
        "settings.switch_edit" => "전환 / 편집",

        // Profiles, Profile Studio & Onboarding
        "profiles.whos_watching" => "누가 시청하나요?",
        "profiles.manage" => "프로필 관리",
        "profiles.done" => "완료",
        "profiles.cancel" => "취소",
        "profiles.save" => "저장",
        "profiles.stay_signed_in" => "로그인 상태 유지",
        "profiles.add" => "프로필 추가",
        "profiles.settings" => "설정",
        "profiles.sign_out" => "로그아웃",
        "profiles.edit" => "프로필 편집",
        "profiles.delete" => "프로필 삭제",
        "profiles.security_preferences" => "보안 및 환경설정",
        "profiles.maturity_rating" => "시청 등급",
        "profiles.kids" => "키즈",
        "profiles.adults" => "성인",
        "profiles.pin_optional" => "프로필 PIN (선택 사항)",
        "profiles.interface_language" => "인터페이스 언어",
        "profiles.subtitles" => "자막",
        "profiles.audio_track" => "오디오 트랙",
        "profiles.back_to_profile" => "프로필로 돌아가기",
        "profiles.enter_pin" => "PIN을 입력하세요",
        "onboarding.title" => "좋아하는 작품 3개 이상 선택",
        "onboarding.subtitle" => "선택한 취향에 맞춰 홈 화면을 구성해 드립니다.",
        "onboarding.skip" => "나중에 하기",
        "onboarding.continue" => "계속하기",
        "onboarding.ready" => "맞춤 추천 준비 완료",
        "onboarding.pick_more" => "맞춤 추천을 위해 몇 개 더 선택해 주세요",

        // Browse & Detail
        "browse.title" => "둘러보기",
        "browse.sort_by" => "정렬 기준",
        "browse.all_genres" => "모든 장르",
        "browse.no_results" => "검색 결과가 없습니다",
        "browse.trending" => "트렌드",
        "browse.popular" => "인기순",
        "browse.top_rated" => "평점순",
        "browse.newest" => "최신순",
        "detail.play" => "재생",
        "detail.resume" => "이어보기",
        "detail.more_info" => "상세 정보",
        "detail.my_list" => "내가 찜한 리스트",
        "detail.in_list" => "찜한 콘텐츠",
        "detail.back" => "뒤로",
        "detail.episodes" => "에피소드",
        "detail.season" => "시즌",
        "detail.now_playing" => "재생 중",
        "detail.trailer_playing" => "예고편 · 클릭하여 일시정지",
        "detail.trailer_paused" => "예고편 일시정지됨 · 클릭하여 다시 재생",
        "detail.rate_dislike" => "마음에 들지 않음",
        "detail.rate_like" => "좋아요",
        "detail.rate_love" => "최고예요!",
        "detail.cast" => "출연진",
        "detail.similar" => "비슷한 콘텐츠",

        // Player
        "player.skip_intro" => "오프닝 건너뛰기",
        "player.up_next" => "다음 콘텐츠",
        "player.next_episode" => "다음 화",
        "player.cancel" => "취소",
        "player.audio_subtitles" => "오디오 및 자막",
        "player.paused" => "일시정지됨",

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

        // Home rows & hero
        "home.continue_watching" => "視聴中コンテンツ",
        "home.trending_now" => "急上昇中",
        "home.latest_releases" => "新着作品",
        "home.popular_movies" => "人気の映画",
        "home.popular_tv_shows" => "人気のTV番組",
        "home.top_rated" => "高評価作品",
        "home.because_you_watched" => "視聴履歴に基づくおすすめ",
        "home.top_picks" => "あなたへのおすすめ",
        "home.my_list" => "マイリスト",

        // Anime filters
        "anime.seasons" => "シーズン",
        "anime.movies" => "劇場版",
        "anime.all_years" => "すべての年",
        "anime.all_seasons" => "すべてのクール",
        "anime.winter" => "冬",
        "anime.spring" => "春",
        "anime.summer" => "夏",
        "anime.fall" => "秋",

        // Settings
        "settings.title" => "設定",
        "settings.search" => "設定を検索",
        "settings.save_changes" => "変更を保存",
        "settings.reset_defaults" => "初期設定に戻す",
        "settings.saved" => "設定を保存しました",
        "settings.reset_done" => "初期設定に戻しました",
        "settings.edit_profile" => "プロフィールを編集",
        "settings.switch_user" => "プロフィールを切り替え",
        "settings.active_profile" => "現在のプロフィール",
        "settings.cat.account" => "アカウントと設定",
        "settings.cat.playback" => "再生",
        "settings.cat.languages" => "言語",
        "settings.cat.sources" => "ソースとライブラリ",
        "settings.cat.appearance" => "外観",
        "settings.cat.controls" => "操作とショートカット",
        "settings.cat.system" => "システムとキャッシュ",
        "settings.cat.updates" => "アップデートと診断",
        "settings.sub.active_profile" => "現在のプロフィール",
        "settings.sub.parental_pin" => "視聴制限とPIN",
        "settings.sub.taste_onboarding" => "好みの設定",
        "settings.sub.when_press_play" => "再生ボタンを押したとき",
        "settings.sub.intros_up_next" => "イントロと次のエピソード",
        "settings.sub.trailers" => "予告編",
        "settings.sub.shaders_mpv" => "シェーダーとmpv.conf",
        "settings.sub.picture_adjustments" => "画質調整",
        "settings.sub.audio" => "音声",
        "settings.sub.on_screen_controls" => "画面コントロール",
        "settings.sub.app_track_languages" => "アプリとトラックの言語",
        "settings.sub.subtitle_priority_sync" => "字幕の優先順位と同期",
        "settings.sub.subtitle_style_preview" => "字幕スタイルプレビュー",
        "settings.app_language" => "アプリの言語",
        "settings.app_language_desc" => "メニュー、設定、ラベルの表示言語を選択します。",
        "settings.audio_language" => "優先音声言語",
        "settings.audio_language_desc" => "プロフィール管理でプロフィールごとに設定できます。",
        "settings.subtitle_language" => "優先字幕言語",
        "settings.subtitle_language_desc" => "利用可能な場合に自動で選択される字幕言語です。",
        "settings.accent_color" => "アクセントカラー",
        "settings.surface_theme" => "サーフェステーマ",
        "settings.reduced_motion" => "視差効果を減らす",
        "settings.show_anime_tab" => "アニメタブを表示",
        "settings.hardware_decoding" => "ハードウェア動画デコード",
        "settings.auto_play_next" => "次のエピソードを自動再生",
        "settings.switch_edit" => "切替 / 編集",

        // Profiles, Profile Studio & Onboarding
        "profiles.whos_watching" => "どなたが観ますか？",
        "profiles.manage" => "プロフィールの管理",
        "profiles.done" => "完了",
        "profiles.cancel" => "キャンセル",
        "profiles.save" => "保存",
        "profiles.stay_signed_in" => "サインインしたままにする",
        "profiles.add" => "プロフィールを追加",
        "profiles.settings" => "設定",
        "profiles.sign_out" => "サインアウト",
        "profiles.edit" => "プロフィールを編集",
        "profiles.delete" => "プロフィールを削除",
        "profiles.security_preferences" => "セキュリティと環境設定",
        "profiles.maturity_rating" => "視聴制限",
        "profiles.kids" => "キッズ",
        "profiles.adults" => "一般",
        "profiles.pin_optional" => "プロフィールPIN（任意）",
        "profiles.interface_language" => "表示言語",
        "profiles.subtitles" => "字幕",
        "profiles.audio_track" => "音声トラック",
        "profiles.back_to_profile" => "プロフィールに戻る",
        "profiles.enter_pin" => "PINを入力してください",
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
        "detail.season" => "シーズン",
        "detail.now_playing" => "再生中",
        "detail.trailer_playing" => "予告編 · クリックで一時停止",
        "detail.trailer_paused" => "予告編を一時停止中 · クリックで再開",
        "detail.rate_dislike" => "好みではない",
        "detail.rate_like" => "いいね",
        "detail.rate_love" => "最高！",
        "detail.cast" => "キャスト",
        "detail.similar" => "関連作品",

        // Player
        "player.skip_intro" => "イントロをスキップ",
        "player.up_next" => "次の作品",
        "player.next_episode" => "次のエピソード",
        "player.cancel" => "キャンセル",
        "player.audio_subtitles" => "音声と字幕",
        "player.paused" => "一時停止中",

        _ => return None,
    })
}

fn tr_zh(key: &str) -> Option<&'static str> {
    Some(match key {
        // Navbar
        "nav.home" => "首页",
        "nav.tv_shows" => "剧集",
        "nav.movies" => "电影",
        "nav.anime" => "动漫",
        "nav.my_list" => "我的片单",
        "nav.genres" => "类型",
        "nav.search_placeholder" => "搜索片名、演员、类型...",
        "nav.settings" => "设置",

        // Home rows & hero
        "home.continue_watching" => "继续观看",
        "home.trending_now" => "当下热门",
        "home.latest_releases" => "最新上线",
        "home.popular_movies" => "热门电影",
        "home.popular_tv_shows" => "热门剧集",
        "home.top_rated" => "高分佳作",
        "home.because_you_watched" => "因为你看过",
        "home.top_picks" => "为你精选",
        "home.my_list" => "我的片单",

        // Anime filters
        "anime.seasons" => "番剧",
        "anime.movies" => "剧场版",
        "anime.all_years" => "全部年份",
        "anime.all_seasons" => "全部季度",
        "anime.winter" => "冬季",
        "anime.spring" => "春季",
        "anime.summer" => "夏季",
        "anime.fall" => "秋季",

        // Settings
        "settings.title" => "设置",
        "settings.search" => "搜索设置",
        "settings.save_changes" => "保存更改",
        "settings.reset_defaults" => "恢复默认",
        "settings.saved" => "设置已保存",
        "settings.reset_done" => "已恢复默认设置",
        "settings.edit_profile" => "编辑资料",
        "settings.switch_user" => "切换用户",
        "settings.active_profile" => "当前资料",
        "settings.cat.account" => "账户与设置",
        "settings.cat.playback" => "播放",
        "settings.cat.languages" => "语言",
        "settings.cat.sources" => "片源与媒体库",
        "settings.cat.appearance" => "外观",
        "settings.cat.controls" => "控制与快捷键",
        "settings.cat.system" => "系统与缓存",
        "settings.cat.updates" => "更新与诊断",
        "settings.sub.active_profile" => "当前资料",
        "settings.sub.parental_pin" => "家长控制与 PIN",
        "settings.sub.taste_onboarding" => "偏好设置",
        "settings.sub.when_press_play" => "点击播放时",
        "settings.sub.intros_up_next" => "片头与下一集",
        "settings.sub.trailers" => "预告片",
        "settings.sub.shaders_mpv" => "着色器与 mpv.conf",
        "settings.sub.picture_adjustments" => "画面调节",
        "settings.sub.audio" => "音频",
        "settings.sub.on_screen_controls" => "屏幕控制",
        "settings.sub.app_track_languages" => "应用与音轨语言",
        "settings.sub.subtitle_priority_sync" => "字幕优先级与同步",
        "settings.sub.subtitle_style_preview" => "字幕样式预览",
        "settings.app_language" => "应用语言",
        "settings.app_language_desc" => "菜单、设置和界面的显示语言。",
        "settings.audio_language" => "首选音频语言",
        "settings.audio_language_desc" => "在资料管理中按用户资料单独设置。",
        "settings.subtitle_language" => "首选字幕语言",
        "settings.subtitle_language_desc" => "可用时自动选择的默认字幕语言。",
        "settings.accent_color" => "强调色",
        "settings.surface_theme" => "界面主题",
        "settings.reduced_motion" => "减弱动态效果",
        "settings.show_anime_tab" => "显示动漫标签页",
        "settings.hardware_decoding" => "硬件视频解码",
        "settings.auto_play_next" => "自动播放下一集",
        "settings.switch_edit" => "切换 / 编辑",

        // Profiles, Profile Studio & Onboarding
        "profiles.whos_watching" => "谁在观看？",
        "profiles.manage" => "管理资料",
        "profiles.done" => "完成",
        "profiles.cancel" => "取消",
        "profiles.save" => "保存",
        "profiles.stay_signed_in" => "保持登录状态",
        "profiles.add" => "添加资料",
        "profiles.settings" => "设置",
        "profiles.sign_out" => "退出登录",
        "profiles.edit" => "编辑资料",
        "profiles.delete" => "删除资料",
        "profiles.security_preferences" => "安全与偏好",
        "profiles.maturity_rating" => "分级限制",
        "profiles.kids" => "儿童",
        "profiles.adults" => "成人",
        "profiles.pin_optional" => "资料 PIN（可选）",
        "profiles.interface_language" => "界面语言",
        "profiles.subtitles" => "字幕",
        "profiles.audio_track" => "音轨",
        "profiles.back_to_profile" => "返回资料",
        "profiles.enter_pin" => "请输入你的 PIN",
        "onboarding.title" => "选择 3 部以上你喜欢的作品",
        "onboarding.subtitle" => "我们将根据你的口味定制首页推荐。",
        "onboarding.skip" => "暂时跳过",
        "onboarding.continue" => "继续",
        "onboarding.ready" => "个性化推荐已就绪",
        "onboarding.pick_more" => "再选几部以优化推荐",

        // Browse & Detail
        "browse.title" => "浏览",
        "browse.sort_by" => "排序方式",
        "browse.all_genres" => "全部类型",
        "browse.no_results" => "未找到相关影片",
        "browse.trending" => "热门趋势",
        "browse.popular" => "最受欢迎",
        "browse.top_rated" => "评分最高",
        "browse.newest" => "最新上线",
        "detail.play" => "播放",
        "detail.resume" => "继续播放",
        "detail.more_info" => "更多信息",
        "detail.my_list" => "我的片单",
        "detail.in_list" => "已在片单中",
        "detail.back" => "返回",
        "detail.episodes" => "剧集",
        "detail.season" => "季",
        "detail.now_playing" => "正在播放",
        "detail.trailer_playing" => "预告片 · 点击暂停",
        "detail.trailer_paused" => "预告片已暂停 · 点击继续",
        "detail.rate_dislike" => "不感兴趣",
        "detail.rate_like" => "喜欢",
        "detail.rate_love" => "超喜欢！",
        "detail.cast" => "演职员",
        "detail.similar" => "更多类似作品",

        // Player
        "player.skip_intro" => "跳过片头",
        "player.up_next" => "即将播放",
        "player.next_episode" => "下一集",
        "player.cancel" => "取消",
        "player.audio_subtitles" => "音频与字幕",
        "player.paused" => "已暂停",

        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_KEYS: &[&str] = &[
        // Navbar
        "nav.home",
        "nav.tv_shows",
        "nav.movies",
        "nav.anime",
        "nav.my_list",
        "nav.genres",
        "nav.search_placeholder",
        "nav.settings",
        // Home rows & hero
        "home.continue_watching",
        "home.trending_now",
        "home.latest_releases",
        "home.popular_movies",
        "home.popular_tv_shows",
        "home.top_rated",
        "home.because_you_watched",
        "home.top_picks",
        "home.my_list",
        // Anime filters
        "anime.seasons",
        "anime.movies",
        "anime.all_years",
        "anime.all_seasons",
        "anime.winter",
        "anime.spring",
        "anime.summer",
        "anime.fall",
        // Settings
        "settings.title",
        "settings.search",
        "settings.save_changes",
        "settings.reset_defaults",
        "settings.saved",
        "settings.reset_done",
        "settings.edit_profile",
        "settings.switch_user",
        "settings.active_profile",
        "settings.cat.account",
        "settings.cat.playback",
        "settings.cat.languages",
        "settings.cat.sources",
        "settings.cat.appearance",
        "settings.cat.controls",
        "settings.cat.system",
        "settings.cat.updates",
        "settings.sub.active_profile",
        "settings.sub.parental_pin",
        "settings.sub.taste_onboarding",
        "settings.sub.when_press_play",
        "settings.sub.intros_up_next",
        "settings.sub.trailers",
        "settings.sub.shaders_mpv",
        "settings.sub.picture_adjustments",
        "settings.sub.audio",
        "settings.sub.on_screen_controls",
        "settings.sub.app_track_languages",
        "settings.sub.subtitle_priority_sync",
        "settings.sub.subtitle_style_preview",
        "settings.app_language",
        "settings.app_language_desc",
        "settings.audio_language",
        "settings.audio_language_desc",
        "settings.subtitle_language",
        "settings.subtitle_language_desc",
        "settings.accent_color",
        "settings.surface_theme",
        "settings.reduced_motion",
        "settings.show_anime_tab",
        "settings.hardware_decoding",
        "settings.auto_play_next",
        "settings.switch_edit",
        // Profiles, Profile Studio & Onboarding
        "profiles.whos_watching",
        "profiles.manage",
        "profiles.done",
        "profiles.cancel",
        "profiles.save",
        "profiles.stay_signed_in",
        "profiles.add",
        "profiles.settings",
        "profiles.sign_out",
        "profiles.edit",
        "profiles.delete",
        "profiles.security_preferences",
        "profiles.maturity_rating",
        "profiles.kids",
        "profiles.adults",
        "profiles.pin_optional",
        "profiles.interface_language",
        "profiles.subtitles",
        "profiles.audio_track",
        "profiles.back_to_profile",
        "profiles.enter_pin",
        "onboarding.title",
        "onboarding.subtitle",
        "onboarding.skip",
        "onboarding.continue",
        "onboarding.ready",
        "onboarding.pick_more",
        // Browse & Detail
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
        "detail.season",
        "detail.now_playing",
        "detail.trailer_playing",
        "detail.trailer_paused",
        "detail.rate_dislike",
        "detail.rate_like",
        "detail.rate_love",
        "detail.cast",
        "detail.similar",
        // Player
        "player.skip_intro",
        "player.up_next",
        "player.next_episode",
        "player.cancel",
        "player.audio_subtitles",
        "player.paused",
    ];

    #[test]
    fn exact_seven_supported_languages() {
        assert_eq!(AppLanguage::ALL.len(), 7);
        assert_eq!(SUPPORTED_LANGUAGES.len(), 7);

        let codes: Vec<&str> = AppLanguage::ALL.iter().map(|l| l.code()).collect();
        assert_eq!(codes, vec!["en", "es", "fr", "id", "ko", "ja", "zh"]);

        let names: Vec<&str> = AppLanguage::ALL.iter().map(|l| l.display_name()).collect();
        assert_eq!(
            names,
            vec![
                "English",
                "Español",
                "Français",
                "Bahasa Indonesia",
                "한국어",
                "日本語",
                "中文",
            ]
        );

        for (lang, &(code, name)) in AppLanguage::ALL.iter().zip(SUPPORTED_LANGUAGES.iter()) {
            assert_eq!(lang.code(), code);
            assert_eq!(lang.display_name(), name);
            assert_eq!(AppLanguage::from_code(code), *lang);
        }
    }

    #[test]
    fn all_keys_translated_and_non_empty_for_all_seven_languages() {
        for &lang in AppLanguage::ALL {
            assert!(!lang.display_name().is_empty());
            for &key in ALL_KEYS {
                let value = lang.tr(key);
                assert!(!value.is_empty(), "empty translation for {}:{key}", lang.code());
                assert_ne!(value, key, "missing translation for {}:{key}", lang.code());
                assert_eq!(tr(lang.code(), key), value);
            }
        }
    }

    #[test]
    fn natural_translations_per_language() {
        assert_eq!(tr("en", "nav.home"), "Home");
        assert_eq!(tr("es", "nav.home"), "Inicio");
        assert_eq!(tr("fr", "nav.home"), "Accueil");
        assert_eq!(tr("id", "nav.home"), "Home");
        assert_eq!(tr("ko", "nav.home"), "홈");
        assert_eq!(tr("ja", "nav.home"), "ホーム");
        assert_eq!(tr("zh", "nav.home"), "首页");

        // Natural Indonesian checks
        assert_eq!(tr("id", "home.continue_watching"), "Lanjut Nonton");
        assert_eq!(tr("id", "settings.switch_user"), "Ganti Profil");
        assert_eq!(tr("id", "settings.reset_defaults"), "Reset Default");
        assert_eq!(tr("id", "player.skip_intro"), "Skip Intro");
        assert_eq!(tr("id", "profiles.whos_watching"), "Siapa yang menonton?");

        // CJK + European checks
        assert_eq!(tr("es", "profiles.whos_watching"), "¿Quién está viendo?");
        assert_eq!(tr("fr", "detail.play"), "Lecture");
        assert_eq!(tr("ko", "settings.title"), "설정");
        assert_eq!(tr("ja", "settings.title"), "設定");
        assert_eq!(tr("zh", "settings.title"), "设置");
    }

    #[test]
    fn legacy_and_unknown_codes_fallback_cleanly_to_english() {
        assert_eq!(AppLanguage::from_code("de"), AppLanguage::En);
        assert_eq!(AppLanguage::from_code("de-DE"), AppLanguage::En);
        assert_eq!(AppLanguage::from_code("xx"), AppLanguage::En);
        assert_eq!(AppLanguage::from_code(""), AppLanguage::En);

        assert_eq!(tr("de", "nav.home"), "Home");
        assert_eq!(tr("xx", "nav.home"), "Home");
        assert_eq!(tr("", "settings.title"), "Settings");

        // Locale variants normalize properly
        assert_eq!(AppLanguage::from_code("id-ID"), AppLanguage::Id);
        assert_eq!(AppLanguage::from_code("JA_jp"), AppLanguage::Ja);
        assert_eq!(AppLanguage::from_code("ko-KR"), AppLanguage::Ko);
        assert_eq!(AppLanguage::from_code("zh-CN"), AppLanguage::Zh);
        assert_eq!(tr("id-ID", "home.continue_watching"), "Lanjut Nonton");
        assert_eq!(tr("JA_jp", "detail.play"), "再生");
        assert_eq!(tr("en", "nonexistent.key"), "nonexistent.key");
        assert_eq!(tr("ja", "nonexistent.key"), "nonexistent.key");
    }
}
