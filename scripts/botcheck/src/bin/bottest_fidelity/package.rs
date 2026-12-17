//! Semantic OOXML package comparison for the Office fidelity certifier.
//!
//! The legacy feature comparator counts tags and compares flattened text. This
//! module follows package relationships by owning part and type, compares
//! resolved relationship identities, document stories (including headers and
//! footers), worksheet cell formulas and caches, slide picture bindings, and
//! opaque part digests. Any unexpected semantic delta is a failure regardless
//! of the similarity threshold.

use crate::support::{sha256_hex, zip_entries, zip_read_entry};
use super::xml::{is_relationship_name, parse_xml_ns, XNode};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Rel {
    pub id: String,
    pub rel_type: String,
    pub raw_target: String,
    pub external: bool,
    pub resolved: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Package {
    pub kind: String,
    pub entries: BTreeMap<String, Vec<u8>>,
    pub hashes: BTreeMap<String, String>,
    pub xml: BTreeMap<String, XNode>,
    pub rels: BTreeMap<String, BTreeMap<String, Rel>>,
}

#[derive(Debug, Clone)]
pub struct Delta {
    pub category: String,
    pub path: String,
    pub message: String,
    pub before: String,
    pub after: String,
}

impl Delta {
    fn new(category: &str, path: &str, message: String) -> Self {
        Self {
            category: category.to_string(),
            path: path.to_string(),
            message,
            before: String::new(),
            after: String::new(),
        }
    }

    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("category".to_string(), Value::String(self.category.clone()));
        map.insert("path".to_string(), Value::String(self.path.clone()));
        map.insert("message".to_string(), Value::String(self.message.clone()));
        if !self.before.is_empty() {
            map.insert("before".to_string(), Value::String(self.before.clone()));
        }
        if !self.after.is_empty() {
            map.insert("after".to_string(), Value::String(self.after.clone()));
        }
        Value::Object(map)
    }
}

#[derive(Debug, Clone)]
pub struct SemanticComparison {
    pub deltas: Vec<Delta>,
    pub part_count: usize,
    pub relationship_count: usize,
}

impl SemanticComparison {
    pub fn passed(&self) -> bool {
        self.deltas.is_empty()
    }

    pub fn deltas_json(&self) -> Value {
        Value::Array(self.deltas.iter().map(|d| d.to_value()).collect())
    }
}

pub fn kind_from_path(path: &Path) -> &'static str {
    match path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .as_deref()
    {
        Some("docx") => "docx",
        Some("xlsx") => "xlsx",
        Some("pptx") => "pptx",
        _ => "",
    }
}

pub fn load_package_path(path: &Path, kind: &str) -> Result<Package, String> {
    let data = fs::read(path).map_err(|e| format!("io-error:{}", e))?;
    load_package_bytes(&data, kind)
}

pub fn load_package_bytes(data: &[u8], kind: &str) -> Result<Package, String> {
    if !matches!(kind, "docx" | "xlsx" | "pptx") {
        return Err("unknown-kind".to_string());
    }
    let infos = zip_entries(data).map_err(|_| "not-a-zip".to_string())?;
    let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut hashes: BTreeMap<String, String> = BTreeMap::new();
    for entry in infos {
        if entries.contains_key(&entry.name) {
            return Err(format!("duplicate-entry:{}", entry.name));
        }
        let bytes = zip_read_entry(data, &entry)
            .map_err(|_| format!("bad-zip-entry:{}", entry.name))?;
        hashes.insert(entry.name.clone(), sha256_hex(&bytes));
        entries.insert(entry.name.clone(), bytes);
    }
    if entries.is_empty() {
        return Err("empty-package".to_string());
    }

    let mut xml: BTreeMap<String, XNode> = BTreeMap::new();
    for (name, bytes) in &entries {
        if name.ends_with(".xml") || name.ends_with(".rels") {
            let node = parse_xml_ns(bytes).map_err(|err| format!("bad-xml:{}:{}", name, err))?;
            xml.insert(name.clone(), node);
        }
    }

    let mut rels: BTreeMap<String, BTreeMap<String, Rel>> = BTreeMap::new();
    for (name, node) in &xml {
        if !name.ends_with(".rels") {
            continue;
        }
        let owner = rel_owner(name)?;
        let mut map: BTreeMap<String, Rel> = BTreeMap::new();
        for child in node.descendants() {
            if child.local() != "Relationship" {
                continue;
            }
            let id = child
                .attr("Id")
                .or_else(|| child.attr("id"))
                .unwrap_or("")
                .to_string();
            if id.is_empty() {
                return Err(format!("bad-relationship:{}", name));
            }
            let rel_type = child.attr("Type").unwrap_or("").to_string();
            if rel_type.is_empty() {
                return Err(format!("relationship-missing-type:{}:{}", owner, id));
            }
            let raw_target = child.attr("Target").unwrap_or("").to_string();
            let target_mode = child.attr("TargetMode").unwrap_or("").to_string();
            let external = target_mode.eq_ignore_ascii_case("External");
            let resolved = if external {
                None
            } else {
                if raw_target.starts_with("http://") || raw_target.starts_with("https://") {
                    return Err(format!(
                        "external-target-without-mode:{}:{}:{}",
                        owner, id, raw_target
                    ));
                }
                let target = resolve_target(&owner, &raw_target)?;
                if !entries.contains_key(&target) {
                    return Err(format!(
                        "dangling-relationship:{}:{}:{}",
                        owner, id, target
                    ));
                }
                Some(target)
            };
            let rel = Rel {
                id: id.clone(),
                rel_type,
                raw_target,
                external,
                resolved,
            };
            if map.insert(id.clone(), rel).is_some() {
                return Err(format!("duplicate-relationship-id:{}:{}", owner, id));
            }
        }
        rels.insert(owner, map);
    }

    Ok(Package {
        kind: kind.to_string(),
        entries,
        hashes,
        xml,
        rels,
    })
}

