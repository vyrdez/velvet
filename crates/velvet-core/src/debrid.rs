use std::collections::HashSet;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use crate::models::DebridProvider;
use crate::models::StreamSource;

const REAL_DEBRID_API_BASE: &str = "https://api.real-debrid.com/rest/1.0";
const TORBOX_API_BASE: &str = "https://api.torbox.app/v1/api";
const ALLDEBRID_API_BASE: &str = "https://api.alldebrid.com/v4";
const INSTANT_CHECK_BATCH_SIZE: usize = 25;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebridConfig {
    pub provider: DebridProvider,
    pub api_key: String,
    #[serde(default)]
    pub base_url_override: Option<String>,
}

impl DebridConfig {
    pub fn new(provider: DebridProvider, api_key: impl Into<String>) -> Self {
        Self {
            provider,
            api_key: api_key.into(),
            base_url_override: None,
        }
    }

    pub fn is_configured(&self) -> bool {
        !self.api_key.trim().is_empty()
    }

    pub fn api_base(&self) -> &str {
        if let Some(over) = self.base_url_override.as_deref() {
            let trimmed = over.trim().trim_end_matches('/');
            if !trimmed.is_empty() {
                return trimmed;
            }
        }
        match self.provider {
            DebridProvider::RealDebrid => REAL_DEBRID_API_BASE,
            DebridProvider::TorBox => TORBOX_API_BASE,
            DebridProvider::AllDebrid => ALLDEBRID_API_BASE,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebridResolvedStream {
    pub provider: DebridProvider,
    pub direct_url: String,
    pub filename: Option<String>,
    pub file_size: Option<u64>,
}

#[derive(Clone)]
pub struct DebridClient {
    http: Client,
}

impl DebridClient {
    pub fn new() -> Result<Self> {
        let http = Client::builder()
            .user_agent("Velvet/0.1.0")
            .timeout(Duration::from_secs(15))
            .build()?;
        Ok(Self { http })
    }

    /// Queries the configured Debrid provider for cached instant-availability of `info_hashes`.
    /// Returns the set of normalized 40-char lowercase info-hashes confirmed cached.
    pub async fn check_cached(
        &self,
        cfg: &DebridConfig,
        info_hashes: &[String],
    ) -> Result<HashSet<String>> {
        if !cfg.is_configured() {
            return Ok(HashSet::new());
        }

        let unique_hashes = normalize_hashes(info_hashes);
        if unique_hashes.is_empty() {
            return Ok(HashSet::new());
        }

        let mut cached = HashSet::new();
        let base = cfg.api_base();
        let token = cfg.api_key.trim();

        for chunk in unique_hashes.chunks(INSTANT_CHECK_BATCH_SIZE) {
            let body = match cfg.provider {
                DebridProvider::RealDebrid => {
                    let joined = chunk.join("/");
                    let url = format!("{base}/torrents/instantAvailability/{joined}");
                    self.get_text_bearer(&url, token, &[]).await?
                }
                DebridProvider::TorBox => {
                    let url = format!("{base}/torrents/checkcached");
                    let joined = chunk.join(",");
                    let query = [
                        ("hash", joined.as_str()),
                        ("format", "object"),
                        ("list_files", "false"),
                    ];
                    self.get_text_bearer(&url, token, &query).await?
                }
                DebridProvider::AllDebrid => {
                    let url = format!("{base}/magnet/instant");
                    let magnets: Vec<String> =
                        chunk.iter().map(|h| format!("magnet:?xt=urn:btih:{h}")).collect();
                    let mut query: Vec<(&str, &str)> = Vec::with_capacity(magnets.len() + 1);
                    query.push(("agent", "velvet"));
                    for m in &magnets {
                        query.push(("magnets[]", m.as_str()));
                    }
                    self.get_text_bearer(&url, token, &query).await?
                }
            };

            let batch = parse_instant_availability(cfg.provider, &body)?;
            cached.extend(batch);
        }

        Ok(cached)
    }

    /// Marks cached `StreamSource` entries in-place and returns the cached info-hash set.
    pub async fn enrich_cached_sources(
        &self,
        cfg: &DebridConfig,
        sources: &mut [StreamSource],
    ) -> Result<HashSet<String>> {
        let hashes: Vec<String> = sources.iter().map(|s| s.info_hash.clone()).collect();
        let cached = self.check_cached(cfg, &hashes).await?;
        for src in sources.iter_mut() {
            let norm = src.info_hash.trim().to_ascii_lowercase();
            if cached.contains(&norm) {
                src.is_debrid_cached = true;
                src.debrid_provider = Some(cfg.provider);
            }
        }
        Ok(cached)
    }

    /// Resolves a torrent info-hash into a direct HTTPS CDN stream URL via the configured provider.
    pub async fn resolve_stream(
        &self,
        cfg: &DebridConfig,
        info_hash: &str,
        file_idx: Option<usize>,
        filename_hint: Option<&str>,
    ) -> Result<DebridResolvedStream> {
        if !cfg.is_configured() {
            bail!("Debrid API key is not configured");
        }
        let hash = normalize_single_hash(info_hash)?;
        let magnet = format!("magnet:?xt=urn:btih:{hash}");
        let allow_http_local = cfg.base_url_override.is_some();

        match cfg.provider {
            DebridProvider::RealDebrid => {
                self.resolve_real_debrid(cfg, &magnet, file_idx, filename_hint, allow_http_local)
                    .await
            }
            DebridProvider::TorBox => {
                self.resolve_torbox(cfg, &magnet, file_idx, filename_hint, allow_http_local)
                    .await
            }
            DebridProvider::AllDebrid => {
                self.resolve_alldebrid(cfg, &magnet, file_idx, filename_hint, allow_http_local)
                    .await
            }
        }
    }

    /// Directly unrestricts an already-generated Real-Debrid or AllDebrid hoster link.
    pub async fn unrestrict_link(
        &self,
        cfg: &DebridConfig,
        hoster_link: &str,
    ) -> Result<DebridResolvedStream> {
        if !cfg.is_configured() {
            bail!("Debrid API key is not configured");
        }
        let allow_http_local = cfg.base_url_override.is_some();
        let base = cfg.api_base();
        let token = cfg.api_key.trim();

        match cfg.provider {
            DebridProvider::RealDebrid => {
                let url = format!("{base}/unrestrict/link");
                let text = self
                    .post_form_bearer(&url, token, &[], &[("link", hoster_link)])
                    .await?;
                parse_real_debrid_unrestrict(&text, allow_http_local)
            }
            DebridProvider::AllDebrid => {
                let url = format!("{base}/link/unlock");
                let text = self
                    .get_text_bearer(&url, token, &[("agent", "velvet"), ("link", hoster_link)])
                    .await?;
                parse_alldebrid_unlock(&text, allow_http_local)
            }
            DebridProvider::TorBox => {
                let url = validate_cdn_url(hoster_link, allow_http_local)?;
                Ok(DebridResolvedStream {
                    provider: DebridProvider::TorBox,
                    direct_url: url,
                    filename: None,
                    file_size: None,
                })
            }
        }
    }

    async fn resolve_real_debrid(
        &self,
        cfg: &DebridConfig,
        magnet: &str,
        file_idx: Option<usize>,
        filename_hint: Option<&str>,
        allow_http_local: bool,
    ) -> Result<DebridResolvedStream> {
        let base = cfg.api_base();
        let token = cfg.api_key.trim();

        let add_url = format!("{base}/torrents/addMagnet");
        let add_text = self
            .post_form_bearer(&add_url, token, &[], &[("magnet", magnet)])
            .await?;
        let add_json: Value = serde_json::from_str(&add_text).context("Invalid Real-Debrid addMagnet JSON")?;
        let torrent_id = add_json
            .get("id")
            .and_then(|v| v.as_str())
            .context("Real-Debrid addMagnet missing torrent id")?
            .to_string();

        let info_url = format!("{base}/torrents/info/{torrent_id}");
        let mut info_text = self.get_text_bearer(&info_url, token, &[]).await?;
        let mut info = parse_real_debrid_info(&info_text)?;

        let mut selected_link_pos = 0usize;
        if info.links.is_empty() && !info.files.is_empty() {
            let entries: Vec<(String, u64)> = info
                .files
                .iter()
                .map(|f| (f.path.clone(), f.bytes))
                .collect();
            let chosen_pos = select_best_video_index(&entries, file_idx, filename_hint).unwrap_or(0);
            let chosen_id = info.files[chosen_pos].id;
            selected_link_pos = info
                .files
                .iter()
                .enumerate()
                .filter(|(i, f)| f.selected == 1 || *i == chosen_pos)
                .position(|(i, _)| i == chosen_pos)
                .unwrap_or(0);

            if info.status.as_deref() == Some("waiting_files_selection")
                || info.files.iter().all(|f| f.selected == 0)
            {
                let select_url = format!("{base}/torrents/selectFiles/{torrent_id}");
                let files_arg = chosen_id.to_string();
                let _ = self
                    .post_form_bearer(&select_url, token, &[], &[("files", files_arg.as_str())])
                    .await?;
            }

            for attempt in 0..6 {
                info_text = self.get_text_bearer(&info_url, token, &[]).await?;
                info = parse_real_debrid_info(&info_text)?;
                if !info.links.is_empty() {
                    break;
                }
                if attempt < 5 {
                    tokio::time::sleep(Duration::from_millis(350)).await;
                }
            }
        }

        let hoster_link = info
            .links
            .get(selected_link_pos)
            .or_else(|| info.links.first())
            .context("Real-Debrid torrent has no ready links (uncached or still downloading)")?;

        let unrestrict_url = format!("{base}/unrestrict/link");
        let unrestrict_text = self
            .post_form_bearer(&unrestrict_url, token, &[], &[("link", hoster_link.as_str())])
            .await?;
        parse_real_debrid_unrestrict(&unrestrict_text, allow_http_local)
    }

    async fn resolve_torbox(
        &self,
        cfg: &DebridConfig,
        magnet: &str,
        file_idx: Option<usize>,
        filename_hint: Option<&str>,
        allow_http_local: bool,
    ) -> Result<DebridResolvedStream> {
        let base = cfg.api_base();
        let token = cfg.api_key.trim();

        let create_url = format!("{base}/torrents/createtorrent");
        let create_text = self
            .post_form_bearer(
                &create_url,
                token,
                &[],
                &[("magnet", magnet), ("allow_zip", "false")],
            )
            .await?;
        let torrent_id = parse_torbox_created_id(&create_text)?;

        let list_url = format!("{base}/torrents/mylist");
        let id_str = torrent_id.to_string();
        let mut files = Vec::new();
        for attempt in 0..5 {
            let list_text = self
                .get_text_bearer(&list_url, token, &[("id", id_str.as_str()), ("bypass_cache", "true")])
                .await?;
            files = parse_torbox_torrent_files(&list_text, torrent_id)?;
            if !files.is_empty() {
                break;
            }
            if attempt < 4 {
                tokio::time::sleep(Duration::from_millis(350)).await;
            }
        }

        let entries: Vec<(String, u64)> = files.iter().map(|f| (f.name.clone(), f.size)).collect();
        let chosen = select_best_video_index(&entries, file_idx, filename_hint)
            .and_then(|pos| files.get(pos))
            .context("TorBox torrent contains no selectable files")?;

        let dl_url = format!("{base}/torrents/requestdl");
        let file_id_str = chosen.id.to_string();
        let dl_text = self
            .get_text_bearer(
                &dl_url,
                token,
                &[
                    ("token", token),
                    ("torrent_id", id_str.as_str()),
                    ("file_id", file_id_str.as_str()),
                    ("zip_link", "false"),
                ],
            )
            .await?;

        let direct_url = parse_torbox_download_url(&dl_text, allow_http_local)?;
        Ok(DebridResolvedStream {
            provider: DebridProvider::TorBox,
            direct_url,
            filename: Some(chosen.name.clone()),
            file_size: (chosen.size > 0).then_some(chosen.size),
        })
    }

    async fn resolve_alldebrid(
        &self,
        cfg: &DebridConfig,
        magnet: &str,
        file_idx: Option<usize>,
        filename_hint: Option<&str>,
        allow_http_local: bool,
    ) -> Result<DebridResolvedStream> {
        let base = cfg.api_base();
        let token = cfg.api_key.trim();

        let upload_url = format!("{base}/magnet/upload");
        let upload_text = self
            .post_form_bearer(
                &upload_url,
                token,
                &[("agent", "velvet")],
                &[("magnets[]", magnet)],
            )
            .await?;
        let magnet_id = parse_alldebrid_upload_id(&upload_text)?;

        let status_url = format!("{base}/magnet/status");
        let id_str = magnet_id.to_string();
        let mut links = Vec::new();
        for attempt in 0..5 {
            let status_text = self
                .get_text_bearer(&status_url, token, &[("agent", "velvet"), ("id", id_str.as_str())])
                .await?;
            links = parse_alldebrid_status_links(&status_text)?;
            if !links.is_empty() {
                break;
            }
            if attempt < 4 {
                tokio::time::sleep(Duration::from_millis(350)).await;
            }
        }

        let entries: Vec<(String, u64)> = links.iter().map(|l| (l.filename.clone(), l.size)).collect();
        let chosen = select_best_video_index(&entries, file_idx, filename_hint)
            .and_then(|pos| links.get(pos))
            .context("AllDebrid magnet has no ready links")?;

        let unlock_url = format!("{base}/link/unlock");
        let unlock_text = self
            .get_text_bearer(
                &unlock_url,
                token,
                &[("agent", "velvet"), ("link", chosen.link.as_str())],
            )
            .await?;
        parse_alldebrid_unlock(&unlock_text, allow_http_local)
    }

    async fn get_text_bearer(
        &self,
        url: &str,
        token: &str,
        query: &[(&str, &str)],
    ) -> Result<String> {
        let mut req = self.http.get(url).bearer_auth(token);
        if !query.is_empty() {
            req = req.query(query);
        }
        let resp = req
            .send()
            .await
            .with_context(|| format!("Debrid GET failed: {url}"))?;
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            bail!("Debrid GET {url} returned HTTP {status}: {body}");
        }
        Ok(body)
    }

    async fn post_form_bearer(
        &self,
        url: &str,
        token: &str,
        query: &[(&str, &str)],
        form: &[(&str, &str)],
    ) -> Result<String> {
        let mut req = self.http.post(url).bearer_auth(token).form(form);
        if !query.is_empty() {
            req = req.query(query);
        }
        let resp = req
            .send()
            .await
            .with_context(|| format!("Debrid POST failed: {url}"))?;
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            bail!("Debrid POST {url} returned HTTP {status}: {body}");
        }
        Ok(body)
    }
}

/// Parses provider-specific cached-availability JSON into normalized lowercase 40-char info hashes.
pub fn parse_instant_availability(
    provider: DebridProvider,
    raw_json: &str,
) -> Result<HashSet<String>> {
    let val: Value = serde_json::from_str(raw_json).context("Invalid Debrid instantAvailability JSON")?;
    let mut cached = HashSet::new();

    match provider {
        DebridProvider::RealDebrid => {
            let Some(obj) = val.as_object() else {
                return Ok(cached);
            };
            for (hash, entry) in obj {
                let is_cached = entry
                    .get("rd")
                    .and_then(|rd| rd.as_array())
                    .is_some_and(|arr| {
                        arr.iter()
                            .any(|variant| variant.as_object().is_some_and(|m| !m.is_empty()))
                    });
                if is_cached && let Some(norm) = normalize_hash_opt(hash) {
                    cached.insert(norm);
                }
            }
        }
        DebridProvider::TorBox => {
            if val.get("success").and_then(|s| s.as_bool()) == Some(false) {
                let detail = val.get("detail").and_then(|d| d.as_str()).unwrap_or("TorBox checkcached failed");
                bail!("{detail}");
            }
            let Some(data) = val.get("data") else {
                return Ok(cached);
            };
            if let Some(obj) = data.as_object() {
                for (hash, entry) in obj {
                    let is_cached = match entry {
                        Value::Null => false,
                        Value::Bool(b) => *b,
                        Value::Object(m) => !m.is_empty(),
                        Value::Array(a) => !a.is_empty(),
                        _ => false,
                    };
                    if is_cached && let Some(norm) = normalize_hash_opt(hash) {
                        cached.insert(norm);
                    }
                }
            } else if let Some(arr) = data.as_array() {
                for item in arr {
                    if let Some(hash_str) = item
                        .as_str()
                        .or_else(|| item.get("hash").and_then(|h| h.as_str()))
                        && let Some(norm) = normalize_hash_opt(hash_str)
                    {
                        cached.insert(norm);
                    }
                }
            }
        }
        DebridProvider::AllDebrid => {
            if val.get("status").and_then(|s| s.as_str()) == Some("error") {
                let msg = val
                    .pointer("/error/message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("AllDebrid magnet/instant failed");
                bail!("{msg}");
            }
            let Some(magnets) = val.pointer("/data/magnets").and_then(|m| m.as_array()) else {
                return Ok(cached);
            };
            for item in magnets {
                let instant = item
                    .get("instant")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if !instant {
                    continue;
                }
                let hash_opt = item
                    .get("hash")
                    .and_then(|v| v.as_str())
                    .and_then(normalize_hash_opt)
                    .or_else(|| {
                        item.get("magnet")
                            .and_then(|v| v.as_str())
                            .and_then(extract_btih_hash)
                    });
                if let Some(norm) = hash_opt {
                    cached.insert(norm);
                }
            }
        }
    }

    Ok(cached)
}

#[derive(Debug, Clone)]
struct RdFileEntry {
    id: u64,
    path: String,
    bytes: u64,
    selected: u8,
}

#[derive(Debug, Clone)]
struct RdTorrentInfo {
    status: Option<String>,
    files: Vec<RdFileEntry>,
    links: Vec<String>,
}

fn parse_real_debrid_info(raw_json: &str) -> Result<RdTorrentInfo> {
    let val: Value = serde_json::from_str(raw_json).context("Invalid Real-Debrid info JSON")?;
    let status = val.get("status").and_then(|v| v.as_str()).map(String::from);
    let files = val
        .get("files")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    Some(RdFileEntry {
                        id: item.get("id")?.as_u64()?,
                        path: item.get("path").and_then(|p| p.as_str()).unwrap_or("").to_string(),
                        bytes: item.get("bytes").and_then(|b| b.as_u64()).unwrap_or(0),
                        selected: item.get("selected").and_then(|s| s.as_u64()).unwrap_or(0) as u8,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let links = val
        .get("links")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    Ok(RdTorrentInfo {
        status,
        files,
        links,
    })
}

pub fn parse_real_debrid_unrestrict(
    raw_json: &str,
    allow_http_local: bool,
) -> Result<DebridResolvedStream> {
    let val: Value =
        serde_json::from_str(raw_json).context("Invalid Real-Debrid unrestrict JSON")?;
    if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
        bail!("Real-Debrid unrestrict error: {err}");
    }
    let raw_url = val
        .get("download")
        .and_then(|v| v.as_str())
        .context("Real-Debrid unrestrict missing download URL")?;
    let direct_url = validate_cdn_url(raw_url, allow_http_local)?;
    let filename = val
        .get("filename")
        .and_then(|v| v.as_str())
        .map(String::from);
    let file_size = val.get("filesize").and_then(|v| v.as_u64());
    Ok(DebridResolvedStream {
        provider: DebridProvider::RealDebrid,
        direct_url,
        filename,
        file_size,
    })
}

fn parse_torbox_created_id(raw_json: &str) -> Result<u64> {
    let val: Value =
        serde_json::from_str(raw_json).context("Invalid TorBox createtorrent JSON")?;
    if val.get("success").and_then(|s| s.as_bool()) == Some(false) {
        let detail = val.get("detail").and_then(|d| d.as_str()).unwrap_or("TorBox createtorrent failed");
        bail!("{detail}");
    }
    val.pointer("/data/torrent_id")
        .and_then(|v| v.as_u64())
        .context("TorBox createtorrent missing data.torrent_id")
}

#[derive(Debug, Clone)]
struct TorBoxFileEntry {
    id: u64,
    name: String,
    size: u64,
}

fn parse_torbox_torrent_files(raw_json: &str, torrent_id: u64) -> Result<Vec<TorBoxFileEntry>> {
    let val: Value = serde_json::from_str(raw_json).context("Invalid TorBox mylist JSON")?;
    if val.get("success").and_then(|s| s.as_bool()) == Some(false) {
        let detail = val.get("detail").and_then(|d| d.as_str()).unwrap_or("TorBox mylist failed");
        bail!("{detail}");
    }
    let Some(data) = val.get("data") else {
        return Ok(Vec::new());
    };
    let torrent_obj = if data.is_object() {
        Some(data)
    } else if let Some(arr) = data.as_array() {
        arr.iter()
            .find(|t| t.get("id").and_then(|id| id.as_u64()) == Some(torrent_id))
            .or_else(|| arr.first())
    } else {
        None
    };

    let Some(files) = torrent_obj.and_then(|t| t.get("files")).and_then(|f| f.as_array()) else {
        return Ok(Vec::new());
    };

    Ok(files
        .iter()
        .filter_map(|f| {
            let name = f
                .get("short_name")
                .or_else(|| f.get("name"))
                .and_then(|n| n.as_str())
                .unwrap_or("")
                .to_string();
            Some(TorBoxFileEntry {
                id: f.get("id")?.as_u64()?,
                name,
                size: f.get("size").and_then(|s| s.as_u64()).unwrap_or(0),
            })
        })
        .collect())
}

pub fn parse_torbox_download_url(raw_json: &str, allow_http_local: bool) -> Result<String> {
    let val: Value = serde_json::from_str(raw_json).context("Invalid TorBox requestdl JSON")?;
    if val.get("success").and_then(|s| s.as_bool()) == Some(false) {
        let detail = val.get("detail").and_then(|d| d.as_str()).unwrap_or("TorBox requestdl failed");
        bail!("{detail}");
    }
    let raw_url = val
        .get("data")
        .and_then(|d| d.as_str().or_else(|| d.get("url").and_then(|u| u.as_str())))
        .context("TorBox requestdl missing download URL")?;
    validate_cdn_url(raw_url, allow_http_local)
}

fn parse_alldebrid_upload_id(raw_json: &str) -> Result<u64> {
    let val: Value = serde_json::from_str(raw_json).context("Invalid AllDebrid upload JSON")?;
    if val.get("status").and_then(|s| s.as_str()) != Some("success") {
        let msg = val
            .pointer("/error/message")
            .and_then(|m| m.as_str())
            .unwrap_or("AllDebrid magnet/upload failed");
        bail!("{msg}");
    }
    val.pointer("/data/magnets/0/id")
        .and_then(|v| v.as_u64())
        .context("AllDebrid magnet/upload missing id")
}

#[derive(Debug, Clone)]
struct AllDebridLinkEntry {
    link: String,
    filename: String,
    size: u64,
}

fn parse_alldebrid_status_links(raw_json: &str) -> Result<Vec<AllDebridLinkEntry>> {
    let val: Value = serde_json::from_str(raw_json).context("Invalid AllDebrid status JSON")?;
    if val.get("status").and_then(|s| s.as_str()) != Some("success") {
        let msg = val
            .pointer("/error/message")
            .and_then(|m| m.as_str())
            .unwrap_or("AllDebrid magnet/status failed");
        bail!("{msg}");
    }
    let Some(magnets) = val.pointer("/data/magnets") else {
        return Ok(Vec::new());
    };
    let obj = if magnets.is_object() {
        Some(magnets)
    } else if let Some(arr) = magnets.as_array() {
        arr.first()
    } else {
        None
    };

    let Some(links) = obj.and_then(|m| m.get("links")).and_then(|l| l.as_array()) else {
        return Ok(Vec::new());
    };

    Ok(links
        .iter()
        .filter_map(|l| {
            Some(AllDebridLinkEntry {
                link: l.get("link")?.as_str()?.to_string(),
                filename: l.get("filename").and_then(|f| f.as_str()).unwrap_or("").to_string(),
                size: l.get("size").and_then(|s| s.as_u64()).unwrap_or(0),
            })
        })
        .collect())
}

pub fn parse_alldebrid_unlock(
    raw_json: &str,
    allow_http_local: bool,
) -> Result<DebridResolvedStream> {
    let val: Value = serde_json::from_str(raw_json).context("Invalid AllDebrid unlock JSON")?;
    if val.get("status").and_then(|s| s.as_str()) != Some("success") {
        let msg = val
            .pointer("/error/message")
            .and_then(|m| m.as_str())
            .unwrap_or("AllDebrid link/unlock failed");
        bail!("{msg}");
    }
    let data = val.get("data").context("AllDebrid unlock missing data")?;
    let raw_url = data
        .get("link")
        .and_then(|v| v.as_str())
        .context("AllDebrid unlock missing direct link")?;
    let direct_url = validate_cdn_url(raw_url, allow_http_local)?;
    let filename = data
        .get("filename")
        .and_then(|v| v.as_str())
        .map(String::from);
    let file_size = data.get("filesize").and_then(|v| v.as_u64());
    Ok(DebridResolvedStream {
        provider: DebridProvider::AllDebrid,
        direct_url,
        filename,
        file_size,
    })
}

fn validate_cdn_url(raw: &str, allow_http_local: bool) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.starts_with("https://") {
        return Ok(trimmed.to_string());
    }
    if allow_http_local && trimmed.starts_with("http://127.0.0.1") {
        return Ok(trimmed.to_string());
    }
    bail!("Debrid returned non-HTTPS stream URL: {trimmed}");
}

fn normalize_hash_opt(raw: &str) -> Option<String> {
    let norm = raw.trim().to_ascii_lowercase();
    if norm.len() == 40 && norm.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(norm)
    } else {
        None
    }
}

fn normalize_single_hash(raw: &str) -> Result<String> {
    normalize_hash_opt(raw).with_context(|| format!("Invalid 40-char info_hash: {raw}"))
}

fn normalize_hashes(hashes: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for h in hashes {
        if let Some(norm) = normalize_hash_opt(h)
            && seen.insert(norm.clone())
        {
            out.push(norm);
        }
    }
    out
}

fn extract_btih_hash(magnet: &str) -> Option<String> {
    let lower = magnet.to_ascii_lowercase();
    let idx = lower.find("urn:btih:")?;
    let rest = &lower[idx + "urn:btih:".len()..];
    let candidate = rest.split('&').next().unwrap_or("");
    normalize_hash_opt(candidate)
}

fn is_video_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".mkv", ".mp4", ".webm", ".avi", ".mov", ".m4v", ".ts"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

fn select_best_video_index(
    entries: &[(String, u64)],
    file_idx: Option<usize>,
    filename_hint: Option<&str>,
) -> Option<usize> {
    if entries.is_empty() {
        return None;
    }
    if let Some(hint) = filename_hint.map(str::trim).filter(|s| !s.is_empty()) {
        let hint_base = hint.rsplit(['/', '\\']).next().unwrap_or(hint);
        if let Some((idx, _)) = entries.iter().enumerate().find(|(_, (name, _))| {
            let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
            base.eq_ignore_ascii_case(hint_base)
        }) {
            return Some(idx);
        }
    }
    if let Some(idx) = file_idx
        && let Some((name, _)) = entries.get(idx)
        && (is_video_filename(name) || entries.len() == 1)
    {
        return Some(idx);
    }
    entries
        .iter()
        .enumerate()
        .filter(|(_, (name, _))| is_video_filename(name))
        .max_by_key(|(_, (_, size))| *size)
        .map(|(i, _)| i)
        .or_else(|| {
            entries
                .iter()
                .enumerate()
                .max_by_key(|(_, (_, size))| *size)
                .map(|(i, _)| i)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::extract::Query;
    use axum::routing::{get, post};
    use std::collections::HashMap;

    const H1: &str = "dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c";
    const H2: &str = "08ada5a7a6183aae1e09d831df6748d566095a10";

    #[test]
    fn real_debrid_instant_availability_parses_cached_variants_only() {
        let raw = format!(
            r#"{{
                "{H1}": {{"rd": [{{"1": {{"filename": "movie.mkv", "filesize": 4200000000}}}}]}},
                "{H2}": {{"rd": []}},
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa": []
            }}"#
        );
        let cached = parse_instant_availability(DebridProvider::RealDebrid, &raw).unwrap();
        assert!(cached.contains(H1));
        assert!(!cached.contains(H2));
        assert_eq!(cached.len(), 1);
    }

    #[test]
    fn torbox_checkcached_parses_object_and_list_formats() {
        let obj_json = format!(
            r#"{{
                "success": true,
                "data": {{
                    "{H1}": {{"name": "Big.Buck.Bunny.mkv", "size": 524288000, "hash": "{H1}"}},
                    "{H2}": null
                }}
            }}"#
        );
        let cached_obj = parse_instant_availability(DebridProvider::TorBox, &obj_json).unwrap();
        assert_eq!(cached_obj, HashSet::from([H1.to_string()]));

