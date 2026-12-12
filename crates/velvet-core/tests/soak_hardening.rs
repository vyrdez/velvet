//! Integration soak test for Milestone M7 (Persistence Hardening & Cache Cleanup).
//!
//! Verifies:
//! 1. Rapid multi-profile store writes (ratings, watchlist, resume points, signals, cache metadata)
//!    stay bounded in DB/WAL size with periodic `checkpoint_wal`.
//! 2. `evict_expired_entries` / `evict_lru_entries` / `clear_cache_root` keep cache size bounded
//!    and leave zero leftover temporary artifacts.
//! 3. Personalization (`build_personalized_home`) and typical store roundtrips stay within `< 50ms`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use velvet_core::cache::{
    cache_size_breakdown, clear_cache_root, evict_expired_entries, evict_lru_entries,
};
use velvet_core::models::{
    HomeFeed, ItemFeatures, MediaItem, SignalKind, UserRating,
};
use velvet_core::profiles::CreateProfileInput;
use velvet_core::reco::{RecoInput, build_personalized_home};
use velvet_core::store::VelvetStore;

fn temp_soak_dir(tag: &str) -> PathBuf {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "velvet_soak_{tag}_{}_{ts}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample_item(id: u64, title: &str, genres: Vec<u64>) -> MediaItem {
    MediaItem {
        id,
        media_type: "movie".to_string(),
        title: title.to_string(),
        overview: "Soak test media item".to_string(),
        poster_url: None,
        backdrop_url: None,
        release_date: Some("2024-06-01".to_string()),
        year: Some("2024".to_string()),
        rating: 8.1,
        vote_count: 1500,
        genre_ids: genres,
        certification: Some("PG-13".to_string()),
        imdb_rating: Some(8.0),
        imdb_votes: Some(120_000),
    }
}

