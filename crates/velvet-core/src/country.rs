//! Zero-key country detection via Cloudflare trace and regional series helpers.

use std::time::Duration;

const TRACE_ENDPOINTS: &[&str] = &[
    "https://1.1.1.1/cdn-cgi/trace",
    "https://www.cloudflare.com/cdn-cgi/trace",
];

/// Curated ISO-3166-1 alpha-2 country presets `(code, English name)` for regional settings UI.
pub const COUNTRY_PRESETS: &[(&str, &str)] = &[
    ("US", "United States"),
    ("GB", "United Kingdom"),
    ("ID", "Indonesia"),
    ("TH", "Thailand"),
    ("KR", "South Korea"),
    ("JP", "Japan"),
    ("IN", "India"),
    ("PH", "Philippines"),
    ("MY", "Malaysia"),
    ("SG", "Singapore"),
    ("VN", "Vietnam"),
    ("TW", "Taiwan"),
    ("HK", "Hong Kong"),
    ("CN", "China"),
    ("FR", "France"),
    ("DE", "Germany"),
    ("ES", "Spain"),
    ("IT", "Italy"),
    ("PT", "Portugal"),
    ("BR", "Brazil"),
    ("MX", "Mexico"),
    ("AR", "Argentina"),
    ("CO", "Colombia"),
    ("CA", "Canada"),
    ("AU", "Australia"),
    ("NZ", "New Zealand"),
    ("TR", "Turkey"),
    ("SE", "Sweden"),
    ("NO", "Norway"),
    ("DK", "Denmark"),
    ("NL", "Netherlands"),
    ("PL", "Poland"),
];

/// Extracts the two-letter ISO-3166-1 alpha-2 country code from a Cloudflare
/// `/cdn-cgi/trace` response body (`loc=XX`). Returns `None` if missing or `"XX"`.
pub fn parse_cloudflare_trace_country(body: &str) -> Option<String> {
    for line in body.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("loc=") {
            let code = rest.trim().to_ascii_uppercase();
            if code.len() == 2 && code.bytes().all(|b| b.is_ascii_uppercase()) && code != "XX" {
                return Some(code);
            }
            return None;
        }
    }
    None
}

/// Queries Cloudflare's zero-key trace endpoints (`1.1.1.1` then `www.cloudflare.com`)
/// and returns the detected ISO-3166-1 alpha-2 country code, if available.
pub async fn detect_country_code(client: &reqwest::Client) -> Option<String> {
    for &url in TRACE_ENDPOINTS {
        let resp = match client.get(url).timeout(Duration::from_secs(4)).send().await {
            Ok(r) if r.status().is_success() => r,
            _ => continue,
        };
        let Ok(body) = resp.text().await else {
            continue;
        };
        if let Some(code) = parse_cloudflare_trace_country(&body) {
            return Some(code);
        }
    }
    None
}

/// Maps an ISO-3166-1 alpha-2 country code to a human-readable regional series rail title
/// (e.g. `"ID"` -> `"Indonesian Series"`, `"GB"` -> `"British Series"`).
pub fn country_code_to_series_label(code: &str) -> Option<String> {
    let demonym = match code.trim().to_ascii_uppercase().as_str() {
        "US" => "American",
        "GB" | "UK" => "British",
        "ID" => "Indonesian",
        "TH" => "Thai",
        "KR" => "Korean",
        "JP" => "Japanese",
        "CN" => "Chinese",
        "TW" => "Taiwanese",
        "HK" => "Hong Kong",
        "IN" => "Indian",
        "PH" => "Filipino",
        "MY" => "Malaysian",
        "SG" => "Singaporean",
        "VN" => "Vietnamese",
        "FR" => "French",
        "DE" => "German",
        "ES" => "Spanish",
        "IT" => "Italian",
        "PT" => "Portuguese",
        "BR" => "Brazilian",
        "MX" => "Mexican",
        "AR" => "Argentine",
        "CO" => "Colombian",
        "CA" => "Canadian",
        "AU" => "Australian",
        "NZ" => "New Zealand",
        "TR" => "Turkish",
        "RU" => "Russian",
        "PL" => "Polish",
        "SE" => "Swedish",
        "NO" => "Norwegian",
        "DK" => "Danish",
        "FI" => "Finnish",
        "NL" => "Dutch",
        "BE" => "Belgian",
        "IE" => "Irish",
        "EG" => "Egyptian",
        "NG" => "Nigerian",
        "ZA" => "South African",
        "IL" => "Israeli",
        "SA" => "Saudi",
        "AE" => "Emirati",
        "PK" => "Pakistani",
        _ => return None,
    };
    Some(format!("{demonym} Series"))
}

/// Returns `true` for regions that already have dedicated standalone Home rails (`KR`, `JP`).
pub fn is_standalone_region(code: &str) -> bool {
    matches!(code.trim().to_ascii_uppercase().as_str(), "KR" | "JP")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_cloudflare_trace_country() {
        let body = "fl=21f42\nh=1.1.1.1\nip=203.0.113.10\ncolo=SIN\nloc=ID\ntls=TLSv1.3\n";
        assert_eq!(parse_cloudflare_trace_country(body).as_deref(), Some("ID"));
    }

    #[test]
    fn parses_lowercase_and_whitespace_trace_country() {
        let body = "  colo=LHR \n  loc=gb \n";
        assert_eq!(parse_cloudflare_trace_country(body).as_deref(), Some("GB"));
    }

    #[test]
    fn rejects_unknown_or_invalid_trace_country() {
        assert_eq!(parse_cloudflare_trace_country("loc=XX\n"), None);
        assert_eq!(parse_cloudflare_trace_country("loc=USA\n"), None);
        assert_eq!(parse_cloudflare_trace_country("loc=12\n"), None);
        assert_eq!(parse_cloudflare_trace_country("colo=SIN\n"), None);
    }

    #[test]
    fn maps_country_codes_to_series_labels() {
        assert_eq!(
            country_code_to_series_label("ID").as_deref(),
            Some("Indonesian Series")
        );
        assert_eq!(
            country_code_to_series_label("gb").as_deref(),
            Some("British Series")
        );
        assert_eq!(
            country_code_to_series_label("TH").as_deref(),
            Some("Thai Series")
        );
        assert_eq!(
            country_code_to_series_label("KR").as_deref(),
            Some("Korean Series")
        );
        assert_eq!(country_code_to_series_label("ZZ"), None);
    }

    #[test]
    fn identifies_standalone_regions() {
        assert!(is_standalone_region("KR"));
        assert!(is_standalone_region("jp"));
        assert!(!is_standalone_region("ID"));
        assert!(!is_standalone_region("US"));
    }
}