        let list_json = format!(
            r#"{{
                "success": true,
                "data": [{{"hash": "{H2}"}}]
            }}"#
        );
        let cached_list = parse_instant_availability(DebridProvider::TorBox, &list_json).unwrap();
        assert_eq!(cached_list, HashSet::from([H2.to_string()]));
    }

    #[test]
    fn alldebrid_magnet_instant_parses_instant_true_entries() {
        let raw = format!(
            r#"{{
                "status": "success",
                "data": {{
                    "magnets": [
                        {{"magnet": "magnet:?xt=urn:btih:{H1}", "hash": "{H1}", "instant": true}},
                        {{"magnet": "magnet:?xt=urn:btih:{H2}", "instant": false}}
                    ]
                }}
            }}"#
        );
        let cached = parse_instant_availability(DebridProvider::AllDebrid, &raw).unwrap();
        assert_eq!(cached, HashSet::from([H1.to_string()]));
    }

    #[test]
    fn unrestrict_and_download_parsers_require_https_and_extract_metadata() {
        let rd = parse_real_debrid_unrestrict(
            r#"{"id":"abc","filename":"Dune.Part.Two.2160p.mkv","filesize":18000000000,"download":"https://cdn.real-debrid.com/d/xyz/Dune.mkv"}"#,
            false,
        )
        .unwrap();
        assert_eq!(rd.provider, DebridProvider::RealDebrid);
        assert_eq!(rd.direct_url, "https://cdn.real-debrid.com/d/xyz/Dune.mkv");
        assert_eq!(rd.file_size, Some(18_000_000_000));

        let tb = parse_torbox_download_url(
            r#"{"success":true,"data":"https://cdn.torbox.app/dl/file.mkv"}"#,
            false,
        )
        .unwrap();
        assert_eq!(tb, "https://cdn.torbox.app/dl/file.mkv");

        let ad = parse_alldebrid_unlock(
            r#"{"status":"success","data":{"link":"https://cdn.alldebrid.com/f/movie.mkv","filename":"movie.mkv","filesize":123456}}"#,
            false,
        )
        .unwrap();
        assert_eq!(ad.provider, DebridProvider::AllDebrid);
        assert_eq!(ad.direct_url, "https://cdn.alldebrid.com/f/movie.mkv");

        // Reject plain HTTP in production mode
        assert!(
            parse_torbox_download_url(r#"{"success":true,"data":"http://insecure.cdn/file.mkv"}"#, false)
                .is_err()
        );
    }

    #[tokio::test]
    async fn debrid_client_check_cached_and_resolve_roundtrip_via_local_mock() {
        let app = Router::new()
            .route(
                "/torrents/checkcached",
                get(|Query(q): Query<HashMap<String, String>>| async move {
                    assert!(q.contains_key("hash"));
                    format!(
                        r#"{{"success":true,"data":{{"{H1}":{{"name":"movie.mkv","size":1048576}}}}}}"#
                    )
                }),
            )
            .route(
                "/torrents/createtorrent",
                post(|| async { r#"{"success":true,"data":{"torrent_id":42}}"# }),
            )
            .route(
                "/torrents/mylist",
                get(|| async {
                    r#"{"success":true,"data":{"id":42,"files":[{"id":0,"name":"sample.txt","size":128},{"id":1,"name":"Movie.2160p.mkv","size":8500000000}]}}"#
                }),
            )
            .route(
                "/torrents/requestdl",
                get(|Query(q): Query<HashMap<String, String>>| async move {
                    assert_eq!(q.get("file_id").map(String::as_str), Some("1"));
                    r#"{"success":true,"data":"https://cdn.torbox.app/stream/42/Movie.2160p.mkv"}"#
                }),
            );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = DebridClient::new().unwrap();
        let cfg = DebridConfig {
            provider: DebridProvider::TorBox,
            api_key: "test-key".to_string(),
            base_url_override: Some(format!("http://{addr}")),
        };

        let cached = client
            .check_cached(&cfg, &[H1.to_string(), H2.to_string()])
            .await
            .unwrap();
        assert_eq!(cached, HashSet::from([H1.to_string()]));

        let resolved = client.resolve_stream(&cfg, H1, None, None).await.unwrap();
        assert_eq!(
            resolved.direct_url,
            "https://cdn.torbox.app/stream/42/Movie.2160p.mkv"
        );
        assert_eq!(resolved.filename.as_deref(), Some("Movie.2160p.mkv"));
        assert_eq!(resolved.file_size, Some(8_500_000_000));

        server.abort();
    }
}