fn rel_owner(rel_part: &str) -> Result<String, String> {
    if rel_part == "_rels/.rels" {
        return Ok(String::new());
    }
    let (dir, file) = rel_part
        .rsplit_once('/')
        .ok_or_else(|| format!("bad-rels-path:{}", rel_part))?;
    let file = file
        .strip_suffix(".rels")
        .ok_or_else(|| format!("bad-rels-path:{}", rel_part))?;
    if dir == "_rels" {
        return Ok(file.to_string());
    }
    let parent = dir
        .strip_suffix("/_rels")
        .ok_or_else(|| format!("bad-rels-path:{}", rel_part))?;
    Ok(format!("{}/{}", parent, file))
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(v) = u8::from_str_radix(hex, 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn normalize_segments(segments: Vec<String>) -> String {
    segments.join("/")
}

fn resolve_target(owner: &str, raw_target: &str) -> Result<String, String> {
    let no_fragment = raw_target.split('#').next().unwrap_or(raw_target);
    let decoded = percent_decode(no_fragment);
    if decoded.starts_with('/') {
        let mut segments: Vec<String> = Vec::new();
        for part in decoded[1..].split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    if segments.pop().is_none() {
                        return Err(format!("target-escapes-package:{}", raw_target));
                    }
                }
                other => segments.push(other.to_string()),
            }
        }
        return Ok(normalize_segments(segments));
    }
    let mut segments: Vec<String> = Vec::new();
    if let Some((dir, _)) = owner.rsplit_once('/') {
        for part in dir.split('/') {
            if !part.is_empty() {
                segments.push(part.to_string());
            }
        }
    }
    for part in decoded.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if segments.pop().is_none() {
                    return Err(format!("target-escapes-package:{}", raw_target));
                }
            }
            other => segments.push(other.to_string()),
        }
    }
    Ok(normalize_segments(segments))
}

impl Package {
    pub fn relationship(&self, owner: &str, id: &str) -> Option<&Rel> {
        self.rels.get(owner).and_then(|map| map.get(id))
    }

    pub fn relationship_count(&self) -> usize {
        self.rels.values().map(|m| m.len()).sum()
    }

    pub fn is_xml_part(&self, name: &str) -> bool {
        name.ends_with(".xml") && !name.ends_with(".rels")
    }
}

fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn push_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
}

fn canonical_node(
    node: &XNode,
    owner: &str,
    pkg: &Package,
    out: &mut String,
) -> Result<(), String> {
    out.push('(');
    out.push_str(&node.name);
    let mut attrs: Vec<(String, String)> = Vec::new();
    for (name, raw_value) in &node.attrs {
        let value = if is_relationship_name(name) {
            let rel = pkg.relationship(owner, raw_value).ok_or_else(|| {
                format!(
                    "dangling-relationship-reference:{}:{}",
                    owner, raw_value
                )
            })?;
            if rel.external {
                format!("@external:{}:{}", rel.rel_type, rel.raw_target)
            } else {
                format!(
                    "@rel:{}:{}",
                    rel.rel_type,
                    rel.resolved.clone().unwrap_or_default()
                )
            }
        } else {
            raw_value.clone()
        };
        attrs.push((name.clone(), value));
    }
    attrs.sort();
    for (name, value) in attrs {
        out.push(' ');
        out.push_str(&name);
        out.push('=');
        push_escaped(out, &value);
    }
    if !node.text.is_empty() {
        out.push_str(" #text:");
        push_escaped(out, &normalize_newlines(&node.text));
    }
    if !node.children.is_empty() {
        out.push('[');
        for child in &node.children {
            canonical_node(child, owner, pkg, out)?;
        }
        out.push(']');
    }
    out.push(')');
    Ok(())
}

fn canonical_parts(pkg: &Package) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for name in pkg.xml.keys() {
        if name.ends_with(".rels") {
            continue;
        }
        let node = pkg.xml.get(name).ok_or_else(|| "internal-xml".to_string())?;
        let mut canon = String::new();
        canonical_node(node, name, pkg, &mut canon)?;
        out.insert(name.clone(), canon);
    }
    Ok(out)
}

fn rel_graph(pkg: &Package) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    for (owner, map) in &pkg.rels {
        let mut list: Vec<String> = Vec::new();
        for rel in map.values() {
            if rel.external {
                list.push(format!("external|{}|{}", rel.rel_type, rel.raw_target));
            } else {
                list.push(format!(
                    "internal|{}|{}",
                    rel.rel_type,
                    rel.resolved.clone().unwrap_or_default()
                ));
            }
        }
        list.sort();
        out.insert(owner.clone(), list);
    }
    out
}

fn story_part(name: &str) -> bool {
    name == "word/document.xml"
        || (name.starts_with("word/header") && name.ends_with(".xml"))
        || (name.starts_with("word/footer") && name.ends_with(".xml"))
        || name == "word/footnotes.xml"
        || name == "word/endnotes.xml"
        || name == "word/comments.xml"
}

