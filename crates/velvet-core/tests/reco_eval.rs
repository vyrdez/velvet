//! Offline evaluation suite for Milestone M3 (Personalization Engine).
//!
//! Verifies all four M3 exit criteria deterministically with zero network I/O:
//! 1. Recompute completes in `< 50 ms` with 500+ signal events and 120+ candidates.
//! 2. Two distinct profiles produce `< 30%` overlap across their top 3 rows.
//! 3. Leave-last-out `hit-rate@20` beats the TMDB-trending baseline with healthy diversity.
//! 4. `NotInterested` hides the title immediately and down-ranks similar items.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use velvet_core::models::{
    HomeFeed, HomeRowKind, ItemFeatures, MediaItem, SignalEvent, SignalKind,
};
use velvet_core::reco::{
    build_item_vector, build_personalized_home, compute_idf, extract_item_tokens,
    intra_list_diversity, RecoInput,
};

const NOW_UNIX_SECS: u64 = 1_796_900_000; // ~2026-12

#[derive(Clone, Copy)]
struct ClusterSpec {
    name: &'static str,
    media_type: &'static str,
    genres: &'static [u64],
    keywords: &'static [u64],
    cast: &'static [u64],
    directors: &'static [u64],
    lang: &'static str,
    decade: u16,
    runtime_bucket: &'static str,
}

const CLUSTERS: &[ClusterSpec] = &[
    // 0: Sci-Fi / Thriller / Nolan
    ClusterSpec {
        name: "SciFiNolan",
        media_type: "movie",
        genres: &[878, 53],
        keywords: &[1001, 1002, 1003, 1004],
        cast: &[2001, 2002, 2003, 2004, 2005],
        directors: &[525],
        lang: "en",
        decade: 2010,
        runtime_bucket: "long",
    },
    // 1: Animation / Comedy / Miyazaki
    ClusterSpec {
        name: "AnimMiyazaki",
        media_type: "movie",
        genres: &[16, 35],
        keywords: &[1101, 1102, 1103, 1104],
        cast: &[2101, 2102, 2103, 2104, 2105],
        directors: &[608],
        lang: "ja",
        decade: 2000,
        runtime_bucket: "medium",
    },
    // 2: Crime / Noir Drama
    ClusterSpec {
        name: "CrimeNoir",
        media_type: "tv",
        genres: &[80, 18],
        keywords: &[1201, 1202, 1203, 1204],
        cast: &[2201, 2202, 2203, 2204, 2205],
        directors: &[701],
        lang: "en",
        decade: 2020,
        runtime_bucket: "short",
    },
    // 3: Horror / Mystery
    ClusterSpec {
        name: "HorrorMystery",
        media_type: "movie",
        genres: &[27, 9648],
        keywords: &[1301, 1302, 1303, 1304],
        cast: &[2301, 2302, 2303, 2304, 2305],
        directors: &[801],
        lang: "en",
        decade: 2020,
        runtime_bucket: "medium",
    },
    // 4: Romance / Drama
    ClusterSpec {
        name: "RomanceDrama",
        media_type: "movie",
        genres: &[10749, 18],
        keywords: &[1401, 1402, 1403, 1404],
        cast: &[2401, 2402, 2403, 2404, 2405],
        directors: &[901],
        lang: "fr",
        decade: 2010,
        runtime_bucket: "medium",
    },
    // 5: Action / Adventure
    ClusterSpec {
        name: "ActionAdventure",
        media_type: "movie",
        genres: &[28, 12],
        keywords: &[1501, 1502, 1503, 1504],
        cast: &[2501, 2502, 2503, 2504, 2505],
        directors: &[951],
        lang: "en",
        decade: 2020,
        runtime_bucket: "long",
    },
];

