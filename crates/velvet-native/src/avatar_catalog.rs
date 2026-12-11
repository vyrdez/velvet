#![allow(dead_code)]

//! Bundled categorized profile avatar catalog (28 curated 256×256 RGBA PNGs).

/// Category tabs for browsing and filtering Velvet profile avatars.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvatarCategory {
    All,
    Cinema,
    Faces,
    Animals,
    Cats,
    Space,
}

impl AvatarCategory {
    /// Ordered list of all category tabs shown in the profile avatar picker.
    pub const ALL_TABS: &'static [AvatarCategory] = &[
        AvatarCategory::All,
        AvatarCategory::Cinema,
        AvatarCategory::Faces,
        AvatarCategory::Animals,
        AvatarCategory::Cats,
        AvatarCategory::Space,
    ];

    /// Human-readable display label for the category tab.
    pub fn label(self) -> &'static str {
        match self {
            AvatarCategory::All => "All",
            AvatarCategory::Cinema => "Cinema",
            AvatarCategory::Faces => "Faces",
            AvatarCategory::Animals => "Animals",
            AvatarCategory::Cats => "Cats",
            AvatarCategory::Space => "Space",
        }
    }
}

/// Static metadata and embedded PNG bytes for a single bundled avatar.
#[derive(Debug, Clone, Copy)]
pub struct AvatarEntry {
    pub id: &'static str,
    pub label: &'static str,
    pub category: AvatarCategory,
    pub tags: &'static [&'static str],
    pub default_bg_hex: &'static str,
    pub png_bytes: &'static [u8],
}

/// Eight curated Harbor/cinema background color swatches `(name, hex)`.
pub const AVATAR_BG_SWATCHES: &[(&str, &str)] = &[
    ("Charcoal", "#1c1c24"),
    ("Crimson", "#b91c1c"),
    ("Cobalt", "#1d4ed8"),
    ("Emerald", "#047857"),
    ("Amber", "#b45309"),
    ("Violet", "#6d28d9"),
    ("Rose", "#be123c"),
    ("Slate", "#334155"),
];

