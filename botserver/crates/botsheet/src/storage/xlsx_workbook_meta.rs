//! Workbook identity, date-system and calculation metadata (#4687, #4692).
//!
//! The preserve path must never guess which worksheet part a model sheet owns:
//! it maps `sheetId`, display name and relationship id to the actual worksheet
//! part, rejects duplicate/missing/ambiguous identity, and reads the workbook's
//! date system and calculation settings. This module is a pure reader over
//! `xl/workbook.xml` and `xl/_rels/workbook.xml.rels`; it never mutates bytes.

use std::collections::{HashMap, HashSet};

use super::xlsx_xml::{
    is_package_relationship_tag, is_spreadsheet_tag, plain_attr, relationship_attr, resolve_package_target,
    XmlScanner,
};

const WORKSHEET_REL_SUFFIX: &str = "/worksheet";

/// Workbook calculation mode from `<calcPr calcMode="...">`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalculationMode {
    Automatic,
    Manual,
    AutomaticNoTable,
}

impl CalculationMode {
    /// Stable machine-readable label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Manual => "manual",
            Self::AutomaticNoTable => "automatic_no_table",
        }
    }

    /// Parses the SpreadsheetML `calcMode` attribute (unknown values default to
    /// automatic, matching Excel's own default).
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "manual" => Self::Manual,
            "autonotable" | "auto_no_table" => Self::AutomaticNoTable,
            _ => Self::Automatic,
        }
    }
}

/// One `<sheet>` entry resolved to its worksheet part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkbookSheetRef {
    /// Numeric `sheetId` attribute, when present and valid.
    pub sheet_id: Option<u32>,
    /// Display name (`name` attribute).
    pub name: String,
    /// Relationship id (`r:id`).
    pub rid: String,
    /// Resolved zip part path of the worksheet (`xl/worksheets/sheetN.xml`).
    pub target: Option<String>,
    /// Visibility state (`hidden`, `veryHidden`) when present.
    pub state: Option<String>,
    /// True when this sheet's identity is missing or duplicated, so no writable
    /// target may be inferred from it.
    pub ambiguous: bool,
}

/// Workbook-level metadata used by the preserve path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkbookMeta {
    /// True when the workbook uses the 1904 date system.
    pub date1904: bool,
    /// Calculation mode declared by `<calcPr>`.
    pub calculation_mode: CalculationMode,
    /// True when `<calcPr fullCalcOnLoad="1">` asks Excel to recalculate.
    pub full_calc_on_load: bool,
    /// `calcId` attribute of `<calcPr>`, when present.
    pub calc_id: Option<u64>,
    /// Sheets in workbook order.
    pub sheets: Vec<WorkbookSheetRef>,
}

impl Default for WorkbookMeta {
    fn default() -> Self {
        Self {
            date1904: false,
            calculation_mode: CalculationMode::Automatic,
            full_calc_on_load: false,
            calc_id: None,
            sheets: Vec::new(),
        }
    }
}

impl WorkbookMeta {
    /// Parses workbook metadata from `xl/workbook.xml` and optional workbook
    /// relationships.
    pub fn parse(workbook_xml: &str, rels_xml: Option<&str>) -> Result<Self, String> {
        let rels = rels_xml.map(parse_workbook_rels).unwrap_or_default();
        let mut meta = Self::default();
        let mut sheets: Vec<WorkbookSheetRef> = Vec::new();
        let mut scanner = XmlScanner::new(workbook_xml);
        while let Some(tag) = scanner.next_tag()? {
            if tag.closing {
                continue;
            }
            if is_spreadsheet_tag(&tag, "workbookPr") {
                meta.date1904 = plain_attr(&tag, "date1904")
                    .is_some_and(|value| value == "1" || value.eq_ignore_ascii_case("true"));
                continue;
            }
            if is_spreadsheet_tag(&tag, "calcPr") {
                if let Some(mode) = plain_attr(&tag, "calcMode") {
                    meta.calculation_mode = CalculationMode::parse(mode);
                }
                meta.full_calc_on_load = plain_attr(&tag, "fullCalcOnLoad")
                    .is_some_and(|value| value == "1" || value.eq_ignore_ascii_case("true"));
                meta.calc_id = plain_attr(&tag, "calcId").and_then(|value| value.parse::<u64>().ok());
                continue;
            }
            if !is_spreadsheet_tag(&tag, "sheet") {
                continue;
            }
            let sheet_id = plain_attr(&tag, "sheetId").and_then(|value| value.parse::<u32>().ok());
            let name = plain_attr(&tag, "name").unwrap_or_default().to_string();
            let rid = relationship_attr(&tag, "id").unwrap_or_default().to_string();
            let state = plain_attr(&tag, "state").map(str::to_string);
            let target = rels.targets.get(&rid).cloned().flatten();
            sheets.push(WorkbookSheetRef {
                sheet_id,
                name,
                rid,
                target,
                state,
                ambiguous: false,
            });
        }
        mark_ambiguous(&mut sheets, &rels.ambiguous);
        meta.sheets = sheets;
        Ok(meta)
    }