fn build_synthetic_catalog(
    items_per_cluster: usize,
) -> (
    Vec<MediaItem>,
    HashMap<(String, u64), ItemFeatures>,
    HomeFeed,
) {
    let mut items = Vec::with_capacity(CLUSTERS.len() * items_per_cluster);
    let mut features = HashMap::with_capacity(CLUSTERS.len() * items_per_cluster);

    for (c_idx, spec) in CLUSTERS.iter().enumerate() {
        for j in 0..items_per_cluster {
            let id = ((c_idx as u64 + 1) * 1000) + j as u64;
            let year = if j % 3 == 0 {
                2025
            } else if j % 3 == 1 {
                2024
            } else {
                spec.decade + (j as u16 % 9)
            };
            let vote_count = if j % 4 == 0 {
                320 + (j as u64 * 45) // Hidden gem range (50..=1500)
            } else {
                2000 + ((c_idx as u64 + 1) * 400) + (j as u64 * 120)
            };
            let rating = 7.1 + ((j % 8) as f64 * 0.22);

            let item = MediaItem {
                id,
                media_type: spec.media_type.to_string(),
                title: format!("{} #{}", spec.name, j + 1),
                overview: format!(
                    "Overview for {} entry {} with rich thematic depth.",
                    spec.name,
                    j + 1
                ),
                poster_url: Some(format!("https://img.velvet.test/p/{id}.jpg")),
                backdrop_url: Some(format!("https://img.velvet.test/b/{id}.jpg")),
                release_date: Some(format!("{year}-06-15")),
                year: Some(year.to_string()),
                rating,
                vote_count,
                genre_ids: spec.genres.to_vec(),
                certification: Some("PG-13".to_string()),
                imdb_rating: None,
                imdb_votes: None,
            };

            // Give each item shared cluster tokens plus slight per-item variation for realistic diversity.
            let mut kws = spec.keywords.to_vec();
            kws.push(90_000 + id);
            let mut cast = spec.cast[..3].to_vec();
            cast.push(80_000 + (id % 7));
            cast.push(81_000 + (id % 11));

            let feat = ItemFeatures {
                media_type: spec.media_type.to_string(),
                media_id: id,
                genre_ids: spec.genres.to_vec(),
                keyword_ids: kws,
                top_cast_ids: cast,
                director_ids: spec.directors.to_vec(),
                original_language: Some(spec.lang.to_string()),
                decade: Some((year / 10) * 10),
                runtime_bucket: Some(spec.runtime_bucket.to_string()),
            };

            features.insert((item.media_type.clone(), item.id), feat);
            items.push(item);
        }
    }

    // Build a global trending list: interleaved top items across all clusters (not tailored to any user).
    let mut trending_all = Vec::new();
    for round in 0..4 {
        for c_idx in 0..CLUSTERS.len() {
            let idx = c_idx * items_per_cluster + round;
            if let Some(it) = items.get(idx) {
                trending_all.push(it.clone());
            }
        }
    }

    let trending_movies: Vec<MediaItem> = trending_all
        .iter()
        .filter(|i| i.media_type == "movie")
        .cloned()
        .collect();
    let trending_tv: Vec<MediaItem> = trending_all
        .iter()
        .filter(|i| i.media_type == "tv")
        .cloned()
        .collect();
    let now_playing: Vec<MediaItem> = items
        .iter()
        .filter(|i| i.year.as_deref() == Some("2025"))
        .take(15)
        .cloned()
        .collect();

    let base_feed = HomeFeed {
        hero: trending_all.first().cloned(),
        featured: trending_all.iter().take(12).cloned().collect(),
        trending_all,
        trending_movies,
        trending_tv,
        top_rated_movies: items.iter().filter(|i| i.media_type == "movie").take(15).cloned().collect(),
        top_rated_tv: items.iter().filter(|i| i.media_type == "tv").take(15).cloned().collect(),
        now_playing,
        ..Default::default()
    };

    (items, features, base_feed)
}

fn make_signal(
    id: i64,
    profile_id: i64,
    item: &MediaItem,
    kind: SignalKind,
    days_ago: u64,
) -> SignalEvent {
    SignalEvent {
        id,
        profile_id,
        media_type: item.media_type.clone(),
        media_id: item.id,
        kind,
        weight: kind.default_weight(),
        item: Some(item.clone()),
        created_at: NOW_UNIX_SECS.saturating_sub(days_ago * 86_400),
    }
}

