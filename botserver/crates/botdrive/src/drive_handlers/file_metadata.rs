//! `POST/GET /api/files/metadata` — #4661 format registry and metadata card.
//!
//! The registry JSON is the same file the Drive UI embeds
//! (`botui/ui/suite/drive/format_registry.v1.json`), so the browser preview
//! card and the API report the same format identity. Extraction is bounded,
//! fail-open and never executes content, decompresses archives or calls
//! external binaries.

use super::*;
use sha2::{Digest, Sha256};

#[path = "file_metadata_registry.rs"]
mod registry;
#[path = "file_metadata_archive.rs"]
mod archive;
#[path = "file_metadata_lzma.rs"]
mod lzma;
#[path = "file_metadata_7z.rs"]
mod seven;
#[path = "file_metadata_rar.rs"]
mod rar;
#[path = "file_metadata_compressed.rs"]
mod compressed;
#[path = "file_metadata_sniff.rs"]
mod sniff;
#[path = "file_metadata_extractors.rs"]
mod extractors;

use registry::*;
use archive::*;
use sniff::*;
use extractors::*;

fn status_code(status: &str) -> String {
    format!("metadata-{}", status.replace('_', "-"))
}

/// Pure metadata extraction for the Drive endpoint and its unit tests.
#[must_use]
pub fn extract_file_metadata(file_name: &str, data: &[u8]) -> serde_json::Value {
    let reg = registry();
    let mut status = "ok".to_string();
    let mut warnings: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let read_truncated = data.len() > MAX_METADATA_BYTES;
    let scan_data = if read_truncated {
        &data[..MAX_METADATA_BYTES]
    } else {
        data
    };
    let detection = detect_format(reg, scan_data, file_name);
    let format = detection
        .format_id
        .as_deref()
        .and_then(|id| format_by_id(reg, id));
    let format_json = format.map(|fmt| {
        serde_json::json!({
            "id": fmt.id.as_str(),
            "name": fmt.name.as_str(),
            "category": fmt.category.as_str(),
            "mime": fmt.mime.first().cloned(),
            "mimes": &fmt.mime,
            "extensions": &fmt.extensions,
            "primaryExtension": fmt.extensions.first().cloned(),
            "renderer": fmt.renderer.as_deref(),
            "previewable": fmt.previewable,
            "icon": fmt.icon.as_deref(),
            "tone": fmt.tone.as_deref(),
            "fields": &fmt.fields,
            "officeKind": fmt.office_kind.as_deref()
        })
    });
    let sha256 = hex::encode(Sha256::digest(data));
    let mut facts = serde_json::Map::new();

    if data.is_empty() {
        status = "empty".to_string();
    } else if format.is_none() {
        status = "not_catalogued".to_string();
    } else if let Some(format) = format {
        if detection.encrypted_office_container {
            status = "encrypted".to_string();
            facts.insert(
                "document".to_string(),
                serde_json::json!({
                    "title": null,
                    "author": null,
                    "pages": null,
                    "encrypted": true,
                    "formatVersion": "OLE2"
                }),
            );
        }
        let is_zip_based = matches!(
            format.id.as_str(),
            "zip" | "jar" | "war" | "apk" | "epub" | "docx" | "xlsx" | "pptx" | "ods"
                | "odt" | "odp" | "pages" | "numbers" | "key"
        );
        if format.category == "archive"
            || format.category == "disk-image"
            || is_zip_based
        {
            let archive = match format.id.as_str() {
                "zip" | "jar" | "war" | "apk" | "epub" | "docx" | "xlsx" | "pptx" | "ods"
                | "odt" | "odp" | "pages" | "numbers" | "key" => {
                    let zip = parse_zip(scan_data);
                    if zip.corrupt {
                        status = "corrupt".to_string();
                    } else if zip.truncated && status == "ok" {
                        status = "truncated".to_string();
                    }
                    if zip.encrypted && status == "ok" {
                        status = "encrypted".to_string();
                    }
                    zip_archive_json(&zip, &format.id)
                }
                "tar" => parse_tar(scan_data),
                "gz" => compressed::parse_gzip(scan_data, "gz"),
                "tgz" => compressed::parse_gzip(scan_data, "tgz"),
                "7z" => seven::parse_7z(scan_data),
                "rar" => rar::parse_rar(scan_data),
                "bz2" | "tbz2" => {
                    compressed::parse_bzip2(scan_data, format.id.as_str())
                }
                "xz" | "txz" => compressed::parse_xz(scan_data, format.id.as_str()),
                "zst" => compressed::parse_zstd(scan_data),
                "lz4" => compressed::parse_lz4(scan_data),
                "cab" => compressed::parse_cab(scan_data),
                "cpio" => compressed::parse_cpio(scan_data, format.id.as_str()),
                "iso" => {
                    let volume = if scan_data.len() >= 32840 {
                        Some(ascii(scan_data, 32808, 32).trim().to_string())
                    } else {
                        None
                    };
                    if scan_data.len() < 32841 {
                        status = "truncated".to_string();
                    }
                    serde_json::json!({
                        "format": "iso",
                        "volumeId": volume,
                        "totalCompressed": scan_data.len(),
                        "encrypted": false,
                        "entries": [],
                        "truncated": scan_data.len() < 32841,
                        "corrupt": false
                    })
                }
                _ => serde_json::json!({
                    "format": format.id,
                    "totalCompressed": scan_data.len(),
                    "encrypted": false,
                    "entries": [],
                    "truncated": false,
                    "corrupt": false
                }),
            };
            if let Some(flag) = archive.get("truncated").and_then(|value| value.as_bool()) {
                if flag && status == "ok" {
                    status = "truncated".to_string();
                }
            }
            if let Some(flag) = archive.get("corrupt").and_then(|value| value.as_bool()) {
                if flag && status == "ok" {
                    status = "corrupt".to_string();
                }
            }
            if archive.get("encrypted").and_then(|value| value.as_bool()) == Some(true)
                && status == "ok"
            {
                status = "encrypted".to_string();
            }
            facts.insert("archive".to_string(), archive);
        }
        if matches!(
            format.id.as_str(),
            "docx" | "xlsx" | "pptx" | "ods" | "odt" | "odp" | "pages" | "numbers" | "key"
                | "epub" | "jar" | "war" | "apk"
        ) {
            let zip = parse_zip(scan_data);
            let names: Vec<&str> = zip.entries.iter().map(|entry| entry.name.as_str()).collect();
            let sheets = names
                .iter()
                .filter(|name| {
                    name.starts_with("xl/worksheets/sheet") && name.ends_with(".xml")
                })
                .count();
            let slides = names
                .iter()
                .filter(|name| name.starts_with("ppt/slides/slide") && name.ends_with(".xml"))
                .count();
            facts.insert(
                "document".to_string(),
                serde_json::json!({
                    "title": null,
                    "author": null,
                    "pages": null,
                    "sheets": if sheets > 0 { Some(sheets) } else { None },
                    "slides": if slides > 0 { Some(slides) } else { None },
                    "encrypted": zip.encrypted
                }),
            );
        } else if format.id == "pdf" {
            let (doc, encrypted, truncated) = pdf_facts(scan_data);
            if encrypted && status == "ok" {
                status = "encrypted".to_string();
            }
            if truncated && status == "ok" {
                status = "truncated".to_string();
            }
            facts.insert("document".to_string(), doc);
        } else if format.category == "image" {
            facts.insert("image".to_string(), image_facts(&format.id, scan_data));
        } else if format.category == "executable" || format.category == "installer" {
            facts.insert("binary".to_string(), binary_facts(&format.id, scan_data));
        } else if format.category == "database" {
            let page_size = if scan_data.len() >= 100 {
                let raw = u16be(scan_data, 16);
                Some(if raw == 1 { 65536 } else { raw })
            } else {
                None
            };
            let encoding = if scan_data.len() >= 60 {
                match u32be(scan_data, 56) {
                    1 => Some("UTF-8"),
                    2 => Some("UTF-16LE"),
                    3 => Some("UTF-16BE"),
                    _ => Some("unknown"),
                }
            } else {
                None
            };
            facts.insert(
                "database".to_string(),
                serde_json::json!({
                    "pageSize": page_size,
                    "encoding": encoding,
                    "tables": null,
                    "formatVersion": if scan_data.len() >= 100 {
                        Some(format!("SQLite {}.{}.{}", scan_data[96], scan_data[97], scan_data[98]))
                    } else { None }
                }),
            );
        } else if format.category == "font" {
            let tables = if scan_data.len() >= 12 && matches!(format.id.as_str(), "ttf" | "otf" | "woff" | "woff2") {
                Some(u16be(scan_data, 12).min(1024))
            } else {
                None
            };
            facts.insert(
                "font".to_string(),
                serde_json::json!({
                    "family": null,
                    "style": null,
                    "formatVersion": format.id.to_ascii_uppercase(),
                    "tables": tables
                }),
            );
        }
        if is_text_entry(format)
            || matches!(
                format.id.as_str(),
                "eml" | "ics" | "vcf" | "m3u" | "m3u8" | "obj" | "gltf" | "step" | "log"
            )
        {
            facts.insert("text".to_string(), text_facts(&format.id, scan_data));
        }
        if detection.method == "extension" && status == "ok" {
            status = "partial".to_string();
            warnings.push("detected-by-extension-only".to_string());
        }
    }
    if read_truncated {
        warnings.push("metadata-read-bounded".to_string());
        if status == "ok" {
            status = "partial".to_string();
        }
    }
    warnings.extend(detection.warnings.iter().cloned());

    serde_json::json!({
        "registry_version": reg.version,
        "schema": reg.schema,
        "status": status,
        "status_code": status_code(&status),
        "format": format_json,
        "detection": {
            "method": detection.method,
            "confidence": detection.confidence,
            "formatId": detection.format_id,
            "mime": format.and_then(|f| f.mime.first()).cloned(),
            "category": format.map(|f| f.category.clone()).unwrap_or_else(|| "unknown".to_string()),
            "expectedExtension": detection.expected_extension,
            "extension": detection.extension,
            "extensionCatalogued": detection.extension_catalogued,
            "catalogued": detection.catalogued,
            "mismatch": detection.mismatch,
            "spoofed": detection.spoofed,
            "declaredMime": detection.declared_mime,
            "warnings": detection.warnings
        },
        "file": {
            "name": file_name,
            "size": data.len(),
            "sha256": sha256,
            "boundedBytesRead": data.len().min(MAX_METADATA_BYTES)
        },
        "facts": serde_json::Value::Object(facts),
        "warnings": warnings,
        "errors": errors,
        "limits": {
            "maxMetadataBytes": MAX_METADATA_BYTES,
            "maxArchiveEntries": MAX_ARCHIVE_ENTRIES,
            "maxTopLevelNames": MAX_TOP_LEVEL_NAMES,
            "maxTextBytes": MAX_TEXT_BYTES,
            "maxTarScanBytes": MAX_TAR_SCAN_BYTES,
            "readTruncated": read_truncated
        }
    })
}

/// POST /api/files/metadata — JSON body `{bucket, path, scope}`.
pub async fn file_metadata(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<DownloadFileBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let data = super::transfer::read_request_bytes(&state, &user, &req).await?;
    let file_name = req.path.rsplit('/').next().unwrap_or("file");
    Ok(Json(extract_file_metadata(file_name, &data)))
}

#[derive(serde::Deserialize)]
pub struct FileMetadataQuery {
    pub bucket: Option<String>,
    pub path: String,
    pub scope: Option<FileScope>,
    pub user_id: Option<String>,
    pub backend: Option<String>,
    pub root: Option<String>,
}

/// GET /api/files/metadata?path=... — same contract as POST.
pub async fn file_metadata_get(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<FileMetadataQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let req = DownloadFileBody {
        bucket: query.bucket,
        path: query.path,
        scope: query.scope,
        user_id: query.user_id,
        backend: query.backend,
        root: query.root,
    };
    file_metadata(State(state), Extension(user), Json(req)).await
}


#[cfg(test)]
#[path = "file_metadata_tests.rs"]
mod tests;
