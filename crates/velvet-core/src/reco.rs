//! Pure, deterministic, zero-network hybrid recommendation engine for Velvet.
//!
//! Combines sparse IDF-weighted item feature vectors, 90-day half-life time-decayed
//! profile taste vectors, TMDB recommendation strength, Bayesian rating priors,
//! freshness/recency, context fit, negative-signal penalties, Maximal Marginal
//! Relevance (MMR, `λ = 0.7`), 10% exploration slots, and cross-row deduplication.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

use crate::models::{
    HomeFeed, HomeRow, HomeRowKind, ItemFeatures, MediaItem, PersonalizedHomeFeed, SignalEvent,
    SignalKind,
};

/// Sparse L2-normalized IDF-weighted feature vector keyed by feature token.
pub type FeatureVector = HashMap<String, f64>;

/// Canonical key identifying a media item: `(media_type, media_id)`.
pub type MediaKey = (String, u64);

/// Half-life in days for exponential signal time decay.
pub const SIGNAL_HALF_LIFE_DAYS: f64 = 90.0;

/// Default Maximal Marginal Relevance trade-off parameter (`λ = 0.7`).
pub const DEFAULT_MMR_LAMBDA: f64 = 0.7;

const SECONDS_PER_DAY: f64 = 86_400.0;
const SECONDS_PER_YEAR: u64 = 31_557_600; // 365.25 days

const BAYESIAN_M: f64 = 250.0;
const BAYESIAN_C: f64 = 6.8;

const TOP_PICKS_LIMIT: usize = 36;
const BECAUSE_YOU_WATCHED_MAX_ROWS: usize = 3;
const BECAUSE_YOU_WATCHED_LIMIT: usize = 28;
const TOP_10_LIMIT: usize = 10;
const GENRE_AFFINITY_MAX_ROWS: usize = 4;
const GENRE_AFFINITY_LIMIT: usize = 32;
const NEW_FOR_YOU_LIMIT: usize = 32;
const HIDDEN_GEMS_LIMIT: usize = 32;
const ANIME_LIMIT: usize = 32;
const FEATURED_LIMIT: usize = 12;const ANIMATION_GENRE_ID: u64 = 16;

/// Input bundle for deterministic home feed personalization.
#[derive(Debug, Clone)]
pub struct RecoInput {
    pub profile_name: String,
    pub now_unix_secs: u64,
    pub local_hour: u8,
    pub signals: Vec<SignalEvent>,
    pub hidden_keys: HashSet<(String, u64)>,
    pub watched_keys: HashSet<(String, u64)>,
    pub continue_watching_keys: HashSet<(String, u64)>,
    pub features_by_key: HashMap<(String, u64), ItemFeatures>,
    /// Keyed by seed `(media_type, media_id)` -> `(candidate, rec_strength)` from
    /// TMDB `/recommendations` + `/similar`.
    pub seed_candidates: HashMap<(String, u64), Vec<(MediaItem, f64)>>,
    pub discover_candidates: Vec<MediaItem>,
    pub base_feed: HomeFeed,
}

/// Parameters for [`score_candidate`].
#[derive(Debug, Clone)]
pub struct CandidateScoreInputs<'a> {
    pub item: &'a MediaItem,
    pub features: Option<&'a ItemFeatures>,
    pub item_vec: &'a FeatureVector,
    pub taste_vec: &'a FeatureVector,
    pub neg_vec: &'a FeatureVector,
    pub tmdb_rec_strength: f64,
    pub is_watched: bool,
    pub is_dropped_or_disliked: bool,
    pub is_continue_watching: bool,
    pub now_unix_secs: u64,
    pub local_hour: u8,
}

/// Aggregated time-decayed taste representation for a profile.
#[derive(Debug, Clone, Default)]
pub struct ProfileTaste {
    /// Unit-L2-normalized positive taste vector.
    pub taste_vec: FeatureVector,
    /// Unit-L2-normalized negative (`NotInterested` / `NotForMe` / `Abandoned`) taste vector.
    pub neg_vec: FeatureVector,
    /// Time-decayed net genre affinities.
    pub genre_affinities: HashMap<u64, f64>,
    /// Items explicitly marked `Completed` in signals.
    pub completed_keys: HashSet<MediaKey>,
    /// Items with `Abandoned`, `NotForMe`, or `NotInterested` signals (not superseded by a newer positive).
    pub dropped_or_disliked_keys: HashSet<MediaKey>,
    /// Items explicitly marked `NotInterested` in signals.
    pub not_interested_keys: HashSet<MediaKey>,
}

/// Maps standard TMDB movie and TV genre IDs to display names.
pub fn tmdb_genre_name(genre_id: u64) -> Option<&'static str> {
    match genre_id {
        28 => Some("Action"),
        12 => Some("Adventure"),
        16 => Some("Animation"),
        35 => Some("Comedy"),
        80 => Some("Crime"),
        99 => Some("Documentary"),
        18 => Some("Drama"),
        10751 => Some("Family"),
        14 => Some("Fantasy"),
        36 => Some("History"),
        27 => Some("Horror"),
        10402 => Some("Music"),
        9648 => Some("Mystery"),
        10749 => Some("Romance"),
        878 => Some("Sci-Fi"),
        10770 => Some("TV Movie"),
        53 => Some("Thriller"),
        10752 => Some("War"),
        37 => Some("Western"),
        10759 => Some("Action & Adventure"),
        10762 => Some("Kids"),
        10763 => Some("News"),
        10764 => Some("Reality"),
        10765 => Some("Sci-Fi & Fantasy"),
        10766 => Some("Soap"),
        10767 => Some("Talk"),
        10768 => Some("War & Politics"),
        _ => None,
    }
}

/// Exponential time decay with a 90-day half-life.
#[inline]
pub fn time_decay(age_secs: u64) -> f64 {
    0.5_f64.powf((age_secs as f64 / SECONDS_PER_DAY) / SIGNAL_HALF_LIFE_DAYS)
}

/// Bayesian rating prior normalized to `[0.0, 1.0]` with `m = 250.0, c = 6.8`.
#[inline]
pub fn bayesian_rating_prior(rating: f64, vote_count: u64) -> f64 {
    let v = vote_count as f64;
    let r = rating.clamp(0.0, 10.0);
    (((v * r) + (BAYESIAN_M * BAYESIAN_C)) / (v + BAYESIAN_M)) / 10.0
}

/// Extracts deduplicated sparse feature tokens for a [`MediaItem`] and optional [`ItemFeatures`].
pub fn extract_item_tokens(item: &MediaItem, features: Option<&ItemFeatures>) -> Vec<String> {
    let mut tokens = Vec::with_capacity(24);
    let mut seen_genres = HashSet::new();

    for &gid in &item.genre_ids {
        if seen_genres.insert(gid) {
            tokens.push(format!("g:{gid}"));
        }
    }

    if let Some(f) = features {
        for &gid in &f.genre_ids {
            if seen_genres.insert(gid) {
                tokens.push(format!("g:{gid}"));
            }
        }
        for &kw in &f.keyword_ids {
            tokens.push(format!("kw:{kw}"));
        }
        for &cast_id in f.top_cast_ids.iter().take(5) {
            tokens.push(format!("cast:{cast_id}"));
        }
        for &dir_id in &f.director_ids {
            tokens.push(format!("dir:{dir_id}"));
        }
        if let Some(lang) = f.original_language.as_deref() {
            let trimmed = lang.trim();
            if !trimmed.is_empty() {
                tokens.push(format!("lang:{}", trimmed.to_ascii_lowercase()));
            }
        }
        if let Some(dec) = f.decade {
            tokens.push(format!("dec:{dec}"));
        } else if let Some(year) = parse_item_year(item) {
            let dec = (year / 10) * 10;
            tokens.push(format!("dec:{dec}"));
        }
        if let Some(bucket) = f.runtime_bucket.as_deref() {
            let trimmed = bucket.trim();
            if !trimmed.is_empty() {
                tokens.push(format!("rt:{}", trimmed.to_ascii_lowercase()));
            }
        }
    } else if let Some(year) = parse_item_year(item) {
        let dec = (year / 10) * 10;
        tokens.push(format!("dec:{dec}"));
    }

    let media_type = item.media_type.trim();
    if !media_type.is_empty() {
        tokens.push(format!("type:{}", media_type.to_ascii_lowercase()));
    }

    dedup_preserve_order(tokens)
}

/// Extracts deduplicated tokens when only [`ItemFeatures`] (and no [`MediaItem`]) is available.
fn extract_tokens_from_features(media_type: &str, f: &ItemFeatures) -> Vec<String> {
    let mut tokens = Vec::with_capacity(20);
    for &gid in &f.genre_ids {
        tokens.push(format!("g:{gid}"));
    }
    for &kw in &f.keyword_ids {
        tokens.push(format!("kw:{kw}"));
    }
    for &cast_id in f.top_cast_ids.iter().take(5) {
        tokens.push(format!("cast:{cast_id}"));
    }
    for &dir_id in &f.director_ids {
        tokens.push(format!("dir:{dir_id}"));
    }
    if let Some(lang) = f.original_language.as_deref() {
        let trimmed = lang.trim();
        if !trimmed.is_empty() {
            tokens.push(format!("lang:{}", trimmed.to_ascii_lowercase()));
        }
    }
    if let Some(dec) = f.decade {
        tokens.push(format!("dec:{dec}"));
    }
    if let Some(bucket) = f.runtime_bucket.as_deref() {
        let trimmed = bucket.trim();
        if !trimmed.is_empty() {
            tokens.push(format!("rt:{}", trimmed.to_ascii_lowercase()));
        }
    }
    let mt = if !f.media_type.trim().is_empty() {
        f.media_type.trim()
    } else {
        media_type.trim()
    };
    if !mt.is_empty() {
        tokens.push(format!("type:{}", mt.to_ascii_lowercase()));
    }
    dedup_preserve_order(tokens)
}

fn dedup_preserve_order(tokens: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::with_capacity(tokens.len());
    let mut out = Vec::with_capacity(tokens.len());
    for tok in tokens {
        if seen.insert(tok.clone()) {
            out.push(tok);
        }
    }
    out
}

/// Computes smoothed IDF weights across a corpus of tokenized documents:
/// `idf(t) = ((N + 1.0) / (df(t) + 1.0)).ln() + 1.0`.
pub fn compute_idf(corpus_tokens: &[Vec<String>]) -> HashMap<String, f64> {
    compute_idf_slices(corpus_tokens.iter().map(Vec::as_slice))
}