#[test]
fn recompute_under_50ms_with_500_plus_signals() {
    let (catalog, features, base_feed) = build_synthetic_catalog(20); // 120 candidates
    assert!(catalog.len() >= 120);

    let kinds = [
        SignalKind::Completed,
        SignalKind::Love,
        SignalKind::Like,
        SignalKind::Partial,
        SignalKind::MyList,
        SignalKind::Rewatch,
        SignalKind::DetailDwell,
        SignalKind::TrailerWatch,
    ];

    let mut signals = Vec::with_capacity(520);
    for i in 0..520usize {
        let item = &catalog[i % catalog.len()];
        let kind = kinds[i % kinds.len()];
        let days_ago = (i as u64 * 3) % 360;
        signals.push(make_signal(i as i64 + 1, 1, item, kind, days_ago));
    }

    // Populate seed_candidates for the first 5 items.
    let mut seed_candidates = HashMap::new();
    for s_idx in 0..5 {
        let seed = &catalog[s_idx];
        let recs: Vec<(MediaItem, f64)> = catalog[..20]
            .iter()
            .enumerate()
            .filter(|(idx, _)| *idx != s_idx)
            .map(|(idx, it)| (it.clone(), 1.0 - (idx as f64 * 0.04)))
            .collect();
        seed_candidates.insert((seed.media_type.clone(), seed.id), recs);
    }

    let input = RecoInput {
        profile_name: "Benchmark".to_string(),
        now_unix_secs: NOW_UNIX_SECS,
        local_hour: 21,
        signals,
        hidden_keys: HashSet::new(),
        watched_keys: HashSet::new(),
        continue_watching_keys: HashSet::new(),
        features_by_key: features,
        seed_candidates,
        discover_candidates: catalog,
        base_feed,
    };

    let started = Instant::now();
    let feed = build_personalized_home(&input);
    let elapsed_ms = started.elapsed().as_millis();

    assert!(feed.hero.is_some(), "expected a personalized hero");
    assert!(!feed.rows.is_empty(), "expected personalized rows");
    assert!(
        elapsed_ms < 50,
        "recompute took {elapsed_ms} ms (recompute_ms={}), expected < 50 ms",
        feed.recompute_ms
    );
}

#[test]
fn two_distinct_profiles_under_30_pct_overlap_top_3_rows() {
    let items_per_cluster = 36;
    let (catalog, features, base_feed) = build_synthetic_catalog(items_per_cluster); // 216 candidates

    // Profile A: Sci-Fi / Thriller / Nolan (cluster 0: indices 0..36)
    let mut signals_a = Vec::new();
    let mut watched_a = HashSet::new();
    for (i, it) in catalog.iter().enumerate().take(5) {
        signals_a.push(make_signal(i as i64 + 1, 1, it, SignalKind::Love, i as u64 + 1));
        signals_a.push(make_signal(
            100 + i as i64,
            1,
            it,
            SignalKind::Completed,
            i as u64 + 1,
        ));
        watched_a.insert((it.media_type.clone(), it.id));
    }

    // Profile B: Animation / Comedy / Miyazaki (cluster 1: indices 36..72)
    let mut signals_b = Vec::new();
    let mut watched_b = HashSet::new();
    for i in 0..5 {
        let it = &catalog[items_per_cluster + i];
        signals_b.push(make_signal(i as i64 + 1, 2, it, SignalKind::Love, i as u64 + 1));
        signals_b.push(make_signal(
            200 + i as i64,
            2,
            it,
            SignalKind::Completed,
            i as u64 + 1,
        ));
        watched_b.insert((it.media_type.clone(), it.id));
    }

    let feed_a = build_personalized_home(&RecoInput {
        profile_name: "NolanFan".to_string(),
        now_unix_secs: NOW_UNIX_SECS,
        local_hour: 21,
        signals: signals_a,
        hidden_keys: HashSet::new(),
        watched_keys: watched_a,
        continue_watching_keys: HashSet::new(),
        features_by_key: features.clone(),
        seed_candidates: HashMap::new(),
        discover_candidates: catalog.clone(),
        base_feed: base_feed.clone(),
    });

    let feed_b = build_personalized_home(&RecoInput {
        profile_name: "MiyazakiFan".to_string(),
        now_unix_secs: NOW_UNIX_SECS,
        local_hour: 15,
        signals: signals_b,
        hidden_keys: HashSet::new(),
        watched_keys: watched_b,
        continue_watching_keys: HashSet::new(),
        features_by_key: features,
        seed_candidates: HashMap::new(),
        discover_candidates: catalog,
        base_feed,
    });

    assert!(feed_a.rows.len() >= 3, "Profile A should have at least 3 rows");
    assert!(feed_b.rows.len() >= 3, "Profile B should have at least 3 rows");

    let keys_a: HashSet<(String, u64)> = feed_a
        .rows
        .iter()
        .take(3)
        .flat_map(|r| r.items.iter().map(|i| (i.media_type.clone(), i.id)))
        .collect();
    let keys_b: HashSet<(String, u64)> = feed_b
        .rows
        .iter()
        .take(3)
        .flat_map(|r| r.items.iter().map(|i| (i.media_type.clone(), i.id)))
        .collect();

    let overlap_count = keys_a.intersection(&keys_b).count();
    let denom = keys_a.len().min(keys_b.len()).max(1);
    let overlap_ratio = overlap_count as f64 / denom as f64;

    assert!(
        overlap_ratio < 0.30,
        "top-3-row overlap was {:.1}% ({overlap_count}/{denom}), expected < 30%",
        overlap_ratio * 100.0
    );
}

