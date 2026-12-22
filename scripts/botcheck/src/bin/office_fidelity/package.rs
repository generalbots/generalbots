//! Semantic OOXML package comparison for the Office fidelity certifier.
//!
//! The legacy feature comparator counts tags and compares flattened text. This
//! module follows package relationships by owning part and type, compares
//! resolved relationship identities, document stories (including headers and
//! footers), worksheet cell formulas and caches, slide picture bindings, and
//! opaque part digests. Any unexpected semantic delta is a failure regardless
//! of the similarity threshold.

use super::super::support::{sha256_hex, zip_entries, zip_read_entry};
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
    pub(super) fn new(category: &str, path: &str, message: String) -> Self {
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
pub struct RelationshipEdge {
    pub owner: String,
    pub id: String,
    pub rel_type: String,
    pub external: bool,
    pub before_target: Option<String>,
    pub after_target: Option<String>,
    pub changed: bool,
}

impl RelationshipEdge {
    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("owner".to_string(), Value::String(self.owner.clone()));
        map.insert(
            "relationship_id".to_string(),
            Value::String(self.id.clone()),
        );
        map.insert("type".to_string(), Value::String(self.rel_type.clone()));
        map.insert("external".to_string(), Value::Bool(self.external));
        map.insert(
            "before_target".to_string(),
            self.before_target
                .clone()
                .map(Value::String)
                .unwrap_or(Value::Null),
        );
        map.insert(
            "after_target".to_string(),
            self.after_target
                .clone()
                .map(Value::String)
                .unwrap_or(Value::Null),
        );
        map.insert("changed".to_string(), Value::Bool(self.changed));
        Value::Object(map)
    }
}

#[derive(Debug, Clone)]
pub struct ObjectDigest {
    pub path: String,
    pub before_sha256: Option<String>,
    pub after_sha256: Option<String>,
    pub before_bytes: Option<usize>,
    pub after_bytes: Option<usize>,
    pub identical: bool,
}

impl ObjectDigest {
    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("path".to_string(), Value::String(self.path.clone()));
        map.insert(
            "before_sha256".to_string(),
            self.before_sha256
                .clone()
                .map(Value::String)
                .unwrap_or(Value::Null),
        );
        map.insert(
            "after_sha256".to_string(),
            self.after_sha256
                .clone()
                .map(Value::String)
                .unwrap_or(Value::Null),
        );
        map.insert(
            "before_bytes".to_string(),
            self.before_bytes
                .map(|n| Value::Number(serde_json::Number::from(n as u64)))
                .unwrap_or(Value::Null),
        );
        map.insert(
            "after_bytes".to_string(),
            self.after_bytes
                .map(|n| Value::Number(serde_json::Number::from(n as u64)))
                .unwrap_or(Value::Null),
        );
        map.insert("identical".to_string(), Value::Bool(self.identical));
        Value::Object(map)
    }
}

#[derive(Debug, Clone)]
pub struct SemanticComparison {
    pub deltas: Vec<Delta>,
    pub part_count: usize,
    pub relationship_count: usize,
    pub object_digests: Vec<ObjectDigest>,
    pub relationship_edges: Vec<RelationshipEdge>,
    pub relationship_diff: Vec<RelationshipEdge>,
}

impl SemanticComparison {
    pub fn passed(&self) -> bool {
        self.deltas.is_empty()
    }

    pub fn deltas_json(&self) -> Value {
        Value::Array(self.deltas.iter().map(|d| d.to_value()).collect())
    }

    pub fn object_digests_json(&self) -> Value {
        Value::Array(self.object_digests.iter().map(|d| d.to_value()).collect())
    }

    pub fn relationship_edges_json(&self) -> Value {
        Value::Array(
            self.relationship_edges
                .iter()
                .map(|edge| edge.to_value())
                .collect(),
        )
    }

