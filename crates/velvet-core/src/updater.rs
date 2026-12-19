use std::cmp::Ordering;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use flate2::read::GzDecoder;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tracing::debug;

pub const DEFAULT_GITHUB_REPO: &str = "vyrdez/velvet";
const MAX_NOTES_SUMMARY_CHARS: usize = 2000;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatePlatform {
    Windows,
    Linux,
    Android,
}

impl UpdatePlatform {
    pub const fn current() -> Self {
        #[cfg(target_os = "android")]
        {
            Self::Android
        }
        #[cfg(all(target_os = "linux", not(target_os = "android")))]
        {
            Self::Linux
        }
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "android")))]
        {
            Self::Linux
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubReleaseAsset {
    pub name: String,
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
    #[serde(default)]
    assets: Vec<GitHubReleaseAsset>,
}

/// Returns `true` when `assets` contains at least one release artifact for `platform`.
pub fn release_has_asset_for_platform(
    assets: &[GitHubReleaseAsset],
    platform: UpdatePlatform,
) -> bool {
    assets.iter().any(|a| {
        let name = a.name.trim().to_ascii_lowercase();
        match platform {
            UpdatePlatform::Windows => {
                name == "update-manifest.json"
                    || name == "velvet.exe.gz"
                    || name == "velvetsetup.exe"
                    || name.ends_with("-win64-portable.zip")
            }
            UpdatePlatform::Linux => name.ends_with(".appimage"),
            UpdatePlatform::Android => {
                let is_apk = name.ends_with(".apk");
                #[cfg(all(target_os = "android", target_arch = "aarch64"))]
                {
                    is_apk && !name.contains("x86_64")
                }
                #[cfg(all(target_os = "android", target_arch = "x86_64"))]
                {
                    is_apk && !name.contains("arm64") && !name.contains("aarch64")
                }
                #[cfg(not(all(
                    target_os = "android",
                    any(target_arch = "aarch64", target_arch = "x86_64")
                )))]
                {
                    is_apk
                }
            }
        }
    })
}

fn api_latest_to_releases_list_url(api_url: &str) -> Option<String> {
    let prefix = api_url.strip_suffix("/releases/latest")?;
    Some(format!("{prefix}/releases?per_page=10"))
}

fn expected_platform_asset_for_tag(tag: &str, platform: UpdatePlatform) -> String {
    let ver = tag.trim().trim_start_matches(['v', 'V']);
    match platform {
        UpdatePlatform::Windows => "update-manifest.json".to_string(),
        UpdatePlatform::Linux => format!("Velvet-{ver}-x86_64.AppImage"),
        UpdatePlatform::Android => {
            #[cfg(target_arch = "x86_64")]
            let abi = "x86_64";
            #[cfg(not(target_arch = "x86_64"))]
            let abi = "arm64";
            format!("Velvet-{ver}-android-{abi}.apk")
        }
    }
}

async fn web_release_has_platform_asset(
    client: &Client,
    release_html_url: &str,
    tag: &str,
    platform: UpdatePlatform,
    user_agent: &str,
) -> bool {
    let Some((repo_base, _)) = release_html_url.split_once("/releases/tag/") else {
        return true;
    };
    let asset = expected_platform_asset_for_tag(tag, platform);
    let url = format!("{repo_base}/releases/download/{tag}/{asset}");
    match client
        .head(&url)
        .header(reqwest::header::USER_AGENT, user_agent)
        .send()
        .await
    {
        Ok(resp) => resp.status().is_success(),
        Err(_) => false,
    }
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
    let mut bullets: Vec<String> = Vec::new();
    let mut in_downloads = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let low = trimmed.to_ascii_lowercase();
        if low.starts_with("### downloads") || low.starts_with("## downloads") {
            in_downloads = true;
            continue;
        }
        if in_downloads {
            if trimmed.starts_with('#') {
                in_downloads = false;
            } else {
                continue;
            }
        }
        if trimmed.starts_with('#') {
            continue;
        }
        let stripped = trimmed
            .trim_start_matches(['-', '*', '•'])
            .trim()
            .replace("**", "")
            .replace("__", "")
            .replace('`', "");
        if stripped.is_empty() {
            continue;
        }
        bullets.push(stripped);
        if bullets.len() >= 16 {
            break;
        }
    }
    let joined = bullets.join("\n");
    if joined.chars().count() <= MAX_NOTES_SUMMARY_CHARS {
        return joined;
    }
    let mut out: String = joined
        .chars()
        .take(MAX_NOTES_SUMMARY_CHARS.saturating_sub(3))
        .collect();
    while out.ends_with([' ', '\n']) {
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
        assets: Vec::new(),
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
    check_latest_release_for_platform(
        client,
        http_or_url,
        current_version,
        opt_in,
        UpdatePlatform::current(),
    )
    .await
}