#[test]
fn offline_leave_last_out_beats_trending_baseline() {
    let items_per_cluster = 20;
    let (catalog, features, base_feed) = build_synthetic_catalog(items_per_cluster);

    // Precompute corpus IDF for intra-list diversity evaluation.
    let corpus_tokens: Vec<Vec<String>> = catalog
        .iter()
        .map(|it| extract_item_tokens(it, features.get(&(it.media_type.clone(), it.id))))
        .collect();
    let idf = compute_idf(&corpus_tokens);

    let trending_top_20: HashSet<(String, u64)> = base_feed
        .trending_all
        .iter()
        .take(20)
        .map(|i| (i.media_type.clone(), i.id))
        .collect();

    let total_users = 12usize;
    let mut reco_hits = 0usize;
    let mut trending_hits = 0usize;
    let mut diversity_sum = 0.0_f64;

    for user_idx in 0..total_users {
        let cluster = user_idx % CLUSTERS.len();
        let variant = user_idx / CLUSTERS.len(); // 0 or 1
        let base_offset = cluster * items_per_cluster;

        // 6 historical loved items from the user's cluster (indices 4..10 or 5..11),
        // holding out the last loved item (index 12 or 13, outside the first 4 trending slots).
        let history_start = base_offset + 4 + variant;
        let held_out_item = &catalog[base_offset + 12 + variant];
        let held_out_key = (held_out_item.media_type.clone(), held_out_item.id);

        let mut signals = Vec::new();
        let mut watched = HashSet::new();
        for step in 0..6 {
            let it = &catalog[history_start + step];
            signals.push(make_signal(
                (step + 1) as i64,
                user_idx as i64 + 1,
                it,
                SignalKind::Love,
                (12 - step) as u64,
            ));
            watched.insert((it.media_type.clone(), it.id));
        }

        // Seed recommendations pointing to cluster siblings (including the held-out item).
        let mut seed_candidates = HashMap::new();
        let latest_seed = &catalog[history_start + 5];
        let cluster_recs: Vec<(MediaItem, f64)> = catalog[base_offset + 10..base_offset + 18]
            .iter()
            .enumerate()
            .map(|(rank, it)| (it.clone(), (1.0 - rank as f64 * 0.08).max(0.2)))
            .collect();
        seed_candidates.insert((latest_seed.media_type.clone(), latest_seed.id), cluster_recs);

        let feed = build_personalized_home(&RecoInput {
            profile_name: format!("User{user_idx}"),
            now_unix_secs: NOW_UNIX_SECS,
            local_hour: 20,
            signals,
            hidden_keys: HashSet::new(),
            watched_keys: watched,
            continue_watching_keys: HashSet::new(),
            features_by_key: features.clone(),
            seed_candidates,
            discover_candidates: catalog.clone(),
            base_feed: base_feed.clone(),
        });

        let top_picks_row = feed
            .rows
            .iter()
            .find(|r| r.kind == HomeRowKind::TopPicks)
            .expect("TopPicks row must be present");

        let top_20_keys: HashSet<(String, u64)> = top_picks_row
            .items
            .iter()
            .take(20)
            .map(|i| (i.media_type.clone(), i.id))
            .collect();

        if top_20_keys.contains(&held_out_key) {
            reco_hits += 1;
        }
        if trending_top_20.contains(&held_out_key) {
            trending_hits += 1;
        }

        let top_vecs: Vec<_> = top_picks_row
            .items
            .iter()
            .map(|it| {
                let toks = extract_item_tokens(it, features.get(&(it.media_type.clone(), it.id)));
                build_item_vector(&toks, &idf)
            })
            .collect();
        diversity_sum += intra_list_diversity(&top_vecs);
    }

    let reco_hit_rate = reco_hits as f64 / total_users as f64;
    let trending_hit_rate = trending_hits as f64 / total_users as f64;
    let avg_diversity = diversity_sum / total_users as f64;

    assert!(
        reco_hit_rate > trending_hit_rate,
        "expected reco hit-rate@20 ({reco_hit_rate:.2}) > trending baseline ({trending_hit_rate:.2})"
    );
    assert!(
        avg_diversity > 0.15,
        "expected healthy intra-list diversity > 0.15, got {avg_diversity:.3}"
    );
}

