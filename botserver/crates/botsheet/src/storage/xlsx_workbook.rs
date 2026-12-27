//! Workbook-level round-trip (E4): worksheet rename, add and delete.
//!
//! The model keeps no stable per-sheet id, so reconciliation is name-first
//! (handles add/delete) with a positional fallback for renames. Patching the
//! package parts lives in [`xlsx_workbook_patch`]. Workbook sheets and
//! relationships are read with namespace-aware XML scanning (#4249): `x:sheet`
//! and arbitrary prefixes bind to the same worksheet part as the default
//! namespace, while foreign-namespace elements are ignored and ambiguous or
//! missing targets never create a replacement sheet.

use crate::types::{Spreadsheet, Worksheet};
use std::collections::{HashMap, HashSet};

use super::xlsx_workbook_meta::WorkbookMeta;
use super::xlsx_xml::{
    is_package_relationship_tag, is_spreadsheet_tag, plain_attr, relationship_attr,
    resolve_package_target, XmlScanner,
};

const WORKSHEET_REL_SUFFIX: &str = "/worksheet";

#[derive(Clone)]
struct OrigSheet {
    name: String,
    sheet_id: String,
    rid: String,
    raw: String,
}

struct WorkbookRels {
    worksheet_targets: HashMap<String, String>,
    ambiguous: HashSet<String>,
}

/// How a model worksheet binds to a worksheet part in the original package.
pub struct SheetBinding {
    pub name: String,
    /// Zip part path of the worksheet (existing, or to be created).
    pub target: String,
    /// True when this worksheet has no original part (a freshly added sheet).
    pub is_new: bool,
    pub(crate) rid: String,
    pub(crate) sheet_id: String,
    pub(crate) orig_name: String,
    pub(crate) sheet_state: Option<String>,
    /// Original `<sheet .../>` tag, reused verbatim (minus a rename) when set.
    pub(crate) orig_raw: Option<String>,
}

/// Result of reconciling the model against the original workbook's sheets.
pub struct WorkbookResolution {
    /// Bindings aligned to `sheet.worksheets` order.
    pub bindings: Vec<SheetBinding>,
    /// Worksheet parts of deleted sheets.
    pub deleted_targets: Vec<String>,
    /// True when the workbook has chart/dialog/macro sheets the model cannot
    /// represent, or an ambiguous relationship target — structural changes are
    /// skipped to avoid dropping or duplicating parts.
    pub(crate) preserve_structure: bool,
}

impl WorkbookResolution {
    /// Pairs of `(original name, model name)` for sheets renamed in this save.
    pub(crate) fn renames(&self) -> Vec<(String, String)> {
        self.bindings
            .iter()
            .filter(|b| !b.is_new && b.orig_name != b.name)
            .map(|b| (b.orig_name.clone(), b.name.clone()))
            .collect()
    }
}

/// Names of workbook sheets bound to `/worksheet` relationships, in workbook
/// order. Chart, dialog and macro sheets are excluded so import does not turn
/// a chart sheet into a blank worksheet (#4254).
pub fn worksheet_sheet_names(bytes: &[u8]) -> Option<Vec<String>> {
    let entries = super::xlsx_zip_preserve::read_entries(bytes).ok()?;
    let workbook_xml = entry_text(&entries, "xl/workbook.xml").ok()?;
    let rels_xml = entry_text(&entries, "xl/_rels/workbook.xml.rels").ok()?;
    let rels = parse_workbook_rels(&rels_xml);
    let orig = parse_sheets(&workbook_xml).ok()?;
    Some(
        orig.into_iter()
            .filter(|sheet| rels.worksheet_targets.contains_key(&sheet.rid))
            .map(|sheet| sheet.name)
            .collect(),
    )
}