pub async fn check_latest_release_for_platform(
    client: &Client,
    http_or_url: &str,
    current_version: &str,
    opt_in: bool,
    platform: UpdatePlatform,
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
    let mut from_web_fallback = false;
    let mut release: GitHubReleaseResponse = if (status == reqwest::StatusCode::FORBIDDEN
        || status == reqwest::StatusCode::TOO_MANY_REQUESTS)
        && let Some(web_url) = api_url_to_web_latest_url(&url)
    {
        from_web_fallback = true;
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

    // Platform asset gate: only notify when the release actually includes an artifact
    // for the running platform (Windows, Linux AppImage, or Android APK).
    if from_web_fallback {
        if !web_release_has_platform_asset(
            client,
            &release.html_url,
            release.tag_name.trim(),
            platform,
            &user_agent,
        )
        .await
        {
            debug!(
                tag = %release.tag_name,
                ?platform,
                "Latest release has no asset for this platform (web fallback); reporting UpToDate"
            );
            return Ok(UpdateCheckOutcome::UpToDate {
                current: current_version.to_string(),
            });
        }
    } else if !release.assets.is_empty()
        && !release_has_asset_for_platform(&release.assets, platform)
    {
        debug!(
            tag = %release.tag_name,
            ?platform,
            "Latest release does not contain an asset for this platform; checking recent releases"
        );
        let mut matched: Option<GitHubReleaseResponse> = None;
        if let Some(list_url) = api_latest_to_releases_list_url(&url)
            && let Ok(list_resp) = client
                .get(&list_url)
                .header(reqwest::header::USER_AGENT, &user_agent)
                .header(reqwest::header::ACCEPT, "application/vnd.github+json")
                .header("X-GitHub-Api-Version", "2022-11-28")
                .send()
                .await
            && list_resp.status().is_success()
            && let Ok(list_text) = list_resp.text().await
            && let Ok(releases) = serde_json::from_str::<Vec<GitHubReleaseResponse>>(&list_text)
        {
            matched = releases
                .into_iter()
                .filter(|r| {
                    !r.draft
                        && !r.tag_name.trim().is_empty()
                        && release_has_asset_for_platform(&r.assets, platform)
                })
                .max_by(|a, b| {
                    let va = parse_semver(&a.tag_name).ok();
                    let vb = parse_semver(&b.tag_name).ok();
                    va.cmp(&vb)
                });
        }
        match matched {
            Some(found) => release = found,
            None => {
                return Ok(UpdateCheckOutcome::UpToDate {
                    current: current_version.to_string(),
                });
            }
        }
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateManifestFile {
    pub path: String,
    pub sha256: String,
    pub size: u64,
    pub asset: String,
    #[serde(default)]
    pub compressed: bool,
    #[serde(default)]
    pub compressed_size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateManifest {
    pub version: String,
    pub tag: String,
    pub files: Vec<UpdateManifestFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateDownloadProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub current_file: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedUpdate {
    pub tag: String,
    pub files_updated: usize,
    pub total_bytes: u64,
}

pub fn sha256_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
    out
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path)
        .with_context(|| format!("Failed to open {} for hashing", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
    Ok(out)
}

pub fn compute_changed_files(
    install_dir: &Path,
    manifest: &UpdateManifest,
) -> Vec<UpdateManifestFile> {
    manifest
        .files
        .iter()
        .filter(|entry| {
            let local_path = install_dir.join(entry.path.replace('/', std::path::MAIN_SEPARATOR_STR));
            match sha256_file(&local_path) {
                Ok(local_hash) => !local_hash.eq_ignore_ascii_case(&entry.sha256),
                Err(_) => true,
            }
        })
        .cloned()
        .collect()
}

pub fn release_download_url(repo: &str, tag: &str, asset: &str) -> String {
    let slug = repo.trim().trim_matches('/');
    format!("https://github.com/{slug}/releases/download/{tag}/{asset}")
}

pub async fn fetch_update_manifest(client: &Client, repo: &str, tag: &str) -> Result<UpdateManifest> {
    let url = release_download_url(repo, tag, "update-manifest.json");
    let user_agent = format!("velvet/{}", env!("CARGO_PKG_VERSION"));
    let resp = client
        .get(&url)
        .header(reqwest::header::USER_AGENT, user_agent)
        .send()
        .await
        .with_context(|| format!("Failed to fetch update manifest from {url}"))?;
    let status = resp.status();
    if !status.is_success() {
        bail!("Update manifest endpoint {url} returned HTTP {status}");
    }
    let text = resp.text().await.context("Failed to read update manifest")?;
    serde_json::from_str(&text).context("Malformed update-manifest.json")
}

#[cfg_attr(
    any(target_os = "android", target_os = "linux"),
    allow(unused_mut, unreachable_code)
)]
pub async fn download_and_stage_update<F>(
    repo: &str,
    tag: &str,
    install_dir: &Path,
    mut on_progress: F,
) -> Result<StagedUpdate>
where
    F: FnMut(UpdateDownloadProgress),
{
    let client = Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .context("Failed to build update downloader client")?;
    #[cfg(target_os = "android")]
    {
        return download_and_stage_android_apk(&client, repo, tag, install_dir, on_progress).await;
    }
    #[cfg(all(target_os = "linux", not(target_os = "android")))]
    {
        return download_and_stage_linux_appimage(&client, repo, tag, install_dir, on_progress)
            .await;
    }
    let manifest = fetch_update_manifest(&client, repo, tag).await?;
    let changed = compute_changed_files(install_dir, &manifest);
    if changed.is_empty() {
        return Ok(StagedUpdate {
            tag: tag.to_owned(),
            files_updated: 0,
            total_bytes: 0,
        });
    }

    let total_bytes: u64 = changed
        .iter()
        .map(|f| {
            if f.compressed_size > 0 {
                f.compressed_size
            } else {
                f.size
            }
        })
        .sum();
    let mut downloaded_bytes: u64 = 0;

    let stage_dir = install_dir.join(".update_stage");
    if stage_dir.exists() {
        let _ = std::fs::remove_dir_all(&stage_dir);
    }

    let user_agent = format!("velvet/{}", env!("CARGO_PKG_VERSION"));
    for entry in &changed {
        on_progress(UpdateDownloadProgress {
            downloaded_bytes,
            total_bytes,
            current_file: entry.path.clone(),
        });

        let url = release_download_url(repo, tag, &entry.asset);
        let mut resp = client
            .get(&url)
            .header(reqwest::header::USER_AGENT, &user_agent)
            .send()
            .await
            .with_context(|| format!("Failed to download update asset {url}"))?;
        let status = resp.status();
        if !status.is_success() {
            bail!("Update asset {url} returned HTTP {status}");
        }

        let mut payload = Vec::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .with_context(|| format!("Download interrupted for {}", entry.asset))?
        {
            downloaded_bytes = downloaded_bytes.saturating_add(chunk.len() as u64);
            payload.extend_from_slice(&chunk);
            on_progress(UpdateDownloadProgress {
                downloaded_bytes,
                total_bytes: total_bytes.max(downloaded_bytes),
                current_file: entry.path.clone(),
            });
        }

        let raw = if entry.compressed {
            let mut decoder = GzDecoder::new(&payload[..]);
            let mut decoded = Vec::with_capacity(entry.size as usize);
            decoder
                .read_to_end(&mut decoded)
                .with_context(|| format!("Failed to decompress {}", entry.asset))?;
            decoded
        } else {
            payload
        };

        let actual_hash = sha256_bytes(&raw);
        if !actual_hash.eq_ignore_ascii_case(&entry.sha256) {
            bail!(
                "Checksum mismatch for {}: expected {}, got {actual_hash}",
                entry.path,
                entry.sha256
            );
        }

        let dest_path: PathBuf = if entry.path.eq_ignore_ascii_case("Velvet.exe") {
            install_dir.join("Velvet.update.exe")
        } else if cfg!(target_os = "linux") && is_linux_update_asset(&entry.path) {
            install_dir.join("Velvet.update.AppImage")
        } else {
            let rel = entry.path.replace('/', std::path::MAIN_SEPARATOR_STR);
            stage_dir.join(rel)
        };
        if let Some(parent) = dest_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&dest_path, &raw)
            .with_context(|| format!("Failed to write staged file {}", dest_path.display()))?;
    }

    Ok(StagedUpdate {
        tag: tag.to_owned(),
        files_updated: changed.len(),
        total_bytes: downloaded_bytes,
    })
}

pub fn apply_staged_update_and_restart(install_dir: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let pid = std::process::id();
        let script_path = std::env::temp_dir().join(format!("velvet_apply_update_{pid}.cmd"));
        let install_str = install_dir.display().to_string();
        let exe_path = install_dir.join("Velvet.exe");
        let update_exe = install_dir.join("Velvet.update.exe");
        let stage_dir = install_dir.join(".update_stage");

        let script = format!(
            "@echo off\r\n\
             setlocal\r\n\
             set \"DIR={install_str}\"\r\n\
             for /L %%i in (1,1,40) do (\r\n\
               tasklist /FI \"PID eq {pid}\" 2>NUL | find \"{pid}\" >NUL\r\n\
               if errorlevel 1 goto apply\r\n\
               timeout /t 1 /nobreak >NUL\r\n\
             )\r\n\
             :apply\r\n\
             if exist \"{}\" (\r\n\
               move /Y \"{}\" \"{}\" >NUL\r\n\
             )\r\n\
             if exist \"{}\" (\r\n\
               xcopy /E /Y /I /Q \"{}\\*\" \"%DIR%\\\" >NUL\r\n\
               rmdir /S /Q \"{}\" >NUL\r\n\
             )\r\n\
             start \"\" \"{}\"\r\n\
             del \"%~f0\" >NUL 2>&1\r\n",
            update_exe.display(),
            update_exe.display(),
            exe_path.display(),
            stage_dir.display(),
            stage_dir.display(),
            stage_dir.display(),
            exe_path.display(),
        );
        std::fs::write(&script_path, script)
            .with_context(|| format!("Failed to write updater script {}", script_path.display()))?;
        std::process::Command::new("cmd.exe")
            .args(["/C", &script_path.to_string_lossy()])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .context("Failed to launch updater swap script")?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;

        let pid = std::process::id();
        let target = resolve_linux_update_target()?;
        let staged = find_linux_staged_binary(install_dir)?;

        let mut perms = std::fs::metadata(&staged)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&staged, perms)
            .with_context(|| format!("Failed to mark staged update executable: {}", staged.display()))?;

        let script_path = std::env::temp_dir().join(format!("velvet_apply_update_{pid}.sh"));
        let staged_esc = shell_single_quote(&staged.to_string_lossy());
        let target_esc = shell_single_quote(&target.to_string_lossy());
        let script_esc = shell_single_quote(&script_path.to_string_lossy());

        let script = format!(
            "#!/bin/sh\n\
             for i in $(seq 1 40); do\n\
               kill -0 {pid} 2>/dev/null || break\n\
               sleep 0.25\n\
             done\n\
             mv -f {staged_esc} {target_esc}\n\
             chmod +x {target_esc}\n\
             nohup {target_esc} >/dev/null 2>&1 &\n\
             rm -f {script_esc}\n"
        );
        std::fs::write(&script_path, script)
            .with_context(|| format!("Failed to write updater script {}", script_path.display()))?;
        std::process::Command::new("/bin/sh")
            .arg(&script_path)
            .spawn()
            .context("Failed to launch Linux updater swap script")?;
        Ok(())
    }
    #[cfg(target_os = "android")]
    {
        let apk_path = install_dir.join("Velvet.update.apk");
        if !apk_path.is_file() {
            bail!(
                "No staged Android APK update found at {}",
                apk_path.display()
            );
        }
        let Some(installer) = ANDROID_APK_INSTALLER.get() else {
            bail!("Android APK installer bridge is not initialized");
        };
        installer(&apk_path)
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "android")))]
    {
        let _ = install_dir;
        bail!("In-app binary swap is only supported on Windows, Linux, and Android")
    }
}