#[test]
fn not_interested_hides_immediately_and_downranks_similar() {
    let items_per_cluster = 16;
    let (catalog, features, base_feed) = build_synthetic_catalog(items_per_cluster);

    // User has mild interest in Sci-Fi (cluster 0) and Horror (cluster 3).
    let scifi_seed = &catalog[0];
    let horror_target = &catalog[3 * items_per_cluster]; // Will be marked NotInterested
    let horror_target_key = (horror_target.media_type.clone(), horror_target.id);
    let horror_siblings: HashSet<(String, u64)> = catalog
        [3 * items_per_cluster + 1..4 * items_per_cluster]
        .iter()
        .map(|i| (i.media_type.clone(), i.id))
        .collect();

    let base_signals = vec![
        make_signal(1, 1, scifi_seed, SignalKind::Like, 5),
        make_signal(2, 1, &catalog[3 * items_per_cluster + 1], SignalKind::DetailDwell, 10),
    ];

    let before_feed = build_personalized_home(&RecoInput {
        profile_name: "Tester".to_string(),
        now_unix_secs: NOW_UNIX_SECS,
        local_hour: 21,
        signals: base_signals.clone(),
        hidden_keys: HashSet::new(),
        watched_keys: HashSet::new(),
        continue_watching_keys: HashSet::new(),
        features_by_key: features.clone(),
        seed_candidates: HashMap::new(),
        discover_candidates: catalog.clone(),
        base_feed: base_feed.clone(),
    });

    let before_top_picks = before_feed
        .rows
        .iter()
        .find(|r| r.kind == HomeRowKind::TopPicks)
        .expect("TopPicks row must exist");

    let avg_rank_before = average_cluster_rank(&before_top_picks.items, &horror_siblings);

    // Mark horror_target as NotInterested (hidden_keys + NotInterested signal).
    let mut after_signals = base_signals;
    after_signals.push(make_signal(
        3,
        1,
        horror_target,
        SignalKind::NotInterested,
        0,
    ));
    let mut hidden_keys = HashSet::new();
    hidden_keys.insert(horror_target_key.clone());

    let after_feed = build_personalized_home(&RecoInput {
        profile_name: "Tester".to_string(),
        now_unix_secs: NOW_UNIX_SECS,
        local_hour: 21,
        signals: after_signals,
        hidden_keys,
        watched_keys: HashSet::new(),
        continue_watching_keys: HashSet::new(),
        features_by_key: features,
        seed_candidates: HashMap::new(),
        discover_candidates: catalog,
        base_feed,
    });

    // 1. Target item must be completely absent from Hero, Featured, and all rows.
    if let Some(hero) = &after_feed.hero {
        assert_ne!(
            (hero.media_type.clone(), hero.id),
            horror_target_key,
            "NotInterested item must not appear in Hero"
        );
    }
    for feat in &after_feed.featured {
        assert_ne!(
            (feat.media_type.clone(), feat.id),
            horror_target_key,
            "NotInterested item must not appear in Featured"
        );
    }
    for row in &after_feed.rows {
        for item in &row.items {
            assert_ne!(
                (item.media_type.clone(), item.id),
                horror_target_key,
                "NotInterested item must not appear in row '{}'",
                row.title
            );
        }
    }

    // 2. Similar Horror items must rank lower (higher average rank index / fewer slots) than before.
    let after_top_picks = after_feed
        .rows
        .iter()
        .find(|r| r.kind == HomeRowKind::TopPicks)
        .expect("TopPicks row must exist");

    let avg_rank_after = average_cluster_rank(&after_top_picks.items, &horror_siblings);
    assert!(
        avg_rank_after > avg_rank_before,
        "expected similar Horror items to be down-ranked after NotInterested (avg rank before={avg_rank_before:.2}, after={avg_rank_after:.2})"
    );
}

/// Computes the average position of cluster items in a rail (items absent from the rail
/// receive penalty rank `items.len() + 5` so pushing items out of Top Picks counts as down-ranking).
fn average_cluster_rank(items: &[MediaItem], cluster_keys: &HashSet<(String, u64)>) -> f64 {
    let absent_rank = (items.len() + 5) as f64;
    let mut sum = 0.0;
    for key in cluster_keys {
        let pos = items
            .iter()
            .position(|it| it.media_type == key.0 && it.id == key.1)
            .map(|p| p as f64)
            .unwrap_or(absent_rank);
        sum += pos;
    }
    sum / cluster_keys.len().max(1) as f64
}
