use std::collections::HashSet;

use crate::models::{HomeFeed, MediaItem};

#[derive(Debug, Clone)]
pub struct FuzzyMatch {
    pub item: MediaItem,
    pub score: i64,
}

fn is_word_boundary(s: &str, byte_idx: usize) -> bool {
    if byte_idx == 0 {
        return true;
    }
    matches!(
        s[..byte_idx].chars().next_back(),
        Some(' ' | '-' | ':' | '/' | '_' | '(' | '[' | '\'')
    )
}

fn subsequence_score(q: &str, c: &str) -> Option<i64> {
    let mut q_chars = q.chars();
    let mut target = q_chars.next()?;

    let mut score: i64 = 0;
    let mut streak: i64 = 0;
    let mut first_match_idx: Option<usize> = None;
    let mut prev_match_idx: Option<usize> = None;
    let mut prev_is_boundary = true;

    for (idx, ch) in c.chars().enumerate() {
        if ch == target {
            if first_match_idx.is_none() {
                first_match_idx = Some(idx);
            }
            score += 10;
            if prev_is_boundary {
                score += 45;
            }
            if let Some(prev) = prev_match_idx {
                let gap = idx - prev - 1;
                if gap == 0 {
                    streak += 1;
                    score += 18 * streak;
                } else {
                    streak = 0;
                    score -= (gap as i64) * 2;
                }
            }
            prev_match_idx = Some(idx);

            match q_chars.next() {
                Some(next_target) => target = next_target,
                None => {
                    let early_bonus = 25 - (first_match_idx.unwrap_or(25) as i64).min(25);
                    score += early_bonus;
                    return if score > 0 {
                        Some(score.min(380))
                    } else {
                        None
                    };
                }
            }
        }
        prev_is_boundary = matches!(ch, ' ' | '-' | ':' | '/' | '_' | '(' | '[' | '\'');
    }

    None
}

fn is_edit_distance_le_one(a: &[char], b: &[char]) -> bool {
    let la = a.len();
    let lb = b.len();
    if la.abs_diff(lb) > 1 {
        return false;
    }
    if la == lb {
        let mut diffs = 0usize;
        let mut first_diff = None;
        for i in 0..la {
            if a[i] != b[i] {
                diffs += 1;
                if diffs == 1 {
                    first_diff = Some(i);
                } else if diffs == 2 {
                    // Allow a single adjacent transposition (Damerau-Levenshtein <= 1)
                    if let Some(p) = first_diff
                        && i == p + 1
                        && a[p] == b[i]
                        && a[i] == b[p]
                    {
                        continue;
                    }
                    return false;
                } else {
                    return false;
                }
            }
        }
        return true;
    }

    let (short, long) = if la < lb { (a, b) } else { (b, a) };
    let mut i = 0usize;
    let mut j = 0usize;
    let mut skipped = false;
    while i < short.len() && j < long.len() {
        if short[i] == long[j] {
            i += 1;
            j += 1;
        } else if !skipped {
            skipped = true;
            j += 1;
        } else {
            return false;
        }
    }
    true
}

fn typo_word_score(q: &str, c: &str) -> Option<i64> {
    let q_words: Vec<&str> = q
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    if q_words.is_empty() {
        return None;
    }
    let c_words: Vec<&str> = c
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    if c_words.is_empty() {
        return None;
    }

    let mut total: i64 = 0;
    for qw in &q_words {
        let qw_chars: Vec<char> = qw.chars().collect();
        let mut best_word_score: Option<i64> = None;

        for (cw_idx, cw) in c_words.iter().enumerate() {
            let pos_bonus = 20 - (cw_idx as i64).min(20);
            let candidate_score = if *cw == *qw {
                Some(120 + pos_bonus)
            } else if cw.starts_with(qw) {
                Some(90 + pos_bonus)
            } else if qw_chars.len() >= 4 && qw.len().abs_diff(cw.len()) <= 4 {
                let cw_chars: Vec<char> = cw.chars().collect();
                if is_edit_distance_le_one(&qw_chars, &cw_chars) {
                    Some(100 + pos_bonus)
                } else {
                    None
                }
            } else {
                None
            };

            if let Some(s) = candidate_score {
                best_word_score = Some(best_word_score.map_or(s, |prev| prev.max(s)));
            }
        }

        total += best_word_score?;
    }

    Some(total.min(360))
}