#[cfg(target_os = "android")]
static ANDROID_APK_INSTALLER: std::sync::OnceLock<fn(&Path) -> Result<()>> =
    std::sync::OnceLock::new();

/// Registers the Android JNI callback that launches the system package installer for a staged APK.
#[cfg(target_os = "android")]
pub fn register_android_apk_installer(callback: fn(&Path) -> Result<()>) {
    let _ = ANDROID_APK_INSTALLER.set(callback);
}

/// Returns `true` if a release asset name matches an Android APK.
pub fn is_android_update_asset(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".apk")
}

#[cfg(target_os = "android")]
async fn download_and_stage_android_apk<F>(
    client: &Client,
    repo: &str,
    tag: &str,
    install_dir: &Path,
    mut on_progress: F,
) -> Result<StagedUpdate>
where
    F: FnMut(UpdateDownloadProgress),
{
    #[derive(Deserialize)]
    struct GhAsset {
        name: String,
        browser_download_url: String,
        #[serde(default)]
        size: u64,
    }
    #[derive(Deserialize)]
    struct GhTagRelease {
        #[serde(default)]
        assets: Vec<GhAsset>,
    }

    let slug = repo.trim().trim_matches('/');
    let api_url = format!("https://api.github.com/repos/{slug}/releases/tags/{tag}");
    let user_agent = format!("velvet/{}", env!("CARGO_PKG_VERSION"));
    let rel: GhTagRelease = client
        .get(&api_url)
        .header(reqwest::header::USER_AGENT, &user_agent)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .with_context(|| format!("Failed to query release {tag}"))?
        .error_for_status()
        .with_context(|| format!("GitHub API error for release {tag}"))?
        .json()
        .await
        .context("Malformed GitHub release JSON")?;

    let apk_asset = rel
        .assets
        .iter()
        .find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.ends_with(".apk") && n.contains("arm64")
        })
        .or_else(|| rel.assets.iter().find(|a| is_android_update_asset(&a.name)))
        .ok_or_else(|| anyhow::anyhow!("Release {tag} does not include an Android APK asset"))?;

    // Fetch optional .sha256 checksum text if published alongside the APK.
    let expected_sha256: Option<String> = if let Some(sha_asset) = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(&format!("{}.sha256", apk_asset.name)))
    {
        match client
            .get(&sha_asset.browser_download_url)
            .header(reqwest::header::USER_AGENT, &user_agent)
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => resp
                .text()
                .await
                .ok()
                .and_then(|t| t.split_whitespace().next().map(str::to_owned)),
            _ => None,
        }
    } else {
        None
    };

    let total_bytes = apk_asset.size;
    let mut downloaded_bytes: u64 = 0;
    on_progress(UpdateDownloadProgress {
        downloaded_bytes: 0,
        total_bytes,
        current_file: apk_asset.name.clone(),
    });

    let mut resp = client
        .get(&apk_asset.browser_download_url)
        .header(reqwest::header::USER_AGENT, &user_agent)
        .send()
        .await
        .with_context(|| format!("Failed to download {}", apk_asset.name))?
        .error_for_status()
        .with_context(|| format!("HTTP error downloading {}", apk_asset.name))?;

    let mut payload = Vec::with_capacity(total_bytes.min(128 * 1024 * 1024) as usize);
    while let Some(chunk) = resp
        .chunk()
        .await
        .with_context(|| format!("Download interrupted for {}", apk_asset.name))?
    {
        downloaded_bytes = downloaded_bytes.saturating_add(chunk.len() as u64);
        payload.extend_from_slice(&chunk);
        on_progress(UpdateDownloadProgress {
            downloaded_bytes,
            total_bytes: total_bytes.max(downloaded_bytes),
            current_file: apk_asset.name.clone(),
        });
    }

    if let Some(expected) = expected_sha256 {
        let actual = sha256_bytes(&payload);
        if !actual.eq_ignore_ascii_case(&expected) {
            bail!(
                "Checksum mismatch for {}: expected {expected}, got {actual}",
                apk_asset.name
            );
        }
    }

    std::fs::create_dir_all(install_dir)?;
    let dest_path = install_dir.join("Velvet.update.apk");
    std::fs::write(&dest_path, &payload)
        .with_context(|| format!("Failed to write staged APK {}", dest_path.display()))?;

    Ok(StagedUpdate {
        tag: tag.to_owned(),
        files_updated: 1,
        total_bytes: downloaded_bytes,
    })
}