    pub fn relationship_diff_json(&self) -> Value {
        Value::Array(
            self.relationship_diff
                .iter()
                .map(|edge| edge.to_value())
                .collect(),
        )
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
        let bytes =
            zip_read_entry(data, &entry).map_err(|_| format!("bad-zip-entry:{}", entry.name))?;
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
                    return Err(format!("dangling-relationship:{}:{}:{}", owner, id, target));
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
                format!("dangling-relationship-reference:{}:{}", owner, raw_value)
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
        let node = pkg
            .xml
            .get(name)
            .ok_or_else(|| "internal-xml".to_string())?;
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

fn relationship_edges(pkg: &Package) -> BTreeMap<(String, String), (String, bool, String)> {
    let mut out = BTreeMap::new();
    for (owner, map) in &pkg.rels {
        for rel in map.values() {
            let target = if rel.external {
                format!("external:{}", rel.raw_target)
            } else {
                rel.resolved.clone().unwrap_or_default()
            };
            out.insert(
                (owner.clone(), rel.id.clone()),
                (rel.rel_type.clone(), rel.external, target),
            );
        }
    }
    out
}

fn ownership_edges(
    before: &Package,
    after: &Package,
) -> (Vec<RelationshipEdge>, Vec<RelationshipEdge>) {
    let before_map = relationship_edges(before);
    let after_map = relationship_edges(after);
    let mut keys: BTreeSet<(String, String)> = before_map.keys().cloned().collect();
    keys.extend(after_map.keys().cloned());
    let mut edges = Vec::new();
    let mut changed = Vec::new();
    for key in keys {
        let b = before_map.get(&key);
        let a = after_map.get(&key);
        let (rel_type, external) = match (b, a) {
            (Some((rel_type, external, _)), _) => (rel_type.clone(), *external),
            (None, Some((rel_type, external, _))) => (rel_type.clone(), *external),
            (None, None) => continue,
        };
        let edge = RelationshipEdge {
            owner: if key.0.is_empty() {
                "<package>".to_string()
            } else {
                key.0.clone()
            },
            id: key.1.clone(),
            rel_type,
            external,
            before_target: b.map(|(_, _, target)| target.clone()),
            after_target: a.map(|(_, _, target)| target.clone()),
            changed: b != a,
        };
        if edge.changed {
            changed.push(edge.clone());
        }
        edges.push(edge);
    }
    (edges, changed)
}

fn object_digests(before: &Package, after: &Package) -> Vec<ObjectDigest> {
    let mut names: BTreeSet<String> = before.hashes.keys().cloned().collect();
    names.extend(after.hashes.keys().cloned());
    names
        .into_iter()
        .map(|path| {
            let before_sha256 = before.hashes.get(&path).cloned();
            let after_sha256 = after.hashes.get(&path).cloned();
            let before_bytes = before.entries.get(&path).map(Vec::len);
            let after_bytes = after.entries.get(&path).map(Vec::len);
            let identical = before_sha256.is_some() && before_sha256 == after_sha256;
            ObjectDigest {
                path,
                before_sha256,
                after_sha256,
                before_bytes,
                after_bytes,
                identical,
            }
        })
        .collect()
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

/// Shared-formula followers whose `si` has no master expression in the same
/// worksheet are an invalid/follower-only structure (#4253). They must not
/// compare as semantically clean against a valid master+follower sheet even
/// when the cached values are unchanged.
fn shared_follower_only_issues(pkg: &Package) -> Vec<(String, String)> {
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
    let mut issues: Vec<(String, String)> = Vec::new();
    for path in worksheet_paths {
        let Some(root) = pkg.xml.get(&path) else {
            continue;
        };
        let sheet_name = sheet_names
            .get(&path)
            .cloned()
            .unwrap_or_else(|| path.clone());
        let mut masters: BTreeSet<String> = BTreeSet::new();
        let mut followers: Vec<(String, String)> = Vec::new();
        for node in root.descendants() {
            if node.local() != "c" {
                continue;
            }
            let address = node.attr("r").unwrap_or("").to_string();
            if address.is_empty() {
                continue;
            }
            for child in &node.children {
                if child.local() != "f" || child.attr("t").unwrap_or("") != "shared" {
                    continue;
                }
                let si = child.attr("si").unwrap_or("").to_string();
                if si.is_empty() {
                    continue;
                }
                if child.text.trim().is_empty() {
                    followers.push((address.clone(), si));
                } else {
                    masters.insert(si);
                }
            }
        }
        for (address, si) in followers {
            if !masters.contains(&si) {
                let key = format!("{}!{}", sheet_name, address);
                let message = format!(
                    "cell {} shared formula follower-only si={} has missing master expression in {}",
                    key, si, path
                );
                issues.push((key, message));
            }
        }
    }
    issues.sort();
    issues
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
            let rel = pkg
                .relationship(name, rel_id)
                .ok_or_else(|| format!("dangling-picture-relationship:{}:{}", name, rel_id))?;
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
            let key = format!("{}#slide-shape:{}:{}:{}", name, shape_id, shape_name, index);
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
    parts.extend(after.xml.keys().filter(|name| story_part(name)).cloned());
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
                        format!(
                            "; cached value unchanged ({}) - stale cache",
                            cached_display(a)
                        )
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
                } else if b.cached != a.cached
                    || b.cell_type != a.cell_type
                    || b.has_cached != a.has_cached
                {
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
                let message = format!("formula cell {} removed (was {})", key, formula_display(b));
                deltas.push(Delta::new("formula_removed", &key, message));
            }
            (None, Some(a)) => {
                let message = format!("formula cell {} added (now {})", key, formula_display(a));
                deltas.push(Delta::new("formula_added", &key, message));
            }
            (None, None) => {}
        }
    }
    let before_issues = shared_follower_only_issues(before);
    for (key, message) in shared_follower_only_issues(after) {
        if before_issues.iter().any(|(existing, _)| existing == &key) {
            continue;
        }
        deltas.push(Delta::new("formula", &key, message));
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

const OFFICE_REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn plain_attr<'a>(node: &'a XNode, local: &str) -> Option<&'a str> {
    node.attrs
        .iter()
        .find(|(name, _)| name.as_str() == local)
        .map(|(_, value)| value.as_str())
}