    /// Resolves a sheet by `sheetId`, falling back to its display name. Returns
    /// `None` when the sheet is missing or its identity is ambiguous.
    pub fn resolve(&self, sheet_id: Option<u32>, name: Option<&str>) -> Option<&WorkbookSheetRef> {
        if let Some(sheet_id) = sheet_id {
            if let Some(hit) = self
                .sheets
                .iter()
                .find(|sheet| sheet.sheet_id == Some(sheet_id) && !sheet.ambiguous)
            {
                return Some(hit);
            }
        }
        name.and_then(|name| self.sheet_by_name(name))
    }

    /// Unique non-ambiguous sheet matching `sheetId`.
    pub fn sheet_by_id(&self, sheet_id: u32) -> Option<&WorkbookSheetRef> {
        let mut hits = self
            .sheets
            .iter()
            .filter(|sheet| sheet.sheet_id == Some(sheet_id) && !sheet.ambiguous);
        let first = hits.next()?;
        if hits.next().is_some() {
            return None;
        }
        Some(first)
    }

    /// Unique non-ambiguous sheet matching display `name`.
    pub fn sheet_by_name(&self, name: &str) -> Option<&WorkbookSheetRef> {
        let mut hits = self
            .sheets
            .iter()
            .filter(|sheet| sheet.name == name && !sheet.ambiguous);
        let first = hits.next()?;
        if hits.next().is_some() {
            return None;
        }
        Some(first)
    }

    /// Unique non-ambiguous sheet matching relationship id `rid`.
    pub fn sheet_by_rid(&self, rid: &str) -> Option<&WorkbookSheetRef> {
        let mut hits = self
            .sheets
            .iter()
            .filter(|sheet| sheet.rid == rid && !sheet.ambiguous);
        let first = hits.next()?;
        if hits.next().is_some() {
            return None;
        }
        Some(first)
    }

    /// True when the workbook keeps calculation in manual mode.
    pub fn is_manual_calculation(&self) -> bool {
        self.calculation_mode == CalculationMode::Manual
    }
}

#[derive(Default)]
struct WorkbookRels {
    targets: HashMap<String, Option<String>>,
    ambiguous: HashSet<String>,
}

fn parse_workbook_rels(rels_xml: &str) -> WorkbookRels {
    let mut seen: HashMap<String, (Option<String>, bool)> = HashMap::new();
    let mut ambiguous: HashSet<String> = HashSet::new();
    let mut scanner = XmlScanner::new(rels_xml);
    while let Ok(Some(tag)) = scanner.next_tag() {
        if !is_package_relationship_tag(&tag, "Relationship") {
            continue;
        }
        let Some(id) = plain_attr(&tag, "Id").map(str::to_string) else {
            continue;
        };
        let target = plain_attr(&tag, "Target").unwrap_or_default();
        let kind = plain_attr(&tag, "Type").unwrap_or_default();
        let external = plain_attr(&tag, "TargetMode")
            .is_some_and(|mode| mode.eq_ignore_ascii_case("External"));
        let worksheet = !external && kind.ends_with(WORKSHEET_REL_SUFFIX);
        let resolved = if worksheet {
            resolve_package_target("xl", target)
        } else {
            None
        };
        let previous = (resolved, worksheet);
        if let Some(existing) = seen.get(&id) {
            if existing != &previous {
                ambiguous.insert(id.clone());
            }
        } else {
            seen.insert(id, previous);
        }
    }
    let mut targets = HashMap::new();
    for (id, (target, worksheet)) in seen {
        if worksheet && !ambiguous.contains(&id) {
            targets.insert(id, target);
        }
    }
    WorkbookRels {
        targets,
        ambiguous,
    }
}