/// Complete catalog of 28 embedded 256×256 RGBA PNG avatars across 5 categories.
pub const AVATAR_CATALOG: &[AvatarEntry] = &[
    // --- Cinema (6) ---
    AvatarEntry {
        id: "cinema_reel",
        label: "Film Reel",
        category: AvatarCategory::Cinema,
        tags: &["cinema", "film", "reel", "movie", "35mm", "classic"],
        default_bg_hex: "#1c1c24",
        png_bytes: include_bytes!("../../../assets/avatars/cinema_reel.png"),
    },
    AvatarEntry {
        id: "cinema_clapper",
        label: "Clapperboard",
        category: AvatarCategory::Cinema,
        tags: &["cinema", "clapper", "slate", "director", "action", "movie"],
        default_bg_hex: "#334155",
        png_bytes: include_bytes!("../../../assets/avatars/cinema_clapper.png"),
    },
    AvatarEntry {
        id: "cinema_popcorn",
        label: "Popcorn",
        category: AvatarCategory::Cinema,
        tags: &["cinema", "popcorn", "snack", "theater", "movie", "night"],
        default_bg_hex: "#1d4ed8",
        png_bytes: include_bytes!("../../../assets/avatars/cinema_popcorn.png"),
    },
    AvatarEntry {
        id: "cinema_camera",
        label: "Movie Camera",
        category: AvatarCategory::Cinema,
        tags: &["cinema", "camera", "vintage", "film", "studio", "lens"],
        default_bg_hex: "#b91c1c",
        png_bytes: include_bytes!("../../../assets/avatars/cinema_camera.png"),
    },
    AvatarEntry {
        id: "cinema_ticket",
        label: "Admit One",
        category: AvatarCategory::Cinema,
        tags: &["cinema", "ticket", "premiere", "pass", "gold", "theater"],
        default_bg_hex: "#6d28d9",
        png_bytes: include_bytes!("../../../assets/avatars/cinema_ticket.png"),
    },
    AvatarEntry {
        id: "cinema_spotlight",
        label: "Spotlight",
        category: AvatarCategory::Cinema,
        tags: &["cinema", "spotlight", "stage", "light", "beam", "premiere"],
        default_bg_hex: "#1c1c24",
        png_bytes: include_bytes!("../../../assets/avatars/cinema_spotlight.png"),
    },
    // --- Faces (6) ---
    AvatarEntry {
        id: "face_noir",
        label: "Noir Detective",
        category: AvatarCategory::Faces,
        tags: &["face", "noir", "detective", "fedora", "mystery", "shadow"],
        default_bg_hex: "#334155",
        png_bytes: include_bytes!("../../../assets/avatars/face_noir.png"),
    },
    AvatarEntry {
        id: "face_visor",
        label: "Cyber Visor",
        category: AvatarCategory::Faces,
        tags: &["face", "visor", "scifi", "cyber", "futuristic", "neon"],
        default_bg_hex: "#1d4ed8",
        png_bytes: include_bytes!("../../../assets/avatars/face_visor.png"),
    },
    AvatarEntry {
        id: "face_director",
        label: "Auteur",
        category: AvatarCategory::Faces,
        tags: &["face", "director", "beret", "glasses", "auteur", "cinema"],
        default_bg_hex: "#b45309",
        png_bytes: include_bytes!("../../../assets/avatars/face_director.png"),
    },
    AvatarEntry {
        id: "face_neon",
        label: "Neon Shades",
        category: AvatarCategory::Faces,
        tags: &["face", "neon", "synthwave", "retro", "sunglasses", "pop"],
        default_bg_hex: "#6d28d9",
        png_bytes: include_bytes!("../../../assets/avatars/face_neon.png"),
    },
    AvatarEntry {
        id: "face_classic",
        label: "Classic Portrait",
        category: AvatarCategory::Faces,
        tags: &["face", "classic", "portrait", "friendly", "warm", "person"],
        default_bg_hex: "#047857",
        png_bytes: include_bytes!("../../../assets/avatars/face_classic.png"),
    },
    AvatarEntry {
        id: "face_minimal",
        label: "Minimalist",
        category: AvatarCategory::Faces,
        tags: &["face", "minimal", "bauhaus", "geometric", "modern", "clean"],
        default_bg_hex: "#be123c",
        png_bytes: include_bytes!("../../../assets/avatars/face_minimal.png"),
    },
    // --- Animals (6) ---
    AvatarEntry {
        id: "animal_fox",
        label: "Red Fox",
        category: AvatarCategory::Animals,
        tags: &["animal", "fox", "forest", "orange", "clever", "wildlife"],
        default_bg_hex: "#047857",
        png_bytes: include_bytes!("../../../assets/avatars/animal_fox.png"),
    },
    AvatarEntry {
        id: "animal_owl",
        label: "Night Owl",
        category: AvatarCategory::Animals,
        tags: &["animal", "owl", "bird", "night", "wise", "nocturnal"],
        default_bg_hex: "#1c1c24",
        png_bytes: include_bytes!("../../../assets/avatars/animal_owl.png"),
    },
    AvatarEntry {
        id: "animal_wolf",
        label: "Silver Wolf",
        category: AvatarCategory::Animals,
        tags: &["animal", "wolf", "silver", "wild", "pack", "moon"],
        default_bg_hex: "#1d4ed8",
        png_bytes: include_bytes!("../../../assets/avatars/animal_wolf.png"),
    },
    AvatarEntry {
        id: "animal_bear",
        label: "Grizzly Bear",
        category: AvatarCategory::Animals,
        tags: &["animal", "bear", "forest", "cozy", "brown", "wildlife"],
        default_bg_hex: "#b45309",
        png_bytes: include_bytes!("../../../assets/avatars/animal_bear.png"),
    },
    AvatarEntry {
        id: "animal_raven",
        label: "Midnight Raven",
        category: AvatarCategory::Animals,
        tags: &["animal", "raven", "crow", "bird", "dark", "gothic"],
        default_bg_hex: "#6d28d9",
        png_bytes: include_bytes!("../../../assets/avatars/animal_raven.png"),
    },
    AvatarEntry {
        id: "animal_koala",
        label: "Koala",
        category: AvatarCategory::Animals,
        tags: &["animal", "koala", "cute", "chill", "leaf", "wildlife"],
        default_bg_hex: "#047857",
        png_bytes: include_bytes!("../../../assets/avatars/animal_koala.png"),
    },
    // --- Cats (5) ---
    AvatarEntry {
        id: "cat_midnight",
        label: "Midnight Cat",
        category: AvatarCategory::Cats,
        tags: &["cat", "midnight", "black", "feline", "gold", "kitty"],
        default_bg_hex: "#6d28d9",
        png_bytes: include_bytes!("../../../assets/avatars/cat_midnight.png"),
    },
    AvatarEntry {
        id: "cat_ginger",
        label: "Ginger Tabby",
        category: AvatarCategory::Cats,
        tags: &["cat", "ginger", "orange", "tabby", "feline", "kitty"],
        default_bg_hex: "#047857",
        png_bytes: include_bytes!("../../../assets/avatars/cat_ginger.png"),
    },
    AvatarEntry {
        id: "cat_cyber",
        label: "Cyber Cat",
        category: AvatarCategory::Cats,
        tags: &["cat", "cyber", "neon", "visor", "scifi", "feline"],
        default_bg_hex: "#1c1c24",
        png_bytes: include_bytes!("../../../assets/avatars/cat_cyber.png"),
    },
    AvatarEntry {
        id: "cat_siamese",
        label: "Siamese",
        category: AvatarCategory::Cats,
        tags: &["cat", "siamese", "cream", "blue-eyes", "elegant", "feline"],
        default_bg_hex: "#be123c",
        png_bytes: include_bytes!("../../../assets/avatars/cat_siamese.png"),
    },
    AvatarEntry {
        id: "cat_calico",
        label: "Calico",
        category: AvatarCategory::Cats,
        tags: &["cat", "calico", "spotted", "cute", "feline", "kitty"],
        default_bg_hex: "#334155",
        png_bytes: include_bytes!("../../../assets/avatars/cat_calico.png"),
    },
    // --- Space (5) ---
    AvatarEntry {
        id: "space_saturn",
        label: "Saturn",
        category: AvatarCategory::Space,
        tags: &["space", "saturn", "planet", "rings", "cosmos", "astronomy"],
        default_bg_hex: "#1c1c24",
        png_bytes: include_bytes!("../../../assets/avatars/space_saturn.png"),
    },
    AvatarEntry {
        id: "space_astronaut",
        label: "Astronaut",
        category: AvatarCategory::Space,
        tags: &["space", "astronaut", "helmet", "cosmonaut", "scifi", "explorer"],
        default_bg_hex: "#1d4ed8",
        png_bytes: include_bytes!("../../../assets/avatars/space_astronaut.png"),
    },
    AvatarEntry {
        id: "space_nebula",
        label: "Nebula",
        category: AvatarCategory::Space,
        tags: &["space", "nebula", "galaxy", "stars", "cosmos", "violet"],
        default_bg_hex: "#1c1c24",
        png_bytes: include_bytes!("../../../assets/avatars/space_nebula.png"),
    },
    AvatarEntry {
        id: "space_comet",
        label: "Comet",
        category: AvatarCategory::Space,
        tags: &["space", "comet", "meteor", "shooting-star", "cosmos", "fast"],
        default_bg_hex: "#334155",
        png_bytes: include_bytes!("../../../assets/avatars/space_comet.png"),
    },
    AvatarEntry {
        id: "space_moon",
        label: "Crescent Moon",
        category: AvatarCategory::Space,
        tags: &["space", "moon", "crescent", "night", "lunar", "stars"],
        default_bg_hex: "#6d28d9",
        png_bytes: include_bytes!("../../../assets/avatars/space_moon.png"),
    },
];

