//! On-demand botsampledocs pack download, verification, caching and safe
//! extraction for Settings → Sample (#4244).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Cursor, Read};

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Integer, Nullable, Text};

use super::catalog::{asset_filename, Catalog, CatalogAsset, CatalogTemplate};
use super::workday_model::{
    resolve_catalog_url, sha256_hex, CATALOG_URL, HTTP_TIMEOUT_SECS, MAX_ASSET_BYTES,
    MAX_CATALOG_BYTES, MAX_PACK_BYTES,
};

#[derive(Debug, Clone)]
pub(super) struct PackAsset {
    pub(super) kind: String,
    pub(super) filename: String,
    pub(super) sha256: String,
    pub(super) mime: String,
    pub(super) bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub(super) struct PackBundle {
    pub(super) template_id: String,
    pub(super) locale: String,
    pub(super) catalog_version: i32,
    pub(super) catalog_sha256: Option<String>,
    pub(super) pack_sha256: String,
    pub(super) pack_bytes: i64,
    pub(super) pack_source: String,
    pub(super) assets: Vec<PackAsset>,
}

impl PackBundle {
    pub(super) fn asset(&self, kind: &str) -> Option<&PackAsset> {
        self.assets.iter().find(|asset| asset.kind == kind)
    }
}

#[derive(Debug)]
pub(super) struct PackFailure {
    pub(super) code: &'static str,
    pub(super) message: String,
}

impl PackFailure {
    fn unavailable(message: impl Into<String>) -> Self {
        Self {
            code: "sample_pack_unavailable",
            message: message.into(),
        }
    }

