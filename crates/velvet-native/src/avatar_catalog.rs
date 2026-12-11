//! Bundled studio avatar catalog for Velvet profiles.
//!
//! All 56 studio avatars (256x256 RGBA PNGs across 9 categories) are embedded
//! directly into the binary via `include_bytes!` so the Profile Studio works
//! completely offline with zero runtime filesystem dependencies.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvatarCategory {
    All,
    People,
    Face,
    Misc,
    Animals,
    Space,
    Elements,
    Manga,
    Kawaii,
    Cats,
}

impl AvatarCategory {
    pub const ALL_TABS: &'static [Self] = &[
        Self::All,
        Self::People,
        Self::Face,
        Self::Misc,
        Self::Animals,
        Self::Space,
        Self::Elements,
        Self::Manga,
        Self::Kawaii,
        Self::Cats,
    ];

    pub const GROUPS: &'static [Self] = &[
        Self::People,
        Self::Face,
        Self::Misc,
        Self::Animals,
        Self::Space,
        Self::Elements,
        Self::Manga,
        Self::Kawaii,
        Self::Cats,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::People => "People",
            Self::Face => "Face",
            Self::Misc => "Misc",
            Self::Animals => "Animals",
            Self::Space => "Space",
            Self::Elements => "Elements",
            Self::Manga => "Manga",
            Self::Kawaii => "Kawaii",
            Self::Cats => "Cats",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AvatarEntry {
    pub id: &'static str,
    pub label: &'static str,
    pub category: AvatarCategory,
    pub tags: &'static [&'static str],
    pub default_bg_hex: &'static str,
    pub png_bytes: &'static [u8],
}

/// Profile accent colors available in the Profile Studio.
pub const PROFILE_COLORS: &[&str] = &[
    "#38bdf8",
    "#60a5fa",
    "#a78bfa",
    "#f472b6",
    "#fb7185",
    "#fb923c",
    "#facc15",
    "#84cc16",
    "#34d399",
    "#22d3ee",
];

/// Background color swatches offered in the Profile Studio avatar customizer.
pub const AVATAR_BG_SWATCHES: &[(&str, Option<&str>)] = &[
    ("Default", None),
    ("Paper", Some("#f4f4f5")),
    ("Sky", Some("#7dd3fc")),
    ("Mint", Some("#86efac")),
    ("Butter", Some("#fde047")),
    ("Peach", Some("#fdba74")),
    ("Blush", Some("#f9a8d4")),
    ("Lavender", Some("#c4b5fd")),
    ("Midnight", Some("#1e1b4b")),
];

