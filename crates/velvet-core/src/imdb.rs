use std::io::{BufRead, BufReader, Cursor};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use flate2::read::GzDecoder;
use tracing::info;

use crate::store::VelvetStore;

pub const IMDB_RATINGS_URL: &str = "https://datasets.imdbws.com/title.ratings.tsv.gz";
pub const IMDB_SYNC_TTL_SECS: u64 = 7 * 86_400;

const DEFAULT_MIN_VOTES: u64 = 50;
const CHUNK_SIZE: usize = 10_000;

pub fn format_imdb_votes(votes: u64) -> String {
    if votes >= 1_000_000 {
        let s = format!("{:.1}", votes as f64 / 1_000_000.0);
        format!("{}M", s.strip_suffix(".0").unwrap_or(&s))
    } else if votes >= 10_000 {
        format!("{:.0}K", votes as f64 / 1_000.0)
    } else if votes >= 1_000 {
        let s = format!("{:.1}", votes as f64 / 1_000.0);
        format!("{}K", s.strip_suffix(".0").unwrap_or(&s))
    } else {
        votes.to_string()
    }
}

pub fn format_imdb_badge(rating: f64, votes: Option<u64>) -> String {
    match votes.filter(|&v| v > 0) {
        Some(v) => format!("{rating:.1} · {}", format_imdb_votes(v)),
        None => format!("{rating:.1}"),
    }
}

pub fn parse_ratings_tsv_reader<R: BufRead>(
    mut reader: R,
    min_votes: u64,
    on_chunk: &mut impl FnMut(&[(String, f64, u64)]) -> Result<()>,
) -> Result<usize> {
    let mut line = String::new();
    let mut chunk: Vec<(String, f64, u64)> = Vec::with_capacity(CHUNK_SIZE);
    let mut total = 0usize;
    let mut is_first_line = true;

    loop {
        line.clear();
        let bytes_read = reader.read_line(&mut line)?;
        if bytes_read == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.is_empty() {
            continue;
        }
        if is_first_line {
            is_first_line = false;
            if trimmed.starts_with("tconst\t") {
                continue;
            }
        }
        let mut cols = trimmed.split('\t');
        let (Some(tconst), Some(rating_str), Some(votes_str)) =
            (cols.next(), cols.next(), cols.next())
        else {
            continue;
        };
        let Ok(votes) = votes_str.parse::<u64>() else {
            continue;
        };
        if votes < min_votes {
            continue;
        }
        let Ok(rating) = rating_str.parse::<f64>() else {
            continue;
        };
        if !rating.is_finite() {
            continue;
        }
        chunk.push((tconst.to_string(), rating, votes));
        if chunk.len() >= CHUNK_SIZE {
            on_chunk(&chunk)?;
            total += chunk.len();
            chunk.clear();
        }
    }

    if !chunk.is_empty() {
        on_chunk(&chunk)?;
        total += chunk.len();
    }

    Ok(total)
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub async fn sync_imdb_ratings_if_due(store: VelvetStore) -> Result<Option<usize>> {
    let now = now_unix_secs();
    if !store.imdb_sync_needed(now, IMDB_SYNC_TTL_SECS)? {
        return Ok(None);
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .context("Failed to build reqwest client for IMDb sync")?;

    let bytes = client
        .get(IMDB_RATINGS_URL)
        .send()
        .await
        .context("Failed to download IMDb title.ratings.tsv.gz")?
        .error_for_status()
        .context("IMDb ratings dataset returned non-success status")?
        .bytes()
        .await
        .context("Failed to read IMDb ratings response body")?;

    let inserted = tokio::task::spawn_blocking(move || -> Result<usize> {
        let decoder = GzDecoder::new(Cursor::new(bytes));
        let reader = BufReader::new(decoder);
        let inserted = parse_ratings_tsv_reader(reader, DEFAULT_MIN_VOTES, &mut |chunk| {
            let refs: Vec<(&str, f64, u64)> = chunk
                .iter()
                .map(|(tconst, rating, votes)| (tconst.as_str(), *rating, *votes))
                .collect();
            store.batch_upsert_imdb_ratings(&refs)?;
            Ok(())
        })?;
        store.mark_imdb_synced(now)?;
        Ok(inserted)
    })
    .await
    .context("IMDb ratings sync blocking task panicked")??;

    info!(inserted, "Synced IMDb title ratings dataset into SQLite");
    Ok(Some(inserted))
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::Compression;
    use flate2::write::GzEncoder;

    use super::*;

    #[test]
    fn formats_imdb_votes_and_badge_cleanly() {
        assert_eq!(format_imdb_votes(0), "0");
        assert_eq!(format_imdb_votes(842), "842");
        assert_eq!(format_imdb_votes(1_000), "1K");
        assert_eq!(format_imdb_votes(1_240), "1.2K");
        assert_eq!(format_imdb_votes(45_600), "46K");
        assert_eq!(format_imdb_votes(1_200_000), "1.2M");
        assert_eq!(format_imdb_votes(2_000_000), "2M");
        assert_eq!(format_imdb_votes(2_500_000), "2.5M");

        assert_eq!(format_imdb_badge(8.4, Some(1_200_000)), "8.4 · 1.2M");
        assert_eq!(format_imdb_badge(8.4, Some(0)), "8.4");
        assert_eq!(format_imdb_badge(8.4, None), "8.4");
    }

    #[test]
    fn parses_gzipped_tsv_into_sqlite_store() {
        let tsv = concat!(
            "tconst\taverageRating\tnumVotes\n",
            "tt1375666\t8.8\t2500000\n",
            "tt0000001\t5.7\t12\n",
            "tt0111161\t9.3\t2900000\n",
        );

        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(tsv.as_bytes()).unwrap();
        let gz_bytes = encoder.finish().unwrap();

        let store = VelvetStore::open_in_memory().unwrap();
        let decoder = GzDecoder::new(Cursor::new(gz_bytes));
        let reader = BufReader::new(decoder);

        let inserted = parse_ratings_tsv_reader(reader, 50, &mut |chunk| {
            let refs: Vec<(&str, f64, u64)> = chunk
                .iter()
                .map(|(tconst, rating, votes)| (tconst.as_str(), *rating, *votes))
                .collect();
            store.batch_upsert_imdb_ratings(&refs)?;
            Ok(())
        })
        .unwrap();

        assert_eq!(inserted, 2);
        assert_eq!(store.imdb_ratings_count().unwrap(), 2);
        assert_eq!(
            store.get_imdb_rating("tt1375666").unwrap(),
            Some((8.8, 2_500_000))
        );
        assert_eq!(
            store.get_imdb_rating("tt0111161").unwrap(),
            Some((9.3, 2_900_000))
        );
        assert_eq!(store.get_imdb_rating("tt0000001").unwrap(), None);
    }
}