fn xml_part_text(pkg: &Package, part: &str) -> String {
    let Some(root) = pkg.xml.get(part) else {
        return String::new();
    };
    root.descendants()
        .into_iter()
        .filter(|node| node.local() == "t" && !node.text.is_empty())
        .map(|node| node.text.trim())
        .collect::<Vec<_>>()
        .join(" ")
}

fn pptx_comment_authors(pkg: &Package) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(root) = pkg.xml.get("ppt/commentAuthors.xml") else {
        return out;
    };
    for node in root.descendants() {
        if node.local() != "cmAuthor" {
            continue;
        }
        let id = plain_attr(node, "id").unwrap_or("");
        let name = plain_attr(node, "name").unwrap_or("");
        if !id.is_empty() {
            out.insert(id.to_string(), name.to_string());
        }
    }
    out
}

fn pptx_comment_owner(pkg: &Package, part: &str, authors: &BTreeMap<String, String>) -> String {
    let Some(root) = pkg.xml.get(part) else {
        return String::new();
    };
    let mut comments = Vec::new();
    for node in root.descendants() {
        if node.local() != "cm" {
            continue;
        }
        let author_id = plain_attr(node, "authorId").unwrap_or("");
        let author = authors
            .get(author_id)
            .cloned()
            .unwrap_or_else(|| format!("id={author_id}"));
        let mut text = String::new();
        for child in node.descendants() {
            if child.local() == "text" && !child.text.is_empty() {
                text.push_str(child.text.trim());
            }
        }
        comments.push(format!("author={author} text={text}"));
    }
    comments.join("; ")
}