/// Computes a fuzzy match score between `query` and `candidate`.
///
/// Scoring tiers:
/// - Exact match: `1000`
/// - Prefix match: `650..=730`
/// - Word-boundary substring match: `600..=630`
/// - Mid-word substring match: `400..=430`
/// - Ordered subsequence or single-character typo match: `1..=380`
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i64> {
    let q = query.trim().to_ascii_lowercase();
    let c = candidate.trim().to_ascii_lowercase();
    if q.is_empty() || c.is_empty() {
        return None;
    }

    if q == c {
        return Some(1000);
    }

    if c.starts_with(&q) {
        let ratio_bonus = (q.len() as i64 * 80) / (c.len().max(1) as i64);
        return Some(650 + ratio_bonus);
    }

    if let Some(pos) = c.find(&q) {
        let mut best_pos = pos;
        let mut at_boundary = is_word_boundary(&c, pos);
        if !at_boundary {
            let mut search_from = pos + q.len();
            while search_from < c.len() {
                if let Some(rel) = c[search_from..].find(&q) {
                    let abs = search_from + rel;
                    if is_word_boundary(&c, abs) {
                        at_boundary = true;
                        best_pos = abs;
                        break;
                    }
                    search_from = abs + q.len();
                } else {
                    break;
                }
            }
        }
        let boundary_bonus = if at_boundary { 200 } else { 0 };
        let early_bonus = 30 - (best_pos as i64).min(30);
        return Some(400 + boundary_bonus + early_bonus);
    }

    let subseq = subsequence_score(&q, &c);
    let typo = typo_word_score(&q, &c);
    match (subseq, typo) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn extend_unique(
    seen: &mut HashSet<(String, u64)>,
    corpus: &mut Vec<MediaItem>,
    items: &[MediaItem],
) {
    for item in items {
        if seen.insert((item.media_type.clone(), item.id)) {
            corpus.push(item.clone());
        }
    }
}

/// Collects and deduplicates searchable media items by `(media_type, id)`
/// across watch history, watchlist, and all `HomeFeed` sections.
pub fn collect_searchable_corpus(
    feed: Option<&HomeFeed>,
    history: &[MediaItem],
    watchlist: &[MediaItem],
) -> Vec<MediaItem> {
    let mut seen: HashSet<(String, u64)> = HashSet::new();
    let mut corpus = Vec::new();

    extend_unique(&mut seen, &mut corpus, history);
    extend_unique(&mut seen, &mut corpus, watchlist);

    if let Some(f) = feed {
        if let Some(hero) = &f.hero {
            extend_unique(&mut seen, &mut corpus, std::slice::from_ref(hero));
        }
        extend_unique(&mut seen, &mut corpus, &f.featured);
        extend_unique(&mut seen, &mut corpus, &f.trending_all);
        extend_unique(&mut seen, &mut corpus, &f.trending_movies);
        extend_unique(&mut seen, &mut corpus, &f.trending_tv);
        extend_unique(&mut seen, &mut corpus, &f.top_rated_movies);
        extend_unique(&mut seen, &mut corpus, &f.top_rated_tv);
        extend_unique(&mut seen, &mut corpus, &f.now_playing);
        extend_unique(&mut seen, &mut corpus, &f.popular_movies);
        extend_unique(&mut seen, &mut corpus, &f.popular_tv);
        extend_unique(&mut seen, &mut corpus, &f.action_movies);
        extend_unique(&mut seen, &mut corpus, &f.scifi_movies);
        extend_unique(&mut seen, &mut corpus, &f.comedy_movies);
        extend_unique(&mut seen, &mut corpus, &f.drama_crime_movies);
        extend_unique(&mut seen, &mut corpus, &f.horror_mystery_movies);
        extend_unique(&mut seen, &mut corpus, &f.anime_movies);
        extend_unique(&mut seen, &mut corpus, &f.crime_drama_tv);
        extend_unique(&mut seen, &mut corpus, &f.scifi_fantasy_tv);
        extend_unique(&mut seen, &mut corpus, &f.comedy_tv);
        extend_unique(&mut seen, &mut corpus, &f.action_adventure_tv);
        extend_unique(&mut seen, &mut corpus, &f.mystery_tv);
        extend_unique(&mut seen, &mut corpus, &f.anime_tv);
        extend_unique(&mut seen, &mut corpus, &f.thriller_movies);
        extend_unique(&mut seen, &mut corpus, &f.fantasy_adventure_movies);
        extend_unique(&mut seen, &mut corpus, &f.medieval_fantasy_movies);
        extend_unique(&mut seen, &mut corpus, &f.medieval_fantasy_tv);
        extend_unique(&mut seen, &mut corpus, &f.romance_movies);
        extend_unique(&mut seen, &mut corpus, &f.classics_movies);
        extend_unique(&mut seen, &mut corpus, &f.international_movies);
        extend_unique(&mut seen, &mut corpus, &f.documentary_movies);
        extend_unique(&mut seen, &mut corpus, &f.kdrama_intl_tv);
        extend_unique(&mut seen, &mut corpus, &f.thriller_tv);
        extend_unique(&mut seen, &mut corpus, &f.docuseries_tv);
        extend_unique(&mut seen, &mut corpus, &f.miniseries_tv);
    }

    corpus
}

/// Runs a zero-network local fuzzy search over `corpus`.
///
/// Matches `item.title` with primary weight and falls back to `item.year` and
/// `item.overview` with secondary weight when the title does not match.
/// Results are sorted descending by `(score, vote_count)` and truncated to `limit`.
pub fn search_local(query: &str, corpus: &[MediaItem], limit: usize) -> Vec<FuzzyMatch> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() || limit == 0 {
        return Vec::new();
    }

    let mut matches: Vec<FuzzyMatch> = Vec::new();
    for item in corpus {
        let score = if let Some(title_score) = fuzzy_score(&q, &item.title) {
            Some(title_score)
        } else {
            let year_score = item
                .year
                .as_deref()
                .and_then(|y| fuzzy_score(&q, y))
                .map(|s| (s / 4).max(1));

            let overview_score = if q.len() >= 3 {
                let ov = item.overview.to_ascii_lowercase();
                ov.find(&q).map(|pos| {
                    if is_word_boundary(&ov, pos) {
                        120
                    } else {
                        80
                    }
                })
            } else {
                None
            };

            match (year_score, overview_score) {
                (Some(y), Some(o)) => Some(y.max(o)),
                (Some(y), None) => Some(y),
                (None, Some(o)) => Some(o),
                (None, None) => None,
            }
        };

        if let Some(score) = score {
            matches.push(FuzzyMatch {
                item: item.clone(),
                score,
            });
        }
    }

    matches.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.item.vote_count.cmp(&a.item.vote_count))
    });
    matches.truncate(limit);
    matches
}