fn compute_idf_slices<'a, I>(corpus_tokens: I) -> HashMap<String, f64>
where
    I: IntoIterator<Item = &'a [String]>,
{
    let mut doc_count = 0usize;
    let mut df: HashMap<&'a str, usize> = HashMap::new();
    let mut doc_seen: HashSet<&'a str> = HashSet::new();

    for doc in corpus_tokens {
        doc_count += 1;
        doc_seen.clear();
        for tok in doc {
            if doc_seen.insert(tok.as_str()) {
                *df.entry(tok.as_str()).or_insert(0) += 1;
            }
        }
    }

    let n = doc_count as f64;
    let mut idf = HashMap::with_capacity(df.len());
    for (tok, count) in df {
        let val = ((n + 1.0) / (count as f64 + 1.0)).ln() + 1.0;
        idf.insert(tok.to_string(), val);
    }
    idf
}

/// Builds a unit-L2-normalized IDF-weighted [`FeatureVector`] from item tokens.
pub fn build_item_vector(tokens: &[String], idf: &HashMap<String, f64>) -> FeatureVector {
    let mut vec: FeatureVector = HashMap::with_capacity(tokens.len());
    for tok in tokens {
        let weight = idf.get(tok).copied().unwrap_or(1.0);
        vec.entry(tok.clone()).or_insert(weight);
    }
    normalize_l2(&mut vec);
    vec
}

/// Normalizes a [`FeatureVector`] in place to unit L2 norm.
pub fn normalize_l2(vec: &mut FeatureVector) {
    let norm_sq: f64 = vec.values().map(|v| v * v).sum();
    if norm_sq > 1e-24 {
        let inv_norm = norm_sq.sqrt().recip();
        for v in vec.values_mut() {
            *v *= inv_norm;
        }
    }
}

/// Cosine similarity between two sparse [`FeatureVector`]s (safe for both normalized and
/// unnormalized vectors).
pub fn cosine_sim(a: &FeatureVector, b: &FeatureVector) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let mut dot = 0.0;
    for (k, &va) in small {
        if let Some(&vb) = large.get(k) {
            dot += va * vb;
        }
    }
    if dot == 0.0 {
        return 0.0;
    }
    let norm_a: f64 = a.values().map(|v| v * v).sum::<f64>().sqrt();
    let norm_b: f64 = b.values().map(|v| v * v).sum::<f64>().sqrt();
    if norm_a <= 1e-12 || norm_b <= 1e-12 {
        return 0.0;
    }
    (dot / (norm_a * norm_b)).clamp(-1.0, 1.0)
}

/// Fast cosine similarity for vectors already normalized to unit L2 norm.
#[inline]
fn cosine_sim_unit(a: &FeatureVector, b: &FeatureVector) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let mut dot = 0.0;
    for (k, &va) in small {
        if let Some(&vb) = large.get(k) {
            dot += va * vb;
        }
    }
    dot.clamp(0.0, 1.0)
}

/// Computes intra-list diversity (`1.0 - avg_pairwise_cosine`) for a ranked list of items.
pub fn intra_list_diversity(vectors: &[FeatureVector]) -> f64 {
    let n = vectors.len();
    if n < 2 {
        return 1.0;
    }
    let mut sum_sim = 0.0;
    let mut pairs = 0usize;
    for i in 0..n {
        for j in (i + 1)..n {
            sum_sim += cosine_sim(&vectors[i], &vectors[j]).max(0.0);
            pairs += 1;
        }
    }
    if pairs == 0 {
        1.0
    } else {
        (1.0 - (sum_sim / pairs as f64)).clamp(0.0, 1.0)
    }
}

/// Builds the time-decayed [`ProfileTaste`] from profile signals and precomputed item vectors.
pub fn build_profile_taste(
    signals: &[SignalEvent],
    vectors_by_key: &HashMap<MediaKey, FeatureVector>,
    features_by_key: &HashMap<MediaKey, ItemFeatures>,
    now_unix_secs: u64,
) -> ProfileTaste {
    let mut taste = ProfileTaste::default();
    let mut latest_pos_ts: HashMap<MediaKey, u64> = HashMap::new();
    let mut latest_neg_ts: HashMap<MediaKey, u64> = HashMap::new();

    for ev in signals {
        let key = (ev.media_type.clone(), ev.media_id);
        let age_secs = now_unix_secs.saturating_sub(ev.created_at);
        let decayed = ev.weight * time_decay(age_secs);

        let is_negative_kind = matches!(
            ev.kind,
            SignalKind::NotInterested | SignalKind::NotForMe | SignalKind::Abandoned
        );

        if ev.kind == SignalKind::NotInterested {
            taste.not_interested_keys.insert(key.clone());
        }
        if ev.kind == SignalKind::Completed {
            taste.completed_keys.insert(key.clone());
        }

        if is_negative_kind || decayed < 0.0 {
            let entry = latest_neg_ts.entry(key.clone()).or_insert(0);
            if ev.created_at >= *entry {
                *entry = ev.created_at;
            }
            let mag = decayed.abs();
            if mag > 0.0
                && let Some(item_vec) = vectors_by_key.get(&key)
            {
                for (tok, &w) in item_vec {
                    if let Some(entry) = taste.neg_vec.get_mut(tok) {
                        *entry += mag * w;
                    } else {
                        taste.neg_vec.insert(tok.clone(), mag * w);
                    }
                }
            }
            // Gently reduce genre affinity for explicitly negative signals.
            for gid in collect_signal_genres(ev, features_by_key.get(&key)) {
                *taste.genre_affinities.entry(gid).or_insert(0.0) -= mag * 0.5;
            }
        } else if decayed > 0.0 {
            if matches!(
                ev.kind,
                SignalKind::Completed | SignalKind::Love | SignalKind::Like | SignalKind::Rewatch
            ) {
                let entry = latest_pos_ts.entry(key.clone()).or_insert(0);
                if ev.created_at >= *entry {
                    *entry = ev.created_at;
                }
            }
            if let Some(item_vec) = vectors_by_key.get(&key) {
                for (tok, &w) in item_vec {
                    if let Some(entry) = taste.taste_vec.get_mut(tok) {
                        *entry += decayed * w;
                    } else {
                        taste.taste_vec.insert(tok.clone(), decayed * w);
                    }
                }
            }
            for gid in collect_signal_genres(ev, features_by_key.get(&key)) {
                *taste.genre_affinities.entry(gid).or_insert(0.0) += decayed;
            }
        }
    }

    for (key, neg_ts) in latest_neg_ts {
        let pos_ts = latest_pos_ts.get(&key).copied().unwrap_or(0);
        if neg_ts >= pos_ts || taste.not_interested_keys.contains(&key) {
            taste.dropped_or_disliked_keys.insert(key);
        }
    }

    normalize_l2(&mut taste.taste_vec);
    normalize_l2(&mut taste.neg_vec);
    taste
}

/// Evaluates the exact M3 hybrid scoring formula for a single candidate.
///
/// Formula:
/// - `+ 0.45 * cosine(taste_vec, item_vec)`
/// - `+ 0.20 * tmdb_rec_strength`
/// - `+ 0.10 * bayesian_rating_prior`
/// - `+ 0.10 * popularity_recency`
/// - `+ 0.10 * freshness`
/// - `+ 0.05 * context_fit`
/// - `- 0.55` if already watched/completed
/// - `- 0.90` if dropped/abandoned or `NotForMe`
/// - `- 0.80 * cosine(neg_vec, item_vec)`
pub fn score_candidate(ctx: &CandidateScoreInputs<'_>) -> f64 {
    let taste_sim = cosine_sim_unit(ctx.taste_vec, ctx.item_vec);
    let neg_sim = cosine_sim_unit(ctx.neg_vec, ctx.item_vec);
    score_candidate_with_sims(
        ctx.item,
        ctx.features,
        taste_sim,
        neg_sim,
        ctx.tmdb_rec_strength,
        ctx.is_watched,
        ctx.is_dropped_or_disliked,
        ctx.is_continue_watching,
        ctx.now_unix_secs,
        ctx.local_hour,
    )
}

#[allow(clippy::too_many_arguments)]
fn score_candidate_with_sims(
    item: &MediaItem,
    features: Option<&ItemFeatures>,
    taste_sim: f64,
    neg_sim: f64,
    tmdb_rec_strength: f64,
    is_watched: bool,
    is_dropped_or_disliked: bool,
    is_continue_watching: bool,
    now_unix_secs: u64,
    local_hour: u8,
) -> f64 {
    let rec_strength = tmdb_rec_strength.clamp(0.0, 1.0);
    let rating_prior = bayesian_rating_prior(item.rating, item.vote_count);

    let current_year = unix_secs_to_year(now_unix_secs);
    let item_year = parse_item_year(item);

    let pop_recency = compute_popularity_recency(item.vote_count, item_year, current_year);
    let freshness = compute_freshness(
        item_year,
        current_year,
        !is_watched && !is_continue_watching,
    );
    let context_fit = compute_context_fit(local_hour, item, features);

    let mut score = (0.45 * taste_sim)
        + (0.20 * rec_strength)
        + (0.10 * rating_prior)
        + (0.10 * pop_recency)
        + (0.10 * freshness)
        + (0.05 * context_fit);

    if is_watched {
        score -= 0.55;
    }
    if is_dropped_or_disliked {
        score -= 0.90;
    }
    score -= 0.80 * neg_sim;

    score
}

/// Maximal Marginal Relevance (MMR) selection for diversity-aware ranking.
///
/// Selects up to `limit` items optimizing `lambda * relevance - (1 - lambda) * max_sim(cand, selected)`.
pub fn mmr_select(
    scored: &[(MediaItem, f64, FeatureVector)],
    limit: usize,
    lambda: f64,
) -> Vec<MediaItem> {
    if scored.is_empty() || limit == 0 {
        return Vec::new();
    }
    let refs: Vec<(&MediaItem, f64, &FeatureVector)> = scored
        .iter()
        .map(|(item, score, vec)| (item, *score, vec))
        .collect();
    mmr_select_refs(&refs, limit, lambda)
}