/// Resolves the model's worksheets against the original workbook (pure read).
pub fn resolve_bindings(
    entries: &[(String, Vec<u8>)],
    sheet: &Spreadsheet,
) -> Result<WorkbookResolution, String> {
    let workbook_xml = entry_text(entries, "xl/workbook.xml")
        .map_err(|_| "workbook missing xl/workbook.xml".to_string())?;
    let orig = parse_sheets(&workbook_xml)?;
    let rels_xml = entry_text(entries, "xl/_rels/workbook.xml.rels").unwrap_or_else(|error| {
        log::warn!("sheets: workbook relationships unreadable: {error}");
        String::new()
    });
    let rels = parse_workbook_rels(&rels_xml);
    // #4687/#4692 — resolve identities through the WorkbookMeta reader as well:
    // duplicate sheetId/name/rid or a missing/non-worksheet target must never
    // let two model sheets bind to the same worksheet part.
    let meta_rels = if rels_xml.is_empty() {
        None
    } else {
        Some(rels_xml.as_str())
    };
    let meta = WorkbookMeta::parse(&workbook_xml, meta_rels)?;
    let meta_unresolved = orig.len() != meta.sheets.len()
        || meta
            .sheets
            .iter()
            .any(|sheet| sheet.ambiguous || sheet.target.is_none());
    let unresolved = meta_unresolved
        || orig.iter().any(|o| {
            o.rid.is_empty()
                || rels.ambiguous.contains(&o.rid)
                || !rels.worksheet_targets.contains_key(&o.rid)
        });
    if unresolved {
        return Ok(preserve_only_bindings(&orig, &rels, &meta, sheet));
    }

    let mut max_sheet_num = max_sheet_number(entries);
    let mut max_rid_num = max_rid_number(&rels_xml);
    let mut max_sheet_id = orig
        .iter()
        .filter_map(|s| s.sheet_id.parse::<u64>().ok())
        .max()
        .unwrap_or(0);

    let mut used = vec![false; orig.len()];
    let mut bindings: Vec<SheetBinding> = Vec::with_capacity(sheet.worksheets.len());

    // Pass 1 — exact name match via WorkbookMeta's unique-identity resolver
    // (add/delete keep surviving names stable; reordered sheets keep their own
    // parts).
    for ws in &sheet.worksheets {
        let hit = meta.sheet_by_name(&ws.name).and_then(|resolved| {
            orig.iter()
                .enumerate()
                .find(|(i, o)| !used[*i] && o.rid == resolved.rid)
                .map(|(i, _)| i)
        });
        if let Some(i) = hit {
            used[i] = true;
            bindings.push(bind_reused(
                &orig[i],
                &rels,
                &ws.name,
                ws.sheet_state.as_deref(),
            ));
        } else {
            bindings.push(SheetBinding::placeholder(ws));
        }
    }

    // Pass 2 — positional fallback for renames; leftover model sheets stay new.
    let mut unused: Vec<usize> = (0..orig.len()).filter(|i| !used[*i]).collect();
    for binding in bindings.iter_mut() {
        if !binding.is_new || !binding.target.is_empty() {
            continue;
        }
        if let Some(oi) = unused.first().copied() {
            unused.remove(0);
            let name = binding.name.clone();
            let sheet_state = binding.sheet_state.clone();
            *binding = bind_reused(&orig[oi], &rels, &name, sheet_state.as_deref());
            used[oi] = true;
        }
    }

    // Remaining model sheets are new: allocate a fresh part, rId and sheetId.
    for binding in bindings.iter_mut() {
        if binding.is_new && binding.target.is_empty() {
            max_sheet_num += 1;
            max_rid_num += 1;
            max_sheet_id += 1;
            binding.target = format!("xl/worksheets/sheet{max_sheet_num}.xml");
            binding.rid = format!("rId{max_rid_num}");
            binding.sheet_id = max_sheet_id.to_string();
        }
    }

    let deleted_targets: Vec<String> = orig
        .iter()
        .enumerate()
        .filter(|(i, _)| !used[*i])
        .filter_map(|(_, o)| rels.worksheet_targets.get(&o.rid).cloned())
        .collect();

    Ok(WorkbookResolution {
        bindings,
        deleted_targets,
        preserve_structure: false,
    })
}

/// Binds model sheets to originals by exact name only; unmatched sheets are
/// skipped and nothing is deleted, so unmodelled sheets survive untouched.
fn preserve_only_bindings(
    orig: &[OrigSheet],
    rels: &WorkbookRels,
    meta: &WorkbookMeta,
    sheet: &Spreadsheet,
) -> WorkbookResolution {
    let mut bindings = Vec::with_capacity(sheet.worksheets.len());
    for ws in &sheet.worksheets {
        // Resolve through WorkbookMeta: ambiguous names/ids/targets return None
        // and are skipped instead of binding the first lookalike part.
        let hit = meta.sheet_by_name(&ws.name).and_then(|resolved| {
            if !rels.worksheet_targets.contains_key(&resolved.rid) {
                return None;
            }
            orig.iter().find(|o| o.rid == resolved.rid)
        });
        match hit {
            Some(o) => bindings.push(bind_reused(
                o,
                rels,
                &ws.name,
                ws.sheet_state.as_deref(),
            )),
            None => bindings.push(SheetBinding::skip(&ws.name)),
        }
    }
    WorkbookResolution {
        bindings,
        deleted_targets: Vec::new(),
        preserve_structure: true,
    }
}

// === Parsing ===