/// Look up an avatar entry by its unique ID.
pub fn find_avatar(id: &str) -> Option<&'static AvatarEntry> {
    AVATAR_CATALOG.iter().find(|entry| entry.id == id)
}

/// Filter avatars by category and optional case-insensitive search query
/// (matches `id`, `label`, `category.label()`, or any tag).
pub fn filter_avatars(category: AvatarCategory, query: &str) -> Vec<&'static AvatarEntry> {
    let q = query.trim().to_ascii_lowercase();
    AVATAR_CATALOG
        .iter()
        .filter(|entry| category == AvatarCategory::All || entry.category == category)
        .filter(|entry| {
            if q.is_empty() {
                return true;
            }
            entry.id.to_ascii_lowercase().contains(&q)
                || entry.label.to_ascii_lowercase().contains(&q)
                || entry.category.label().to_ascii_lowercase().contains(&q)
                || entry.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
        })
        .collect()
}

/// Deterministically select a pseudo-random avatar ID from a caller-provided seed.
pub fn random_avatar_id(seed: u64) -> &'static str {
    // SplitMix64 mixing step for uniform distribution across sequential seeds.
    let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    let idx = (z as usize) % AVATAR_CATALOG.len();
    AVATAR_CATALOG[idx].id
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

    #[test]
    fn catalog_has_28_unique_valid_png_avatars() {
        assert_eq!(AVATAR_CATALOG.len(), 28);
        let mut ids = HashSet::new();
        for entry in AVATAR_CATALOG {
            assert!(ids.insert(entry.id), "duplicate avatar id: {}", entry.id);
            assert!(
                entry.png_bytes.len() > 8 && entry.png_bytes[..8] == PNG_MAGIC,
                "invalid PNG magic bytes for {}",
                entry.id
            );
            assert!(
                entry.default_bg_hex.starts_with('#') && entry.default_bg_hex.len() == 7,
                "invalid default_bg_hex for {}",
                entry.id
            );
        }
    }

    #[test]
    fn all_five_categories_are_populated() {
        assert_eq!(filter_avatars(AvatarCategory::Cinema, "").len(), 6);
        assert_eq!(filter_avatars(AvatarCategory::Faces, "").len(), 6);
        assert_eq!(filter_avatars(AvatarCategory::Animals, "").len(), 6);
        assert_eq!(filter_avatars(AvatarCategory::Cats, "").len(), 5);
        assert_eq!(filter_avatars(AvatarCategory::Space, "").len(), 5);
        assert_eq!(filter_avatars(AvatarCategory::All, "").len(), 28);
    }

    #[test]
    fn filter_avatars_supports_category_and_keyword_search() {
        let cyber_all = filter_avatars(AvatarCategory::All, "cyber");
        assert!(cyber_all.iter().any(|e| e.id == "cat_cyber"));
        assert!(cyber_all.iter().any(|e| e.id == "face_visor"));

        let cyber_cats = filter_avatars(AvatarCategory::Cats, "CYBER");
        assert_eq!(cyber_cats.len(), 1);
        assert_eq!(cyber_cats[0].id, "cat_cyber");

        let saturn = filter_avatars(AvatarCategory::Space, "rings");
        assert_eq!(saturn.len(), 1);
        assert_eq!(saturn[0].id, "space_saturn");

        let none = filter_avatars(AvatarCategory::Cinema, "saturn");
        assert!(none.is_empty());
    }

    #[test]
    fn find_and_random_avatar_helpers_work() {
        assert_eq!(find_avatar("cinema_reel").map(|e| e.label), Some("Film Reel"));
        assert!(find_avatar("does_not_exist").is_none());

        for seed in 0..32 {
            let id = random_avatar_id(seed);
            assert!(find_avatar(id).is_some());
        }
        assert_eq!(AVATAR_BG_SWATCHES.len(), 8);
    }
}
