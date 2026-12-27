//! External asset extraction, manifest recording and bounded archiving (#4659).
//!
//! The HTML is parsed without a regex dependency: attribute values (`src`,
//! `background`, `poster`, `srcset`, stylesheet `href`) and CSS `url(...)`
//! references are located as byte spans. Fetching is separated from the pure
//! archive builder so tests and fixtures stay deterministic and offline.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;
use url::Url;

use crate::campaign_eml::asset_urls::{
    allowed_content_type, filename_for, host_allowed, is_tracking_url, sanitized_content_type,
    url_kind_from_ref,
};
pub use crate::campaign_eml::asset_urls::extract_asset_refs;


/// Maximum size of one archived asset (512 KiB) and of all assets together
/// (2 MiB). Assets outside these limits stay referenced by URL and are marked
/// `skipped_size` in the manifest.
pub const DEFAULT_MAX_ASSET_BYTES: usize = 512 * 1024;
pub const DEFAULT_MAX_TOTAL_BYTES: usize = 2 * 1024 * 1024;
pub const DEFAULT_MAX_ASSETS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchivePolicy {
    pub max_asset_bytes: usize,
    pub max_total_bytes: usize,
    pub max_assets: usize,
    pub allow_http: bool,
}

impl Default for ArchivePolicy {
    fn default() -> Self {
        Self {
            max_asset_bytes: DEFAULT_MAX_ASSET_BYTES,
            max_total_bytes: DEFAULT_MAX_TOTAL_BYTES,
            max_assets: DEFAULT_MAX_ASSETS,
            allow_http: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedAsset {
    pub bytes: Vec<u8>,
    pub content_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineAsset {
    pub cid: String,
    pub content_type: String,
    pub filename: String,
    pub bytes: Vec<u8>,
}

/// One external URL recorded in the snapshot manifest.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AssetManifestEntry {
    pub url: String,
    pub kind: String,
    /// `archived`, `not_archived`, `skipped_policy`, `skipped_size` or
    /// `fetch_failed`.
    pub fetch_status: String,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub content_type: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub size_bytes: Option<usize>,
    #[serde(default)]
    pub fetched_at: Option<String>,
    #[serde(default)]
    pub archived_at: Option<String>,
    #[serde(default)]
    pub cid: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct AssetArchive {
    pub html: String,
    pub manifest: Vec<AssetManifestEntry>,
    pub inline: Vec<InlineAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetRef {
    pub start: usize,
    pub end: usize,
    pub url: String,
    pub kind: String,
}

pub type FetchFuture<'a> =
    Pin<Box<dyn Future<Output = Result<FetchedAsset, String>> + Send + 'a>>;

/// Async asset source used by the live send path. Tests inject deterministic
/// results into [`archive_html_with_results`] instead.
pub trait AssetFetcher {
    fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a>;
}

#[derive(Clone)]
pub struct ReqwestFetcher {
    client: reqwest::Client,
    hard_limit_bytes: usize,
}

impl ReqwestFetcher {
    pub fn new() -> Self {
        let client = match reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::limited(3))
            .build()
        {
            Ok(client) => client,
            Err(_) => reqwest::Client::new(),
        };
        Self {
            client,
            hard_limit_bytes: DEFAULT_MAX_ASSET_BYTES.saturating_mul(4),
        }
    }
}

impl Default for ReqwestFetcher {
    fn default() -> Self {
        Self::new()
    }
}

impl AssetFetcher for ReqwestFetcher {
    fn fetch<'a>(&'a self, url: &'a str) -> FetchFuture<'a> {
        let client = self.client.clone();
        let target = url.to_string();
        let hard_limit = self.hard_limit_bytes;
        Box::pin(async move {
            let response = client
                .get(&target)
                .header(reqwest::header::ACCEPT, "image/*,text/css,*/*;q=0.5")
                .send()
                .await
                .map_err(|error| format!("request failed: {error}"))?;
            if !response.status().is_success() {
                return Err(format!("http {}", response.status().as_u16()));
            }
            if let Some(length) = response.content_length() {
                if length as usize > hard_limit {
                    return Err("response exceeds fetch cap".to_string());
                }
            }
            let content_type = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("application/octet-stream")
                .to_string();
            let bytes = response
                .bytes()
                .await
                .map_err(|error| format!("body read failed: {error}"))?
                .to_vec();
            Ok(FetchedAsset {
                bytes,
                content_type,
            })
        })
    }
}


fn rewrite_spans(html: &str, refs: &[AssetRef], urls_to_cid: &HashMap<String, String>) -> String {
    let mut spans: Vec<&AssetRef> = refs.iter().collect();
    spans.sort_by_key(|item| std::cmp::Reverse(item.start));
    let mut output = html.to_string();
    let mut last_start = output.len();
    for item in spans {
        let Some(cid) = urls_to_cid.get(&item.url) else {
            continue;
        };
        if item.end > output.len() || item.start >= item.end || item.end > last_start {
            continue;
        }
        output.replace_range(item.start..item.end, &format!("cid:{cid}"));
        last_start = item.start;
    }
    output
}

fn build_archive_with_lookup<F>(html: &str, policy: &ArchivePolicy, now: &DateTime<Utc>, mut lookup: F) -> AssetArchive
where
    F: FnMut(&str) -> Option<Result<FetchedAsset, String>>,
{
    let refs = extract_asset_refs(html);
    let mut unique: Vec<(String, String)> = Vec::new();
    for item in &refs {
        if !unique.iter().any(|(url, _)| url == &item.url) {
            unique.push((item.url.clone(), url_kind_from_ref(&item.kind, &item.url)));
        }
    }
    let now_text = now.to_rfc3339();
    let mut manifest = Vec::new();
    let mut inline = Vec::new();
    let mut urls_to_cid: HashMap<String, String> = HashMap::new();
    let mut total_bytes = 0usize;
    let mut considered = 0usize;
    for (url, kind) in unique {
        let mut entry = AssetManifestEntry {
            url: url.clone(),
            kind: kind.clone(),
            fetch_status: "not_archived".to_string(),
            reason: None,
            content_type: None,
            sha256: None,
            size_bytes: None,
            fetched_at: None,
            archived_at: None,
            cid: None,
            filename: None,
        };
        if kind == "tracking" {
            entry.reason = Some("tracking_endpoint".to_string());
            manifest.push(entry);
            continue;
        }
        if !host_allowed(&url, policy) {
            entry.fetch_status = "skipped_policy".to_string();
            entry.reason = Some("invalid_or_blocked_url".to_string());
            manifest.push(entry);
            continue;
        }
        if considered >= policy.max_assets {
            entry.fetch_status = "skipped_policy".to_string();
            entry.reason = Some("asset_limit".to_string());
            manifest.push(entry);
            continue;
        }
        considered += 1;
        entry.fetched_at = Some(now_text.clone());
        match lookup(&url) {
            Some(Ok(asset)) => {
                let raw_type = sanitized_content_type(&asset.content_type);
                let Some(content_type) = allowed_content_type(&raw_type) else {
                    entry.fetch_status = "skipped_policy".to_string();
                    entry.reason = Some("unsupported_content_type".to_string());
                    entry.content_type = Some(raw_type);
                    manifest.push(entry);
                    continue;
                };
                if asset.bytes.is_empty() {
                    entry.fetch_status = "fetch_failed".to_string();
                    entry.reason = Some("empty_asset".to_string());
                    entry.content_type = Some(content_type);
                    manifest.push(entry);
                    continue;
                }
                if asset.bytes.len() > policy.max_asset_bytes
                    || total_bytes.saturating_add(asset.bytes.len()) > policy.max_total_bytes
                {
                    entry.fetch_status = "skipped_size".to_string();
                    entry.reason = Some("asset_too_large".to_string());
                    entry.content_type = Some(content_type);
                    entry.size_bytes = Some(asset.bytes.len());
                    manifest.push(entry);
                    continue;
                }
                let digest = hex::encode(Sha256::digest(&asset.bytes));
                let index = inline.len();
                let cid = format!("asset-{}-{}@campaign.general-bots.local", index + 1, &digest[..8]);
                let filename = filename_for(&url, &content_type, index);
                total_bytes = total_bytes.saturating_add(asset.bytes.len());
                entry.fetch_status = "archived".to_string();
                entry.content_type = Some(content_type.clone());
                entry.sha256 = Some(digest);
                entry.size_bytes = Some(asset.bytes.len());
                entry.archived_at = Some(now_text.clone());
                entry.cid = Some(cid.clone());
                entry.filename = Some(filename.clone());
                urls_to_cid.insert(url.clone(), cid.clone());
                inline.push(InlineAsset {
                    cid,
                    content_type,
                    filename,
                    bytes: asset.bytes,
                });
                manifest.push(entry);
            }
            Some(Err(error)) => {
                let reason: String = error.chars().filter(|ch| !ch.is_control()).take(200).collect();
                entry.fetch_status = "fetch_failed".to_string();
                entry.reason = Some(if reason.trim().is_empty() {
                    "fetch_failed".to_string()
                } else {
                    reason
                });
                manifest.push(entry);
            }
            None => {
                entry.fetch_status = "fetch_failed".to_string();
                entry.reason = Some("not_fetched".to_string());
                manifest.push(entry);
            }
        }
    }
    let rewritten = rewrite_spans(html, &refs, &urls_to_cid);
    AssetArchive {
        html: rewritten,
        manifest,
        inline,
    }
}

/// Pure archive builder with explicit fetch results (offline tests/fixtures).
pub fn archive_html_with_results(
    html: &str,
    policy: &ArchivePolicy,
    now: &DateTime<Utc>,
    results: &HashMap<String, Result<FetchedAsset, String>>,
) -> AssetArchive {
    build_archive_with_lookup(html, policy, now, |url| results.get(url).cloned())
}

/// Live archive builder: fetches each external asset through `fetcher`, then
/// applies policy and size limits deterministically.
pub async fn archive_assets_async<F: AssetFetcher>(
    html: &str,
    policy: &ArchivePolicy,
    now: &DateTime<Utc>,
    fetcher: &F,
) -> AssetArchive {
    let refs = extract_asset_refs(html);
    let mut unique: Vec<String> = Vec::new();
    for item in &refs {
        if !unique.iter().any(|url| url == &item.url) {
            unique.push(item.url.clone());
        }
    }
    let mut results: HashMap<String, Result<FetchedAsset, String>> = HashMap::new();
    for url in unique {
        if is_tracking_url(&url) || !host_allowed(&url, policy) {
            continue;
        }
        let result = fetcher.fetch(&url).await;
        results.insert(url, result);
    }
    archive_html_with_results(html, policy, now, &results)
}