fn story_label(part: &str) -> &'static str {
    if part.starts_with("word/header") {
        "header story"
    } else if part.starts_with("word/footer") {
        "footer story"
    } else if part == "word/footnotes.xml" {
        "footnotes story"
    } else if part == "word/endnotes.xml" {
        "endnotes story"
    } else if part == "word/comments.xml" {
        "comments story"
    } else {
        "document story"
    }
}

fn story_text(node: &XNode) -> String {
    let mut out = String::new();
    for item in node.descendants() {
        if matches!(item.local(), "t" | "delText" | "instrText") && !item.text.is_empty() {
            out.push_str(&item.text);
        }
    }
    out
}

fn split_words(text: &str) -> Vec<String> {
    text.split_whitespace().map(|s| s.to_string()).collect()
}

fn changed_tokens(before: &str, after: &str) -> Vec<(String, String)> {
    let a = split_words(before);
    let b = split_words(after);
    let mut out = Vec::new();
    if a.len() == b.len() {
        for (left, right) in a.iter().zip(b.iter()) {
            if left != right {
                out.push((left.clone(), right.clone()));
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    if before != after {
        let prefix = before
            .chars()
            .zip(after.chars())
            .take_while(|(l, r)| l == r)
            .count();
        let before_rest: String = before.chars().skip(prefix).collect();
        let after_rest: String = after.chars().skip(prefix).collect();
        let suffix = before_rest
            .chars()
            .rev()
            .zip(after_rest.chars().rev())
            .take_while(|(l, r)| l == r)
            .count();
        let old_mid: String = before_rest
            .chars()
            .take(before_rest.chars().count().saturating_sub(suffix))
            .collect();
        let new_mid: String = after_rest
            .chars()
            .take(after_rest.chars().count().saturating_sub(suffix))
            .collect();
        out.push((old_mid, new_mid));
    }
    out
}

fn section_refs(pkg: &Package) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let doc = match pkg.xml.get("word/document.xml") {
        Some(node) => node,
        None => return out,
    };
    for node in doc.descendants() {
        let local = node.local();
        if local != "headerReference" && local != "footerReference" {
            continue;
        }
        let kind = if local == "headerReference" {
            "header"
        } else {
            "footer"
        };
        let role = node.attr("type").unwrap_or("default");
        let rel_id = node.attr_any_ns("id").unwrap_or("");
        let target = pkg
            .relationship("word/document.xml", rel_id)
            .and_then(|rel| rel.resolved.clone())
            .unwrap_or_else(|| "<unresolved>".to_string());
        out.push(format!(
            "word/document.xml {} section type={} relationship={} target={}",
            kind, role, rel_id, target
        ));
    }
    out.sort();
    out.dedup();
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FormulaInfo {
    sheet_path: String,
    sheet_name: String,
    address: String,
    formula: String,
    formula_meta: String,
    cached: String,
    has_cached: bool,
    cell_type: String,
}

fn xlsx_formula_map(pkg: &Package) -> Result<BTreeMap<String, FormulaInfo>, String> {
    let mut sheet_names: BTreeMap<String, String> = BTreeMap::new();
    if let Some(workbook) = pkg.xml.get("xl/workbook.xml") {
        for sheet in workbook.descendants() {
            if sheet.local() != "sheet" {
                continue;
            }
            let name = sheet.attr("name").unwrap_or("").to_string();
            let rel_id = sheet.attr_any_ns("id").unwrap_or("");
            if let Some(rel) = pkg.relationship("xl/workbook.xml", rel_id) {
                if let Some(target) = &rel.resolved {
                    sheet_names.insert(target.clone(), name);
                }
            }
        }
    }
    let mut worksheet_paths: BTreeSet<String> = sheet_names.keys().cloned().collect();
    for name in pkg.entries.keys() {
        if name.starts_with("xl/worksheets/") && name.ends_with(".xml") {
            worksheet_paths.insert(name.clone());
        }
    }
    let mut out: BTreeMap<String, FormulaInfo> = BTreeMap::new();
    for path in worksheet_paths {
        let sheet_name = sheet_names
            .get(&path)
            .cloned()
            .unwrap_or_else(|| path.clone());
        let root = match pkg.xml.get(&path) {
            Some(node) => node,
            None => continue,
        };
        // Shared-formula base expressions by si, resolved before collecting.
        let mut shared: BTreeMap<String, String> = BTreeMap::new();
        for node in root.descendants() {
            if node.local() != "c" {
                continue;
            }
            for child in &node.children {
                if child.local() != "f" {
                    continue;
                }
                let is_shared = child.attr("t").unwrap_or("") == "shared";
                if is_shared && !child.text.trim().is_empty() {
                    if let Some(si) = child.attr("si") {
                        shared.insert(si.to_string(), child.text.trim().to_string());
                    }
                }
            }
        }
        for node in root.descendants() {
            if node.local() != "c" {
                continue;
            }
            let address = node.attr("r").unwrap_or("").to_string();
            if address.is_empty() {
                continue;
            }
            let cell_type = node.attr("t").unwrap_or("").to_string();
            let mut formula = String::new();
            let mut has_formula = false;
            let mut formula_meta = String::new();
            let mut cached = String::new();
            let mut has_cached = false;
            for child in &node.children {
                match child.local() {
                    "f" => {
                        has_formula = true;
                        let raw = child.text.trim().to_string();
                        let t = child.attr("t").unwrap_or("");
                        let si = child.attr("si").unwrap_or("");
                        let reference = child.attr("ref").unwrap_or("");
                        if t == "shared" && raw.is_empty() {
                            let base = shared.get(si).cloned().unwrap_or_default();
                            formula = format!("shared[si={}]:{}", si, base);
                        } else if t == "shared" {
                            formula = format!("shared[si={}]:{}", si, raw);
                        } else {
                            formula = raw;
                        }
                        formula_meta = format!("t={};si={};ref={}", t, si, reference);
                    }
                    "v" => {
                        cached = child.text.clone();
                        has_cached = true;
                    }
                    _ => {}
                }
            }
            if !has_formula {
                continue;
            }
            let key = format!("{}!{}", sheet_name, address);
            out.insert(
                key,
                FormulaInfo {
                    sheet_path: path.clone(),
                    sheet_name: sheet_name.clone(),
                    address,
                    formula,
                    formula_meta,
                    cached,
                    has_cached,
                    cell_type,
                },
            );
        }
    }
    Ok(out)
}

fn formula_display(info: &FormulaInfo) -> String {
    if info.formula.is_empty() {
        "<empty>".to_string()
    } else {
        info.formula.clone()
    }
}

fn cached_display(info: &FormulaInfo) -> String {
    if info.has_cached {
        if info.cached.is_empty() {
            "<empty>".to_string()
        } else {
            info.cached.clone()
        }
    } else {
        "<none>".to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PictureInfo {
    slide: String,
    shape_id: String,
    shape_name: String,
    rel_id: String,
    target: String,
    target_hash: String,
}

fn pptx_picture_map(pkg: &Package) -> Result<BTreeMap<String, PictureInfo>, String> {
    let mut out = BTreeMap::new();
    for name in pkg.entries.keys() {
        if !(name.starts_with("ppt/slides/slide") && name.ends_with(".xml")) {
            continue;
        }
        let root = match pkg.xml.get(name) {
            Some(node) => node,
            None => continue,
        };
        let pics: Vec<&XNode> = root
            .descendants()
            .into_iter()
            .filter(|node| node.local() == "pic")
            .collect();
        for (index, pic) in pics.iter().enumerate() {
            let c_nv_pr = match pic.find_descendant("cNvPr") {
                Some(node) => node,
                None => continue,
            };
            let shape_id = c_nv_pr.attr("id").unwrap_or("").to_string();
            let shape_name = c_nv_pr.attr("name").unwrap_or("").to_string();
            let blip = match pic.find_descendant("blip") {
                Some(node) => node,
                None => continue,
            };
            let rel_id = blip
                .attr_any_ns("embed")
                .or_else(|| blip.attr_any_ns("link"))
                .unwrap_or("");
            if rel_id.is_empty() {
                continue;
            }
            let rel = pkg.relationship(name, rel_id).ok_or_else(|| {
                format!("dangling-picture-relationship:{}:{}", name, rel_id)
            })?;
            let (target, target_hash) = if rel.external {
                (
                    format!("external:{}", rel.raw_target),
                    format!("external-sha256:{}", sha256_hex(rel.raw_target.as_bytes())),
                )
            } else {
                let target = rel.resolved.clone().unwrap_or_default();
                let hash = pkg
                    .hashes
                    .get(&target)
                    .cloned()
                    .unwrap_or_else(|| "<missing>".to_string());
                (target, hash)
            };
            let key = format!(
                "{}#slide-shape:{}:{}:{}",
                name, shape_id, shape_name, index
            );
            out.insert(
                key,
                PictureInfo {
                    slide: name.clone(),
                    shape_id,
                    shape_name,
                    rel_id: rel_id.to_string(),
                    target,
                    target_hash,
                },
            );
        }
    }
    Ok(out)
}

fn compare_text_maps(
    before: &Package,
    after: &Package,
    deltas: &mut Vec<Delta>,
) -> Result<(), String> {
    if before.kind != "docx" {
        return Ok(());
    }
    let before_secs = section_refs(before);
    let after_secs = section_refs(after);
    let mut parts: BTreeSet<String> = before
        .xml
        .keys()
        .filter(|name| story_part(name))
        .cloned()
        .collect();
    parts.extend(
        after
            .xml
            .keys()
            .filter(|name| story_part(name))
            .cloned(),
    );
    for part in parts {
        if part.ends_with(".rels") {
            continue;
        }
        let before_node = before.xml.get(&part);
        let after_node = after.xml.get(&part);
        match (before_node, after_node) {
            (Some(b), Some(a)) => {
                let before_text = story_text(b);
                let after_text = story_text(a);
                if before_text == after_text {
                    continue;
                }
                let tokens = changed_tokens(&before_text, &after_text);
                let token_desc = if tokens.is_empty() {
                    "text changed".to_string()
                } else {
                    tokens
                        .iter()
                        .map(|(old, new)| format!("token {:?} -> {:?}", old, new))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                let label = story_label(&part);
                let category = if part.starts_with("word/header") {
                    "header"
                } else if part.starts_with("word/footer") {
                    "footer"
                } else {
                    "story"
                };
                let section_note = if before_secs.is_empty() && after_secs.is_empty() {
                    String::new()
                } else {
                    format!(
                        "; section relationships: before=[{}] after=[{}]",
                        before_secs.join("; "),
                        after_secs.join("; ")
                    )
                };
                let message = format!(
                    "{} {} changed {}; {} -> {}{}",
                    label,
                    part,
                    token_desc,
                    before_text.chars().take(160).collect::<String>(),
                    after_text.chars().take(160).collect::<String>(),
                    section_note
                );
                let mut delta = Delta::new(category, &part, message);
                delta.before = before_text;
                delta.after = after_text;
                deltas.push(delta);
            }
            _ => {}
        }
    }
    Ok(())
}

fn compare_formulas(
    before: &Package,
    after: &Package,
    deltas: &mut Vec<Delta>,
) -> Result<(), String> {
    if before.kind != "xlsx" {
        return Ok(());
    }
    let before_map = xlsx_formula_map(before)?;
    let after_map = xlsx_formula_map(after)?;
    let mut keys: BTreeSet<String> = before_map.keys().cloned().collect();
    keys.extend(after_map.keys().cloned());
    for key in keys {
        match (before_map.get(&key), after_map.get(&key)) {
            (Some(b), Some(a)) => {
                if b.formula != a.formula || b.formula_meta != a.formula_meta {
                    let stale = if b.cached == a.cached && b.has_cached {
                        format!("; cached value unchanged ({}) - stale cache", cached_display(a))
                    } else {
                        String::new()
                    };
                    let message = format!(
                        "cell {} address {} formula {} -> {}{}; cached value {} -> {}",
                        key,
                        a.address,
                        formula_display(b),
                        formula_display(a),
                        stale,
                        cached_display(b),
                        cached_display(a)
                    );
                    let mut delta = Delta::new("formula", &key, message);
                    delta.before = formula_display(b);
                    delta.after = formula_display(a);
                    deltas.push(delta);
                } else if b.cached != a.cached || b.cell_type != a.cell_type || b.has_cached != a.has_cached {
                    let message = format!(
                        "cell {} cached/value changed {} -> {} (type {} -> {})",
                        key,
                        cached_display(b),
                        cached_display(a),
                        b.cell_type,
                        a.cell_type
                    );
                    let mut delta = Delta::new("value", &key, message);
                    delta.before = cached_display(b);
                    delta.after = cached_display(a);
                    deltas.push(delta);
                }
            }
            (Some(b), None) => {
                let message = format!(
                    "formula cell {} removed (was {})",
                    key,
                    formula_display(b)
                );
                deltas.push(Delta::new("formula_removed", &key, message));
            }
            (None, Some(a)) => {
                let message = format!(
                    "formula cell {} added (now {})",
                    key,
                    formula_display(a)
                );
                deltas.push(Delta::new("formula_added", &key, message));
            }
            (None, None) => {}
        }
    }
    Ok(())
}

fn compare_pictures(
    before: &Package,
    after: &Package,
    deltas: &mut Vec<Delta>,
) -> Result<(), String> {
    if before.kind != "pptx" {
        return Ok(());
    }
    let before_map = pptx_picture_map(before)?;
    let after_map = pptx_picture_map(after)?;
    let mut keys: BTreeSet<String> = before_map.keys().cloned().collect();
    keys.extend(after_map.keys().cloned());
    for key in keys {
        match (before_map.get(&key), after_map.get(&key)) {
            (Some(b), Some(a)) => {
                if b.target != a.target || b.target_hash != a.target_hash {
                    let message = format!(
                        "picture binding changed on slide {} shape id={} name={:?} relationship {} resolved target {} (sha256 {}) -> relationship {} resolved target {} (sha256 {})",
                        a.slide,
                        a.shape_id,
                        a.shape_name,
                        b.rel_id,
                        b.target,
                        b.target_hash,
                        a.rel_id,
                        a.target,
                        a.target_hash
                    );
                    let mut delta = Delta::new("picture", &a.slide, message);
                    delta.before = format!("{}:{}", b.target, b.target_hash);
                    delta.after = format!("{}:{}", a.target, a.target_hash);
                    deltas.push(delta);
                }
            }
            (Some(b), None) => {
                let message = format!(
                    "picture removed on slide {} shape id={} name={:?} relationship {} target {} (sha256 {})",
                    b.slide, b.shape_id, b.shape_name, b.rel_id, b.target, b.target_hash
                );
                deltas.push(Delta::new("picture_removed", &b.slide, message));
            }
            (None, Some(a)) => {
                let message = format!(
                    "picture added on slide {} shape id={} name={:?} relationship {} target {} (sha256 {})",
                    a.slide, a.shape_id, a.shape_name, a.rel_id, a.target, a.target_hash
                );
                deltas.push(Delta::new("picture_added", &a.slide, message));
            }
            (None, None) => {}
        }
    }
    Ok(())
}

pub fn compare_packages(
    before: &Package,
    after: &Package,
) -> Result<SemanticComparison, String> {
    if before.kind != after.kind {
        return Err(format!(
            "kind-mismatch:{}:{}",
            before.kind, after.kind
        ));
    }
    let mut deltas: Vec<Delta> = Vec::new();

    let mut names: BTreeSet<String> = before.entries.keys().cloned().collect();
    names.extend(after.entries.keys().cloned());
    for name in &names {
        match (before.entries.contains_key(name), after.entries.contains_key(name)) {
            (true, false) => deltas.push(Delta::new(
                "part_missing",
                name,
                format!("part {} is missing from the round-trip package", name),
            )),
            (false, true) => deltas.push(Delta::new(
                "part_extra",
                name,
                format!("unexpected extra part {} in the round-trip package", name),
            )),
            _ => {}
        }
    }

    // Opaque binary/unknown parts are compared by uncompressed digest.
    for name in &names {
        if before.is_xml_part(name) || name.ends_with(".rels") {
            continue;
        }
        match (before.hashes.get(name), after.hashes.get(name)) {
            (Some(b), Some(a)) if b != a => {
                let message = format!(
                    "opaque part {} digest changed: sha256 {} ({} bytes) -> {} ({} bytes)",
                    name,
                    b,
                    before.entries.get(name).map(|v| v.len()).unwrap_or(0),
                    a,
                    after.entries.get(name).map(|v| v.len()).unwrap_or(0)
                );
                let mut delta = Delta::new("opaque_part", name, message);
                delta.before = b.clone();
                delta.after = a.clone();
                deltas.push(delta);
            }
            _ => {}
        }
    }

    // XML parts are compared by expanded names, sorted attributes, normalized
    // namespace prefixes and resolved relationship targets.
    let before_xml = canonical_parts(before)?;
    let after_xml = canonical_parts(after)?;
    let mut xml_names: BTreeSet<String> = before_xml.keys().cloned().collect();
    xml_names.extend(after_xml.keys().cloned());
    for name in xml_names {
        match (before_xml.get(&name), after_xml.get(&name)) {
            (Some(b), Some(a)) if b != a => {
                let message = format!(
                    "semantic XML changed in {} (canonical expanded-name tree differs)",
                    name
                );
                deltas.push(Delta::new("xml_part", &name, message));
            }
            _ => {}
        }
    }

    // Relationship graph is compared by owning part and type/target identity,
    // ignoring relationship Ids and entry order.
    let before_rel = rel_graph(before);
    let after_rel = rel_graph(after);
    let mut owners: BTreeSet<String> = before_rel.keys().cloned().collect();
    owners.extend(after_rel.keys().cloned());
    for owner in owners {
        let b = before_rel.get(&owner).cloned().unwrap_or_default();
        let a = after_rel.get(&owner).cloned().unwrap_or_default();
        if b != a {
            let owner_label = if owner.is_empty() { "<package>" } else { &owner };
            let message = format!(
                "relationship graph changed for {}: before=[{}] after=[{}]",
                owner_label,
                b.join(", "),
                a.join(", ")
            );
            let mut delta = Delta::new("relationship", owner_label, message);
            delta.before = b.join(", ");
            delta.after = a.join(", ");
            deltas.push(delta);
        }
    }

    compare_text_maps(before, after, &mut deltas)?;
    compare_formulas(before, after, &mut deltas)?;
    compare_pictures(before, after, &mut deltas)?;

    Ok(SemanticComparison {
        deltas,
        part_count: names.len(),
        relationship_count: before.relationship_count().max(after.relationship_count()),
    })
}

pub struct ComparedPackagePair {
    pub before: Package,
    pub after: Package,
    pub comparison: SemanticComparison,
}

pub fn compare_paths_loaded(
    before_path: &Path,
    after_path: &Path,
) -> Result<ComparedPackagePair, String> {
    let kind_before = kind_from_path(before_path);
    let kind_after = kind_from_path(after_path);
    if kind_before.is_empty() {
        return Err(format!("unknown-kind:{}", before_path.display()));
    }
    if kind_after.is_empty() {
        return Err(format!("unknown-kind:{}", after_path.display()));
    }
    if kind_before != kind_after {
        return Err(format!("kind-mismatch:{}:{}", kind_before, kind_after));
    }
    let before = load_package_path(before_path, kind_before)
        .map_err(|e| format!("original:{}", e))?;
    let after = load_package_path(after_path, kind_after)
        .map_err(|e| format!("roundtrip:{}", e))?;
    let comparison = compare_packages(&before, &after)?;
    Ok(ComparedPackagePair {
        before,
        after,
        comparison,
    })
}

pub fn compare_files(before: &Path, after: &Path) -> Result<SemanticComparison, String> {
    Ok(compare_paths_loaded(before, after)?.comparison)
}

/// Apply manifest-declared deterministic edits to a clone of the original XML
/// tree before semantic comparison. This permits only the recorded change and
/// rejects neighboring cells, shapes or stories.
pub fn apply_allowed_deltas(
    before: &Package,
    allowance: &Value,
) -> Result<Package, String> {
    let edits = match allowance.get("allowed_deltas").and_then(|v| v.as_array()) {
        Some(v) => v,
        None => return Ok(before.clone()),
    };
    let mut patched = before.clone();
    for edit in edits {
        let kind = edit.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        match kind {
            "text_token_replacement" => {
                let part = edit
                    .get("part")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "allowance-missing-part".to_string())?;
                let from = edit
                    .get("from")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "allowance-missing-from".to_string())?;
                let to = edit
                    .get("to")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "allowance-missing-to".to_string())?;
                let expected_count = edit
                    .get("count")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1) as usize;
                let tree = patched
                    .xml
                    .get_mut(part)
                    .ok_or_else(|| format!("allowance-missing-part:{}", part))?;
                let replaced = replace_text_in_tree(tree, from, to);
                if replaced != expected_count {
                    return Err(format!(
                        "allowance-text-count:{}:expected={}:actual={}",
                        part, expected_count, replaced
                    ));
                }
            }
            "xlsx_value_change" => {
                let sheet = edit
                    .get("sheet")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let cell = edit
                    .get("cell")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "allowance-missing-cell".to_string())?;
                let delta = edit.get("delta").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let sheet_path = if sheet.is_empty() {
                    None
                } else {
                    Some(
                        resolve_sheet_path(&patched, sheet)
                            .ok_or_else(|| format!("allowance-sheet-missing:{}", sheet))?,
                    )
                };
                let mut patched_any = false;
                for (path, tree) in patched.xml.iter_mut() {
                    if !(path.starts_with("xl/worksheets/") && path.ends_with(".xml")) {
                        continue;
                    }
                    if let Some(wanted) = &sheet_path {
                        if wanted != path {
                            continue;
                        }
                    }
                    if patch_cell_number(tree, cell, delta)? {
                        patched_any = true;
                        break;
                    }
                }
                if !patched_any {
                    return Err(format!("allowance-cell-missing:{}!{}", sheet, cell));
                }
            }
            "xlsx_formula_cache_update" => {
                let sheet = edit
                    .get("sheet")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let cell = edit
                    .get("cell")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "allowance-missing-cell".to_string())?;
                let expected = edit
                    .get("to")
                    .or_else(|| edit.get("expected"))
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "allowance-missing-to".to_string())?;
                let sheet_path = if sheet.is_empty() {
                    None
                } else {
                    Some(
                        resolve_sheet_path(&patched, sheet)
                            .ok_or_else(|| format!("allowance-sheet-missing:{}", sheet))?,
                    )
                };
                let mut patched_any = false;
                for (path, tree) in patched.xml.iter_mut() {
                    if !(path.starts_with("xl/worksheets/") && path.ends_with(".xml")) {
                        continue;
                    }
                    if let Some(wanted) = &sheet_path {
                        if wanted != path {
                            continue;
                        }
                    }
                    if patch_formula_cache(tree, cell, expected)? {
                        patched_any = true;
                        break;
                    }
                }
                if !patched_any {
                    return Err(format!("allowance-cell-missing:{}!{}", sheet, cell));
                }
            }
            other => {
                return Err(format!("unsupported-allowance:{}", other));
            }
        }
    }
    Ok(patched)
}

