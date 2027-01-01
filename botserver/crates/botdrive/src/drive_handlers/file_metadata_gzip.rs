//! #4661 — Bounded GZIP/DEFLATE metadata (header facts + TAR stream inspection).

use std::io::Read;

use super::super::archive::{parse_tar, safe_ratio};
use super::super::registry::*;

pub(super) const MAX_GZIP_INFLATE: usize = 4 * 1024 * 1024;

pub(super) fn empty_archive(format_id: &str, len: usize) -> serde_json::Map<String, serde_json::Value> {
    let mut map = serde_json::Map::new();
    map.insert("format".to_string(), serde_json::json!(format_id));
    map.insert("entryCount".to_string(), serde_json::Value::Null);
    map.insert("totalUncompressed".to_string(), serde_json::Value::Null);
    map.insert("totalCompressed".to_string(), serde_json::json!(len));
    map.insert("ratio".to_string(), serde_json::Value::Null);
    map.insert("encrypted".to_string(), serde_json::json!(false));
    map.insert("topLevelNames".to_string(), serde_json::json!([]));
    map.insert("entries".to_string(), serde_json::json!([]));
    map.insert("truncated".to_string(), serde_json::json!(false));
    map.insert("corrupt".to_string(), serde_json::json!(false));
    map.insert("warning".to_string(), serde_json::Value::Null);
    map
}

fn ascii_end(data: &[u8], start: usize, end: usize) -> String {
    let stop = end.min(data.len());
    let mut out = String::new();
    for byte in &data[start.min(stop)..stop] {
        if *byte == 0 {
            break;
        }
        out.push(*byte as char);
    }
    out
}

pub(crate) fn parse_gzip(data: &[u8], format_id: &str) -> serde_json::Value {
    let mut archive = empty_archive(format_id, data.len());
    if data.len() < 18 {
        archive.insert("truncated".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("gzip-too-small"));
        return serde_json::Value::Object(archive);
    }
    let flags = data[3];
    let mtime = u32le(data, 4);
    let mut pos = 10usize;
    let mut original_name: Option<String> = None;
    let mut corrupt = false;
    let mut truncated = false;
    if flags & 4 != 0 {
        if pos + 2 > data.len() {
            corrupt = true;
        } else {
            let xlen = u16le(data, pos) as usize;
            pos = pos.saturating_add(2 + xlen);
        }
    }
    if !corrupt && flags & 8 != 0 {
        let start = pos;
        while pos < data.len() && data[pos] != 0 {
            pos += 1;
        }
        if pos >= data.len() {
            truncated = true;
        } else {
            original_name = Some(ascii_end(data, start, pos));
            pos += 1;
        }
    }
    if !corrupt && flags & 16 != 0 {
        while pos < data.len() && data[pos] != 0 {
            pos += 1;
        }
        if pos < data.len() {
            pos += 1;
        }
    }
    if !corrupt && flags & 2 != 0 {
        pos = pos.saturating_add(2);
    }
    let isize = u32le(data, data.len() - 4) as u64;
    let mut archive_format = format_id.to_string();
    if let Some(name) = original_name.as_deref() {
        if format_id == "gz" && name.to_ascii_lowercase().ends_with(".tar") {
            archive_format = "tgz".to_string();
        }
    }
    let is_tar_name = original_name
        .as_deref()
        .is_some_and(|name| name.to_ascii_lowercase().ends_with(".tar"));
    archive.insert("format".into(), serde_json::json!(archive_format.as_str()));
    archive.insert("originalName".into(), serde_json::json!(original_name));
    archive.insert(
        "modified".into(),
        serde_json::json!(if mtime > 0 { Some(mtime.to_string()) } else { None }),
    );
    archive.insert("os".into(), serde_json::json!(data[9]));
    archive.insert("totalUncompressed".into(), serde_json::json!(isize));
    archive.insert(
        "ratio".into(),
        serde_json::json!(safe_ratio(data.len() as u64, isize)),
    );
    let deflate_end = data.len().saturating_sub(8);
    if !corrupt && pos < deflate_end {
        let mut decoder = flate2::read::DeflateDecoder::new(&data[pos..deflate_end]);
        let mut inflated = Vec::new();
        let mut limited = decoder.by_ref().take(MAX_GZIP_INFLATE as u64);
        match limited.read_to_end(&mut inflated) {
            Ok(_) => {
                archive.insert("decompressed".into(), serde_json::json!(true));
                let bounded = inflated.len() >= MAX_GZIP_INFLATE;
                let looks_tar = inflated.len() >= 512
                    && (format_id == "tgz"
                        || archive_format == "tgz"
                        || is_tar_name
                        || bytes_match(&inflated, 257, b"ustar"));
                if looks_tar {
                    let tar = parse_tar(&inflated);
                    let count = tar["entryCount"].as_u64().unwrap_or(0);
                    let tar_corrupt = tar["corrupt"].as_bool().unwrap_or(false);
                    if count > 0 && !tar_corrupt {
                        archive.insert("entryCount".into(), serde_json::json!(count));
                        archive.insert(
                            "parsedEntries".into(),
                            serde_json::json!(tar["entries"]
                                .as_array()
                                .map(|items| items.len())
                                .unwrap_or(0)),
                        );
                        archive.insert("entries".into(), tar["entries"].clone());
                        archive.insert("topLevelNames".into(), tar["topLevelNames"].clone());
                        archive.insert("tarUncompressed".into(), tar["totalUncompressed"].clone());
                        archive.insert("format".into(), serde_json::json!("tgz"));
                    } else if tar_corrupt {
                        archive.insert("warning".into(), serde_json::json!("gzip-tar-corrupt"));
                    }
                    if tar["truncated"].as_bool() == Some(true) || bounded {
                        truncated = true;
                        if archive
                            .get("warning")
                            .and_then(|value| value.as_str())
                            .is_none()
                        {
                            archive.insert(
                                "warning".into(),
                                serde_json::json!("gzip-tar-truncated"),
                            );
                        }
                    }
                } else if (format_id == "tgz" || is_tar_name) && !inflated.is_empty() {
                    archive.insert("corrupt".into(), serde_json::json!(true));
                    archive.insert("warning".into(), serde_json::json!("gzip-tar-invalid"));
                }
            }
            Err(_) => {
                if format_id == "tgz" || is_tar_name {
                    truncated = true;
                    archive.insert(
                        "warning".into(),
                        serde_json::json!("gzip-payload-truncated"),
                    );
                }
            }
        }
    }
    if corrupt {
        archive.insert("corrupt".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("gzip-header-corrupt"));
    } else if truncated {
        archive.insert("truncated".into(), serde_json::json!(true));
        if archive
            .get("warning")
            .and_then(|value| value.as_str())
            .is_none()
        {
            archive.insert("warning".into(), serde_json::json!("gzip-truncated"));
        }
    }
    serde_json::Value::Object(archive)
}