pub const AVATAR_CATALOG: &[AvatarEntry] = &[
    // --- People (10) ---
    AvatarEntry {
        id: "p-1",
        label: "Person 1",
        category: AvatarCategory::People,
        tags: &["people", "person", "puffs", "sage", "portrait"],
        default_bg_hex: "#f1f5f9",
        png_bytes: include_bytes!("../../../assets/avatars/p-1.png"),
    },
    AvatarEntry {
        id: "p-2",
        label: "Person 2",
        category: AvatarCategory::People,
        tags: &["people", "person", "beard", "brown", "portrait"],
        default_bg_hex: "#f1f5f9",
        png_bytes: include_bytes!("../../../assets/avatars/p-2.png"),
    },
    AvatarEntry {
        id: "p-3",
        label: "Person 3",
        category: AvatarCategory::People,
        tags: &["people", "person", "fade", "yellow", "portrait"],
        default_bg_hex: "#f1f5f9",
        png_bytes: include_bytes!("../../../assets/avatars/p-3.png"),
    },
    AvatarEntry {
        id: "p-4",
        label: "Person 4",
        category: AvatarCategory::People,
        tags: &["people", "person", "silver", "curly", "glasses", "violet"],
        default_bg_hex: "#f1f5f9",
        png_bytes: include_bytes!("../../../assets/avatars/p-4.png"),
    },
    AvatarEntry {
        id: "p-5",
        label: "Person 5",
        category: AvatarCategory::People,
        tags: &["people", "person", "pink", "spiky", "sky"],
        default_bg_hex: "#f1f5f9",
        png_bytes: include_bytes!("../../../assets/avatars/p-5.png"),
    },
    AvatarEntry {
        id: "p-6",
        label: "Person 6",
        category: AvatarCategory::People,
        tags: &["people", "person", "hijab", "orange", "blue"],
        default_bg_hex: "#f1f5f9",
        png_bytes: include_bytes!("../../../assets/avatars/p-6.png"),
    },
    AvatarEntry {
        id: "p-7",
        label: "Person 7",
        category: AvatarCategory::People,
        tags: &["people", "person", "bald", "beard", "silver", "red"],
        default_bg_hex: "#f1f5f9",
        png_bytes: include_bytes!("../../../assets/avatars/p-7.png"),
    },
    AvatarEntry {
        id: "p-8",
        label: "Person 8",
        category: AvatarCategory::People,
        tags: &["people", "person", "blonde", "long", "cyan"],
        default_bg_hex: "#f1f5f9",
        png_bytes: include_bytes!("../../../assets/avatars/p-8.png"),
    },
    AvatarEntry {
        id: "p-9",
        label: "Person 9",
        category: AvatarCategory::People,
        tags: &["people", "person", "curly", "glasses", "orange"],
        default_bg_hex: "#f1f5f9",
        png_bytes: include_bytes!("../../../assets/avatars/p-9.png"),
    },
    AvatarEntry {
        id: "p-10",
        label: "Person 10",
        category: AvatarCategory::People,
        tags: &["people", "person", "bob", "purple", "portrait"],
        default_bg_hex: "#f1f5f9",
        png_bytes: include_bytes!("../../../assets/avatars/p-10.png"),
    },

    // --- Face (12) ---
    AvatarEntry {
        id: "f-red",
        label: "Red",
        category: AvatarCategory::Face,
        tags: &["face", "smile", "smiley", "red", "harbor", "gradient"],
        default_bg_hex: "#ef4444",
        png_bytes: include_bytes!("../../../assets/avatars/f-red.png"),
    },
    AvatarEntry {
        id: "f-orange",
        label: "Orange",
        category: AvatarCategory::Face,
        tags: &["face", "smile", "smiley", "orange", "harbor", "gradient"],
        default_bg_hex: "#f97316",
        png_bytes: include_bytes!("../../../assets/avatars/f-orange.png"),
    },
    AvatarEntry {
        id: "f-gold",
        label: "Gold",
        category: AvatarCategory::Face,
        tags: &["face", "smile", "smiley", "gold", "amber", "yellow", "harbor"],
        default_bg_hex: "#f59e0b",
        png_bytes: include_bytes!("../../../assets/avatars/f-gold.png"),
    },
    AvatarEntry {
        id: "f-green",
        label: "Green",
        category: AvatarCategory::Face,
        tags: &["face", "smile", "smiley", "green", "harbor", "gradient"],
        default_bg_hex: "#22c55e",
        png_bytes: include_bytes!("../../../assets/avatars/f-green.png"),
    },
    AvatarEntry {
        id: "f-teal",
        label: "Teal",
        category: AvatarCategory::Face,
        tags: &["face", "smile", "smiley", "teal", "harbor", "gradient"],
        default_bg_hex: "#14b8a6",
        png_bytes: include_bytes!("../../../assets/avatars/f-teal.png"),
    },
    AvatarEntry {
        id: "f-blue",
        label: "Blue",
        category: AvatarCategory::Face,
        tags: &["face", "smile", "smiley", "blue", "harbor", "gradient"],
        default_bg_hex: "#3b82f6",
        png_bytes: include_bytes!("../../../assets/avatars/f-blue.png"),
    },
    AvatarEntry {
        id: "f-indigo",
        label: "Indigo",
        category: AvatarCategory::Face,
        tags: &["face", "smile", "smiley", "indigo", "harbor", "gradient"],
        default_bg_hex: "#6366f1",
        png_bytes: include_bytes!("../../../assets/avatars/f-indigo.png"),
    },
    AvatarEntry {
        id: "f-purple",
        label: "Purple",
        category: AvatarCategory::Face,
        tags: &["face", "smile", "smiley", "purple", "violet", "harbor"],
        default_bg_hex: "#a855f7",
        png_bytes: include_bytes!("../../../assets/avatars/f-purple.png"),
    },
    AvatarEntry {
        id: "f-pink",
        label: "Pink",
        category: AvatarCategory::Face,
        tags: &["face", "smile", "smiley", "pink", "magenta", "harbor"],
        default_bg_hex: "#ec4899",
        png_bytes: include_bytes!("../../../assets/avatars/f-pink.png"),
    },
    AvatarEntry {
        id: "f-rose",
        label: "Rose",
        category: AvatarCategory::Face,
        tags: &["face", "smile", "smiley", "rose", "crimson", "harbor"],
        default_bg_hex: "#f43f5e",
        png_bytes: include_bytes!("../../../assets/avatars/f-rose.png"),
    },
    AvatarEntry {
        id: "f-slate",
        label: "Slate",
        category: AvatarCategory::Face,
        tags: &["face", "smile", "smiley", "slate", "dark", "harbor"],
        default_bg_hex: "#1e3a4c",
        png_bytes: include_bytes!("../../../assets/avatars/f-slate.png"),
    },
    AvatarEntry {
        id: "f-graphite",
        label: "Graphite",
        category: AvatarCategory::Face,
        tags: &["face", "smile", "smiley", "graphite", "charcoal", "noir", "harbor"],
        default_bg_hex: "#3f3f46",
        png_bytes: include_bytes!("../../../assets/avatars/f-graphite.png"),
    },

    // --- Misc (7) ---
    AvatarEntry {
        id: "m-dreamer",
        label: "Dreamer",
        category: AvatarCategory::Misc,
        tags: &["misc", "dreamer", "star", "eyes", "violet"],
        default_bg_hex: "#6d28d9",
        png_bytes: include_bytes!("../../../assets/avatars/m-dreamer.png"),
    },
    AvatarEntry {
        id: "m-rebel",
        label: "Rebel",
        category: AvatarCategory::Misc,
        tags: &["misc", "rebel", "headband", "red", "bold"],
        default_bg_hex: "#dc2626",
        png_bytes: include_bytes!("../../../assets/avatars/m-rebel.png"),
    },
    AvatarEntry {
        id: "m-techie",
        label: "Techie",
        category: AvatarCategory::Misc,
        tags: &["misc", "techie", "visor", "cyan", "cyber", "futuristic"],
        default_bg_hex: "#0d9488",
        png_bytes: include_bytes!("../../../assets/avatars/m-techie.png"),
    },
    AvatarEntry {
        id: "m-zen",
        label: "Zen Master",
        category: AvatarCategory::Misc,
        tags: &["misc", "zen", "halo", "calm", "serene", "mint"],
        default_bg_hex: "#86efac",
        png_bytes: include_bytes!("../../../assets/avatars/m-zen.png"),
    },
    AvatarEntry {
        id: "m-ninja",
        label: "Ninja",
        category: AvatarCategory::Misc,
        tags: &["misc", "ninja", "mask", "stealth", "navy"],
        default_bg_hex: "#1e3a8a",
        png_bytes: include_bytes!("../../../assets/avatars/m-ninja.png"),
    },
    AvatarEntry {
        id: "m-robot",
        label: "Robot",
        category: AvatarCategory::Misc,
        tags: &["misc", "robot", "bot", "android", "antenna", "sci-fi"],
        default_bg_hex: "#0ea5e9",
        png_bytes: include_bytes!("../../../assets/avatars/m-robot.png"),
    },
    AvatarEntry {
        id: "m-wizard",
        label: "Wizard",
        category: AvatarCategory::Misc,
        tags: &["misc", "wizard", "magic", "hat", "beard", "fantasy"],
        default_bg_hex: "#581c87",
        png_bytes: include_bytes!("../../../assets/avatars/m-wizard.png"),
    },

    // --- Animals (7) ---
    AvatarEntry {
        id: "a-lion",
        label: "Brave Lion",
        category: AvatarCategory::Animals,
        tags: &["animals", "lion", "brave", "mane", "amber"],
        default_bg_hex: "#f59e0b",
        png_bytes: include_bytes!("../../../assets/avatars/a-lion.png"),
    },
    AvatarEntry {
        id: "a-koala",
        label: "Cheerful Koala",
        category: AvatarCategory::Animals,
        tags: &["animals", "koala", "cheerful", "cute", "pink"],
        default_bg_hex: "#db2777",
        png_bytes: include_bytes!("../../../assets/avatars/a-koala.png"),
    },
    AvatarEntry {
        id: "a-raccoon",
        label: "Curious Raccoon",
        category: AvatarCategory::Animals,
        tags: &["animals", "raccoon", "curious", "mask", "slate"],
        default_bg_hex: "#334155",
        png_bytes: include_bytes!("../../../assets/avatars/a-raccoon.png"),
    },
    AvatarEntry {
        id: "a-bear",
        label: "Friendly Bear",
        category: AvatarCategory::Animals,
        tags: &["animals", "bear", "friendly", "warm", "gold"],
        default_bg_hex: "#eab308",
        png_bytes: include_bytes!("../../../assets/avatars/a-bear.png"),
    },
    AvatarEntry {
        id: "a-panda",
        label: "Happy Panda",
        category: AvatarCategory::Animals,
        tags: &["animals", "panda", "happy", "bamboo", "emerald"],
        default_bg_hex: "#10b981",
        png_bytes: include_bytes!("../../../assets/avatars/a-panda.png"),
    },
    AvatarEntry {
        id: "a-unicorn",
        label: "Magic Unicorn",
        category: AvatarCategory::Animals,
        tags: &["animals", "unicorn", "magic", "horn", "fantasy", "purple"],
        default_bg_hex: "#a855f7",
        png_bytes: include_bytes!("../../../assets/avatars/a-unicorn.png"),
    },
    AvatarEntry {
        id: "a-owl",
        label: "Mysterious Owl",
        category: AvatarCategory::Animals,
        tags: &["animals", "owl", "mysterious", "night", "wise", "blue"],
        default_bg_hex: "#2563eb",
        png_bytes: include_bytes!("../../../assets/avatars/a-owl.png"),
    },

    // --- Space (4) ---
    AvatarEntry {
        id: "s-astro",
        label: "Astronaut",
        category: AvatarCategory::Space,
        tags: &["space", "astronaut", "helmet", "visor", "explorer"],
        default_bg_hex: "#0f172a",
        png_bytes: include_bytes!("../../../assets/avatars/s-astro.png"),
    },
    AvatarEntry {
        id: "s-alien",
        label: "Alien",
        category: AvatarCategory::Space,
        tags: &["space", "alien", "ufo", "green", "martian"],
        default_bg_hex: "#14532d",
        png_bytes: include_bytes!("../../../assets/avatars/s-alien.png"),
    },
    AvatarEntry {
        id: "s-saturn",
        label: "Saturn",
        category: AvatarCategory::Space,
        tags: &["space", "saturn", "planet", "rings", "cosmos"],
        default_bg_hex: "#1e1b4b",
        png_bytes: include_bytes!("../../../assets/avatars/s-saturn.png"),
    },
    AvatarEntry {
        id: "s-rocket",
        label: "Rocket",
        category: AvatarCategory::Space,
        tags: &["space", "rocket", "launch", "ship", "stars"],
        default_bg_hex: "#172554",
        png_bytes: include_bytes!("../../../assets/avatars/s-rocket.png"),
    },

    // --- Elements (4) ---
    AvatarEntry {
        id: "e-earth",
        label: "Earth",
        category: AvatarCategory::Elements,
        tags: &["elements", "earth", "nature", "leaf", "forest"],
        default_bg_hex: "#14532d",
        png_bytes: include_bytes!("../../../assets/avatars/e-earth.png"),
    },
    AvatarEntry {
        id: "e-fire",
        label: "Fire",
        category: AvatarCategory::Elements,
        tags: &["elements", "fire", "flame", "ember", "heat"],
        default_bg_hex: "#7c2d12",
        png_bytes: include_bytes!("../../../assets/avatars/e-fire.png"),
    },
    AvatarEntry {
        id: "e-electric",
        label: "Electric",
        category: AvatarCategory::Elements,
        tags: &["elements", "electric", "lightning", "bolt", "spark"],
        default_bg_hex: "#422006",
        png_bytes: include_bytes!("../../../assets/avatars/e-electric.png"),
    },
    AvatarEntry {
        id: "e-water",
        label: "Water",
        category: AvatarCategory::Elements,
        tags: &["elements", "water", "drop", "wave", "ocean"],
        default_bg_hex: "#0c4a6e",
        png_bytes: include_bytes!("../../../assets/avatars/e-water.png"),
    },

    // --- Manga (2) ---
    AvatarEntry {
        id: "mg-boy",
        label: "Manga Boy",
        category: AvatarCategory::Manga,
        tags: &["manga", "anime", "boy", "ink", "monochrome"],
        default_bg_hex: "#18181b",
        png_bytes: include_bytes!("../../../assets/avatars/mg-boy.png"),
    },
    AvatarEntry {
        id: "mg-girl",
        label: "Manga Girl",
        category: AvatarCategory::Manga,
        tags: &["manga", "anime", "girl", "ink", "monochrome"],
        default_bg_hex: "#27272a",
        png_bytes: include_bytes!("../../../assets/avatars/mg-girl.png"),
    },

    // --- Kawaii (6) ---
    AvatarEntry {
        id: "k-grumpy",
        label: "Grumpy",
        category: AvatarCategory::Kawaii,
        tags: &["kawaii", "chibi", "grumpy", "pastel", "cute"],
        default_bg_hex: "#fb923c",
        png_bytes: include_bytes!("../../../assets/avatars/k-grumpy.png"),
    },
    AvatarEntry {
        id: "k-shocked",
        label: "Shocked",
        category: AvatarCategory::Kawaii,
        tags: &["kawaii", "chibi", "shocked", "surprised", "pastel"],
        default_bg_hex: "#9d174d",
        png_bytes: include_bytes!("../../../assets/avatars/k-shocked.png"),
    },
    AvatarEntry {
        id: "k-thinking",
        label: "Thinking",
        category: AvatarCategory::Kawaii,
        tags: &["kawaii", "chibi", "thinking", "hmm", "lime"],
        default_bg_hex: "#a3e635",
        png_bytes: include_bytes!("../../../assets/avatars/k-thinking.png"),
    },
    AvatarEntry {
        id: "k-kiss",
        label: "Kiss",
        category: AvatarCategory::Kawaii,
        tags: &["kawaii", "chibi", "kiss", "heart", "teal"],
        default_bg_hex: "#2dd4bf",
        png_bytes: include_bytes!("../../../assets/avatars/k-kiss.png"),
    },
    AvatarEntry {
        id: "k-crying",
        label: "Crying",
        category: AvatarCategory::Kawaii,
        tags: &["kawaii", "chibi", "crying", "tears", "coral"],
        default_bg_hex: "#f87171",
        png_bytes: include_bytes!("../../../assets/avatars/k-crying.png"),
    },
    AvatarEntry {
        id: "k-shy",
        label: "Shy",
        category: AvatarCategory::Kawaii,
        tags: &["kawaii", "chibi", "shy", "blush", "blue"],
        default_bg_hex: "#60a5fa",
        png_bytes: include_bytes!("../../../assets/avatars/k-shy.png"),
    },

    // --- Cats (4) ---
    AvatarEntry {
        id: "c-tabby",
        label: "Plush Tabby",
        category: AvatarCategory::Cats,
        tags: &["cats", "cat", "tabby", "plush", "feline"],
        default_bg_hex: "#292524",
        png_bytes: include_bytes!("../../../assets/avatars/c-tabby.png"),
    },
    AvatarEntry {
        id: "c-blep",
        label: "Midnight Blep",
        category: AvatarCategory::Cats,
        tags: &["cats", "cat", "midnight", "black", "blep", "tongue"],
        default_bg_hex: "#18181b",
        png_bytes: include_bytes!("../../../assets/avatars/c-blep.png"),
    },
    AvatarEntry {
        id: "c-cloud",
        label: "Cloud Grump",
        category: AvatarCategory::Cats,
        tags: &["cats", "cat", "cloud", "fluffy", "grump", "white"],
        default_bg_hex: "#1f2937",
        png_bytes: include_bytes!("../../../assets/avatars/c-cloud.png"),
    },
    AvatarEntry {
        id: "c-headset",
        label: "Silver Cat",
        category: AvatarCategory::Cats,
        tags: &["cats", "cat", "silver", "headset", "gamer", "music"],
        default_bg_hex: "#27272a",
        png_bytes: include_bytes!("../../../assets/avatars/c-headset.png"),
    },
];