/// Combines local fuzzy hits and remote TMDB hits, deduplicates by `(media_type, id)`,
/// boosts exact and prefix title matches to the top, and truncates to `limit`.
pub fn merge_search_results(
    local: &[MediaItem],
    remote: &[MediaItem],
    query: &str,
    limit: usize,
) -> Vec<MediaItem> {
    if limit == 0 {
        return Vec::new();
    }

    let q = query.trim().to_ascii_lowercase();
    let mut seen: HashSet<(String, u64)> = HashSet::new();
    let mut combined: Vec<MediaItem> = Vec::with_capacity(local.len() + remote.len());

    extend_unique(&mut seen, &mut combined, local);
    extend_unique(&mut seen, &mut combined, remote);

    if !q.is_empty() {
        combined.sort_by(|a, b| {
            let rank = |item: &MediaItem| -> (u8, i64, u64) {
                let title = item.title.trim().to_ascii_lowercase();
                let tier = if title == q {
                    3
                } else if title.starts_with(&q) {
                    2
                } else if fuzzy_score(&q, &title).is_some() {
                    1
                } else {
                    0
                };
                let score = fuzzy_score(&q, &title).unwrap_or(0);
                (tier, score, item.vote_count)
            };

            rank(b).cmp(&rank(a))
        });
    }

    combined.truncate(limit);
    combined
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    fn make_item(
        id: u64,
        media_type: &str,
        title: &str,
        year: Option<&str>,
        overview: &str,
        vote_count: u64,
    ) -> MediaItem {
        MediaItem {
            id,
            media_type: media_type.to_string(),
            title: title.to_string(),
            overview: overview.to_string(),
            poster_url: None,
            backdrop_url: None,
            release_date: year.map(|y| format!("{y}-01-01")),
            year: year.map(str::to_string),
            rating: 8.0,
            vote_count,
            genre_ids: vec![],
            certification: None,
            imdb_rating: None,
            imdb_votes: None,
        }
    }

    #[test]
    fn fuzzy_matches_prefix_initials_and_typos() {
        let exact = fuzzy_score("Interstellar", "Interstellar").expect("exact should match");
        let prefix = fuzzy_score("Inter", "Interstellar").expect("prefix should match");
        let boundary =
            fuzzy_score("Rings", "Lord of the Rings").expect("word-boundary substring should match");
        let midword =
            fuzzy_score("stell", "Interstellar").expect("mid-word substring should match");

        assert_eq!(exact, 1000);
        assert!(prefix >= 650 && prefix < exact);
        assert!(boundary >= 600 && boundary < prefix);
        assert!(midword >= 400 && midword < boundary);

        // Abbreviations and initials
        assert!(fuzzy_score("lotr", "Lord of the Rings").is_some());
        assert!(fuzzy_score("brk bd", "Breaking Bad").is_some());
        assert!(fuzzy_score("intrslr", "Interstellar").is_some());

        // Single-character typo tolerance (deletion, substitution, insertion)
        assert!(fuzzy_score("interstelar", "Interstellar").is_some());
        assert!(fuzzy_score("interstellor", "Interstellar").is_some());
        assert!(fuzzy_score("interstellaar", "Interstellar").is_some());

        // Non-matches
        assert!(fuzzy_score("", "Interstellar").is_none());
        assert!(fuzzy_score("   ", "Interstellar").is_none());
        assert!(fuzzy_score("zzzzzz", "Interstellar").is_none());
    }

    #[test]
    fn local_search_under_150ms_on_600_items() {
        let mut corpus: Vec<MediaItem> = (0..599)
            .map(|i| {
                make_item(
                    i + 1,
                    if i % 2 == 0 { "movie" } else { "tv" },
                    &format!("Catalog Entry Number {i}"),
                    Some("2022"),
                    "An unrelated catalog description used for benchmarking local search speed.",
                    100 + i,
                )
            })
            .collect();

        corpus.push(make_item(
            9999,
            "movie",
            "Interstellar",
            Some("2014"),
            "A team of explorers travel through a wormhole in space.",
            35_000,
        ));

        let start = Instant::now();
        let results = search_local("interstelar", &corpus, 20);
        let elapsed = start.elapsed();

        assert!(
            elapsed.as_millis() < 150,
            "local search took {}ms, expected < 150ms",
            elapsed.as_millis()
        );
        assert!(!results.is_empty());
        assert_eq!(results[0].item.title, "Interstellar");
    }

    #[test]
    fn merge_search_results_dedups_and_ranks_exact_first() {
        let local = vec![
            make_item(1, "movie", "Dune: Part Two", Some("2024"), "", 8_000),
            make_item(2, "movie", "Dune", Some("2021"), "", 12_000),
        ];
        let remote = vec![
            make_item(3, "tv", "Dune: Prophecy", Some("2024"), "", 1_500),
            make_item(2, "movie", "Dune", Some("2021"), "", 12_000),
            make_item(4, "movie", "Dune Drifter", Some("2020"), "", 300),
        ];

        let merged = merge_search_results(&local, &remote, "dune", 10);

        assert_eq!(merged.len(), 4);
        assert_eq!(merged[0].title, "Dune");
        assert_eq!(merged[0].id, 2);
        assert!(merged[1].title.starts_with("Dune"));
    }
}