fn parse_sheets(workbook_xml: &str) -> Result<Vec<OrigSheet>, String> {
    let mut scanner = XmlScanner::new(workbook_xml);
    let mut sheets = Vec::new();
    while let Some(tag) = scanner.next_tag()? {
        if !is_spreadsheet_tag(&tag, "sheet") {
            continue;
        }
        let name = plain_attr(&tag, "name").unwrap_or_default().to_string();
        let sheet_id = plain_attr(&tag, "sheetId").unwrap_or_default().to_string();
        let rid = relationship_attr(&tag, "id").unwrap_or_default().to_string();
        let raw = workbook_xml[tag.start..tag.end].to_string();
        sheets.push(OrigSheet {
            name,
            sheet_id,
            rid,
            raw,
        });
    }
    Ok(sheets)
}

fn parse_workbook_rels(rels_xml: &str) -> WorkbookRels {
    let mut scanner = XmlScanner::new(rels_xml);
    let mut seen: HashMap<String, (String, String, bool)> = HashMap::new();
    let mut ambiguous: HashSet<String> = HashSet::new();
    loop {
        let tag = match scanner.next_tag() {
            Ok(Some(tag)) => tag,
            Ok(None) | Err(_) => break,
        };
        if !is_package_relationship_tag(&tag, "Relationship") {
            continue;
        }
        let Some(id) = plain_attr(&tag, "Id").map(str::to_string) else {
            continue;
        };
        let target = plain_attr(&tag, "Target").unwrap_or_default().to_string();
        let kind = plain_attr(&tag, "Type").unwrap_or_default().to_string();
        let external = plain_attr(&tag, "TargetMode")
            .is_some_and(|mode| mode.eq_ignore_ascii_case("External"));
        let is_worksheet = !external && kind.ends_with(WORKSHEET_REL_SUFFIX);
        let previous = (target, kind, is_worksheet);
        if let Some(existing) = seen.get(&id) {
            if existing != &previous {
                ambiguous.insert(id.clone());
            }
        } else {
            seen.insert(id, previous);
        }
    }
    let mut worksheet_targets = HashMap::new();
    for (id, (target, _, is_worksheet)) in seen {
        if !is_worksheet || ambiguous.contains(&id) {
            continue;
        }
        if let Some(part) = resolve_package_target("xl", &target) {
            worksheet_targets.insert(id, part);
        }
    }
    WorkbookRels {
        worksheet_targets,
        ambiguous,
    }
}

// === Binding helpers ===

fn bind_reused(
    orig: &OrigSheet,
    rels: &WorkbookRels,
    name: &str,
    sheet_state: Option<&str>,
) -> SheetBinding {
    // A missing or ambiguous target leaves the binding unpatched instead of
    // inventing a replacement worksheet part (#4249).
    let target = rels
        .worksheet_targets
        .get(&orig.rid)
        .cloned()
        .unwrap_or_default();
    SheetBinding {
        name: name.to_string(),
        target,
        is_new: false,
        rid: orig.rid.clone(),
        sheet_id: orig.sheet_id.clone(),
        orig_name: orig.name.clone(),
        sheet_state: sheet_state.map(|s| s.to_string()),
        orig_raw: Some(orig.raw.clone()),
    }
}

impl SheetBinding {
    fn placeholder(ws: &Worksheet) -> Self {
        SheetBinding {
            name: ws.name.clone(),
            target: String::new(),
            is_new: true,
            rid: String::new(),
            sheet_id: String::new(),
            orig_name: String::new(),
            sheet_state: ws.sheet_state.clone(),
            orig_raw: None,
        }
    }

    /// A binding with no part: the sheet is neither patched nor added.
    fn skip(name: &str) -> Self {
        SheetBinding {
            name: name.to_string(),
            target: String::new(),
            is_new: false,
            rid: String::new(),
            sheet_id: String::new(),
            orig_name: String::new(),
            sheet_state: None,
            orig_raw: None,
        }
    }
}

fn max_sheet_number(entries: &[(String, Vec<u8>)]) -> u64 {
    let Some(re) = crate::re_cache::cached_re!(r"^xl/worksheets/sheet(\d+)\.xml$") else {
        return 0;
    };
    entries
        .iter()
        .filter_map(|(n, _)| re.captures(n).and_then(|c| c.get(1)))
        .filter_map(|m| m.as_str().parse::<u64>().ok())
        .max()
        .unwrap_or(0)
}

fn max_rid_number(rels_xml: &str) -> u64 {
    let mut maximum = 0u64;
    let mut scanner = XmlScanner::new(rels_xml);
    while let Ok(Some(tag)) = scanner.next_tag() {
        let Some(id) = plain_attr(&tag, "Id") else {
            continue;
        };
        if let Some(number) = id.strip_prefix("rId").and_then(|n| n.parse::<u64>().ok()) {
            maximum = maximum.max(number);
        }
    }
    maximum
}

// === Small helpers ===

fn entry_text(entries: &[(String, Vec<u8>)], name: &str) -> Result<String, String> {
    entries
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, d)| String::from_utf8_lossy(d).to_string())
        .ok_or_else(|| format!("missing {name}"))
}