fn mmr_select_refs(
    scored: &[(&MediaItem, f64, &FeatureVector)],
    limit: usize,
    lambda: f64,
) -> Vec<MediaItem> {
    let n = scored.len();
    if n == 0 || limit == 0 {
        return Vec::new();
    }
    let k = limit.min(n);
    let lam = lambda.clamp(0.0, 1.0);
    let one_minus_lam = 1.0 - lam;

    // Sort candidate indices deterministically by relevance descending and cap pool for fast MMR.
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| cmp_scored_items(scored[a].0, scored[a].1, scored[b].0, scored[b].1));
    let pool_cap = (k * 3).clamp(k, 64).min(n);
    order.truncate(pool_cap);

    let max_score = scored[order[0]].1;
    let min_score = scored[order[pool_cap - 1]].1;
    let score_span = (max_score - min_score).max(1e-9);

    let mut selected = Vec::with_capacity(k);
    let mut chosen = vec![false; pool_cap];
    let mut max_sim = vec![0.0_f64; pool_cap];

    // Pick top-scoring candidate first.
    chosen[0] = true;
    selected.push(scored[order[0]].0.clone());

    let mut last_picked_pos = 0usize;

    for _ in 1..k {
        let last_vec = scored[order[last_picked_pos]].2;
        let mut best_pos: Option<usize> = None;
        let mut best_mmr = f64::NEG_INFINITY;

        for (pos, &idx) in order.iter().enumerate() {
            if chosen[pos] {
                continue;
            }
            let sim = cosine_sim_unit(scored[idx].2, last_vec);
            if sim > max_sim[pos] {
                max_sim[pos] = sim;
            }
            let norm_rel = ((scored[idx].1 - min_score) / score_span).clamp(0.0, 1.0);
            let mmr_score = (lam * norm_rel) - (one_minus_lam * max_sim[pos]);
            match best_pos {
                None => {
                    best_pos = Some(pos);
                    best_mmr = mmr_score;
                }
                Some(prev_pos) => {
                    if mmr_score > best_mmr + 1e-12
                        || ((mmr_score - best_mmr).abs() <= 1e-12
                            && cmp_items_deterministic(scored[idx].0, scored[order[prev_pos]].0)
                                == Ordering::Less)
                    {
                        best_pos = Some(pos);
                        best_mmr = mmr_score;
                    }
                }
            }
        }

        if let Some(pick_pos) = best_pos {
            chosen[pick_pos] = true;
            selected.push(scored[order[pick_pos]].0.clone());
            last_picked_pos = pick_pos;
        } else {
            break;
        }
    }

    selected
}

type CompactVec = Vec<(u32, f64)>;
type ScoredCompact<'a> = (&'a MediaItem, f64, &'a [(u32, f64)]);

#[inline]
fn cosine_sim_compact(a: &[(u32, f64)], b: &[(u32, f64)]) -> f64 {
    let (mut i, mut j) = (0usize, 0usize);
    let mut dot = 0.0;
    while i < a.len() && j < b.len() {
        let (ka, va) = a[i];
        let (kb, vb) = b[j];
        match ka.cmp(&kb) {
            Ordering::Equal => {
                dot += va * vb;
                i += 1;
                j += 1;
            }
            Ordering::Less => i += 1,
            Ordering::Greater => j += 1,
        }
    }
    dot.clamp(0.0, 1.0)
}

#[inline]
fn dot_compact_dense(a: &[(u32, f64)], dense: &[f64]) -> f64 {
    let mut dot = 0.0;
    for &(id, w) in a {
        dot += w * dense[id as usize];
    }
    dot.clamp(0.0, 1.0)
}

fn normalize_dense_l2(vec: &mut [f64]) {
    let norm_sq: f64 = vec.iter().map(|v| v * v).sum();
    if norm_sq > 1e-24 {
        let inv = norm_sq.sqrt().recip();
        for v in vec.iter_mut() {
            *v *= inv;
        }
    }
}

fn mmr_select_compact(
    scored: &[ScoredCompact<'_>],
    limit: usize,
    lambda: f64,
) -> Vec<MediaItem> {
    let n = scored.len();
    if n == 0 || limit == 0 {
        return Vec::new();
    }
    let k = limit.min(n);
    let lam = lambda.clamp(0.0, 1.0);
    let one_minus_lam = 1.0 - lam;

    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| cmp_scored_items(scored[a].0, scored[a].1, scored[b].0, scored[b].1));
    let pool_cap = (k * 3).clamp(k, 64).min(n);
    order.truncate(pool_cap);

    let max_score = scored[order[0]].1;
    let min_score = scored[order[pool_cap - 1]].1;
    let score_span = (max_score - min_score).max(1e-9);

    let mut selected = Vec::with_capacity(k);
    let mut chosen = vec![false; pool_cap];
    let mut max_sim = vec![0.0_f64; pool_cap];

    chosen[0] = true;
    selected.push(scored[order[0]].0.clone());

    let mut last_picked_pos = 0usize;

    for _ in 1..k {
        let last_vec = scored[order[last_picked_pos]].2;
        let mut best_pos: Option<usize> = None;
        let mut best_mmr = f64::NEG_INFINITY;

        for (pos, &idx) in order.iter().enumerate() {
            if chosen[pos] {
                continue;
            }
            let sim = cosine_sim_compact(scored[idx].2, last_vec);
            if sim > max_sim[pos] {
                max_sim[pos] = sim;
            }
            let norm_rel = ((scored[idx].1 - min_score) / score_span).clamp(0.0, 1.0);
            let mmr_score = (lam * norm_rel) - (one_minus_lam * max_sim[pos]);
            match best_pos {
                None => {
                    best_pos = Some(pos);
                    best_mmr = mmr_score;
                }
                Some(prev_pos) => {
                    if mmr_score > best_mmr + 1e-12
                        || ((mmr_score - best_mmr).abs() <= 1e-12
                            && cmp_items_deterministic(scored[idx].0, scored[order[prev_pos]].0)
                                == Ordering::Less)
                    {
                        best_pos = Some(pos);
                        best_mmr = mmr_score;
                    }
                }
            }
        }

        if let Some(pick_pos) = best_pos {
            chosen[pick_pos] = true;
            selected.push(scored[order[pick_pos]].0.clone());
            last_picked_pos = pick_pos;
        } else {
            break;
        }
    }

    selected
}

/// Returns the top-weighted positive seed items `(media_type, media_id, title)` for
/// TMDB `/recommendations` + `/similar` fetching and `"Because you watched ..."` rows.
pub fn top_seed_keys(
    signals: &[SignalEvent],
    now_unix_secs: u64,
    limit: usize,
) -> Vec<(String, u64, String)> {
    if limit == 0 {
        return Vec::new();
    }

    let mut weights: HashMap<MediaKey, f64> = HashMap::new();
    let mut titles: HashMap<MediaKey, String> = HashMap::new();
    let mut disallowed: HashSet<MediaKey> = HashSet::new();

    for ev in signals {
        let key = (ev.media_type.clone(), ev.media_id);
        let age_secs = now_unix_secs.saturating_sub(ev.created_at);
        let decayed = ev.weight * time_decay(age_secs);

        if matches!(
            ev.kind,
            SignalKind::NotInterested | SignalKind::NotForMe | SignalKind::Abandoned
        ) {
            disallowed.insert(key.clone());
            *weights.entry(key).or_insert(0.0) += decayed;
            continue;
        }

        if let Some(item) = &ev.item
            && !item.title.trim().is_empty()
        {
            titles.insert(key.clone(), item.title.clone());
        }
        *weights.entry(key).or_insert(0.0) += decayed;
    }

    let mut ranked: Vec<(MediaKey, f64, String)> = weights
        .into_iter()
        .filter(|(k, w)| *w > 0.0 && !disallowed.contains(k))
        .map(|(k, w)| {
            let title = titles.remove(&k).unwrap_or_default();
            (k, w, title)
        })
        .collect();

    ranked.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then_with(|| a.0 .0.cmp(&b.0 .0))
            .then_with(|| a.0 .1.cmp(&b.0 .1))
    });

    ranked
        .into_iter()
        .take(limit)
        .map(|((mt, id), _, title)| (mt, id, title))
        .collect()
}

/// Returns the top genre IDs ordered by time-decayed profile affinity so `VelvetEngine`
/// can fetch TMDB `/discover` candidates and order Genre Affinity rows.
pub fn top_genre_ids(
    signals: &[SignalEvent],
    features: &HashMap<(String, u64), ItemFeatures>,
    now_unix_secs: u64,
    limit: usize,
) -> Vec<u64> {
    if limit == 0 {
        return Vec::new();
    }

    let mut scores: HashMap<u64, f64> = HashMap::new();

    for ev in signals {
        let key = (ev.media_type.clone(), ev.media_id);
        let age_secs = now_unix_secs.saturating_sub(ev.created_at);
        let decayed = ev.weight * time_decay(age_secs);
        let gids = collect_signal_genres(ev, features.get(&key));

        for gid in gids {
            *scores.entry(gid).or_insert(0.0) += decayed;
        }
    }

    let mut ranked: Vec<(u64, f64)> = scores.into_iter().filter(|(_, w)| *w > 0.0).collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    ranked.into_iter().take(limit).map(|(gid, _)| gid).collect()
}

