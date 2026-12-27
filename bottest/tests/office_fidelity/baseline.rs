//! A02 (#4666) — recorded package baseline for the bundled Office fixtures.
//!
//! The baseline is a checked-in observation record: input length, immutable
//! source identity (path + SHA-256), part paths, content types, relationship
//! edges, semantic probes and current save disposition for every bundled
//! DOCX/XLSX/PPTX fixture plus the standalone Project XML control. The test
//! recomputes each observation from the pristine bytes; a mismatch, a missing
//! fixture or a missing observation is a hard failure. The original fixtures
//! are only read, never rewritten.
//!
//! The Q04 timing protocol is declared in the same record with
//! `measurements: null`: no latency or memory number may be invented here.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

const BASELINE_FILE: &str = "package-baseline.json";

pub(super) fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("office-fidelity")
}

pub(super) fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf()
}

pub(super) fn load_baseline() -> Value {
    let path = fixtures_dir().join(BASELINE_FILE);
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("invalid baseline JSON {}: {error}", path.display()))
}

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest.iter() {
        out.push_str(&format!("{:02x}", *byte));
    }
    out
}

pub(super) fn xml_root_name(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut rest: &str = text.as_ref();
    loop {
        let start = rest.find('<')?;
        let after = &rest[start + 1..];
        if after.starts_with('?') {
            let end = after.find("?>")?;
            rest = &after[end + 2..];
            continue;
        }
        if after.starts_with("!--") {
            let end = after.find("-->")?;
            rest = &after[end + 3..];
            continue;
        }
        if after.starts_with('!') {
            let end = after.find('>')?;
            rest = &after[end + 1..];
            continue;
        }
        let name: String = after
            .chars()
            .take_while(|ch| {
                ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | ':' | '.')
            })
            .collect();
        if name.is_empty() {
            return None;
        }
        return Some(name.rsplit(':').next().unwrap_or(name.as_str()).to_string());
    }
}

pub(super) fn zip_parts(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec()))
        .map_err(|error| format!("not a zip package: {error}"))?;
    let mut out = Vec::with_capacity(archive.len());
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("zip entry {index}: {error}"))?;
        let name = entry
            .name()
            .map_err(|error| format!("zip entry {index} name: {error}"))?
            .to_string();
        let mut content = Vec::new();
        entry
            .read_to_end(&mut content)
            .map_err(|error| format!("read {name}: {error}"))?;
        out.push((name, content));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

fn xml_attrs(tag: &str) -> BTreeMap<String, String> {
    let bytes = tag.as_bytes();
    let mut attrs = BTreeMap::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if !(bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') {
            i += 1;
            continue;
        }
        let name_start = i;
        while i < bytes.len()
            && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'_' | b':' | b'-' | b'.'))
        {
            i += 1;
        }
        let name = &tag[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let quote = bytes[i];
        if quote != b'"' && quote != b'\'' {
            continue;
        }
        i += 1;
        let value_start = i;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        if i > bytes.len() {
            break;
        }
        attrs.insert(name.to_string(), tag[value_start..i].to_string());
        i += 1;
    }
    attrs
}

fn elements<'a>(text: &'a str, tag: &str) -> Vec<String> {
    let needle = format!("<{tag}");
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(&needle) {
        let after = &rest[start + needle.len()..];
        let boundary = after.chars().next();
        if boundary
            .map(|c| c.is_ascii_whitespace() || c == '>' || c == '/')
            .unwrap_or(false)
        {
            if let Some(end) = after.find('>') {
                out.push(rest[start..start + needle.len() + end + 1].to_string());
                rest = &after[end + 1..];
                continue;
            }
        }
        rest = &rest[start + needle.len()..];
    }
    out
}

fn rel_owner(rel_part: &str) -> Option<String> {
    if rel_part == "_rels/.rels" {
        return Some(String::new());
    }
    let (dir, file) = rel_part.rsplit_once('/')?;
    let file = file.strip_suffix(".rels")?;
    if dir == "_rels" {
        return Some(file.to_string());
    }
    let parent = dir.strip_suffix("/_rels")?;
    Some(format!("{parent}/{file}"))
}