/// Returns `true` if a release asset name matches a Linux AppImage or Linux binary.
#[cfg(all(target_os = "linux", not(target_os = "android")))]
async fn download_and_stage_linux_appimage<F>(
    client: &Client,
    repo: &str,
    tag: &str,
    install_dir: &Path,
    mut on_progress: F,
) -> Result<StagedUpdate>
where
    F: FnMut(UpdateDownloadProgress),
{
    #[derive(Deserialize)]
    struct GhAsset {
        name: String,
        browser_download_url: String,
        #[serde(default)]
        size: u64,
    }
    #[derive(Deserialize)]
    struct GhTagRelease {
        #[serde(default)]
        assets: Vec<GhAsset>,
    }

    let slug = repo.trim().trim_matches('/');
    let api_url = format!("https://api.github.com/repos/{slug}/releases/tags/{tag}");
    let user_agent = format!("velvet/{}", env!("CARGO_PKG_VERSION"));
    let rel: GhTagRelease = client
        .get(&api_url)
        .header(reqwest::header::USER_AGENT, &user_agent)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .with_context(|| format!("Failed to query release {tag}"))?
        .error_for_status()
        .with_context(|| format!("GitHub API error for release {tag}"))?
        .json()
        .await
        .context("Malformed GitHub release JSON")?;

    let appimage_asset = rel
        .assets
        .iter()
        .find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.ends_with(".appimage") && n.contains("x86_64")
        })
        .or_else(|| {
            rel.assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".appimage"))
        })
        .ok_or_else(|| anyhow::anyhow!("Release {tag} does not include a Linux AppImage asset"))?;

    // Fetch optional .sha256 checksum text if published alongside the AppImage.
    let expected_sha256: Option<String> = if let Some(sha_asset) = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(&format!("{}.sha256", appimage_asset.name)))
    {
        match client
            .get(&sha_asset.browser_download_url)
            .header(reqwest::header::USER_AGENT, &user_agent)
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => resp
                .text()
                .await
                .ok()
                .and_then(|t| t.split_whitespace().next().map(str::to_owned)),
            _ => None,
        }
    } else {
        None
    };

    let total_bytes = appimage_asset.size;
    let mut downloaded_bytes: u64 = 0;
    on_progress(UpdateDownloadProgress {
        downloaded_bytes: 0,
        total_bytes,
        current_file: appimage_asset.name.clone(),
    });

    let mut resp = client
        .get(&appimage_asset.browser_download_url)
        .header(reqwest::header::USER_AGENT, &user_agent)
        .send()
        .await
        .with_context(|| format!("Failed to download {}", appimage_asset.name))?
        .error_for_status()
        .with_context(|| format!("HTTP error downloading {}", appimage_asset.name))?;

    let mut payload = Vec::with_capacity(total_bytes.min(256 * 1024 * 1024) as usize);
    while let Some(chunk) = resp
        .chunk()
        .await
        .with_context(|| format!("Download interrupted for {}", appimage_asset.name))?
    {
        downloaded_bytes = downloaded_bytes.saturating_add(chunk.len() as u64);
        payload.extend_from_slice(&chunk);
        on_progress(UpdateDownloadProgress {
            downloaded_bytes,
            total_bytes: total_bytes.max(downloaded_bytes),
            current_file: appimage_asset.name.clone(),
        });
    }

    if let Some(expected) = expected_sha256 {
        let actual = sha256_bytes(&payload);
        if !actual.eq_ignore_ascii_case(&expected) {
            bail!(
                "Checksum mismatch for {}: expected {expected}, got {actual}",
                appimage_asset.name
            );
        }
    }

    std::fs::create_dir_all(install_dir)?;
    let dest_path = install_dir.join("Velvet.update.AppImage");
    std::fs::write(&dest_path, &payload)
        .with_context(|| format!("Failed to write staged AppImage {}", dest_path.display()))?;

    Ok(StagedUpdate {
        tag: tag.to_owned(),
        files_updated: 1,
        total_bytes: downloaded_bytes,
    })
}