/// Builds the complete personalized Home feed (Hero, Featured, and dynamic rows)
/// with MMR diversity, 10% exploration slots, and cross-row deduplication.
pub fn build_personalized_home(input: &RecoInput) -> PersonalizedHomeFeed {
    let started = Instant::now();

    // 1. Collect all hidden keys (explicit hidden_keys + any NotInterested signal).
    let mut hidden_keys = input.hidden_keys.clone();
    for ev in &input.signals {
        if ev.kind == SignalKind::NotInterested {
            hidden_keys.insert((ev.media_type.clone(), ev.media_id));
        }
    }

    // 2. Assemble deduplicated candidate pool and aggregate max TMDB rec_strength.
    let mut pool_items: HashMap<MediaKey, MediaItem> = HashMap::new();
    let mut rec_strength_by_key: HashMap<MediaKey, f64> = HashMap::new();

    for candidates in input.seed_candidates.values() {
        for (item, strength) in candidates {
            let key = item_key(item);
            let s = strength.clamp(0.0, 1.0);
            let entry = rec_strength_by_key.entry(key.clone()).or_insert(0.0);
            if s > *entry {
                *entry = s;
            }
            upsert_candidate(&mut pool_items, item);
        }
    }

    for item in &input.discover_candidates {
        upsert_candidate(&mut pool_items, item);
    }

    if let Some(hero) = &input.base_feed.hero {
        upsert_candidate(&mut pool_items, hero);
    }
    for slice in [
        &input.base_feed.featured,
        &input.base_feed.trending_all,
        &input.base_feed.trending_movies,
        &input.base_feed.trending_tv,
        &input.base_feed.top_rated_movies,
        &input.base_feed.top_rated_tv,
        &input.base_feed.now_playing,
        &input.base_feed.latest_releases,
        &input.base_feed.popular_movies,
        &input.base_feed.popular_tv,
        &input.base_feed.action_movies,
        &input.base_feed.adventure_movies,
        &input.base_feed.scifi_movies,
        &input.base_feed.fantasy_movies,
        &input.base_feed.comedy_movies,
        &input.base_feed.drama_movies,
        &input.base_feed.crime_movies,
        &input.base_feed.horror_movies,
        &input.base_feed.mystery_movies,
        &input.base_feed.drama_crime_movies,
        &input.base_feed.horror_mystery_movies,
        &input.base_feed.anime_movies,
        &input.base_feed.crime_drama_tv,
        &input.base_feed.scifi_fantasy_tv,
        &input.base_feed.comedy_tv,
        &input.base_feed.action_adventure_tv,
        &input.base_feed.action_tv,
        &input.base_feed.adventure_tv,
        &input.base_feed.scifi_tv,
        &input.base_feed.fantasy_tv,
        &input.base_feed.drama_tv,
        &input.base_feed.crime_tv,
        &input.base_feed.horror_tv,
        &input.base_feed.mystery_tv,
        &input.base_feed.anime_tv,
        &input.base_feed.airing_now_anime,
        &input.base_feed.anime_studio_ghibli,
        &input.base_feed.anime_studio_kyoto_animation,
        &input.base_feed.anime_studio_mappa,
        &input.base_feed.anime_studio_ufotable,
        &input.base_feed.thriller_movies,
        &input.base_feed.fantasy_adventure_movies,
        &input.base_feed.medieval_fantasy_movies,
        &input.base_feed.medieval_fantasy_tv,
        &input.base_feed.romance_movies,
        &input.base_feed.classics_movies,
        &input.base_feed.international_movies,
        &input.base_feed.documentary_movies,
        &input.base_feed.kdrama_intl_tv,
        &input.base_feed.korean_series,
        &input.base_feed.japanese_series,
        &input.base_feed.asian_series,
        &input.base_feed.local_country_series,
        &input.base_feed.thriller_tv,
        &input.base_feed.docuseries_tv,
        &input.base_feed.miniseries_tv,
    ] {
        for item in slice {
            upsert_candidate(&mut pool_items, item);
        }
    }

    // 3. Extract tokens for every unique item in candidates + signals to build corpus IDF.
    let mut tokens_by_key: HashMap<MediaKey, Vec<String>> =
        HashMap::with_capacity(pool_items.len() + input.signals.len().min(256));

    for (key, item) in &pool_items {
        let toks = extract_item_tokens(item, input.features_by_key.get(key));
        tokens_by_key.insert(key.clone(), toks);
    }

    for ev in &input.signals {
        let key = (ev.media_type.clone(), ev.media_id);
        if tokens_by_key.contains_key(&key) {
            continue;
        }
        let feat = input.features_by_key.get(&key);
        let toks = if let Some(item) = &ev.item {
            extract_item_tokens(item, feat)
        } else if let Some(f) = feat {
            extract_tokens_from_features(&ev.media_type, f)
        } else {
            vec![format!("type:{}", ev.media_type.to_ascii_lowercase())]
        };
        tokens_by_key.insert(key, toks);
    }

    // Intern all corpus tokens into compact u32 IDs so cosine similarity & taste accumulation
    // use sorted slices / dense arrays with zero String hashing or per-signal heap allocations.
    let mut token_to_id: HashMap<&str, u32> = HashMap::with_capacity(tokens_by_key.len() * 4);
    let mut df_by_id: Vec<usize> = Vec::with_capacity(tokens_by_key.len() * 4);
    let mut doc_ids: Vec<u32> = Vec::with_capacity(32);

    let mut raw_ids_by_key: HashMap<MediaKey, Vec<u32>> =
        HashMap::with_capacity(tokens_by_key.len());

    for (key, toks) in &tokens_by_key {
        doc_ids.clear();
        for tok in toks {
            let id = if let Some(&existing) = token_to_id.get(tok.as_str()) {
                existing
            } else {
                let next = df_by_id.len() as u32;
                token_to_id.insert(tok.as_str(), next);
                df_by_id.push(0);
                next
            };
            doc_ids.push(id);
        }
        doc_ids.sort_unstable();
        doc_ids.dedup();
        for &id in &doc_ids {
            df_by_id[id as usize] += 1;
        }
        raw_ids_by_key.insert(key.clone(), doc_ids.clone());
    }

    let num_tokens = df_by_id.len();
    let doc_count_f = tokens_by_key.len() as f64;
    let idf_by_id: Vec<f64> = df_by_id
        .iter()
        .map(|&count| ((doc_count_f + 1.0) / (count as f64 + 1.0)).ln() + 1.0)
        .collect();

    let mut vectors_by_key: HashMap<MediaKey, CompactVec> =
        HashMap::with_capacity(raw_ids_by_key.len());
    for (key, ids) in raw_ids_by_key {
        let mut norm_sq = 0.0;
        let mut vec: CompactVec = Vec::with_capacity(ids.len());
        for id in ids {
            let w = idf_by_id[id as usize];
            norm_sq += w * w;
            vec.push((id, w));
        }
        if norm_sq > 1e-24 {
            let inv = norm_sq.sqrt().recip();
            for (_, w) in &mut vec {
                *w *= inv;
            }
        }
        vectors_by_key.insert(key, vec);
    }

    // 4. Build time-decayed profile taste & negative dense vectors.
    let mut taste_dense = vec![0.0_f64; num_tokens];
    let mut neg_dense = vec![0.0_f64; num_tokens];
    let mut completed_keys: HashSet<MediaKey> = HashSet::new();
    let mut dropped_or_disliked_keys: HashSet<MediaKey> = HashSet::new();
    let mut not_interested_keys: HashSet<MediaKey> = HashSet::new();
    let mut latest_pos_ts: HashMap<MediaKey, u64> = HashMap::new();
    let mut latest_neg_ts: HashMap<MediaKey, u64> = HashMap::new();

    for ev in &input.signals {
        let key = (ev.media_type.clone(), ev.media_id);
        let age_secs = input.now_unix_secs.saturating_sub(ev.created_at);
        let decayed = ev.weight * time_decay(age_secs);

        if ev.kind == SignalKind::NotInterested {
            not_interested_keys.insert(key.clone());
        }
        if ev.kind == SignalKind::Completed {
            completed_keys.insert(key.clone());
        }

        let is_negative = matches!(
            ev.kind,
            SignalKind::NotInterested | SignalKind::NotForMe | SignalKind::Abandoned
        ) || decayed < 0.0;

        if is_negative {
            let entry = latest_neg_ts.entry(key.clone()).or_insert(0);
            if ev.created_at >= *entry {
                *entry = ev.created_at;
            }
            let mag = decayed.abs();
            if mag > 0.0
                && let Some(item_vec) = vectors_by_key.get(&key)
            {
                for &(id, w) in item_vec {
                    neg_dense[id as usize] += mag * w;
                }
            }
        } else if decayed > 0.0 {
            let entry = latest_pos_ts.entry(key.clone()).or_insert(0);
            if ev.created_at >= *entry {
                *entry = ev.created_at;
            }
            if let Some(item_vec) = vectors_by_key.get(&key) {
                for &(id, w) in item_vec {
                    taste_dense[id as usize] += decayed * w;
                }
            }
        }
    }

    for (key, neg_ts) in latest_neg_ts {
        let pos_ts = latest_pos_ts.get(&key).copied().unwrap_or(0);
        if neg_ts >= pos_ts || not_interested_keys.contains(&key) {
            dropped_or_disliked_keys.insert(key);
        }
    }

    normalize_dense_l2(&mut taste_dense);
    normalize_dense_l2(&mut neg_dense);

    // 5. Score all non-hidden candidates.
    let empty_vec: &[(u32, f64)] = &[];
    let mut scored_map: HashMap<MediaKey, f64> = HashMap::with_capacity(pool_items.len());
    let mut scored_candidates: Vec<ScoredCompact<'_>> =
        Vec::with_capacity(pool_items.len());

    for (key, item) in &pool_items {
        if hidden_keys.contains(key) {
            continue;
        }
        let item_vec = vectors_by_key.get(key).map(Vec::as_slice).unwrap_or(empty_vec);
        let is_watched = input.watched_keys.contains(key) || completed_keys.contains(key);
        let is_dropped = dropped_or_disliked_keys.contains(key);
        let is_cw = input.continue_watching_keys.contains(key);
        let rec_strength = rec_strength_by_key.get(key).copied().unwrap_or(0.0);

        let taste_sim = dot_compact_dense(item_vec, &taste_dense);
        let neg_sim = dot_compact_dense(item_vec, &neg_dense);

        let score = score_candidate_with_sims(
            item,
            input.features_by_key.get(key),
            taste_sim,
            neg_sim,
            rec_strength,
            is_watched,
            is_dropped,
            is_cw,
            input.now_unix_secs,
            input.local_hour,
        );

        scored_map.insert(key.clone(), score);
        scored_candidates.push((item, score, item_vec));
    }

    scored_candidates.sort_by(|a, b| cmp_scored_items(a.0, a.1, b.0, b.1));

    // Determine whether this profile's #1 genre affinity is Animation (genre 16).
    let ranked_top_genres =
        top_genre_ids(&input.signals, &input.features_by_key, input.now_unix_secs, 4);
    let profile_loves_animation = ranked_top_genres.first().copied() == Some(ANIMATION_GENRE_ID);

    // 6. Personalized Featured (top 12 with backdrop + overview, excluding hidden) & Hero.
    let mut featured: Vec<MediaItem> = Vec::with_capacity(FEATURED_LIMIT);
    let mut featured_keys: HashSet<MediaKey> = HashSet::with_capacity(FEATURED_LIMIT);

    for &(item, _, _) in &scored_candidates {
        if featured.len() >= FEATURED_LIMIT {
            break;
        }
        let key = item_key(item);
        if dropped_or_disliked_keys.contains(&key) {
            continue;
        }
        if !profile_loves_animation
            && is_animation_item(item, input.features_by_key.get(&key))
        {
            continue;
        }
        let has_backdrop = item
            .backdrop_url
            .as_deref()
            .is_some_and(|u| !u.trim().is_empty());
        let has_overview = !item.overview.trim().is_empty();
        if has_backdrop && has_overview && featured_keys.insert(key) {
            featured.push(item.clone());
        }
    }
    if featured.len() < FEATURED_LIMIT {
        for &(item, _, _) in &scored_candidates {
            if featured.len() >= FEATURED_LIMIT {
                break;
            }
            let key = item_key(item);
            if dropped_or_disliked_keys.contains(&key) {
                continue;
            }
            if featured_keys.insert(key) {
                featured.push(item.clone());
            }
        }
    }
    if featured.len() < FEATURED_LIMIT {
        for &(item, _, _) in &scored_candidates {
            if featured.len() >= FEATURED_LIMIT {
                break;
            }
            let key = item_key(item);
            if featured_keys.insert(key) {
                featured.push(item.clone());
            }
        }
    }
    let hero = featured.first().cloned();

    // Cross-row deduplication across Continue Watching, Top Picks, Because you watched,
    // Top 10 Today, and Genre Affinity rows.
    let mut used_across_rows: HashSet<MediaKey> = input.continue_watching_keys.clone();
    let mut rows: Vec<HomeRow> = Vec::with_capacity(12);

    // 7. Row 1: Top Picks for {profile_name} (MMR λ=0.7 + 10% exploration).
    let top_two_genres: HashSet<u64> = ranked_top_genres.iter().take(2).copied().collect();

    let mut top_picks_pool: Vec<ScoredCompact<'_>> = scored_candidates
        .iter()
        .copied()
        .filter(|(item, _, _)| {
            let key = item_key(item);
            if used_across_rows.contains(&key) {
                return false;
            }
            if !profile_loves_animation
                && is_animation_item(item, input.features_by_key.get(&key))
            {
                return false;
            }
            true
        })
        .collect();
    if top_picks_pool.is_empty() {
        top_picks_pool = scored_candidates
            .iter()
            .copied()
            .filter(|(item, _, _)| !used_across_rows.contains(&item_key(item)))
            .collect();
    }

    let mut top_picks = mmr_select_compact(&top_picks_pool, TOP_PICKS_LIMIT, DEFAULT_MMR_LAMBDA);
    inject_exploration_slots(
        &mut top_picks,
        &scored_candidates,
        &top_two_genres,
        &input.watched_keys,
        &completed_keys,
        &dropped_or_disliked_keys,
        &used_across_rows,
        &input.features_by_key,
        !profile_loves_animation,
    );
    dedup_row_items(&mut top_picks);

    if !top_picks.is_empty() {
        for item in &top_picks {
            used_across_rows.insert(item_key(item));
        }
        let profile_label = input.profile_name.trim();
        let title = if profile_label.is_empty() {
            "Top Picks for You".to_string()
        } else {
            format!("Top Picks for {profile_label}")
        };
        rows.push(HomeRow {
            id: "top_picks".to_string(),
            title,
            subtitle: None,
            kind: HomeRowKind::TopPicks,
            items: top_picks,
        });
    }

    // Helper to build the dedicated Anime & Animation row ranked by profile taste.
    let build_anime_row = |used: &HashSet<MediaKey>| -> Option<HomeRow> {
        let mut anime_cands: Vec<ScoredCompact<'_>> = scored_candidates
            .iter()
            .copied()
            .filter(|(item, _, _)| {
                let key = item_key(item);
                is_animation_item(item, input.features_by_key.get(&key)) && !used.contains(&key)
            })
            .collect();
        if anime_cands.is_empty() {
            anime_cands = scored_candidates
                .iter()
                .copied()
                .filter(|(item, _, _)| {
                    is_animation_item(item, input.features_by_key.get(&item_key(item)))
                })
                .collect();
        }
        let mut anime_items = mmr_select_compact(&anime_cands, ANIME_LIMIT, DEFAULT_MMR_LAMBDA);
        dedup_row_items(&mut anime_items);
        if anime_items.is_empty() {
            None
        } else {
            Some(HomeRow {
                id: "anime_animation".to_string(),
                title: "Anime & Animation".to_string(),
                subtitle: Some("Handpicked animated films & series".to_string()),
                kind: HomeRowKind::Anime,
                items: anime_items,
            })
        }
    };

    // If this profile's #1 genre is Animation, give Anime & Animation top billing right after Top Picks.
    let mut anime_row_emitted = false;
    if profile_loves_animation
        && let Some(anime_row) = build_anime_row(&used_across_rows)
    {
        for item in &anime_row.items {
            used_across_rows.insert(item_key(item));
        }
        rows.push(anime_row);
        anime_row_emitted = true;
    }

    // 8. Row 2..=4: Up to 3 "Because you watched {Seed Title}" rows.
    let seeds = top_seed_keys(&input.signals, input.now_unix_secs, 8);
    let mut byw_count = 0usize;

    for (seed_mt, seed_id, raw_title) in seeds {
        if byw_count >= BECAUSE_YOU_WATCHED_MAX_ROWS {
            break;
        }
        let seed_key = (seed_mt.clone(), seed_id);
        let seed_title = if !raw_title.trim().is_empty() {
            raw_title
        } else if let Some(item) = pool_items.get(&seed_key) {
            item.title.clone()
        } else {
            continue;
        };

        let seed_vec = vectors_by_key.get(&seed_key).map(Vec::as_slice);
        let mut row_cands: Vec<ScoredCompact<'_>> = Vec::new();
        let mut seen_row: HashSet<MediaKey> = HashSet::new();

        if let Some(tmdb_cands) = input.seed_candidates.get(&seed_key) {
            for (cand, strength) in tmdb_cands {
                let ckey = item_key(cand);
                if ckey == seed_key
                    || hidden_keys.contains(&ckey)
                    || used_across_rows.contains(&ckey)
                    || !seen_row.insert(ckey.clone())
                {
                    continue;
                }
                if let Some(pool_item) = pool_items.get(&ckey) {
                    let cvec = vectors_by_key
                        .get(&ckey)
                        .map(Vec::as_slice)
                        .unwrap_or(empty_vec);
                    let base_score = scored_map.get(&ckey).copied().unwrap_or(0.0);
                    let sim_to_seed = seed_vec
                        .map(|sv| cosine_sim_compact(sv, cvec))
                        .unwrap_or(0.0);
                    let combined =
                        (0.45 * strength.clamp(0.0, 1.0)) + (0.35 * sim_to_seed) + (0.20 * base_score);
                    row_cands.push((pool_item, combined, cvec));
                }
            }
        }

        // Supplement with content-similar items from the candidate pool if TMDB seed list is sparse.
        if row_cands.len() < BECAUSE_YOU_WATCHED_LIMIT
            && let Some(sv) = seed_vec
        {
            for &(item, base_score, cvec) in &scored_candidates {
                let ckey = item_key(item);
                if ckey == seed_key
                    || used_across_rows.contains(&ckey)
                    || dropped_or_disliked_keys.contains(&ckey)
                    || seen_row.contains(&ckey)
                {
                    continue;
                }
                let sim = cosine_sim_compact(sv, cvec);
                if sim >= 0.25 {
                    seen_row.insert(ckey);
                    let combined = (0.65 * sim) + (0.35 * base_score);
                    row_cands.push((item, combined, cvec));
                }
            }
        }

        let mut items = mmr_select_compact(&row_cands, BECAUSE_YOU_WATCHED_LIMIT, 0.75);
        dedup_row_items(&mut items);
        if !items.is_empty() {
            for item in &items {
                used_across_rows.insert(item_key(item));
            }
            rows.push(HomeRow {
                id: format!("because_you_watched_{seed_mt}_{seed_id}"),
                title: format!("Because you watched {seed_title}"),
                subtitle: Some("Similar cast, themes & tone".to_string()),
                kind: HomeRowKind::BecauseYouWatched,
                items,
            });
            byw_count += 1;
        }
    }

    // 9. Top 10 Today (live-action only, filtered & deduped against prior rows, up to 10 items).
    let mut top_10_items: Vec<MediaItem> = Vec::with_capacity(TOP_10_LIMIT);
    let mut seen_top_10: HashSet<MediaKey> = HashSet::new();

    let trending_sources = [
        &input.base_feed.trending_all,
        &input.base_feed.trending_movies,
        &input.base_feed.trending_tv,
    ];
    for source in trending_sources {
        for item in source {
            if top_10_items.len() >= TOP_10_LIMIT {
                break;
            }
            let key = item_key(item);
            if hidden_keys.contains(&key)
                || used_across_rows.contains(&key)
                || is_animation_item(item, input.features_by_key.get(&key))
                || !seen_top_10.insert(key.clone())
            {
                continue;
            }
            top_10_items.push(item.clone());
        }
    }
    dedup_row_items(&mut top_10_items);
    if !top_10_items.is_empty() {
        for item in &top_10_items {
            used_across_rows.insert(item_key(item));
        }
        rows.push(HomeRow {
            id: "top_10_today".to_string(),
            title: "Top 10 Today".to_string(),
            subtitle: None,
            kind: HomeRowKind::Top10Today,
            items: top_10_items,
        });
    }

    // 10. Top 3-4 live-action Genre Affinity rows ordered by profile affinity (skipping Animation 16,
    // which has its own dedicated Anime & Animation row).
    let mut genre_order: Vec<u64> = top_genre_ids(
        &input.signals,
        &input.features_by_key,
        input.now_unix_secs,
        GENRE_AFFINITY_MAX_ROWS + 1,
    )
    .into_iter()
    .filter(|&gid| gid != ANIMATION_GENRE_ID)
    .take(GENRE_AFFINITY_MAX_ROWS)
    .collect();
    if genre_order.is_empty() {
        // Cold-start fallback: pick most frequent known non-Animation genres in the candidate pool.
        let mut counts: HashMap<u64, usize> = HashMap::new();
        for &(item, _, _) in &scored_candidates {
            let key = item_key(item);
            if is_animation_item(item, input.features_by_key.get(&key)) {
                continue;
            }
            for gid in item_genres(item, input.features_by_key.get(&key)) {
                if gid != ANIMATION_GENRE_ID && tmdb_genre_name(gid).is_some() {
                    *counts.entry(gid).or_insert(0) += 1;
                }
            }
        }
        let mut by_freq: Vec<(u64, usize)> = counts.into_iter().collect();
        by_freq.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        genre_order = by_freq
            .into_iter()
            .take(GENRE_AFFINITY_MAX_ROWS)
            .map(|(gid, _)| gid)
            .collect();
    }

    for gid in genre_order {
        let Some(genre_name) = tmdb_genre_name(gid) else {
            continue;
        };
        let genre_cands: Vec<ScoredCompact<'_>> = scored_candidates
            .iter()
            .copied()
            .filter(|(item, _, _)| {
                let key = item_key(item);
                !used_across_rows.contains(&key)
                    && !is_animation_item(item, input.features_by_key.get(&key))
                    && item_genres(item, input.features_by_key.get(&key)).contains(&gid)
            })
            .collect();
        let mut items = mmr_select_compact(&genre_cands, GENRE_AFFINITY_LIMIT, DEFAULT_MMR_LAMBDA);
        dedup_row_items(&mut items);
        if !items.is_empty() {
            for item in &items {
                used_across_rows.insert(item_key(item));
            }
            rows.push(HomeRow {
                id: format!("genre_{gid}"),
                title: genre_name.to_string(),
                subtitle: None,
                kind: HomeRowKind::GenreAffinity,
                items,
            });
        }
    }

    // 10b. Dedicated Anime & Animation row in a clean slot (unless already given top billing).
    if !anime_row_emitted
        && let Some(anime_row) = build_anime_row(&used_across_rows)
    {
        rows.push(anime_row);
    }

    // 11. New for you (live-action recent releases within last 2 years ranked by taste).
    let current_year = unix_secs_to_year(input.now_unix_secs);
    let now_playing_keys: HashSet<MediaKey> =
        input.base_feed.now_playing.iter().map(item_key).collect();

    let new_cands: Vec<ScoredCompact<'_>> = scored_candidates
        .iter()
        .copied()
        .filter(|(item, _, _)| {
            let key = item_key(item);
            if is_animation_item(item, input.features_by_key.get(&key)) {
                return false;
            }
            let is_recent = parse_item_year(item)
                .map(|y| current_year.saturating_sub(y) <= 2)
                .unwrap_or(false);
            is_recent || now_playing_keys.contains(&key)
        })
        .collect();
    let mut new_items = mmr_select_compact(&new_cands, NEW_FOR_YOU_LIMIT, 0.75);
    dedup_row_items(&mut new_items);
    if !new_items.is_empty() {
        rows.push(HomeRow {
            id: "new_for_you".to_string(),
            title: "New for you".to_string(),
            subtitle: Some("Recent releases matched to your taste".to_string()),
            kind: HomeRowKind::NewForYou,
            items: new_items,
        });
    }

    // 12. Hidden Gems (live-action high Bayesian rating with vote_count in 50..=1500, ranked by taste).
    let gem_cands: Vec<ScoredCompact<'_>> = scored_candidates
        .iter()
        .copied()
        .filter(|(item, _, _)| {
            let key = item_key(item);
            !is_animation_item(item, input.features_by_key.get(&key))
                && (50..=1500).contains(&item.vote_count)
        })
        .map(|(item, base_score, vec)| {
            let prior = bayesian_rating_prior(item.rating, item.vote_count);
            let gem_score = (0.55 * base_score) + (0.45 * prior);
            (item, gem_score, vec)
        })
        .collect();
    let mut gem_items = mmr_select_compact(&gem_cands, HIDDEN_GEMS_LIMIT, 0.75);
    dedup_row_items(&mut gem_items);
    if !gem_items.is_empty() {
        rows.push(HomeRow {
            id: "hidden_gems".to_string(),
            title: "Hidden Gems".to_string(),
            subtitle: Some("Critically acclaimed picks off the beaten path".to_string()),
            kind: HomeRowKind::HiddenGems,
            items: gem_items,
        });
    }

    PersonalizedHomeFeed {
        hero,
        featured,
        rows,
        recompute_ms: started.elapsed().as_millis() as u64,
    }
}