/// Maps legacy v1 avatar IDs (such as `"cinema_reel"`) to their closest Studio
/// equivalent so existing saved profiles continue to render cleanly.
fn legacy_avatar_alias(id: &str) -> Option<&'static str> {
    match id {
        // Legacy Cinema -> closest Studio character/face
        "cinema_reel" => Some("f-red"),
        "cinema_clapper" => Some("f-graphite"),
        "cinema_camera" => Some("m-techie"),
        "cinema_popcorn" => Some("f-gold"),
        "cinema_ticket" => Some("f-orange"),
        "cinema_spotlight" => Some("m-dreamer"),
        // Legacy Faces -> Harbor Face tiles / Misc
        "face_classic" => Some("f-blue"),
        "face_noir" => Some("f-graphite"),
        "face_neon" => Some("f-pink"),
        "face_visor" => Some("m-techie"),
        "face_minimal" => Some("f-slate"),
        "face_director" => Some("m-rebel"),
        // Legacy Animals -> Studio Animals
        "animal_fox" => Some("a-raccoon"),
        "animal_owl" => Some("a-owl"),
        "animal_wolf" => Some("a-lion"),
        "animal_bear" => Some("a-bear"),
        "animal_koala" => Some("a-koala"),
        "animal_raven" => Some("a-owl"),
        // Legacy Cats -> Studio Cats
        "cat_midnight" => Some("c-blep"),
        "cat_ginger" => Some("c-tabby"),
        "cat_siamese" => Some("c-cloud"),
        "cat_cyber" => Some("c-headset"),
        "cat_calico" => Some("c-tabby"),
        // Legacy Space -> Studio Space
        "space_astronaut" => Some("s-astro"),
        "space_saturn" => Some("s-saturn"),
        "space_nebula" => Some("s-alien"),
        "space_comet" => Some("s-rocket"),
        "space_moon" => Some("s-saturn"),
        // Prefix fallbacks for any other legacy IDs
        _ if id.starts_with("cinema_") => Some("f-red"),
        _ if id.starts_with("face_") => Some("f-blue"),
        _ if id.starts_with("animal_") => Some("a-bear"),
        _ if id.starts_with("cat_") => Some("c-tabby"),
        _ if id.starts_with("space_") => Some("s-astro"),
        _ => None,
    }
}