#[test]
fn multi_profile_persistence_and_cache_soak_stays_bounded_and_fast() {
    let root = temp_soak_dir("m7");
    let store_dir = root.join("store");
    let cache_dir = root.join("cache");
    let streams_dir = cache_dir.join("streams");
    let images_dir = cache_dir.join("images");
    fs::create_dir_all(&streams_dir).unwrap();
    fs::create_dir_all(&images_dir).unwrap();

    let catalog: Vec<MediaItem> = (1..=60)
        .map(|i| {
            let genres = match i % 3 {
                0 => vec![878, 12],
                1 => vec![18, 80],
                _ => vec![28, 53],
            };
            sample_item(10_000 + i, &format!("Soak Title {i}"), genres)
        })
        .collect();

    let profile_ids: Vec<i64>;
    {
        let store = VelvetStore::open_in_dir(&store_dir).expect("open store");
        let mut pids = vec![store.list_profiles().unwrap()[0].id];
        for name in ["Cinema", "LateNight", "SciFi"] {
            let created = store
                .create_profile(CreateProfileInput {
                    name: name.to_string(),
                    avatar_id: 1,
                    ..Default::default()
                })
                .expect("create soak profile");
            pids.push(created.id);
        }
        profile_ids = pids;

        // Seed item features & certifications once.
        let mut features_by_key = HashMap::new();
        for item in &catalog {
            let feat = ItemFeatures {
                media_type: item.media_type.clone(),
                media_id: item.id,
                genre_ids: item.genre_ids.clone(),
                keyword_ids: vec![101, 202],
                top_cast_ids: vec![301, 302],
                director_ids: vec![401],
                original_language: Some("en".to_string()),
                decade: Some(2020),
                runtime_bucket: Some("medium".to_string()),
            };
            store.put_cached_item_features(&feat).unwrap();
            store
                .put_cached_certification(&item.media_type, item.id, Some("PG-13"))
                .unwrap();
            features_by_key.insert((item.media_type.clone(), item.id), feat);
        }

        // Rapid multi-profile churn: 160 iterations * 4 profiles = 640+ signal/watch/rating ops.
        let now_base: u64 = 1_796_900_000;
        for step in 0..160u64 {
            for (p_idx, &pid) in profile_ids.iter().enumerate() {
                let item = &catalog[((step as usize) + p_idx * 7) % catalog.len()];
                let pos = ((step % 50) as f64) * 90.0;
                store
                    .record_watch(pid, item, None, None, pos, 5400.0)
                    .unwrap();

                if step % 3 == 0 {
                    let _ = store.toggle_watchlist(pid, item).unwrap();
                }
                let rating = match (step + p_idx as u64) % 4 {
                    0 => Some(UserRating::Love),
                    1 => Some(UserRating::Like),
                    2 => Some(UserRating::NotForMe),
                    _ => None,
                };
                store.set_rating(pid, item, rating).unwrap();
                let signal_kind = match step % 3 {
                    0 => SignalKind::Completed,
                    1 => SignalKind::DetailDwell,
                    _ => SignalKind::TrailerWatch,
                };
                store
                    .record_signal_at(
                        pid,
                        &item.media_type,
                        item.id,
                        signal_kind,
                        Some(item),
                        now_base + step,
                    )
                    .unwrap();
                store
                    .record_source_health(&format!("GRP{}", step % 8), step % 5 != 0, Some(650.0))
                    .unwrap();
            }

            if step % 40 == 39 {
                store.checkpoint_wal(false).unwrap();
            }
        }

        // Measure store roundtrip latency budget (< 50ms) after churn.
        let store_t0 = Instant::now();
        let active_pid = profile_ids[0];
        let _ = store.record_watch(active_pid, &catalog[0], None, None, 1234.0, 5400.0);
        let signals = store.list_signals(active_pid, 600).unwrap();
        let hidden_keys = store.list_hidden_keys(active_pid).unwrap();
        let history = store.get_history(active_pid).unwrap();
        let store_elapsed = store_t0.elapsed();
        assert!(
            store_elapsed < Duration::from_millis(50),
            "store read/write roundtrip exceeded 50ms budget: {store_elapsed:?}"
        );
        assert!(!signals.is_empty());

        // Measure personalized home reco budget (< 50ms) with live store signals.
        let base_feed = HomeFeed {
            trending_all: catalog.iter().take(20).cloned().collect(),
            popular_movies: catalog.iter().skip(20).take(20).cloned().collect(),
            top_rated_movies: catalog.iter().skip(40).take(20).cloned().collect(),
            ..Default::default()
        };

        let watched_keys: HashSet<(String, u64)> = history
            .iter()
            .filter(|h| h.duration_secs > 0.0 && (h.position_secs / h.duration_secs) >= 0.90)
            .map(|h| (h.item.media_type.clone(), h.item.id))
            .collect();

        let reco_input = RecoInput {
            profile_name: "Profile 1".to_string(),
            now_unix_secs: now_base + 1000,
            local_hour: 21,
            signals,
            hidden_keys,
            watched_keys,
            continue_watching_keys: HashSet::new(),
            features_by_key,
            seed_candidates: HashMap::new(),
            discover_candidates: Vec::new(),
            base_feed,
        };
        let reco_t0 = Instant::now();
        let home = build_personalized_home(&reco_input);
        let reco_elapsed = reco_t0.elapsed();
        assert!(
            reco_elapsed < Duration::from_millis(50),
            "build_personalized_home exceeded 50ms budget: {reco_elapsed:?}"
        );
        assert!(!home.rows.is_empty());

        // Checkpoint WAL (TRUNCATE) and verify bounded DB & WAL size.
        store.checkpoint_wal(true).unwrap();
        let db_bytes = fs::metadata(store_dir.join("velvet.db")).unwrap().len();
        let wal_bytes = fs::metadata(store_dir.join("velvet.db-wal"))
            .map(|m| m.len())
            .unwrap_or(0);
        assert_eq!(wal_bytes, 0, "WAL must be truncated to 0 bytes");
        assert!(
            db_bytes < 5 * 1024 * 1024,
            "soak DB grew unexpectedly large: {db_bytes} bytes"
        );
    }

    // Verify zero leftover .bak.tmp artifacts in store_dir and reopen cleanly after Drop.
    let leftover_tmp: Vec<_> = fs::read_dir(&store_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.ends_with(".tmp") || n.ends_with(".bak.tmp"))
        })
        .collect();
    assert!(
        leftover_tmp.is_empty(),
        "unexpected leftover temp files in store_dir: {leftover_tmp:?}"
    );

    let reopened = VelvetStore::open_in_dir(&store_dir).expect("reopen after soak Drop");
    assert_eq!(reopened.list_profiles().unwrap().len(), profile_ids.len());
    drop(reopened);

    // Cache churn: expired entries + LRU cap + full cleanup.
    let protected_stream = streams_dir.join("active_protected_stream.mkv");
    fs::write(&protected_stream, vec![7u8; 4096]).unwrap();

    let expired_time = SystemTime::now() - Duration::from_secs(72 * 3600);
    for i in 0..24 {
        let stream_file = streams_dir.join(format!("seg_{i:02}.bin"));
        let img_file = images_dir.join(format!("poster_{i:02}.jpg"));
        fs::write(&stream_file, vec![1u8; 4096]).unwrap();
        fs::write(&img_file, vec![2u8; 2048]).unwrap();
        if i < 12 {
            fs::OpenOptions::new()
                .write(true)
                .open(&stream_file)
                .unwrap()
                .set_modified(expired_time)
                .unwrap();
            fs::OpenOptions::new()
                .write(true)
                .open(&img_file)
                .unwrap()
                .set_modified(expired_time)
                .unwrap();
        }
    }

    let evicted = evict_expired_entries(&cache_dir, 24).unwrap();
    assert_eq!(evicted, 24, "12 expired streams + 12 expired images must evict");
    assert!(protected_stream.exists());

    // Enforce tight LRU cap on streams (16 KB) while protecting active stream.
    let _freed = evict_lru_entries(&streams_dir, 16 * 1024, &["active_protected".to_string()]);
    let breakdown = cache_size_breakdown(&cache_dir);
    assert!(
        breakdown.streams_bytes <= 16 * 1024,
        "streams cache exceeded cap: {} bytes",
        breakdown.streams_bytes
    );
    assert!(protected_stream.exists());

    // Final full cache clear (zero active streams) leaves zero leftover cache files.
    let _ = clear_cache_root(&cache_dir, &[]);
    let final_breakdown = cache_size_breakdown(&cache_dir);
    assert_eq!(final_breakdown.total_bytes, 0);

    let _ = fs::remove_dir_all(&root);
}