/// Computes a profile's genre affinity map from recent `watch_history` items,
/// combining recency-weighted genres into a normalized `genre_id -> weight` map.
pub fn watch_history_genre_weights(history: &[&MediaItem]) -> HashMap<u64, f64> {
    let mut weights: HashMap<u64, f64> = HashMap::new();
    let total = history.len().max(1) as f64;
    for (idx, item) in history.iter().enumerate() {
        let recency = 1.0 - (idx as f64 / (total + 1.0)) * 0.5;
        for &gid in &item.genre_ids {
            *weights.entry(gid).or_insert(0.0) += recency;
        }
    }
    let max_w = weights.values().copied().fold(0.0_f64, f64::max);
    if max_w > 0.0 {
        for v in weights.values_mut() {
            *v /= max_w;
        }
    }
    weights
}

/// Dynamically orders Home discovery rails using `ProfileTaste` (`taste_vec` + `genre_affinities`),
/// local `watch_history` genre weights, and time-of-day context while keeping pinned
/// `TopPicks` / `Top10Today` rails at the front and discouraging adjacent duplicate genres.
pub fn order_home_discovery_rails(
    rails: Vec<HomeRow>,
    taste: &ProfileTaste,
    watch_history_genres: &HashMap<u64, f64>,
    local_hour: u8,
) -> Vec<HomeRow> {
    if rails.len() <= 2 {
        return rails;
    }

    let mut pinned = Vec::new();
    let mut dynamic = Vec::new();
    for row in rails {
        if matches!(row.kind, HomeRowKind::TopPicks | HomeRowKind::Top10Today) {
            pinned.push(row);
        } else {
            dynamic.push(row);
        }
    }

    let mut scored: Vec<(HomeRow, f64, Option<u64>)> = dynamic
        .into_iter()
        .map(|row| {
            let mut genre_counts: HashMap<u64, usize> = HashMap::new();
            let mut taste_sum = 0.0_f64;
            let mut history_sum = 0.0_f64;
            let mut rating_sum = 0.0_f64;
            let mut context_sum = 0.0_f64;

            for item in &row.items {
                for &gid in &item.genre_ids {
                    *genre_counts.entry(gid).or_insert(0) += 1;
                    taste_sum += taste.genre_affinities.get(&gid).copied().unwrap_or(0.0);
                    history_sum += watch_history_genres.get(&gid).copied().unwrap_or(0.0);
                }
                let toks = extract_item_tokens(item, None);
                let token_overlap: f64 = toks
                    .iter()
                    .filter_map(|t| taste.taste_vec.get(t))
                    .sum();
                taste_sum += token_overlap;
                rating_sum += bayesian_rating_prior(item.rating, item.vote_count);
                context_sum += compute_context_fit(local_hour, item, None);
            }

            let denom = (row.items.len().max(1)) as f64;
            let kind_bonus = match row.kind {
                HomeRowKind::BecauseYouWatched => 0.35,
                HomeRowKind::NewForYou => 0.15,
                HomeRowKind::Anime => {
                    let anim_aff = taste.genre_affinities.get(&ANIMATION_GENRE_ID).copied().unwrap_or(0.0)
                        + watch_history_genres.get(&ANIMATION_GENRE_ID).copied().unwrap_or(0.0);
                    if anim_aff > 0.25 { 0.45 } else { -0.05 }
                }
                _ => 0.0,
            };

            let score = (0.40 * (taste_sum / denom))
                + (0.30 * (history_sum / denom))
                + (0.15 * (rating_sum / denom))
                + (0.15 * (context_sum / denom))
                + kind_bonus;

            let dominant_genre = genre_counts
                .into_iter()
                .max_by_key(|&(_, count)| count)
                .map(|(gid, _)| gid);

            (row, score, dominant_genre)
        })
        .collect();

    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.0.id.cmp(&b.0.id))
    });

    // Greedy diversity pass so two consecutive rails don't share the same dominant genre when avoidable.
    let mut ordered = Vec::with_capacity(pinned.len() + scored.len());
    ordered.extend(pinned);

    let mut last_genre: Option<u64> = None;
    let mut remaining = scored;
    while !remaining.is_empty() {
        let pick_idx = remaining
            .iter()
            .position(|(_, _, dom)| dom.is_none() || *dom != last_genre)
            .unwrap_or(0);
        let (row, _, dom) = remaining.remove(pick_idx);
        last_genre = dom;
        ordered.push(row);
    }

    ordered
}