fn resolve_target(owner: &str, raw_target: &str) -> Option<String> {
    let no_fragment = raw_target.split('#').next().unwrap_or(raw_target);
    let mut segments: Vec<String> = Vec::new();
    if !no_fragment.starts_with('/') {
        if let Some((dir, _)) = owner.rsplit_once('/') {
            for part in dir.split('/') {
                if !part.is_empty() {
                    segments.push(part.to_string());
                }
            }
        }
    }
    let rest = if no_fragment.starts_with('/') {
        &no_fragment[1..]
    } else {
        no_fragment
    };
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                segments.pop()?;
            }
            other => segments.push(other.to_string()),
        }
    }
    Some(segments.join("/"))
}

pub(super) type Edge = (String, String, String, String, String, bool, Option<String>);

pub(super) fn baseline_edges(entry: &Value) -> Option<Vec<Edge>> {
    let items = entry.get("relationship_edges")?.as_array()?;
    let mut out = Vec::new();
    for item in items {
        out.push((
            item.get("owner")?.as_str()?.to_string(),
            item.get("id")?.as_str()?.to_string(),
            item.get("type")?.as_str()?.to_string(),
            item.get("target")?.as_str()?.to_string(),
            item.get("target_mode")?.as_str()?.to_string(),
            item.get("external")?.as_bool()?,
            item.get("resolved_target")?
                .as_str()
                .map(str::to_string),
        ));
    }
    out.sort();
    Some(out)
}

pub(super) fn computed_edges(parts: &[(String, Vec<u8>)]) -> Result<Vec<Edge>, String> {
    let mut out = Vec::new();
    for (name, content) in parts {
        if !name.ends_with(".rels") {
            continue;
        }
        let owner = rel_owner(name).ok_or_else(|| format!("bad rels path {name}"))?;
        let text = String::from_utf8_lossy(content);
        for tag in elements(&text, "Relationship") {
            let attrs = xml_attrs(&tag);
            let target_mode = attrs.get("TargetMode").cloned().unwrap_or_default();
            let external = target_mode.eq_ignore_ascii_case("External");
            let target = attrs.get("Target").cloned().unwrap_or_default();
            let resolved = if external {
                None
            } else {
                resolve_target(&owner, &target)
            };
            out.push((
                owner.clone(),
                attrs.get("Id").cloned().unwrap_or_default(),
                attrs.get("Type").cloned().unwrap_or_default(),
                target,
                target_mode,
                external,
                resolved,
            ));
        }
    }
    out.sort();
    Ok(out)
}

pub(super) fn json_pairs(entry: &Value, key: &str, first: &str, second: &str) -> Option<Vec<(String, String)>> {
    let items = entry.get(key)?.as_array()?;
    let mut out = Vec::new();
    for item in items {
        out.push((
            item.get(first)?.as_str()?.to_string(),
            item.get(second)?.as_str()?.to_string(),
        ));
    }
    out.sort();
    Some(out)
}

pub(super) fn computed_content_types(parts: &[(String, Vec<u8>)]) -> Option<(Vec<(String, String)>, Vec<(String, String)>)> {
    let content = parts
        .iter()
        .find(|(name, _)| name == "[Content_Types].xml")
        .map(|(_, content)| String::from_utf8_lossy(content).into_owned())?;
    let mut defaults = elements(&content, "Default")
        .into_iter()
        .map(|tag| {
            let attrs = xml_attrs(&tag);
            (
                attrs.get("Extension").cloned().unwrap_or_default(),
                attrs.get("ContentType").cloned().unwrap_or_default(),
            )
        })
        .collect::<Vec<_>>();
    let mut overrides = elements(&content, "Override")
        .into_iter()
        .map(|tag| {
            let attrs = xml_attrs(&tag);
            (
                attrs.get("PartName").cloned().unwrap_or_default(),
                attrs.get("ContentType").cloned().unwrap_or_default(),
            )
        })
        .collect::<Vec<_>>();
    defaults.sort();
    overrides.sort();
    Some((defaults, overrides))
}