fn replace_text_in_tree(node: &mut XNode, from: &str, to: &str) -> usize {
    let mut count = 0usize;
    if matches!(node.local(), "t" | "delText" | "instrText") && node.text.contains(from) {
        count += node.text.matches(from).count();
        node.text = node.text.replace(from, to);
    }
    for child in node.children.iter_mut() {
        count += replace_text_in_tree(child, from, to);
    }
    count
}

fn resolve_sheet_path(pkg: &Package, sheet: &str) -> Option<String> {
    if let Some(workbook) = pkg.xml.get("xl/workbook.xml") {
        for node in workbook.descendants() {
            if node.local() != "sheet" {
                continue;
            }
            if node.attr("name").unwrap_or("") == sheet {
                let rel_id = node.attr_any_ns("id").unwrap_or("");
                if let Some(rel) = pkg.relationship("xl/workbook.xml", rel_id) {
                    if let Some(target) = &rel.resolved {
                        return Some(target.clone());
                    }
                }
            }
        }
    }
    None
}

fn patch_cell_number(tree: &mut XNode, address: &str, delta: f64) -> Result<bool, String> {
    let cell = find_cell_mut(tree, address);
    let cell = match cell {
        Some(c) => c,
        None => return Ok(false),
    };
    let value_node = match cell.find_descendant_mut("v") {
        Some(v) => v,
        None => return Err(format!("allowance-cell-has-no-value:{}", address)),
    };
    let old: f64 = value_node
        .text
        .trim()
        .parse()
        .map_err(|_| format!("allowance-cell-not-numeric:{}", address))?;
    let new = old + delta;
    value_node.text = format_number(new);
    Ok(true)
}