fn mark_ambiguous(sheets: &mut [WorkbookSheetRef], ambiguous_rids: &HashSet<String>) {
    let mut ids: HashMap<u32, usize> = HashMap::new();
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut rids: HashMap<String, usize> = HashMap::new();
    for sheet in sheets.iter() {
        if let Some(id) = sheet.sheet_id {
            *ids.entry(id).or_default() += 1;
        }
        if !sheet.name.is_empty() {
            *names.entry(sheet.name.clone()).or_default() += 1;
        }
        if !sheet.rid.is_empty() {
            *rids.entry(sheet.rid.clone()).or_default() += 1;
        }
    }
    for sheet in sheets.iter_mut() {
        let duplicate_id = sheet
            .sheet_id
            .and_then(|id| ids.get(&id))
            .is_some_and(|count| *count > 1);
        let duplicate_name = names.get(&sheet.name).is_some_and(|count| *count > 1);
        let duplicate_rid = rids.get(&sheet.rid).is_some_and(|count| *count > 1);
        let missing_target = sheet.rid.is_empty() || sheet.target.is_none();
        sheet.ambiguous = sheet.ambiguous
            || duplicate_id
            || duplicate_name
            || duplicate_rid
            || ambiguous_rids.contains(&sheet.rid)
            || missing_target;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORKBOOK: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<x:workbook xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<x:workbookPr date1904="1"/>"#,
        r#"<x:calcPr calcId="124519" calcMode="manual" fullCalcOnLoad="1"/>"#,
        r#"<x:sheets>"#,
        r#"<x:sheet name="Second" sheetId="7" r:id="rId2"/>"#,
        r#"<x:sheet name="First" sheetId="2" r:id="rId1"/>"#,
        r#"</x:sheets></x:workbook>"#
    );

    const RELS: &str = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="/xl/worksheets/sheet7.xml"/>"#,
        r#"</Relationships>"#
    );

    #[test]
    fn parses_date_and_calculation_metadata_and_resolves_reordered_sheets() {
        let meta = WorkbookMeta::parse(WORKBOOK, Some(RELS)).expect("meta");
        assert!(meta.date1904);
        assert_eq!(meta.calculation_mode, CalculationMode::Manual);
        assert!(meta.is_manual_calculation());
        assert!(meta.full_calc_on_load);
        assert_eq!(meta.calc_id, Some(124519));
        assert_eq!(meta.sheets.len(), 2);
        let by_id = meta.sheet_by_id(7).expect("sheetId 7");
        assert_eq!(by_id.name, "Second");
        assert_eq!(by_id.target.as_deref(), Some("xl/worksheets/sheet7.xml"));
        let by_name = meta.sheet_by_name("First").expect("First");
        assert_eq!(by_name.sheet_id, Some(2));
        assert_eq!(by_name.target.as_deref(), Some("xl/worksheets/sheet1.xml"));
        let resolved = meta.resolve(Some(2), Some("First")).expect("resolve");
        assert_eq!(resolved.rid, "rId1");
    }

    #[test]
    fn duplicate_or_missing_identity_is_never_a_writable_target() {
        let duplicate = concat!(
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
            r#"<sheets>"#,
            r#"<sheet name="Budget" sheetId="1" r:id="rId1"/>"#,
            r#"<sheet name="Budget" sheetId="1" r:id="rId1"/>"#,
            r#"<sheet name="Missing" sheetId="3" r:id="rId9"/>"#,
            r#"</sheets></workbook>"#
        );
        let rels = concat!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
            r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>"#,
            r#"</Relationships>"#
        );
        let meta = WorkbookMeta::parse(duplicate, Some(rels)).expect("meta");
        assert!(meta.sheet_by_id(1).is_none());
        assert!(meta.sheet_by_name("Budget").is_none());
        assert!(meta.resolve(Some(1), Some("Budget")).is_none());
        let missing = meta.sheets.iter().find(|sheet| sheet.name == "Missing").expect("Missing");
        assert!(missing.ambiguous);
        assert!(missing.target.is_none());
    }
}
