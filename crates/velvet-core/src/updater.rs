use std::cmp::Ordering;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tracing::debug;

pub const DEFAULT_GITHUB_REPO: &str = "vyrdez/velvet";
const MAX_NOTES_SUMMARY_CHARS: usize = 280;
const UPDATER_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateCheckOutcome {
    Disabled,
    UpToDate {
        current: String,
    },
    UpdateAvailable {
        current: String,
        latest_tag: String,
        release_url: String,
        notes_summary: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreReleaseIdent {
    Numeric(u64),
    AlphaNumeric(String),
}

impl Ord for PreReleaseIdent {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Numeric(a), Self::Numeric(b)) => a.cmp(b),
            (Self::Numeric(_), Self::AlphaNumeric(_)) => Ordering::Less,
            (Self::AlphaNumeric(_), Self::Numeric(_)) => Ordering::Greater,
            (Self::AlphaNumeric(a), Self::AlphaNumeric(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreReleaseIdent {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub prerelease: Option<Vec<PreReleaseIdent>>,
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.prerelease, &other.prerelease) {
                (None, None) => Ordering::Equal,
                // Normal release has higher precedence than a pre-release (SemVer 2.0.0 §11.3).
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => {
                    for (ia, ib) in a.iter().zip(b.iter()) {
                        let ord = ia.cmp(ib);
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                    a.len().cmp(&b.len())
                }
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Parses a semantic version string (with optional leading `v`/`V`, `-prerelease`, and `+build`).
pub fn parse_semver(raw: &str) -> Result<SemVer> {
    let trimmed = raw.trim();
    let without_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);

    // Strip build metadata (+...) because it does not affect version precedence.
    let without_build = without_v.split('+').next().unwrap_or(without_v);
    let (core, pre_str) = match without_build.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (without_build, None),
    };

    let mut parts = core.split('.');
    let major = parse_numeric_part(parts.next(), "major", raw)?;
    let minor = parse_numeric_part(parts.next(), "minor", raw)?;
    let patch = parse_numeric_part(parts.next(), "patch", raw)?;
    if parts.next().is_some() {
        bail!("Invalid semver '{raw}': too many version components");
    }

    let prerelease = if let Some(pre) = pre_str {
        if pre.is_empty() {
            bail!("Invalid semver '{raw}': empty prerelease identifier");
        }
        let mut idents = Vec::new();
        for token in pre.split('.') {
            if token.is_empty() {
                bail!("Invalid semver '{raw}': empty prerelease segment");
            }
            if token.bytes().all(|b| b.is_ascii_digit()) {
                let num = token
                    .parse::<u64>()
                    .with_context(|| format!("Invalid prerelease number in '{raw}'"))?;
                idents.push(PreReleaseIdent::Numeric(num));
            } else if token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                idents.push(PreReleaseIdent::AlphaNumeric(token.to_string()));
            } else {
                bail!("Invalid semver '{raw}': invalid prerelease token '{token}'");
            }
        }
        Some(idents)
    } else {
        None
    };

    Ok(SemVer {
        major,
        minor,
        patch,
        prerelease,
    })
}

fn parse_numeric_part(part: Option<&str>, label: &str, raw: &str) -> Result<u64> {
    let s = part.with_context(|| format!("Invalid semver '{raw}': missing {label} component"))?;
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        bail!("Invalid semver '{raw}': invalid {label} component '{s}'");
    }
    s.parse::<u64>()
        .with_context(|| format!("Invalid semver '{raw}': {label} overflow"))
}

#[derive(Debug, Deserialize)]
struct GitHubReleaseResponse {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
}

pub fn resolve_release_endpoint(http_or_url: &str) -> Result<String> {
    let trimmed = http_or_url.trim();
    if trimmed.is_empty() {
        return Ok(format!(
            "https://api.github.com/repos/{DEFAULT_GITHUB_REPO}/releases/latest"
        ));
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Ok(trimmed.to_string());
    }
    let parts: Vec<&str> = trimmed.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() == 2 {
        return Ok(format!(
            "https://api.github.com/repos/{}/{}/releases/latest",
            parts[0], parts[1]
        ));
    }
    bail!("Invalid GitHub repo or release URL: '{http_or_url}'")
}

fn summarize_release_notes(body: Option<&str>) -> String {
    let Some(raw) = body else {
        return String::new();
    };
    let collapsed = raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.chars().count() <= MAX_NOTES_SUMMARY_CHARS {
        return collapsed;
    }
    let mut out: String = collapsed
        .chars()
        .take(MAX_NOTES_SUMMARY_CHARS.saturating_sub(3))
        .collect();
    while out.ends_with(' ') {
        out.pop();
    }
    out.push_str("...");
    out
}

fn api_url_to_web_latest_url(api_url: &str) -> Option<String> {
    let rest = api_url.strip_prefix("https://api.github.com/repos/")?;
    let slug = rest.strip_suffix("/releases/latest")?;
    let mut parts = slug.split('/').filter(|s| !s.is_empty());
    let owner = parts.next()?;
    let repo = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    Some(format!("https://github.com/{owner}/{repo}/releases/latest"))
}

fn extract_tag_from_release_url(final_url: &str) -> Option<String> {
    let (_, raw_tag) = final_url.rsplit_once("/releases/tag/")?;
    let tag = raw_tag
        .split(['?', '#', '/'])
        .next()
        .map(str::trim)
        .unwrap_or("");
    if tag.is_empty() || tag == "latest" {
        return None;
    }
    Some(tag.to_owned())
}

async fn fetch_release_via_web_redirect(
    client: &Client,
    web_latest_url: &str,
    user_agent: &str,
) -> Result<GitHubReleaseResponse> {
    let resp = client
        .get(web_latest_url)
        .header(reqwest::header::USER_AGENT, user_agent)
        .send()
        .await
        .with_context(|| format!("Fallback release check to {web_latest_url} failed"))?;
    let status = resp.status();
    if !status.is_success() {
        bail!("Fallback release check {web_latest_url} returned HTTP {status}");
    }
    let final_url = resp.url().as_str().to_owned();
    let tag_name = extract_tag_from_release_url(&final_url)
        .with_context(|| format!("Could not extract release tag from redirected URL '{final_url}'"))?;
    Ok(GitHubReleaseResponse {
        tag_name,
        html_url: final_url,
        body: None,
        draft: false,
    })
}

/// Checks GitHub Releases (or a custom HTTP endpoint) for a newer release when `opt_in` is true.
/// When `opt_in == false`, returns `UpdateCheckOutcome::Disabled` immediately with zero network I/O.
pub async fn check_latest_release(
    http_or_url: &str,
    current_version: &str,
    opt_in: bool,
) -> Result<UpdateCheckOutcome> {
    if !opt_in {
        debug!("Update check skipped: check_updates_opt_in is disabled");
        return Ok(UpdateCheckOutcome::Disabled);
    }
    let client = Client::builder()
        .timeout(UPDATER_TIMEOUT)
        .build()
        .context("Failed to build updater HTTP client")?;
    check_latest_release_with_client(&client, http_or_url, current_version, opt_in).await
}

pub async fn check_latest_release_with_client(
    client: &Client,
    http_or_url: &str,
    current_version: &str,
    opt_in: bool,
) -> Result<UpdateCheckOutcome> {
    if !opt_in {
        debug!("Update check skipped: check_updates_opt_in is disabled");
        return Ok(UpdateCheckOutcome::Disabled);
    }

    let current_ver = parse_semver(current_version)
        .with_context(|| format!("Invalid current version '{current_version}'"))?;
    let url = resolve_release_endpoint(http_or_url)?;

    let user_agent = format!("velvet/{}", env!("CARGO_PKG_VERSION"));
    let resp = client
        .get(&url)
        .header(reqwest::header::USER_AGENT, &user_agent)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .with_context(|| format!("Update check request to {url} failed"))?;

    let status = resp.status();
    let release: GitHubReleaseResponse = if (status == reqwest::StatusCode::FORBIDDEN
        || status == reqwest::StatusCode::TOO_MANY_REQUESTS)
        && let Some(web_url) = api_url_to_web_latest_url(&url)
    {
        debug!("GitHub API returned HTTP {status}; falling back to web redirect {web_url}");
        fetch_release_via_web_redirect(client, &web_url, &user_agent).await?
    } else if !status.is_success() {
        bail!("Update check endpoint {url} returned HTTP {status}");
    } else {
        let payload = resp
            .text()
            .await
            .context("Failed to read update check response body")?;
        serde_json::from_str(&payload).context("Malformed GitHub release JSON")?
    };

    if release.tag_name.trim().is_empty() {
        bail!("GitHub release response is missing tag_name");
    }

    if release.draft {
        return Ok(UpdateCheckOutcome::UpToDate {
            current: current_version.to_string(),
        });
    }

    let latest_ver = parse_semver(&release.tag_name)
        .with_context(|| format!("Invalid release tag semver '{}'", release.tag_name))?;

    if latest_ver > current_ver {
        let release_url = if release.html_url.trim().is_empty() {
            format!(
                "https://github.com/{DEFAULT_GITHUB_REPO}/releases/tag/{}",
                release.tag_name.trim()
            )
        } else {
            release.html_url
        };
        Ok(UpdateCheckOutcome::UpdateAvailable {
            current: current_version.to_string(),
            latest_tag: release.tag_name,
            release_url,
            notes_summary: summarize_release_notes(release.body.as_deref()),
        })
    } else {
        Ok(UpdateCheckOutcome::UpToDate {
            current: current_version.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

    use axum::extract::State;
    use axum::http::StatusCode;
    use axum::routing::get;
    use axum::{Router, response::IntoResponse};
    use tokio::net::TcpListener;

    use super::*;

    #[derive(Clone)]
    struct MockServerState {
        hits: Arc<AtomicUsize>,
        status: StatusCode,
        body: String,
    }

    async fn spawn_mock_server(
        status: StatusCode,
        body: impl Into<String>,
    ) -> (String, Arc<AtomicUsize>) {
        let hits = Arc::new(AtomicUsize::new(0));
        let state = MockServerState {
            hits: Arc::clone(&hits),
            status,
            body: body.into(),
        };
        let app = Router::new()
            .route(
                "/releases/latest",
                get(|State(st): State<MockServerState>| async move {
                    st.hits.fetch_add(1, AtomicOrdering::SeqCst);
                    (st.status, st.body).into_response()
                }),
            )
            .with_state(state);

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        (format!("http://{addr}/releases/latest"), hits)
    }

    #[tokio::test]
    async fn opt_in_false_returns_disabled_with_zero_network_requests() {
        let (url, hits) = spawn_mock_server(
            StatusCode::OK,
            r#"{"tag_name":"v9.9.9","html_url":"https://example.invalid"}"#,
        )
        .await;

        let outcome = check_latest_release(&url, "0.1.0", false).await.unwrap();
        assert_eq!(outcome, UpdateCheckOutcome::Disabled);
        assert_eq!(
            hits.load(AtomicOrdering::SeqCst),
            0,
            "opt_in=false must never hit the network"
        );
    }

    #[test]
    fn semver_parsing_and_prerelease_precedence() {
        assert!(parse_semver("v1.0.0").unwrap() > parse_semver("0.1.0").unwrap());
        assert!(parse_semver("1.0.0").unwrap() > parse_semver("1.0.0-rc.1").unwrap());
        assert!(parse_semver("1.0.0-rc.10").unwrap() > parse_semver("1.0.0-rc.2").unwrap());
        assert!(parse_semver("1.0.0-alpha.1").unwrap() > parse_semver("1.0.0-alpha").unwrap());
        assert!(parse_semver("1.0.0-alpha.beta").unwrap() > parse_semver("1.0.0-1").unwrap());
        assert_eq!(
            parse_semver("v0.1.0+build.42").unwrap(),
            parse_semver("0.1.0").unwrap()
        );
        assert!(parse_semver("not-a-version").is_err());
        assert!(parse_semver("1.0").is_err());
        assert!(parse_semver("1.0.0-").is_err());
    }

    #[test]
    fn resolve_release_endpoint_handles_repo_slug_and_url() {
        assert_eq!(
            resolve_release_endpoint("").unwrap(),
            "https://api.github.com/repos/vyrdez/velvet/releases/latest"
        );
        assert_eq!(
            resolve_release_endpoint(DEFAULT_GITHUB_REPO).unwrap(),
            "https://api.github.com/repos/vyrdez/velvet/releases/latest"
        );
        assert_eq!(
            resolve_release_endpoint("http://127.0.0.1:8080/releases/latest").unwrap(),
            "http://127.0.0.1:8080/releases/latest"
        );
        assert!(resolve_release_endpoint("bad_slug").is_err());
    }

    #[tokio::test]
    async fn check_latest_release_reports_update_available_and_up_to_date() {
        let long_notes = format!("## Highlights\n\n{}", "A".repeat(320));
        let json = serde_json::json!({
            "tag_name": "v1.0.0",
            "html_url": "https://github.com/vyrdez/velvet/releases/tag/v1.0.0",
            "body": long_notes
        })
        .to_string();
        let (url, hits) = spawn_mock_server(StatusCode::OK, json).await;

        let avail = check_latest_release(&url, "0.1.0", true).await.unwrap();
        assert_eq!(hits.load(AtomicOrdering::SeqCst), 1);
        match avail {
            UpdateCheckOutcome::UpdateAvailable {
                current,
                latest_tag,
                release_url,
                notes_summary,
            } => {
                assert_eq!(current, "0.1.0");
                assert_eq!(latest_tag, "v1.0.0");
                assert_eq!(
                    release_url,
                    "https://github.com/vyrdez/velvet/releases/tag/v1.0.0"
                );
                assert!(notes_summary.chars().count() <= MAX_NOTES_SUMMARY_CHARS);
                assert!(notes_summary.ends_with("..."));
            }
            other => panic!("expected UpdateAvailable, got {other:?}"),
        }

        // Same version -> UpToDate
        let up_to_date = check_latest_release(&url, "1.0.0", true).await.unwrap();
        assert_eq!(
            up_to_date,
            UpdateCheckOutcome::UpToDate {
                current: "1.0.0".to_string()
            }
        );

        // Pre-release remote tag vs stable current -> UpToDate
        let (pre_url, _) = spawn_mock_server(
            StatusCode::OK,
            r#"{"tag_name":"v1.0.0-rc.1","html_url":"https://example.invalid/rc1"}"#,
        )
        .await;
        let pre_outcome = check_latest_release(&pre_url, "1.0.0", true).await.unwrap();
        assert_eq!(
            pre_outcome,
            UpdateCheckOutcome::UpToDate {
                current: "1.0.0".to_string()
            }
        );
    }

    #[tokio::test]
    async fn check_latest_release_handles_malformed_json_and_http_errors() {
        let (bad_json_url, _) = spawn_mock_server(StatusCode::OK, "{not valid json").await;
        assert!(check_latest_release(&bad_json_url, "0.1.0", true).await.is_err());

        let (missing_tag_url, _) =
            spawn_mock_server(StatusCode::OK, r#"{"html_url":"https://example.invalid"}"#).await;
        assert!(
            check_latest_release(&missing_tag_url, "0.1.0", true)
                .await
                .is_err()
        );

        let (err_status_url, _) =
            spawn_mock_server(StatusCode::INTERNAL_SERVER_ERROR, "server error").await;
        assert!(
            check_latest_release(&err_status_url, "0.1.0", true)
                .await
                .is_err()
        );
    }

    #[test]
    fn github_web_redirect_helpers_extract_slug_and_tag() {
        assert_eq!(
            api_url_to_web_latest_url("https://api.github.com/repos/vyrdez/velvet/releases/latest")
                .as_deref(),
            Some("https://github.com/vyrdez/velvet/releases/latest")
        );
        assert_eq!(
            api_url_to_web_latest_url("http://127.0.0.1:8080/releases/latest"),
            None
        );
        assert_eq!(
            extract_tag_from_release_url("https://github.com/vyrdez/velvet/releases/tag/v0.4.0")
                .as_deref(),
            Some("v0.4.0")
        );
        assert_eq!(
            extract_tag_from_release_url(
                "https://github.com/vyrdez/velvet/releases/tag/v0.4.0?ref=1"
            )
            .as_deref(),
            Some("v0.4.0")
        );
        assert_eq!(
            extract_tag_from_release_url("https://github.com/vyrdez/velvet/releases/latest"),
            None
        );
    }
}