fn patch_formula_cache(tree: &mut XNode, address: &str, expected: &str) -> Result<bool, String> {
    let cell = find_cell_mut(tree, address);
    let cell = match cell {
        Some(c) => c,
        None => return Ok(false),
    };
    if !cell
        .children
        .iter()
        .any(|child| child.local() == "f")
    {
        return Err(format!("allowance-cell-has-no-formula:{}", address));
    }
    let value_node = match cell.find_descendant_mut("v") {
        Some(v) => v,
        None => return Err(format!("allowance-cell-has-no-value:{}", address)),
    };
    value_node.text = expected.to_string();
    Ok(true)
}

fn format_number(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1.0e15 {
        format!("{}", v as i64)
    } else {
        let mut s = format!("{}", v);
        if s.contains('e') || s.contains('E') {
            s = format!("{:.6}", v);
        }
        s
    }
}

fn find_cell_mut<'a>(node: &'a mut XNode, address: &str) -> Option<&'a mut XNode> {
    if node.local() == "c" && node.attr("r") == Some(address) {
        return Some(node);
    }
    for child in node.children.iter_mut() {
        if let Some(found) = find_cell_mut(child, address) {
            return Some(found);
        }
    }
    None
}

pub fn compare_files_with_allowance(
    before_path: &Path,
    after_path: &Path,
    allowance: Option<&Value>,
) -> Result<SemanticComparison, String> {
    let pair = compare_paths_loaded(before_path, after_path)?;
    match allowance {
        Some(value) => {
            let patched = apply_allowed_deltas(&pair.before, value)?;
            compare_packages(&patched, &pair.after)
        }
        None => Ok(pair.comparison),
    }
}