/// Returns `true` if a release asset name matches a Linux AppImage or Linux binary.
pub fn is_linux_update_asset(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".appimage") || lower.starts_with("velvet-linux")
}

#[cfg(target_os = "linux")]
fn resolve_linux_update_target() -> Result<PathBuf> {
    if let Some(appimage) = std::env::var_os("APPIMAGE")
        && !appimage.is_empty()
    {
        return Ok(PathBuf::from(appimage));
    }
    std::env::current_exe().context("Could not determine current executable path for update")
}

#[cfg(target_os = "linux")]
fn find_linux_staged_binary(install_dir: &Path) -> Result<PathBuf> {
    let direct = install_dir.join("Velvet.update.AppImage");
    if direct.is_file() {
        return Ok(direct);
    }
    let stage_dir = install_dir.join(".update_stage");
    if let Ok(entries) = std::fs::read_dir(&stage_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file()
                && let Some(name) = path.file_name().and_then(|n| n.to_str())
                && is_linux_update_asset(name)
            {
                return Ok(path);
            }
        }
    }
    bail!(
        "No staged Linux update binary found in {}",
        install_dir.display()
    )
}

#[cfg(target_os = "linux")]
fn shell_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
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
                assert!(!notes_summary.is_empty());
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

    #[tokio::test]
    async fn platform_asset_filtering_skips_other_os_only_releases() {
        let win_only_json = serde_json::json!({
            "tag_name": "v1.3.3",
            "html_url": "https://github.com/vyrdez/velvet/releases/tag/v1.3.3",
            "assets": [
                { "name": "Velvet.exe.gz" },
                { "name": "VelvetSetup.exe" },
                { "name": "update-manifest.json" }
            ]
        })
        .to_string();
        let (url, _) = spawn_mock_server(StatusCode::OK, win_only_json).await;
        let client = Client::new();

        let win = check_latest_release_for_platform(&client, &url, "1.3.1", true, UpdatePlatform::Windows)
            .await
            .unwrap();
        assert!(matches!(win, UpdateCheckOutcome::UpdateAvailable { .. }));

        let linux = check_latest_release_for_platform(&client, &url, "1.3.1", true, UpdatePlatform::Linux)
            .await
            .unwrap();
        assert_eq!(
            linux,
            UpdateCheckOutcome::UpToDate {
                current: "1.3.1".to_string()
            }
        );

        let android = check_latest_release_for_platform(&client, &url, "1.3.1", true, UpdatePlatform::Android)
            .await
            .unwrap();
        assert_eq!(
            android,
            UpdateCheckOutcome::UpToDate {
                current: "1.3.1".to_string()
            }
        );

        let linux_assets = vec![GitHubReleaseAsset {
            name: "Velvet-1.3.3-x86_64.AppImage".to_string(),
        }];
        assert!(release_has_asset_for_platform(&linux_assets, UpdatePlatform::Linux));
        assert!(!release_has_asset_for_platform(&linux_assets, UpdatePlatform::Android));

        let apk_assets = vec![GitHubReleaseAsset {
            name: "Velvet-1.3.3-android-arm64.apk".to_string(),
        }];
        assert!(release_has_asset_for_platform(&apk_assets, UpdatePlatform::Android));
        assert!(!release_has_asset_for_platform(&apk_assets, UpdatePlatform::Linux));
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

    #[test]
    fn compute_changed_files_skips_matching_hashes() {
        let dir = std::env::temp_dir().join(format!("velvet_upd_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let same_bytes = b"libmpv-unchanged";
        let old_exe = b"old-velvet-exe";
        let new_exe = b"new-velvet-exe";
        std::fs::write(dir.join("libmpv-2.dll"), same_bytes).unwrap();
        std::fs::write(dir.join("Velvet.exe"), old_exe).unwrap();

        let manifest = UpdateManifest {
            version: "1.0.0".to_owned(),
            tag: "v1.0.0".to_owned(),
            files: vec![
                UpdateManifestFile {
                    path: "libmpv-2.dll".to_owned(),
                    sha256: sha256_bytes(same_bytes),
                    size: same_bytes.len() as u64,
                    asset: "libmpv-2.dll.gz".to_owned(),
                    compressed: true,
                    compressed_size: 20,
                },
                UpdateManifestFile {
                    path: "Velvet.exe".to_owned(),
                    sha256: sha256_bytes(new_exe),
                    size: new_exe.len() as u64,
                    asset: "Velvet.exe.gz".to_owned(),
                    compressed: true,
                    compressed_size: 20,
                },
            ],
        };

        let changed = compute_changed_files(&dir, &manifest);
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].path, "Velvet.exe");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