/// Ranks "Because You Watched [Title]" candidates by combining seed item similarity,
/// profile `taste_vec` + `neg_vec`, `watch_history` exclusion, and Bayesian rating,
/// then applies Maximal Marginal Relevance (MMR, `λ = 0.7`) to preserve diversity.
#[allow(clippy::too_many_arguments)]
pub fn rank_because_you_watched_candidates(
    seed_item: &MediaItem,
    seed_features: Option<&ItemFeatures>,
    candidates: &[MediaItem],
    features_by_key: &HashMap<MediaKey, ItemFeatures>,
    taste: &ProfileTaste,
    watch_history_keys: &HashSet<MediaKey>,
    excluded_keys: &HashSet<MediaKey>,
    limit: usize,
) -> Vec<MediaItem> {
    if limit == 0 || candidates.is_empty() {
        return Vec::new();
    }

    let seed_key = item_key(seed_item);
    let mut filtered: Vec<&MediaItem> = Vec::new();
    let mut seen: HashSet<MediaKey> = HashSet::new();

    for item in candidates {
        let key = item_key(item);
        if key == seed_key
            || watch_history_keys.contains(&key)
            || excluded_keys.contains(&key)
            || taste.not_interested_keys.contains(&key)
            || !seen.insert(key)
        {
            continue;
        }
        filtered.push(item);
    }

    if filtered.is_empty() {
        return Vec::new();
    }

    // Build compact IDF vectors for seed + candidates.
    let mut token_to_id: HashMap<String, u32> = HashMap::new();
    let mut df: Vec<usize> = Vec::new();

    let mut intern_doc = |toks: Vec<String>| -> Vec<u32> {
        let mut ids: Vec<u32> = toks
            .into_iter()
            .map(|t| {
                if let Some(&id) = token_to_id.get(&t) {
                    id
                } else {
                    let id = df.len() as u32;
                    token_to_id.insert(t, id);
                    df.push(0);
                    id
                }
            })
            .collect();
        ids.sort_unstable();
        ids.dedup();
        for &id in &ids {
            df[id as usize] += 1;
        }
        ids
    };

    let seed_ids = intern_doc(extract_item_tokens(seed_item, seed_features));
    let cand_ids: Vec<Vec<u32>> = filtered
        .iter()
        .map(|item| {
            let key = item_key(item);
            intern_doc(extract_item_tokens(item, features_by_key.get(&key)))
        })
        .collect();

    let doc_count = (1 + filtered.len()) as f64;
    let idf: Vec<f64> = df
        .iter()
        .map(|&c| ((doc_count + 1.0) / (c as f64 + 1.0)).ln() + 1.0)
        .collect();

    let to_compact = |ids: &[u32]| -> CompactVec {
        let mut norm_sq = 0.0;
        let mut v: CompactVec = ids
            .iter()
            .map(|&id| {
                let w = idf[id as usize];
                norm_sq += w * w;
                (id, w)
            })
            .collect();
        let norm = norm_sq.sqrt();
        if norm > 0.0 {
            for (_, w) in &mut v {
                *w /= norm;
            }
        }
        v
    };

    let seed_vec = to_compact(&seed_ids);
    let cand_vecs: Vec<CompactVec> = cand_ids.iter().map(|ids| to_compact(ids)).collect();

    let mut taste_dense = vec![0.0_f64; idf.len()];
    let mut neg_dense = vec![0.0_f64; idf.len()];
    for (tok, &w) in &taste.taste_vec {
        if let Some(&id) = token_to_id.get(tok) {
            taste_dense[id as usize] = w;
        }
    }
    for (tok, &w) in &taste.neg_vec {
        if let Some(&id) = token_to_id.get(tok) {
            neg_dense[id as usize] = w;
        }
    }

    let scored: Vec<ScoredCompact<'_>> = filtered
        .iter()
        .zip(cand_vecs.iter())
        .map(|(&item, vec)| {
            let seed_sim = cosine_sim_compact(vec, &seed_vec);
            let taste_sim: f64 = vec.iter().map(|&(id, w)| w * taste_dense[id as usize]).sum();
            let neg_sim: f64 = vec.iter().map(|&(id, w)| w * neg_dense[id as usize]).sum();
            let rating_prior = bayesian_rating_prior(item.rating, item.vote_count);
            let score = (0.50 * seed_sim) + (0.35 * taste_sim) + (0.15 * rating_prior) - (0.45 * neg_sim);
            (item, score, vec.as_slice())
        })
        .collect();

    mmr_select_compact(&scored, limit, DEFAULT_MMR_LAMBDA)
}