/// Ownership bindings that must follow each slide across a round trip:
/// notes/comments (with authors), media, hyperlinks, persistent
/// presentation ids and custom-show references. Layout/master/theme bindings
/// are compared by the relationship graph instead.
fn pptx_ownership_bindings(pkg: &Package) -> BTreeMap<String, Vec<String>> {
    let authors = pptx_comment_authors(pkg);
    let mut out = BTreeMap::new();
    for name in pkg.xml.keys() {
        if !(name.starts_with("ppt/slides/slide") && name.ends_with(".xml")) {
            continue;
        }
        // Text and XML structure are already compared as semantic XML parts.
        // Repeating visible text here would report an ordinary title edit as
        // both an XML delta and an ownership delta.
        let mut bindings = Vec::new();
        if let Some(rels) = pkg.rels.get(name) {
            for rel in rels.values() {
                let kind = rel
                    .rel_type
                    .trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or("");
                let target = if rel.external {
                    format!("external={}", rel.raw_target)
                } else {
                    rel.resolved.clone().unwrap_or_default()
                };
                match kind {
                    "notesSlide" => bindings.push(format!(
                        "notes {target} text={}",
                        xml_part_text(pkg, &target)
                    )),
                    "comments" => bindings.push(format!(
                        "comments {target} {}",
                        pptx_comment_owner(pkg, &target, &authors)
                    )),
                    "slideLayout" | "slideMaster" | "theme" | "notesMaster" => {}
                    _ => bindings.push(format!("{kind} {target}")),
                }
            }
        }
        bindings.sort();
        out.insert(name.clone(), bindings);
    }
    if let Some(presentation) = pkg.xml.get("ppt/presentation.xml") {
        let mut bindings = Vec::new();
        for node in presentation.descendants() {
            if node.local() == "sldId" {
                let id = plain_attr(node, "id").unwrap_or("");
                let rid = node.attr_expanded(OFFICE_REL_NS, "id").unwrap_or("");
                let target = pkg
                    .relationship("ppt/presentation.xml", rid)
                    .and_then(|rel| rel.resolved.clone())
                    .unwrap_or_else(|| format!("unresolved:{rid}"));
                bindings.push(format!("slide-id {id} -> {target}"));
            }
            if node.local() == "custShow" {
                let id = plain_attr(node, "id").unwrap_or("");
                let name = plain_attr(node, "name").unwrap_or("");
                let mut targets = Vec::new();
                for child in node.descendants() {
                    if child.local() != "sld" {
                        continue;
                    }
                    let rid = child.attr_expanded(OFFICE_REL_NS, "id").unwrap_or("");
                    let target = pkg
                        .relationship("ppt/presentation.xml", rid)
                        .and_then(|rel| rel.resolved.clone())
                        .unwrap_or_else(|| format!("unresolved:{rid}"));
                    targets.push(target);
                }
                targets.sort();
                bindings.push(format!("cust-show {id} {name} -> [{}]", targets.join(", ")));
            }
        }
        bindings.sort();
        out.insert("ppt/presentation.xml".to_string(), bindings);
    }
    out
}

fn compare_pptx_ownership(before: &Package, after: &Package, deltas: &mut Vec<Delta>) {
    if before.kind != "pptx" {
        return;
    }
    let before_map = pptx_ownership_bindings(before);
    let after_map = pptx_ownership_bindings(after);
    let mut keys: BTreeSet<String> = before_map.keys().cloned().collect();
    keys.extend(after_map.keys().cloned());
    for key in keys {
        let b = before_map.get(&key).cloned().unwrap_or_default();
        let a = after_map.get(&key).cloned().unwrap_or_default();
        if b != a {
            let message = format!(
                "slide ownership changed for {key}: before=[{}] after=[{}]; visible text before=[{}] after=[{}]",
                b.join("; "),
                a.join("; "),
                xml_part_text(before, &key),
                xml_part_text(after, &key)
            );
            let mut delta = Delta::new("ownership", &key, message);
            delta.before = b.join("; ");
            delta.after = a.join("; ");
            deltas.push(delta);
        }
    }
}