pub fn structural_counts(pkg: &Package, kind: &str) -> BTreeMap<String, i64> {
    let mut out: BTreeMap<String, i64> = BTreeMap::new();
    match kind {
        "docx" => {
            let doc = pkg.xml.get("word/document.xml");
            let mut paragraphs = 0i64;
            let mut tables = 0i64;
            let mut cells = 0i64;
            let mut sections = 0i64;
            if let Some(root) = doc {
                for node in root.descendants() {
                    match node.local() {
                        "p" => paragraphs += 1,
                        "tbl" => tables += 1,
                        "tc" => cells += 1,
                        "sectPr" => sections += 1,
                        _ => {}
                    }
                }
            }
            out.insert("paragraphs".to_string(), paragraphs);
            out.insert("tables".to_string(), tables);
            out.insert("cells".to_string(), cells);
            out.insert("sections".to_string(), sections);
        }
        "xlsx" => {
            let sheets = pkg
                .xml
                .get("xl/workbook.xml")
                .map(|root| {
                    root.descendants()
                        .into_iter()
                        .filter(|n| n.local() == "sheet")
                        .count() as i64
                })
                .unwrap_or(0);
            let mut cells = 0i64;
            let mut formulas = 0i64;
            let mut merges = 0i64;
            for (name, root) in &pkg.xml {
                if !(name.starts_with("xl/worksheets/") && name.ends_with(".xml")) {
                    continue;
                }
                for node in root.descendants() {
                    match node.local() {
                        "c" => cells += 1,
                        "f" => formulas += 1,
                        "mergeCell" => merges += 1,
                        _ => {}
                    }
                }
            }
            let charts = pkg
                .entries
                .keys()
                .filter(|name| name.starts_with("xl/charts/chart") && name.ends_with(".xml"))
                .count() as i64;
            out.insert("sheets".to_string(), sheets);
            out.insert("cells".to_string(), cells);
            out.insert("formulas".to_string(), formulas);
            out.insert("merges".to_string(), merges);
            out.insert("charts".to_string(), charts);
        }
        "pptx" => {
            let slides: Vec<&String> = pkg
                .entries
                .keys()
                .filter(|name| name.starts_with("ppt/slides/slide") && name.ends_with(".xml"))
                .collect();
            let mut shapes = 0i64;
            let mut pictures = 0i64;
            for name in &slides {
                if let Some(root) = pkg.xml.get(*name) {
                    for node in root.descendants() {
                        match node.local() {
                            "sp" => shapes += 1,
                            "pic" => pictures += 1,
                            _ => {}
                        }
                    }
                }
            }
            let masters = pkg
                .entries
                .keys()
                .filter(|name| name.starts_with("ppt/slideMasters/") && name.ends_with(".xml"))
                .count() as i64;
            let layouts = pkg
                .entries
                .keys()
                .filter(|name| name.starts_with("ppt/slideLayouts/") && name.ends_with(".xml"))
                .count() as i64;
            out.insert("slides".to_string(), slides.len() as i64);
            out.insert("shapes".to_string(), shapes);
            out.insert("pictures".to_string(), pictures);
            out.insert("masters".to_string(), masters);
            out.insert("layouts".to_string(), layouts);
        }
        _ => {}
    }
    out
}