#[allow(clippy::too_many_arguments)]
fn inject_exploration_slots(
    top_picks: &mut [MediaItem],
    scored_candidates: &[ScoredCompact<'_>],
    top_two_genres: &HashSet<u64>,
    watched_keys: &HashSet<MediaKey>,
    completed_keys: &HashSet<MediaKey>,
    dropped_or_disliked_keys: &HashSet<MediaKey>,
    used_top_rows: &HashSet<MediaKey>,
    features_by_key: &HashMap<MediaKey, ItemFeatures>,
    exclude_animation: bool,
) {
    if top_picks.len() < 10 || top_two_genres.is_empty() {
        return;
    }

    let mut chosen_keys: HashSet<MediaKey> = top_picks.iter().map(item_key).collect();

    // Candidate pool for exploration: novel items outside the profile's top-2 genres,
    // ranked by Bayesian rating prior descending.
    let mut exploration_pool: Vec<(&MediaItem, f64)> = scored_candidates
        .iter()
        .filter_map(|(item, _, _)| {
            let key = item_key(item);
            if chosen_keys.contains(&key)
                || used_top_rows.contains(&key)
                || watched_keys.contains(&key)
                || completed_keys.contains(&key)
                || dropped_or_disliked_keys.contains(&key)
            {
                return None;
            }
            if exclude_animation && is_animation_item(item, features_by_key.get(&key)) {
                return None;
            }
            let genres = item_genres(item, features_by_key.get(&key));
            if genres.is_empty() || genres.iter().any(|g| top_two_genres.contains(g)) {
                return None;
            }
            let prior = bayesian_rating_prior(item.rating, item.vote_count);
            Some((*item, prior))
        })
        .collect();

    exploration_pool.sort_by(|a, b| cmp_scored_items(a.0, a.1, b.0, b.1));

    let mut exp_iter = exploration_pool.into_iter();
    let mut slot = 9; // 10th slot (0-indexed), then 20th slot, etc.
    while slot < top_picks.len() {
        let next_unique = exp_iter.find(|(exp_item, _)| !chosen_keys.contains(&item_key(exp_item)));
        if let Some((exp_item, _)) = next_unique {
            let old_key = item_key(&top_picks[slot]);
            chosen_keys.remove(&old_key);
            chosen_keys.insert(item_key(exp_item));
            top_picks[slot] = exp_item.clone();
        } else {
            break;
        }
        slot += 10;
    }
}

#[inline]
fn is_animation_item(item: &MediaItem, features: Option<&ItemFeatures>) -> bool {
    item.is_animation()
        || features.is_some_and(|f| f.genre_ids.contains(&ANIMATION_GENRE_ID))
}

fn dedup_row_items(items: &mut Vec<MediaItem>) {
    let mut seen: HashSet<MediaKey> = HashSet::with_capacity(items.len());
    items.retain(|item| seen.insert(item_key(item)));
}

#[inline]
fn item_key(item: &MediaItem) -> MediaKey {
    (item.media_type.clone(), item.id)
}

fn upsert_candidate(pool: &mut HashMap<MediaKey, MediaItem>, item: &MediaItem) {
    let key = item_key(item);
    match pool.get_mut(&key) {
        None => {
            pool.insert(key, item.clone());
        }
        Some(existing) => {
            if existing.backdrop_url.is_none() && item.backdrop_url.is_some() {
                existing.backdrop_url = item.backdrop_url.clone();
            }
            if existing.poster_url.is_none() && item.poster_url.is_some() {
                existing.poster_url = item.poster_url.clone();
            }
            if existing.overview.trim().is_empty() && !item.overview.trim().is_empty() {
                existing.overview = item.overview.clone();
            }
            if existing.genre_ids.is_empty() && !item.genre_ids.is_empty() {
                existing.genre_ids = item.genre_ids.clone();
            }
            if item.vote_count > existing.vote_count {
                existing.vote_count = item.vote_count;
                existing.rating = item.rating;
            }
        }
    }
}

fn collect_signal_genres(ev: &SignalEvent, features: Option<&ItemFeatures>) -> Vec<u64> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    if let Some(item) = &ev.item {
        for &g in &item.genre_ids {
            if seen.insert(g) {
                out.push(g);
            }
        }
    }
    if let Some(f) = features {
        for &g in &f.genre_ids {
            if seen.insert(g) {
                out.push(g);
            }
        }
    }
    out
}

fn item_genres(item: &MediaItem, features: Option<&ItemFeatures>) -> Vec<u64> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for &g in &item.genre_ids {
        if seen.insert(g) {
            out.push(g);
        }
    }
    if let Some(f) = features {
        for &g in &f.genre_ids {
            if seen.insert(g) {
                out.push(g);
            }
        }
    }
    out
}

#[inline]
fn unix_secs_to_year(unix_secs: u64) -> u16 {
    1970_u16.saturating_add((unix_secs / SECONDS_PER_YEAR) as u16)
}

fn parse_item_year(item: &MediaItem) -> Option<u16> {
    if let Some(y) = item.year.as_deref()
        && let Ok(parsed) = y.trim().parse::<u16>()
        && (1880..=2100).contains(&parsed)
    {
        return Some(parsed);
    }
    if let Some(rd) = item.release_date.as_deref() {
        let prefix: String = rd.trim().chars().take(4).collect();
        if let Ok(parsed) = prefix.parse::<u16>()
            && (1880..=2100).contains(&parsed)
        {
            return Some(parsed);
        }
    }
    None
}

fn compute_popularity_recency(vote_count: u64, item_year: Option<u16>, current_year: u16) -> f64 {
    let pop = ((vote_count as f64 + 1.0).ln() / 10.0).clamp(0.0, 1.0);
    let recency = match item_year {
        Some(y) => match current_year.saturating_sub(y) {
            0..=1 => 1.0,
            2..=3 => 0.85,
            4..=6 => 0.65,
            7..=12 => 0.45,
            13..=25 => 0.30,
            _ => 0.20,
        },
        None => 0.40,
    };
    (0.60 * pop) + (0.40 * recency)
}

fn compute_freshness(item_year: Option<u16>, current_year: u16, is_unseen: bool) -> f64 {
    let release_boost: f64 = match item_year {
        Some(y) => match current_year.saturating_sub(y) {
            0..=2 => 0.60,
            3..=4 => 0.30,
            _ => 0.10,
        },
        None => 0.15,
    };
    let unseen_boost: f64 = if is_unseen { 0.40 } else { 0.0 };
    (release_boost + unseen_boost).clamp(0.0, 1.0)
}

fn compute_context_fit(
    local_hour: u8,
    item: &MediaItem,
    features: Option<&ItemFeatures>,
) -> f64 {
    let bucket = features
        .and_then(|f| f.runtime_bucket.as_deref())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if item.media_type.eq_ignore_ascii_case("tv") {
                "short".to_string()
            } else {
                "medium".to_string()
            }
        });

    let hour = local_hour % 24;
    let is_prime_evening = (19..=22).contains(&hour);
    let is_early_evening = (17..=18).contains(&hour);

    if is_prime_evening {
        match bucket.as_str() {
            "long" | "epic" => 1.0,
            "medium" | "standard" => 0.80,
            "short" | "mini" => 0.50,
            _ => 0.65,
        }
    } else if is_early_evening {
        match bucket.as_str() {
            "medium" | "standard" => 0.90,
            "short" | "mini" => 0.80,
            "long" | "epic" => 0.70,
            _ => 0.75,
        }
    } else {
        // Daytime or late night: slightly favors shorter runtimes / TV episodes.
        match bucket.as_str() {
            "short" | "mini" => 1.0,
            "medium" | "standard" => 0.65,
            "long" | "epic" => 0.35,
            _ => 0.60,
        }
    }
}

#[inline]
fn cmp_scored_items(a: &MediaItem, score_a: f64, b: &MediaItem, score_b: f64) -> Ordering {
    score_b
        .total_cmp(&score_a)
        .then_with(|| cmp_items_deterministic(a, b))
}