pub fn compare_packages(before: &Package, after: &Package) -> Result<SemanticComparison, String> {
    if before.kind != after.kind {
        return Err(format!("kind-mismatch:{}:{}", before.kind, after.kind));
    }
    let mut deltas: Vec<Delta> = Vec::new();

    let mut names: BTreeSet<String> = before.entries.keys().cloned().collect();
    names.extend(after.entries.keys().cloned());
    for name in &names {
        match (
            before.entries.contains_key(name),
            after.entries.contains_key(name),
        ) {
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
            let owner_label = if owner.is_empty() {
                "<package>"
            } else {
                &owner
            };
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
    super::docx_sections::compare_header_footer_bindings(before, after, &mut deltas)?;
    compare_formulas(before, after, &mut deltas)?;
    compare_pictures(before, after, &mut deltas)?;
    deltas.extend(super::pivots::relationship_deltas(after));
    compare_pptx_ownership(before, after, &mut deltas);

    let (relationship_edges, relationship_diff) = ownership_edges(before, after);
    let object_digests = object_digests(before, after);

    Ok(SemanticComparison {
        deltas,
        part_count: names.len(),
        relationship_count: before.relationship_count().max(after.relationship_count()),
        object_digests,
        relationship_edges,
        relationship_diff,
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
    let before =
        load_package_path(before_path, kind_before).map_err(|e| format!("original:{}", e))?;
    let after =
        load_package_path(after_path, kind_after).map_err(|e| format!("roundtrip:{}", e))?;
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
pub fn apply_allowed_deltas(before: &Package, allowance: &Value) -> Result<Package, String> {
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
                let expected_count =
                    edit.get("count").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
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
                let sheet = edit.get("sheet").and_then(|v| v.as_str()).unwrap_or("");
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
                let sheet = edit.get("sheet").and_then(|v| v.as_str()).unwrap_or("");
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
    if let Some(native_expected) = allowance.get("native_expected") {
        apply_native_expected(&mut patched, before, native_expected)?;
    }
    Ok(patched)
}

fn apply_native_expected(
    patched: &mut Package,
    before: &Package,
    expected: &Value,
) -> Result<(), String> {
    if let Some(values) = expected
        .get("recalculated_values")
        .and_then(Value::as_object)
    {
        for (qualified_cell, spec) in values {
            let (sheet, cell) = qualified_cell
                .split_once('!')
                .ok_or_else(|| format!("native-expected-invalid-cell:{}", qualified_cell))?;
            let after = spec
                .get("after")
                .ok_or_else(|| format!("native-expected-missing-after:{}", qualified_cell))?;
            let after = json_scalar_text(after)
                .ok_or_else(|| format!("native-expected-invalid-after:{}", qualified_cell))?;
            let path = resolve_sheet_path(patched, sheet)
                .ok_or_else(|| format!("native-expected-sheet-missing:{}", sheet))?;
            let old = before
                .xml
                .get(&path)
                .and_then(|tree| cell_value(tree, cell))
                .ok_or_else(|| format!("native-expected-cell-missing:{}", qualified_cell))?;
            let tree = patched
                .xml
                .get_mut(&path)
                .ok_or_else(|| format!("native-expected-sheet-missing:{}", sheet))?;
            if !set_cell_value(tree, cell, &after)? {
                return Err(format!("native-expected-cell-missing:{}", qualified_cell));
            }
            patch_pivot_cache_records(patched, sheet, cell, &old, &after)?;
        }
    }
    if let Some(series) = expected.get("chart_series").and_then(Value::as_object) {
        for item in series.values() {
            let item = match item.as_object() {
                Some(item) => item,
                None => continue,
            };
            let reference = item
                .get("ref")
                .and_then(Value::as_str)
                .ok_or_else(|| "native-expected-chart-series-missing-ref".to_string())?;
            let values = item
                .get("after")
                .and_then(Value::as_array)
                .ok_or_else(|| "native-expected-chart-series-missing-after".to_string())?;
            let values: Vec<String> = values
                .iter()
                .map(|value| {
                    json_scalar_text(value)
                        .ok_or_else(|| "native-expected-invalid-chart-value".to_string())
                })
                .collect::<Result<_, _>>()?;
            let mut found = 0usize;
            for (path, tree) in patched.xml.iter_mut() {
                if !path.starts_with("xl/charts/") || !path.ends_with(".xml") {
                    continue;
                }
                found += usize::from(patch_chart_series(tree, reference, &values));
            }
            if found != 1 {
                return Err(format!(
                    "native-expected-chart-series-not-found:{}",
                    reference
                ));
            }
        }
    }
    Ok(())
}

fn json_scalar_text(value: &Value) -> Option<String> {
    match value {
        Value::String(value) => Some(value.clone()),
        Value::Number(value) => Some(value.to_string()),
        _ => None,
    }
}

fn cell_value(tree: &XNode, address: &str) -> Option<String> {
    if tree.local() == "c" && tree.attr("r") == Some(address) {
        return tree.find_descendant("v").map(|value| value.text.clone());
    }
    tree.children
        .iter()
        .find_map(|child| cell_value(child, address))
}

fn set_cell_value(tree: &mut XNode, address: &str, value: &str) -> Result<bool, String> {
    let cell = match find_cell_mut(tree, address) {
        Some(cell) => cell,
        None => return Ok(false),
    };
    let value_node = cell
        .find_descendant_mut("v")
        .ok_or_else(|| format!("native-expected-cell-has-no-value:{}", address))?;
    value_node.text = value.to_string();
    Ok(true)
}

fn column_index(address: &str) -> Option<usize> {
    let mut value = 0usize;
    let mut found = false;
    for byte in address.bytes() {
        if !byte.is_ascii_alphabetic() {
            break;
        }
        found = true;
        value = value
            .checked_mul(26)?
            .checked_add((byte.to_ascii_uppercase() - b'A' + 1) as usize)?;
    }
    found.then_some(value)
}

fn patch_pivot_cache_records(
    pkg: &mut Package,
    sheet: &str,
    cell: &str,
    old_value: &str,
    new_value: &str,
) -> Result<(), String> {
    if old_value == new_value {
        return Ok(());
    }
    let Some(cell_column) = column_index(cell) else {
        return Err(format!("native-expected-invalid-cell:{}", cell));
    };
    let mut offsets = Vec::new();
    for (path, tree) in &pkg.xml {
        if !path.starts_with("xl/pivotCache/pivotCacheDefinition") || !path.ends_with(".xml") {
            continue;
        }
        for node in tree.descendants() {
            if node.local() != "worksheetSource" || node.attr("sheet") != Some(sheet) {
                continue;
            }
            let Some(range) = node.attr("ref") else {
                continue;
            };
            let start = range.split(':').next().unwrap_or("");
            let Some(start_column) = column_index(start) else {
                continue;
            };
            let Some(start_row) = row_index(start) else {
                continue;
            };
            let Some(cell_row) = row_index(cell) else {
                continue;
            };
            if cell_column < start_column || cell_row <= start_row {
                continue;
            }
            offsets.push((
                cell_row - start_row - 1,
                cell_column - start_column,
                path.clone(),
            ));
        }
    }
    for (record_offset, field_offset, definition_path) in offsets {
        let records_path = pkg
            .rels
            .get(&definition_path)
            .and_then(|rels| {
                rels.values()
                    .find(|rel| rel.rel_type.ends_with("/pivotCacheRecords"))
            })
            .and_then(|rel| rel.resolved.clone());
        let Some(records_path) = records_path else {
            continue;
        };
        let Some(records) = pkg.xml.get_mut(&records_path) else {
            continue;
        };
        let mut rows: Vec<_> = records
            .children
            .iter_mut()
            .filter(|child| child.local() == "r")
            .collect();
        let row = rows
            .get_mut(record_offset)
            .ok_or_else(|| format!("native-expected-pivot-record-missing:{}!{}", sheet, cell))?;
        let field = row
            .children
            .get_mut(field_offset)
            .ok_or_else(|| format!("native-expected-pivot-field-missing:{}!{}", sheet, cell))?;
        if field.local() != "n" || field.attr("v") != Some(old_value) {
            return Err(format!(
                "native-expected-pivot-source-mismatch:{}!{}",
                sheet, cell
            ));
        }
        let value_attr = field
            .attrs
            .iter_mut()
            .find(|(name, _)| name == "v")
            .ok_or_else(|| {
                format!(
                    "native-expected-pivot-field-value-missing:{}!{}",
                    sheet, cell
                )
            })?;
        value_attr.1 = new_value.to_string();
    }
    Ok(())
}

fn row_index(address: &str) -> Option<usize> {
    let row = address
        .bytes()
        .skip_while(u8::is_ascii_alphabetic)
        .collect::<Vec<_>>();
    if row.is_empty() || !row.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(&row).ok()?.parse().ok()
}

fn patch_chart_series(tree: &mut XNode, reference: &str, values: &[String]) -> bool {
    if tree.local() == "ser" {
        let Some(num_ref) = find_num_ref_mut(tree, reference) else {
            return false;
        };
        let Some(cache) = num_ref
            .children
            .iter_mut()
            .find(|child| child.local() == "numCache")
        else {
            return false;
        };
        let points: Vec<_> = cache
            .children
            .iter_mut()
            .filter(|child| child.local() == "pt")
            .collect();
        if points.len() != values.len() {
            return false;
        }
        for point in points {
            let Some(index) = point
                .attr("idx")
                .and_then(|value| value.parse::<usize>().ok())
            else {
                return false;
            };
            let Some(value) = values.get(index) else {
                return false;
            };
            let Some(value_node) = point.children.iter_mut().find(|child| child.local() == "v")
            else {
                return false;
            };
            value_node.text = value.clone();
        }
        return true;
    }
    tree.children
        .iter_mut()
        .any(|child| patch_chart_series(child, reference, values))
}

fn find_num_ref_mut<'a>(node: &'a mut XNode, reference: &str) -> Option<&'a mut XNode> {
    if node.local() == "numRef"
        && node
            .children
            .iter()
            .any(|child| child.local() == "f" && child.text.trim() == reference)
    {
        return Some(node);
    }
    node.children
        .iter_mut()
        .find_map(|child| find_num_ref_mut(child, reference))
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
    if !cell.children.iter().any(|child| child.local() == "f") {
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

pub fn validate_expected_structure(pkg: &Package, kind: &str, expected: &Value) -> Vec<String> {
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
                        rel.rel_type.ends_with(suffix) && rel.resolved.as_deref() == Some(target)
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
    // External relationships are allowed only when explicitly declared with
    // the exact owner, relationship id, type suffix and remote target. An
    // undeclared or altered remote target is a structural failure even when
    // the package itself parses cleanly.
    let declared = expected
        .get("external_relationships")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut actual_external: Vec<(String, String, String, String)> = Vec::new();
    for (owner, map) in &pkg.rels {
        for rel in map.values() {
            if rel.external {
                actual_external.push((
                    owner.clone(),
                    rel.id.clone(),
                    rel.rel_type.clone(),
                    rel.raw_target.clone(),
                ));
            }
        }
    }
    let mut matched_actual: Vec<bool> = vec![false; actual_external.len()];
    for (spec_index, spec) in declared.iter().enumerate() {
        let owner = spec.get("owner").and_then(|v| v.as_str()).unwrap_or("");
        let id = spec.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let suffix = spec
            .get("type_suffix")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let target = spec.get("target").and_then(|v| v.as_str()).unwrap_or("");
        let mode = spec
            .get("target_mode")
            .and_then(|v| v.as_str())
            .unwrap_or("External");
        if owner.is_empty() || id.is_empty() || suffix.is_empty() || target.is_empty() {
            errors.push(format!(
                "invalid declared external relationship at index {}: owner, id, type_suffix and target are required",
                spec_index
            ));
            continue;
        }
        if !mode.eq_ignore_ascii_case("External") {
            errors.push(format!(
                "invalid declared external relationship {}:{} target_mode must be External, found {}",
                owner, id, mode
            ));
            continue;
        }
        let mut found_index: Option<usize> = None;
        for (index, actual) in actual_external.iter().enumerate() {
            if matched_actual[index] {
                continue;
            }
            let (a_owner, a_id, a_type, a_target) = actual;
            if a_owner == owner
                && a_id == id
                && a_type.ends_with(suffix)
                && a_target == target
            {
                found_index = Some(index);
                break;
            }
        }
        match found_index {
            Some(index) => matched_actual[index] = true,
            None => errors.push(format!(
                "missing declared external relationship: owner={} id={} type_suffix={} target={}",
                owner, id, suffix, target
            )),
        }
    }
    for (index, (owner, id, rel_type, target)) in actual_external.iter().enumerate() {
        if !matched_actual[index] {
            errors.push(format!(
                "undeclared external relationship: owner={} id={} type={} target={}",
                owner, id, rel_type, target
            ));
        }
    }
    errors
}