/// Finds an avatar by ID, supporting backward-compatible legacy IDs.
pub fn find_avatar(id: &str) -> Option<&'static AvatarEntry> {
    if let Some(entry) = AVATAR_CATALOG.iter().find(|entry| entry.id == id) {
        return Some(entry);
    }
    legacy_avatar_alias(id)
        .and_then(|mapped| AVATAR_CATALOG.iter().find(|entry| entry.id == mapped))
}

/// Filters avatars by category and optional case-insensitive search query
/// (matches against `label`, `id`, and `tags`).
pub fn filter_avatars(category: AvatarCategory, query: &str) -> Vec<&'static AvatarEntry> {
    let q = query.trim().to_ascii_lowercase();
    AVATAR_CATALOG
        .iter()
        .filter(|entry| category == AvatarCategory::All || entry.category == category)
        .filter(|entry| {
            if q.is_empty() {
                return true;
            }
            entry.label.to_ascii_lowercase().contains(&q)
                || entry.id.to_ascii_lowercase().contains(&q)
                || entry.tags.iter().any(|t| t.contains(&q))
        })
        .collect()
}

/// Picks a deterministic pseudo-random avatar ID from a caller-supplied seed
/// (e.g. current timestamp nanos or counter) without requiring the `rand` crate.
pub fn random_avatar_id(seed: u64) -> &'static str {
    let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    let idx = (x as usize) % AVATAR_CATALOG.len();
    AVATAR_CATALOG[idx].id
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

    fn decode_png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
        if bytes.len() < 33 || &bytes[0..8] != PNG_SIGNATURE {
            return None;
        }
        // First chunk must be IHDR (length 13)
        let ihdr_len = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        if ihdr_len != 13 || &bytes[12..16] != b"IHDR" {
            return None;
        }
        let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        // Verify IEND trailer chunk is present near the end
        if !bytes.windows(4).any(|w| w == b"IEND") {
            return None;
        }
        Some((width, height))
    }

    #[test]
    fn catalog_contains_all_56_valid_256px_pngs() {
        assert_eq!(AVATAR_CATALOG.len(), 56);
        let mut seen = HashSet::new();
        for entry in AVATAR_CATALOG {
            assert!(seen.insert(entry.id), "duplicate avatar id: {}", entry.id);
            let dims = decode_png_dimensions(entry.png_bytes);
            assert_eq!(
                dims,
                Some((256, 256)),
                "avatar {} failed PNG header/256x256 validation",
                entry.id
            );
            assert!(
                entry.default_bg_hex.starts_with('#') && entry.default_bg_hex.len() == 7,
                "avatar {} has invalid default_bg_hex: {}",
                entry.id,
                entry.default_bg_hex
            );
        }
    }

    #[test]
    fn all_nine_categories_are_populated_with_expected_counts() {
        assert_eq!(AvatarCategory::ALL_TABS.len(), 10);
        assert_eq!(AvatarCategory::ALL_TABS[0], AvatarCategory::All);
        assert_eq!(AvatarCategory::GROUPS.len(), 9);

        let expected = [
            (AvatarCategory::People, 10),
            (AvatarCategory::Face, 12),
            (AvatarCategory::Misc, 7),
            (AvatarCategory::Animals, 7),
            (AvatarCategory::Space, 4),
            (AvatarCategory::Elements, 4),
            (AvatarCategory::Manga, 2),
            (AvatarCategory::Kawaii, 6),
            (AvatarCategory::Cats, 4),
        ];

        for (category, count) in expected {
            assert!(AvatarCategory::GROUPS.contains(&category));
            let items = filter_avatars(category, "");
            assert_eq!(
                items.len(),
                count,
                "category {:?} expected {} avatars, found {}",
                category,
                count,
                items.len()
            );
        }
    }

    #[test]
    fn profile_colors_and_bg_swatches_match_spec() {
        assert_eq!(PROFILE_COLORS.len(), 10);
        for hex in PROFILE_COLORS {
            assert!(hex.starts_with('#') && hex.len() == 7, "invalid hex: {hex}");
        }

        assert_eq!(AVATAR_BG_SWATCHES.len(), 9);
        assert_eq!(AVATAR_BG_SWATCHES[0], ("Default", None));
        for (label, hex) in &AVATAR_BG_SWATCHES[1..] {
            assert!(!label.is_empty());
            let hex = hex.expect("non-default swatch must have hex");
            assert!(hex.starts_with('#') && hex.len() == 7, "invalid swatch hex: {hex}");
        }
    }

    #[test]
    fn lookup_supports_studio_and_legacy_ids() {
        assert_eq!(find_avatar("p-1").unwrap().label, "Person 1");
        assert_eq!(find_avatar("f-red").unwrap().label, "Red");
        assert_eq!(find_avatar("m-robot").unwrap().label, "Robot");
        assert_eq!(find_avatar("a-unicorn").unwrap().label, "Magic Unicorn");
        assert_eq!(find_avatar("s-astro").unwrap().label, "Astronaut");
        assert_eq!(find_avatar("e-fire").unwrap().label, "Fire");
        assert_eq!(find_avatar("mg-boy").unwrap().label, "Manga Boy");
        assert_eq!(find_avatar("k-shy").unwrap().label, "Shy");
        assert_eq!(find_avatar("c-blep").unwrap().label, "Midnight Blep");

        // Legacy compatibility
        assert!(find_avatar("cinema_reel").is_some());
        assert_eq!(find_avatar("space_astronaut").unwrap().id, "s-astro");
        assert_eq!(find_avatar("animal_koala").unwrap().id, "a-koala");
        assert_eq!(find_avatar("cat_midnight").unwrap().id, "c-blep");
        assert_eq!(find_avatar("face_neon").unwrap().id, "f-pink");

        // Unknown IDs still return None
        assert!(find_avatar("does_not_exist").is_none());
    }

    #[test]
    fn filtering_and_random_picker_work() {
        let cats = filter_avatars(AvatarCategory::Cats, "");
        assert_eq!(cats.len(), 4);

        let search_robot = filter_avatars(AvatarCategory::All, "robot");
        assert_eq!(search_robot.len(), 1);
        assert_eq!(search_robot[0].id, "m-robot");

        let picked = random_avatar_id(42);
        assert!(find_avatar(picked).is_some());
    }
}