#[inline]
fn cmp_items_deterministic(a: &MediaItem, b: &MediaItem) -> Ordering {
    a.media_type.cmp(&b.media_type).then_with(|| a.id.cmp(&b.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item(id: u64, media_type: &str, genres: Vec<u64>, year: &str) -> MediaItem {
        MediaItem {
            id,
            media_type: media_type.to_string(),
            title: format!("Title {id}"),
            overview: "A compelling story.".to_string(),
            poster_url: Some("https://img/p.jpg".to_string()),
            backdrop_url: Some("https://img/b.jpg".to_string()),
            release_date: Some(format!("{year}-05-01")),
            year: Some(year.to_string()),
            rating: 8.2,
            vote_count: 1200,
            genre_ids: genres,
            certification: None,
            imdb_rating: None,
            imdb_votes: None,
        }
    }

    #[test]
    fn decay_half_life_is_90_days() {
        assert!((time_decay(0) - 1.0).abs() < 1e-12);
        assert!((time_decay(90 * 86_400) - 0.5).abs() < 1e-12);
        assert!((time_decay(180 * 86_400) - 0.25).abs() < 1e-12);
    }

    #[test]
    fn bayesian_prior_shrinks_low_vote_items_toward_mean() {
        let low_votes = bayesian_rating_prior(9.8, 5);
        let high_votes = bayesian_rating_prior(9.0, 10_000);
        assert!(high_votes > low_votes);
        assert!((bayesian_rating_prior(6.8, 0) - 0.68).abs() < 1e-9);
    }

    #[test]
    fn extract_tokens_merges_item_and_features() {
        let item = sample_item(1, "movie", vec![878], "2014");
        let feat = ItemFeatures {
            media_type: "movie".to_string(),
            media_id: 1,
            genre_ids: vec![878, 18],
            keyword_ids: vec![100, 200],
            top_cast_ids: vec![1, 2, 3, 4, 5, 6],
            director_ids: vec![525],
            original_language: Some("EN".to_string()),
            decade: None,
            runtime_bucket: Some("long".to_string()),
        };
        let toks = extract_item_tokens(&item, Some(&feat));
        assert!(toks.contains(&"g:878".to_string()));
        assert!(toks.contains(&"g:18".to_string()));
        assert!(toks.contains(&"kw:100".to_string()));
        assert!(toks.contains(&"cast:5".to_string()));
        assert!(!toks.contains(&"cast:6".to_string()));
        assert!(toks.contains(&"dir:525".to_string()));
        assert!(toks.contains(&"lang:en".to_string()));
        assert!(toks.contains(&"dec:2010".to_string()));
        assert!(toks.contains(&"rt:long".to_string()));
        assert!(toks.contains(&"type:movie".to_string()));
    }

    #[test]
    fn separates_anime_from_live_action_and_dedups_rows() {
        let now = 1_750_000_000_u64;
        let mut live_action = Vec::new();
        for i in 1..=45_u64 {
            let genre = match i % 3 {
                0 => vec![28, 53],
                1 => vec![878, 18],
                _ => vec![35, 80],
            };
            live_action.push(sample_item(i, "movie", genre, "2024"));
        }
        let mut anime_movies = Vec::new();
        for i in 100..=108_u64 {
            anime_movies.push(sample_item(i, "movie", vec![16, 28], "2024"));
        }
        let mut anime_tv = Vec::new();
        for i in 200..=208_u64 {
            anime_tv.push(sample_item(i, "tv", vec![16, 10759], "2024"));
        }

        let base_feed = HomeFeed {
            hero: live_action.first().cloned(),
            featured: live_action.iter().take(6).cloned().collect(),
            trending_all: live_action.iter().take(12).cloned().collect(),
            trending_movies: live_action.iter().take(15).cloned().collect(),
            popular_movies: live_action.iter().skip(10).cloned().collect(),
            anime_movies: anime_movies.clone(),
            anime_tv: anime_tv.clone(),
            ..Default::default()
        };

        // Live-action profile: Animation should be separated into HomeRowKind::Anime.
        let live_feed = build_personalized_home(&RecoInput {
            profile_name: "Alex".to_string(),
            now_unix_secs: now,
            local_hour: 20,
            signals: vec![SignalEvent {
                id: 1,
                profile_id: 1,
                media_type: "movie".to_string(),
                media_id: 1,
                kind: SignalKind::Like,
                weight: 1.0,
                item: Some(live_action[0].clone()),
                created_at: now - 3600,
            }],
            hidden_keys: HashSet::new(),
            watched_keys: HashSet::new(),
            continue_watching_keys: HashSet::new(),
            features_by_key: HashMap::new(),
            seed_candidates: HashMap::new(),
            discover_candidates: Vec::new(),
            base_feed: base_feed.clone(),
        });

        let mut seen_across_primary: HashSet<MediaKey> = HashSet::new();
        let mut found_anime_row = false;
        for row in &live_feed.rows {
            // Every row must be strictly deduplicated internally.
            let mut row_seen = HashSet::new();
            for item in &row.items {
                assert!(
                    row_seen.insert(item_key(item)),
                    "duplicate item {:?} inside row '{}'",
                    item_key(item),
                    row.title
                );
            }
            match row.kind {
                HomeRowKind::Anime => {
                    found_anime_row = true;
                    assert!(!row.items.is_empty());
                    assert!(row.items.iter().all(|m| m.is_animation()));
                }
                HomeRowKind::TopPicks
                | HomeRowKind::Top10Today
                | HomeRowKind::GenreAffinity
                | HomeRowKind::NewForYou
                | HomeRowKind::HiddenGems => {
                    assert!(
                        row.items.iter().all(|m| !m.is_animation()),
                        "animation leaked into live-action row '{}'",
                        row.title
                    );
                }
                HomeRowKind::BecauseYouWatched => {}
            }
            if matches!(
                row.kind,
                HomeRowKind::TopPicks
                    | HomeRowKind::BecauseYouWatched
                    | HomeRowKind::Top10Today
                    | HomeRowKind::GenreAffinity
            ) {
                for item in &row.items {
                    assert!(
                        seen_across_primary.insert(item_key(item)),
                        "duplicate item {:?} repeated across primary rows (in '{}')",
                        item_key(item),
                        row.title
                    );
                }
            }
        }
        assert!(found_anime_row, "dedicated Anime & Animation row must be emitted");

        // Animation-loving profile: Anime & Animation row gets top billing right after TopPicks.
        let anime_feed = build_personalized_home(&RecoInput {
            profile_name: "Mina".to_string(),
            now_unix_secs: now,
            local_hour: 20,
            signals: vec![
                SignalEvent {
                    id: 1,
                    profile_id: 2,
                    media_type: "movie".to_string(),
                    media_id: 100,
                    kind: SignalKind::Like,
                    weight: 1.5,
                    item: Some(anime_movies[0].clone()),
                    created_at: now - 1000,
                },
                SignalEvent {
                    id: 2,
                    profile_id: 2,
                    media_type: "tv".to_string(),
                    media_id: 200,
                    kind: SignalKind::Completed,
                    weight: 2.0,
                    item: Some(anime_tv[0].clone()),
                    created_at: now - 500,
                },
            ],
            hidden_keys: HashSet::new(),
            watched_keys: HashSet::new(),
            continue_watching_keys: HashSet::new(),
            features_by_key: HashMap::new(),
            seed_candidates: HashMap::new(),
            discover_candidates: Vec::new(),
            base_feed,
        });
        assert!(anime_feed.rows.len() >= 2);
        assert_eq!(anime_feed.rows[0].kind, HomeRowKind::TopPicks);
        assert_eq!(anime_feed.rows[1].kind, HomeRowKind::Anime);
    }

    #[test]
    fn order_home_discovery_rails_ranks_by_taste_and_history_with_pinned_first() {
        let mut taste = ProfileTaste::default();
        taste.genre_affinities.insert(878, 0.9);
        taste.genre_affinities.insert(35, 0.2);

        let mut history_genres = HashMap::new();
        history_genres.insert(878, 1.0);

        let mut scifi_item = sample_item(1, "movie", vec![878], "2024");
        scifi_item.title = "Dune".into();
        let mut comedy_item = sample_item(2, "movie", vec![35], "2024");
        comedy_item.title = "Comedy Hit".into();
        let mut top_item = sample_item(3, "movie", vec![18], "2024");
        top_item.title = "Top Pick".into();

        let rails = vec![
            HomeRow {
                id: "genre_35".into(),
                title: "Comedy".into(),
                subtitle: None,
                kind: HomeRowKind::GenreAffinity,
                items: vec![comedy_item],
            },
            HomeRow {
                id: "top_picks".into(),
                title: "Top Picks".into(),
                subtitle: None,
                kind: HomeRowKind::TopPicks,
                items: vec![top_item],
            },
            HomeRow {
                id: "genre_878".into(),
                title: "Sci-Fi".into(),
                subtitle: None,
                kind: HomeRowKind::GenreAffinity,
                items: vec![scifi_item],
            },
        ];

        let ordered = order_home_discovery_rails(rails, &taste, &history_genres, 21);
        assert_eq!(ordered[0].id, "top_picks");
        assert_eq!(ordered[1].id, "genre_878");
        assert_eq!(ordered[2].id, "genre_35");
    }

    #[test]
    fn rank_because_you_watched_candidates_excludes_watched_and_preserves_diversity() {
        let mut seed = sample_item(10, "movie", vec![878, 53], "2010");
        seed.title = "Inception".into();
        let mut watched = sample_item(11, "movie", vec![878, 53], "2020");
        watched.title = "Tenet".into();
        let mut match_a = sample_item(12, "movie", vec![878, 18], "2014");
        match_a.title = "Interstellar".into();
        let mut match_b = sample_item(13, "movie", vec![53, 9648], "2010");
        match_b.title = "Shutter Island".into();
        let mut off_genre = sample_item(14, "movie", vec![10749, 35], "2022");
        off_genre.title = "Random Romcom".into();

        let mut taste = ProfileTaste::default();
        taste.taste_vec.insert("genre:878".into(), 0.8);
        taste.taste_vec.insert("genre:53".into(), 0.6);

        let mut watch_history = HashSet::new();
        watch_history.insert(item_key(&watched));

        let ranked = rank_because_you_watched_candidates(
            &seed,
            None,
            &[seed.clone(), watched, match_a.clone(), match_b, off_genre],
            &HashMap::new(),
            &taste,
            &watch_history,
            &HashSet::new(),
            5,
        );

        assert!(!ranked.iter().any(|m| m.id == 10 || m.id == 11));
        assert_eq!(ranked[0].id, 12);
    }
}