pub fn validate_expected_structure(
    pkg: &Package,
    kind: &str,
    expected: &Value,
) -> Vec<String> {
    let mut errors: Vec<String> = Vec::new();
    if let Some(parts) = expected.get("required_parts").and_then(|v| v.as_array()) {
        for part in parts {
            if let Some(name) = part.as_str() {
                if !pkg.entries.contains_key(name) {
                    errors.push(format!("missing required part: {}", name));
                }
            }
        }
    }
    if let Some(rels) = expected
        .get("required_relationships")
        .and_then(|v| v.as_array())
    {
        for spec in rels {
            let owner = spec.get("owner").and_then(|v| v.as_str()).unwrap_or("");
            let suffix = spec
                .get("type_suffix")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let target = spec.get("target").and_then(|v| v.as_str()).unwrap_or("");
            let found = pkg
                .rels
                .get(owner)
                .map(|map| {
                    map.values().any(|rel| {
                        rel.rel_type.ends_with(suffix)
                            && rel.resolved.as_deref() == Some(target)
                    })
                })
                .unwrap_or(false);
            if !found {
                errors.push(format!(
                    "missing required relationship: owner={} type_suffix={} target={}",
                    owner, suffix, target
                ));
            }
        }
    }
    if let Some(counts) = expected.get("counts") {
        let actual = structural_counts(pkg, kind);
        if let Some(map) = counts.as_object() {
            for (key, value) in map {
                let want = value.as_i64().unwrap_or(-1);
                let got = actual.get(key).copied().unwrap_or(-1);
                if want != got {
                    errors.push(format!(
                        "structural count mismatch for {}: expected {}, actual {}",
                        key, want, got
                    ));
                }
            }
        }
    }
    errors
}