    fn invalid(message: impl Into<String>) -> Self {
        Self {
            code: "sample_pack_invalid",
            message: message.into(),
        }
    }
}

#[derive(QueryableByName)]
struct CachedPack {
    #[diesel(sql_type = Text)]
    sha256: String,
    #[diesel(sql_type = diesel::sql_types::Bytea)]
    bytes: Vec<u8>,
    #[diesel(sql_type = BigInt)]
    size: i64,
    #[diesel(sql_type = Integer)]
    catalog_version: i32,
    #[diesel(sql_type = Nullable<Text>)]
    catalog_sha256: Option<String>,
}

async fn fetch_bounded(
    client: &reqwest::Client,
    url: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, PackFailure> {
    let response = client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/json, application/zip, */*")
        .send()
        .await
        .map_err(|error| PackFailure::unavailable(format!("sample asset request failed: {error}")))?;
    if !response.status().is_success() {
        return Err(PackFailure::unavailable(format!(
            "sample asset returned HTTP {}",
            response.status().as_u16()
        )));
    }
    if let Some(length) = response.content_length() {
        if length > max_bytes as u64 {
            return Err(PackFailure::invalid("sample asset exceeds size limit"));
        }
    }
    let mut response = response;
    let mut bytes: Vec<u8> = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| PackFailure::unavailable(format!("sample asset body failed: {error}")))?
    {
        if bytes.len().saturating_add(chunk.len()) > max_bytes {
            return Err(PackFailure::invalid("sample asset exceeds size limit"));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn verify_bundle(
    pack_bytes: Vec<u8>,
    template_id: &str,
    locale_code: &str,
    catalog_version: i32,
    catalog_sha256: Option<String>,
    pack_source: &str,
    expected_sha: &str,
    expected_size: i64,
    assets_catalog: &BTreeMap<String, CatalogAsset>,
) -> Result<PackBundle, PackFailure> {
    let actual_sha = sha256_hex(&pack_bytes);
    if actual_sha != expected_sha {
        return Err(PackFailure::invalid("sample pack sha256 mismatch"));
    }
    if pack_bytes.len() as i64 != expected_size {
        return Err(PackFailure::invalid("sample pack byte length mismatch"));
    }
    let mut expected_assets: HashMap<String, (String, String, Option<u64>)> = HashMap::new();
    for kind in ["brief", "tracker", "request", "meeting"] {
        let Some(asset) = assets_catalog.get(kind) else {
            return Err(PackFailure::invalid(format!(
                "sample catalog is missing {kind} metadata for {template_id}/{locale_code}"
            )));
        };
        let filename = asset_filename(asset);
        if filename.is_empty() {
            return Err(PackFailure::invalid("sample catalog asset has no filename"));
        }
        expected_assets.insert(
            filename,
            (kind.to_string(), asset.sha256.clone(), asset.bytes),
        );
    }
    let mut allowed: HashSet<String> = expected_assets.keys().cloned().collect();
    for extra in ["manifest.json", "LICENSE", "sample-workday.ftl"] {
        allowed.insert(extra.to_string());
    }

    let cursor = Cursor::new(pack_bytes.as_slice());
    let mut archive = zip::ZipArchive::new(cursor)
        .map_err(|error| PackFailure::invalid(format!("sample pack is not a valid ZIP: {error}")))?;
    let mut seen: HashSet<String> = HashSet::new();
    let mut found: HashMap<String, Vec<u8>> = HashMap::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| PackFailure::invalid(format!("cannot read sample pack entry: {error}")))?;
        let name = entry
            .name()
            .map_err(|error| PackFailure::invalid(format!("sample pack entry name is invalid: {error}")))?
            .to_string();
        if !super::workday_model::safe_archive_path(&name) {
            return Err(PackFailure::invalid("sample pack contains an unsafe path"));
        }
        if entry.is_dir() {
            continue;
        }
        if let Some(mode) = entry.unix_mode() {
            if (mode & 0o170000) == 0o120000 {
                return Err(PackFailure::invalid("sample pack contains a symbolic link"));
            }
        }
        if !seen.insert(name.clone()) {
            return Err(PackFailure::invalid("sample pack contains duplicate paths"));
        }
        if !allowed.contains(&name) {
            return Err(PackFailure::invalid(format!(
                "sample pack contains an unexpected entry: {name}"
            )));
        }
        let size = entry.size();
        if size > MAX_ASSET_BYTES as u64 {
            return Err(PackFailure::invalid("sample pack entry exceeds size limit"));
        }
        let mut data = Vec::with_capacity(size.min(MAX_ASSET_BYTES as u64) as usize);
        let mut limited = (&mut entry).take(MAX_ASSET_BYTES as u64 + 1);
        limited
            .read_to_end(&mut data)
            .map_err(|error| PackFailure::invalid(format!("cannot read sample pack entry: {error}")))?;
        if data.len() > MAX_ASSET_BYTES {
            return Err(PackFailure::invalid("sample pack entry exceeds size limit"));
        }
        found.insert(name, data);
    }

    if let Some(manifest) = found.get("manifest.json") {
        if let Ok(value) = serde_json::from_slice::<serde_json::Value>(manifest) {
            if let Some(template) = value.get("template").and_then(|v| v.as_str()) {
                if template != template_id {
                    return Err(PackFailure::invalid("sample pack manifest template mismatch"));
                }
            }
            if let Some(locale) = value.get("locale").and_then(|v| v.as_str()) {
                if locale != locale_code {
                    return Err(PackFailure::invalid("sample pack manifest locale mismatch"));
                }
            }
        }
    }

    let mut assets = Vec::new();
    for (filename, (kind, expected_asset_sha, expected_bytes)) in expected_assets {
        let Some(bytes) = found.remove(&filename) else {
            return Err(PackFailure::invalid(format!(
                "sample pack is missing required file: {filename}"
            )));
        };
        if sha256_hex(&bytes) != expected_asset_sha {
            return Err(PackFailure::invalid(format!(
                "sample pack file sha256 mismatch: {filename}"
            )));
        }
        if let Some(size) = expected_bytes {
            if bytes.len() as u64 != size {
                return Err(PackFailure::invalid(format!(
                    "sample pack file byte length mismatch: {filename}"
                )));
            }
        }
        assets.push(PackAsset {
            kind: kind.clone(),
            filename: filename.clone(),
            sha256: expected_asset_sha,
            mime: super::workday_model::mime_for(&filename).to_string(),
            bytes,
        });
    }

    Ok(PackBundle {
        template_id: template_id.to_string(),
        locale: locale_code.to_string(),
        catalog_version,
        catalog_sha256,
        pack_sha256: actual_sha,
        pack_bytes: pack_bytes.len() as i64,
        pack_source: pack_source.to_string(),
        assets,
    })
}

fn read_cache(
    pool: &botlib::db_pool::DbPool,
    template_id: &str,
    locale_code: &str,
) -> Result<Option<CachedPack>, String> {
    let mut conn = pool.get().map_err(|error| format!("pool error: {error}"))?;
    sql_query(
        "SELECT sha256, bytes, size, catalog_version, catalog_sha256 FROM sample_workday_pack_cache \
         WHERE template_id = $1 AND locale = $2 ORDER BY updated_at DESC LIMIT 1",
    )
    .bind::<Text, _>(template_id)
    .bind::<Text, _>(locale_code)
    .get_result::<CachedPack>(&mut conn)
    .optional()
    .map_err(|error| format!("sample pack cache lookup failed: {error}"))
}

fn write_cache(
    pool: &botlib::db_pool::DbPool,
    template_id: &str,
    locale_code: &str,
    bundle: &PackBundle,
    pack_bytes: &[u8],
) -> Result<(), String> {
    let mut conn = pool.get().map_err(|error| format!("pool error: {error}"))?;
    sql_query(
        "INSERT INTO sample_workday_pack_cache \
         (sha256, template_id, locale, bytes, size, catalog_version, catalog_sha256, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, NOW(), NOW()) \
         ON CONFLICT (sha256) DO UPDATE SET \
         template_id = EXCLUDED.template_id, locale = EXCLUDED.locale, \
         bytes = EXCLUDED.bytes, size = EXCLUDED.size, \
         catalog_version = EXCLUDED.catalog_version, catalog_sha256 = EXCLUDED.catalog_sha256, \
         updated_at = NOW()",
    )
    .bind::<Text, _>(&bundle.pack_sha256)
    .bind::<Text, _>(template_id)
    .bind::<Text, _>(locale_code)
    .bind::<diesel::sql_types::Bytea, _>(pack_bytes.to_vec())
    .bind::<BigInt, _>(bundle.pack_bytes)
    .bind::<Integer, _>(bundle.catalog_version)
    .bind::<Nullable<Text>, _>(bundle.catalog_sha256.as_deref())
    .execute(&mut conn)
    .map_err(|error| format!("sample pack cache write failed: {error}"))?;
    Ok(())
}

/// Acquires the selected pack. Repeat activation reuses the verified cached
/// bytes without network. A cold activation downloads the fixed catalog and
/// the single selected company/locale ZIP only, verifies both and extracts
/// the four localized files.
pub(super) async fn acquire_pack(
    pool: &botlib::db_pool::DbPool,
    template_id: &str,
    locale_code: &str,
) -> Result<PackBundle, PackFailure> {
    let embedded = super::catalog::catalog().map_err(|message| PackFailure::invalid(message))?;
    let embedded_template = embedded
        .templates
        .get(template_id)
        .ok_or_else(|| PackFailure::invalid("unknown sample template"))?;
    let embedded_assets = embedded_template
        .locales
        .get(locale_code)
        .ok_or_else(|| PackFailure::invalid("unsupported sample locale"))?;

    if let Ok(Some(cached)) = read_cache(pool, template_id, locale_code) {
        let actual = sha256_hex(&cached.bytes);
        if actual == cached.sha256 && cached.size == cached.bytes.len() as i64 {
            return verify_bundle(
                cached.bytes,
                template_id,
                locale_code,
                cached.catalog_version,
                cached.catalog_sha256.clone(),
                "cache",
                &cached.sha256,
                cached.size,
                embedded_assets,
            );
        }
        log::warn!("sample-workday: cached pack failed verification; refetching");
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(HTTP_TIMEOUT_SECS))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| PackFailure::unavailable(format!("sample HTTP client failed: {error}")))?;
    let catalog_bytes = fetch_bounded(&client, CATALOG_URL, MAX_CATALOG_BYTES)
        .await
        .map_err(|error| PackFailure { code: error.code, message: format!("sample catalog unavailable: {}", error.message) })?;
    let catalog_sha = sha256_hex(&catalog_bytes);
    let remote: Catalog = serde_json::from_slice(&catalog_bytes)
        .map_err(|error| PackFailure::invalid(format!("sample catalog is not valid JSON: {error}")))?;
    let remote_template: &CatalogTemplate = remote
        .templates
        .get(template_id)
        .ok_or_else(|| PackFailure::invalid("sample catalog does not contain the selected template"))?;
    let pack = remote_template
        .packs
        .get(locale_code)
        .ok_or_else(|| PackFailure::invalid("sample catalog does not contain the selected locale pack"))?;
    let expected_prefix = format!("v1/{template_id}/{locale_code}/");
    if !pack.path.starts_with(&expected_prefix) || !pack.path.ends_with(".zip") {
        return Err(PackFailure::invalid("sample catalog pack path is outside the selected company and locale"));
    }
    let pack_url = resolve_catalog_url(&pack.path)
        .map_err(|error| PackFailure::invalid(format!("sample catalog pack path refused: {error}")))?;
    let pack_bytes = fetch_bounded(&client, &pack_url, MAX_PACK_BYTES)
        .await
        .map_err(|error| PackFailure { code: error.code, message: format!("sample pack download failed: {}", error.message) })?;
    let remote_assets = remote_template
        .locales
        .get(locale_code)
        .ok_or_else(|| PackFailure::invalid("sample catalog is missing the selected locale files"))?;
    if pack.bytes > MAX_PACK_BYTES as u64 {
        return Err(PackFailure::invalid("sample pack declares an oversized archive"));
    }
    let bundle = verify_bundle(
        pack_bytes.clone(),
        template_id,
        locale_code,
        remote.version as i32,
        Some(catalog_sha),
        "download",
        &pack.sha256,
        pack.bytes as i64,
        remote_assets,
    )?;
    if let Err(error) = write_cache(pool, template_id, locale_code, &bundle, &pack_bytes) {
        log::warn!("sample-workday: verified pack cache write failed: {error}");
    }
    log::info!(
        "sample-workday: verified pack {} bytes for {template_id}/{locale_code}",
        bundle.pack_bytes
    );
    Ok(bundle)
}
