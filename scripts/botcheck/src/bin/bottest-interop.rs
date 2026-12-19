//! Rust port of bottest/tools/interop/{interop.py,ix_extract.py,ix_fixtures.py,
//! ix_fonts.py,ix_report.py} (#2463).

#[path = "bottest_support/mod.rs"]
mod support;

use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use support::{
    count_local, fnmatchcase, json_equals, json_pretty, map_insert, number_from_i64, parse_xml,
    python_repr_str, unique_temp_dir, zip_entries, zip_read_entry, zip_stored, XmlElement,
    XmlParts, ZipBuildEntry,
};

const SELF_TEST_DIR: &str = "/tmp/opencode";
const SCHEMA: &str = "gb-interop-conversion-report/1";
const ISSUE: i64 = 2463;
const GENERATOR: &str = "scripts/botcheck/src/bin/bottest-interop.rs";
const KINDS: [&str; 3] = ["docx", "pptx", "xlsx"];
const COUNT_FEATURES: [&str; 4] = ["headings", "tables", "images", "formulas"];

const AVAILABLE_FONTS: [&str; 13] = [
    "Carlito",
    "Caladea",
    "Liberation Sans",
    "Liberation Serif",
    "Liberation Mono",
    "Liberation Sans Narrow",
    "DejaVu Sans",
    "DejaVu Serif",
    "DejaVu Sans Mono",
    "Comic Neue",
    "Noto Sans",
    "Noto Serif",
    "Noto Sans Mono",
];

const METRIC_COMPATIBLE: [(&str, &str); 9] = [
    ("calibri", "Carlito"),
    ("cambria", "Caladea"),
    ("arial", "Liberation Sans"),
    ("helvetica", "Liberation Sans"),
    ("times new roman", "Liberation Serif"),
    ("times", "Liberation Serif"),
    ("courier new", "Liberation Mono"),
    ("courier", "Liberation Mono"),
    ("arial narrow", "Liberation Sans Narrow"),
];

const APPROXIMATE: [(&str, &str); 5] = [
    ("verdana", "DejaVu Sans"),
    ("tahoma", "DejaVu Sans"),
    ("trebuchet ms", "DejaVu Sans"),
    ("georgia", "Liberation Serif"),
    ("comic sans ms", "Comic Neue"),
];

const NO_METRIC_EQUIVALENT: [&str; 6] = [
    "symbol",
    "wingdings",
    "webdings",
    "wingdings 2",
    "wingdings 3",
    "ms gothic",
];

// ---------------------------------------------------------------------------
// ix_fonts
// ---------------------------------------------------------------------------

fn casefold(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            'ß' => out.push_str("ss"),
            'ς' => out.push('σ'),
            _ => {
                for l in c.to_lowercase() {
                    out.push(l);
                }
            }
        }
    }
    out
}

fn normalize_font(name: &str) -> String {
    let value = name.trim();
    if value.is_empty() {
        return String::new();
    }
    let first = value.chars().next().unwrap_or(' ');
    if first == '+' || first == '@' || first == '*' {
        return String::new();
    }
    value.to_string()
}

fn available_cf(name: &str) -> bool {
    let key = casefold(name);
    AVAILABLE_FONTS.iter().any(|f| casefold(*f) == key.as_str())
}

fn decide_font(name: &str) -> Value {
    let font = normalize_font(name);
    let key = casefold(&font);
    let mut map = Map::new();
    if font.is_empty() {
        map_insert(&mut map, "font", Value::String(String::new()));
        map_insert(&mut map, "status", Value::String("unresolved".to_string()));
        map_insert(&mut map, "fallback", Value::Null);
        map_insert(&mut map, "strategy", Value::String("none".to_string()));
        map_insert(&mut map, "warning", Value::Bool(false));
        map_insert(&mut map, "compatible", Value::Bool(false));
        map_insert(
            &mut map,
            "reason",
            Value::String("empty-font-name".to_string()),
        );
        return Value::Object(map);
    }
    if available_cf(&font) {
        map_insert(&mut map, "font", Value::String(font));
        map_insert(&mut map, "status", Value::String("available".to_string()));
        map_insert(&mut map, "fallback", Value::Null);
        map_insert(&mut map, "strategy", Value::String("none".to_string()));
        map_insert(&mut map, "warning", Value::Bool(false));
        map_insert(&mut map, "compatible", Value::Bool(false));
        map_insert(&mut map, "reason", Value::String("in-inventory".to_string()));
        return Value::Object(map);
    }
    if NO_METRIC_EQUIVALENT.iter().any(|f| casefold(*f) == key.as_str()) {
        map_insert(&mut map, "font", Value::String(font));
        map_insert(&mut map, "status", Value::String("unresolved".to_string()));
        map_insert(&mut map, "fallback", Value::Null);
        map_insert(&mut map, "strategy", Value::String("none".to_string()));
        map_insert(&mut map, "warning", Value::Bool(true));
        map_insert(&mut map, "compatible", Value::Bool(false));
        map_insert(
            &mut map,
            "reason",
            Value::String("no-metric-equivalent".to_string()),
        );
        return Value::Object(map);
    }
    if let Some(entry) = METRIC_COMPATIBLE
        .iter()
        .find(|entry| (*entry).0 == key.as_str())
    {
        let fallback = entry.1;
        if available_cf(fallback) {
            map_insert(&mut map, "font", Value::String(font));
            map_insert(
                &mut map,
                "status",
                Value::String("substituted".to_string()),
            );
            map_insert(
                &mut map,
                "fallback",
                Value::String(fallback.to_string()),
            );
            map_insert(
                &mut map,
                "strategy",
                Value::String("metric-compatible".to_string()),
            );
            map_insert(&mut map, "warning", Value::Bool(true));
            map_insert(&mut map, "compatible", Value::Bool(true));
            map_insert(
                &mut map,
                "reason",
                Value::String("metric-compatible-mapping".to_string()),
            );
            return Value::Object(map);
        }
    }
    if let Some(entry) = APPROXIMATE
        .iter()
        .find(|entry| (*entry).0 == key.as_str())
    {
        let fallback = entry.1;
        if available_cf(fallback) {
            map_insert(&mut map, "font", Value::String(font));
            map_insert(
                &mut map,
                "status",
                Value::String("substituted".to_string()),
            );
            map_insert(
                &mut map,
                "fallback",
                Value::String(fallback.to_string()),
            );
            map_insert(&mut map, "strategy", Value::String("approximate".to_string()));
            map_insert(&mut map, "warning", Value::Bool(true));
            map_insert(&mut map, "compatible", Value::Bool(false));
            map_insert(
                &mut map,
                "reason",
                Value::String("approximate-mapping".to_string()),
            );
            return Value::Object(map);
        }
    }
    map_insert(&mut map, "font", Value::String(font));
    map_insert(&mut map, "status", Value::String("unresolved".to_string()));
    map_insert(&mut map, "fallback", Value::Null);
    map_insert(&mut map, "strategy", Value::String("none".to_string()));
    map_insert(&mut map, "warning", Value::Bool(true));
    map_insert(&mut map, "compatible", Value::Bool(false));
    map_insert(&mut map, "reason", Value::String("no-mapping".to_string()));
    Value::Object(map)
}

fn decide_all(fonts: &[String]) -> Vec<Value> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for f in fonts {
        let n = normalize_font(f);
        if !n.is_empty() {
            seen.insert(n);
        }
    }
    seen.into_iter().map(|f| decide_font(&f)).collect()
}

// ---------------------------------------------------------------------------
// ix_extract
// ---------------------------------------------------------------------------

fn kind_for(path: &Path) -> String {
    match path.extension() {
        Some(ext) => {
            let lower = ext.to_string_lossy().to_lowercase();
            if KINDS.contains(&lower.as_str()) {
                lower
            } else {
                String::new()
            }
        }
        None => String::new(),
    }
}

fn part_patterns(kind: &str) -> &'static [&'static str] {
    match kind {
        "docx" => &[
            "word/document.xml",
            "word/styles.xml",
            "word/fontTable.xml",
        ],
        "pptx" => &[
            "ppt/slides/slide*.xml",
            "ppt/slideMasters/*.xml",
            "ppt/theme/*.xml",
        ],
        "xlsx" => &[
            "xl/workbook.xml",
            "xl/worksheets/sheet*.xml",
            "xl/styles.xml",
            "xl/tables/*.xml",
            "xl/drawings/*.xml",
        ],
        _ => &[],
    }
}

fn load_parts(path: &Path, kind: &str) -> Result<XmlParts, String> {
    if !KINDS.contains(&kind) {
        return Err("unknown-kind".to_string());
    }
    let data = fs::read(path).map_err(|_| "io-error".to_string())?;
    let entries = match zip_entries(&data) {
        Ok(e) => e,
        Err(_) => return Err("not-a-zip".to_string()),
    };
    let patterns = part_patterns(kind);
    let mut selected: BTreeSet<String> = BTreeSet::new();
    for e in &entries {
        if patterns.iter().any(|p| fnmatchcase(&e.name, p)) {
            selected.insert(e.name.clone());
        }
    }
    let mut parts = XmlParts::new();
    for name in selected {
        let entry = match entries.iter().find(|e| e.name == name) {
            Some(e) => e,
            None => continue,
        };
        let bytes = match zip_read_entry(&data, entry) {
            Ok(b) => b,
            Err(_) => return Err("not-a-zip".to_string()),
        };
        let root = match parse_xml(&bytes) {
            Ok(r) => r,
            Err(_) => return Err(format!("bad-xml:{}", name)),
        };
        parts.insert(name, root);
    }
    Ok(parts)
}

#[derive(Clone, Debug, PartialEq)]
struct Features {
    headings: i64,
    tables: i64,
    images: i64,
    formulas: i64,
    fonts: Vec<String>,
}

impl Features {
    fn count(&self, name: &str) -> i64 {
        match name {
            "headings" => self.headings,
            "tables" => self.tables,
            "images" => self.images,
            "formulas" => self.formulas,
            _ => 0,
        }
    }
    fn to_value(&self) -> Value {
        let mut map = Map::new();
        map_insert(&mut map, "headings", number_from_i64(self.headings));
        map_insert(&mut map, "tables", number_from_i64(self.tables));
        map_insert(&mut map, "images", number_from_i64(self.images));
        map_insert(&mut map, "formulas", number_from_i64(self.formulas));
        map_insert(
            &mut map,
            "fonts",
            Value::Array(
                self.fonts
                    .iter()
                    .map(|f| Value::String(String::clone(f)))
                    .collect(),
            ),
        );
        Value::Object(map)
    }
    fn python_repr(&self) -> String {
        let fonts: Vec<String> = self.fonts.iter().map(|f| python_repr_str(f)).collect();
        format!(
            "{{'headings': {}, 'tables': {}, 'images': {}, 'formulas': {}, 'fonts': [{}]}}",
            self.headings,
            self.tables,
            self.images,
            self.formulas,
            fonts.join(", ")
        )
    }
}

#[derive(Clone, Debug)]
struct Extracted {
    kind: String,
    features: Features,
}

fn add_font(fonts: &mut BTreeSet<String>, value: &str) {
    let name = value.trim();
    if name.is_empty() {
        return;
    }
    let first = name.chars().next().unwrap_or(' ');
    if first == '+' || first == '@' || first == '*' {
        return;
    }
    fonts.insert(name.to_string());
}

fn extract(path: &Path) -> Result<Extracted, String> {
    let kind = kind_for(path);
    if kind.is_empty() {
        return Err("unknown-kind".to_string());
    }
    let parts = load_parts(path, &kind)?;
    match kind.as_str() {
        "docx" => Ok(Extracted {
            kind: kind.clone(),
            features: docx_features(&parts),
        }),
        "pptx" => Ok(Extracted {
            kind: kind.clone(),
            features: pptx_features(&parts),
        }),
        _ => Ok(Extracted {
            kind: kind.clone(),
            features: xlsx_features(&parts),
        }),
    }
}

fn docx_features(parts: &XmlParts) -> Features {
    let document = parts.get("word/document.xml");
    let styles = parts.get("word/styles.xml");
    let font_table = parts.get("word/fontTable.xml");
    let mut fonts: BTreeSet<String> = BTreeSet::new();
    for root in [document, styles, font_table].iter().flatten() {
        for element in root.iter() {
            let tag = element.name.as_str();
            if tag == "rFonts" {
                for key in ["ascii", "hAnsi", "cs", "eastAsia"] {
                    add_font(&mut fonts, &element.attr_value(key));
                }
            } else if tag == "font" {
                add_font(&mut fonts, &element.attr_value("name"));
            }
        }
    }
    let mut headings = 0i64;
    if let Some(doc) = document {
        for paragraph in doc
            .iter()
            .into_iter()
            .filter(|e| e.name.as_str() == "p")
        {
            for child in paragraph.iter() {
                if child.name.as_str() == "pStyle"
                    && child
                        .attr_value("val")
                        .to_lowercase()
                        .starts_with("heading")
                {
                    headings += 1;
                    break;
                }
                if child.name.as_str() == "outlineLvl" {
                    headings += 1;
                    break;
                }
            }
        }
    }
    Features {
        headings,
        tables: count_local(document, "tbl") as i64,
        images: (count_local(document, "drawing") + count_local(document, "pict")) as i64,
        formulas: (count_local(document, "oMath")
            + count_local(document, "oleObject")
            + count_local(document, "object")) as i64,
        fonts: fonts.into_iter().collect(),
    }
}

fn pptx_features(parts: &XmlParts) -> Features {
    let roots: Vec<&XmlElement> = parts
        .iter()
        .filter(|(n, _)| n.contains("/slides/") || n.contains("/slideMasters/"))
        .map(|(_, r)| r)
        .collect();
    let mut fonts: BTreeSet<String> = BTreeSet::new();
    let mut headings = 0i64;
    for root in &roots {
        for element in root.iter() {
            match element.name.as_str() {
                "latin" | "ea" | "cs" => {
                    add_font(&mut fonts, &element.attr_value("typeface"));
                }
                "ph" => {
                    let ty = element.attr_value("type").to_lowercase();
                    if ty == "title" || ty == "ctrtitle" {
                        headings += 1;
                    }
                }
                _ => {}
            }
        }
    }
    let sum_nodes = |name: &str| -> i64 {
        roots
            .iter()
            .map(|r| count_local(Some(*r), name))
            .sum::<usize>() as i64
    };
    Features {
        headings,
        tables: sum_nodes("tbl"),
        images: sum_nodes("pic"),
        formulas: sum_nodes("oleObj") + sum_nodes("oleObject"),
        fonts: fonts.into_iter().collect(),
    }
}

fn xlsx_features(parts: &XmlParts) -> Features {
    let worksheets: Vec<&XmlElement> = parts
        .iter()
        .filter(|(n, _)| n.contains("/worksheets/"))
        .map(|(_, r)| r)
        .collect();
    let tables: Vec<&XmlElement> = parts
        .iter()
        .filter(|(n, _)| n.contains("/tables/"))
        .map(|(_, r)| r)
        .collect();
    let drawings: Vec<&XmlElement> = parts
        .iter()
        .filter(|(n, _)| n.contains("/drawings/"))
        .map(|(_, r)| r)
        .collect();
    let styles = parts.get("xl/styles.xml");
    let mut fonts: BTreeSet<String> = BTreeSet::new();
    if let Some(styles_root) = styles {
        for font in styles_root
            .iter()
            .into_iter()
            .filter(|e| e.name.as_str() == "font")
        {
            for name_el in font
                .iter()
                .into_iter()
                .filter(|e| e.name.as_str() == "name")
            {
                add_font(&mut fonts, &name_el.attr_value("val"));
            }
        }
    }
    let sum_nodes = |roots: &[&XmlElement], name: &str| -> i64 {
        roots
            .iter()
            .map(|r| count_local(Some(*r), name))
            .sum::<usize>() as i64
    };
    Features {
        headings: 0,
        tables: sum_nodes(&tables, "table"),
        images: sum_nodes(&drawings, "pic"),
        formulas: sum_nodes(&worksheets, "f"),
        fonts: fonts.into_iter().collect(),
    }
}

// ---------------------------------------------------------------------------
// ix_fixtures
// ---------------------------------------------------------------------------

fn declare(namespaces: &[(&str, &str)]) -> String {
    namespaces
        .iter()
        .map(|(p, u)| format!("xmlns:{}=\"{}\"", p, u))
        .collect::<Vec<_>>()
        .join(" ")
}

fn zipped(members: Vec<(String, Vec<u8>)>) -> Vec<u8> {
    let entries: Vec<ZipBuildEntry> = members
        .into_iter()
        .map(|(name, data)| ZipBuildEntry { name, data })
        .collect();
    zip_stored(&entries, 0o600u32 << 16)
}

fn build_docx(
    headings: i64,
    tables: i64,
    images: i64,
    formulas: i64,
    fonts: &[String],
) -> Vec<u8> {
    let primary = fonts
        .first()
        .cloned()
        .unwrap_or_else(|| "Calibri".to_string());
    let ns = declare(&[
        ("w", "http://schemas.openxmlformats.org/wordprocessingml/2006/main"),
        ("m", "http://schemas.openxmlformats.org/officeDocument/2006/math"),
    ]);
    let mut body = String::new();
    for index in 0..headings {
        body.push_str(&format!(
            "<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii=\"{}\" w:hAnsi=\"{}\"/></w:rPr><w:t>H{}</w:t></w:r></w:p>",
            primary, primary, index
        ));
    }
    for _ in 0..tables {
        body.push_str("<w:tbl><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>");
    }
    for _ in 0..images {
        body.push_str("<w:p><w:r><w:drawing/></w:r></w:p>");
    }
    for _ in 0..formulas {
        body.push_str("<w:p><m:oMath><m:r><m:t>x</m:t></m:r></m:oMath></w:p>");
    }
    let font_table: String = fonts
        .iter()
        .map(|name| format!("<w:font w:name=\"{}\"/>", name))
        .collect();
    let document = format!(
        "<?xml version=\"1.0\"?><w:document {}><w:body>{}</w:body></w:document>",
        ns, body
    );
    let styles = format!("<w:styles {}/>", ns);
    let font_table_xml = format!("<w:fonts {}>{}</w:fonts>", ns, font_table);
    zipped(vec![
        ("word/document.xml".to_string(), document.into_bytes()),
        ("word/styles.xml".to_string(), styles.into_bytes()),
        (
            "word/fontTable.xml".to_string(),
            font_table_xml.into_bytes(),
        ),
    ])
}

fn build_pptx(
    headings: i64,
    tables: i64,
    images: i64,
    formulas: i64,
    fonts: &[String],
) -> Vec<u8> {
    let ns = declare(&[
        ("p", "http://schemas.openxmlformats.org/presentationml/2006/main"),
        ("a", "http://schemas.openxmlformats.org/drawingml/2006/main"),
    ]);
    let mut shapes = String::new();
    for _ in 0..headings {
        shapes.push_str(
            "<p:sp><p:nvSpPr><p:nvPr><p:ph type=\"title\"/></p:nvPr></p:nvSpPr></p:sp>",
        );
    }
    for _ in 0..tables {
        shapes.push_str(
            "<p:graphicFrame><a:tbl><a:tr><a:tc/></a:tr></a:tbl></p:graphicFrame>",
        );
    }
    for _ in 0..images {
        shapes.push_str("<p:pic/>");
    }
    for _ in 0..formulas {
        shapes.push_str("<p:graphicFrame><p:oleObj/></p:graphicFrame>");
    }
    for name in fonts {
        shapes.push_str(&format!(
            "<p:sp><a:rPr><a:latin typeface=\"{}\"/></a:rPr></p:sp>",
            name
        ));
    }
    let slide = format!(
        "<?xml version=\"1.0\"?><p:sld {}><p:cSld><p:spTree>{}</p:spTree></p:cSld></p:sld>",
        ns, shapes
    );
    zipped(vec![(
        "ppt/slides/slide1.xml".to_string(),
        slide.into_bytes(),
    )])
}

fn build_xlsx(formulas: i64, tables: i64, images: i64, fonts: &[String]) -> Vec<u8> {
    let ns_main = declare(&[("m", "http://schemas.openxmlformats.org/spreadsheetml/2006/main")]);
    let ns_draw = declare(&[(
        "xdr",
        "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing",
    )]);
    let mut cells = String::new();
    for _ in 0..formulas {
        cells.push_str("<row><c><f>1+1</f><v>2</v></c></row>");
    }
    let font_nodes: String = fonts
        .iter()
        .map(|name| format!("<font><name val=\"{}\"/></font>", name))
        .collect();
    let mut members: Vec<(String, Vec<u8>)> = vec![
        (
            "xl/workbook.xml".to_string(),
            format!(
                "<workbook {}><sheets><sheet name=\"Sheet1\"/></sheets></workbook>",
                ns_main
            )
            .into_bytes(),
        ),
        (
            "xl/worksheets/sheet1.xml".to_string(),
            format!(
                "<worksheet {}><sheetData>{}</sheetData></worksheet>",
                ns_main, cells
            )
            .into_bytes(),
        ),
        (
            "xl/styles.xml".to_string(),
            format!(
                "<styleSheet {}><fonts>{}</fonts></styleSheet>",
                ns_main, font_nodes
            )
            .into_bytes(),
        ),
        (
            "xl/drawings/drawing1.xml".to_string(),
            format!(
                "<xdr:wsDr {}>{}</xdr:wsDr>",
                ns_draw,
                "<xdr:pic/>".repeat(images.max(0) as usize)
            )
            .into_bytes(),
        ),
    ];
    for index in 0..tables {
        members.push((
            format!("xl/tables/table{}.xml", index + 1),
            format!(
                "<table {} id=\"{}\" name=\"T{}\"/>",
                ns_main,
                index + 1,
                index + 1
            )
            .into_bytes(),
        ));
    }
    zipped(members)
}

fn expected_features(
    _kind: &str,
    headings: i64,
    tables: i64,
    images: i64,
    formulas: i64,
    fonts: &[String],
) -> Features {
    let set: BTreeSet<String> = fonts.iter().cloned().collect();
    Features {
        headings,
        tables,
        images,
        formulas,
        fonts: set.into_iter().collect(),
    }
}

// ---------------------------------------------------------------------------
// ix_report
// ---------------------------------------------------------------------------

fn count_losses(
    source: &Features,
    converted: &Features,
    decisions: &[Value],
) -> Vec<Value> {
    let mut losses: Vec<Value> = Vec::new();
    for name in COUNT_FEATURES {
        let before = source.count(name);
        let after = converted.count(name);
        if before > after {
            let mut map = Map::new();
            map_insert(&mut map, "feature", Value::String(name.to_string()));
            map_insert(&mut map, "type", Value::String("count".to_string()));
            map_insert(&mut map, "source", number_from_i64(before));
            map_insert(&mut map, "converted", number_from_i64(after));
            map_insert(&mut map, "delta", number_from_i64(after - before));
            map_insert(
                &mut map,
                "severity",
                Value::String(if after == 0 { "dropped" } else { "partial" }.to_string()),
            );
            losses.push(Value::Object(map));
        }
    }
    let converted_fonts: BTreeSet<String> = converted.fonts.iter().cloned().collect();
    let mut by_name: BTreeMap<String, &Value> = BTreeMap::new();
    for d in decisions {
        let font = d.get("font").and_then(|v| v.as_str()).unwrap_or("");
        by_name.insert(font.to_string(), d);
    }
    let source_fonts: BTreeSet<String> = source.fonts.iter().cloned().collect();
    for font in source_fonts.difference(&converted_fonts) {
        let decision = match by_name.get(font) {
            Some(d) => Value::clone(*d),
            None => Value::Object(Map::new()),
        };
        let fallback = decision.get("fallback").cloned().unwrap_or(Value::Null);
        let fallback_str = fallback.as_str().unwrap_or("");
        let warning = decision
            .get("warning")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let documented = warning
            && !fallback_str.is_empty()
            && converted_fonts.contains(fallback_str);
        let strategy = decision
            .get("strategy")
            .and_then(|v| v.as_str())
            .unwrap_or("none");
        let mut map = Map::new();
        map_insert(&mut map, "feature", Value::String("fonts".to_string()));
        map_insert(&mut map, "type", Value::String("font".to_string()));
        map_insert(&mut map, "font", Value::String(String::clone(font)));
        map_insert(&mut map, "source", Value::String("present".to_string()));
        map_insert(&mut map, "converted", Value::String("absent".to_string()));
        map_insert(&mut map, "fallback", fallback);
        map_insert(&mut map, "strategy", Value::String(strategy.to_string()));
        map_insert(&mut map, "documented", Value::Bool(documented));
        losses.push(Value::Object(map));
    }
    losses
}

fn compute_gate(source: &Features, converted: &Features, decisions: &[Value]) -> Value {
    let mut failures: Vec<Value> = Vec::new();
    let mut warnings: Vec<Value> = Vec::new();
    let mut checks: Vec<Value> = Vec::new();
    for name in COUNT_FEATURES {
        let before = source.count(name);
        let after = converted.count(name);
        if before > 0 && after == 0 {
            let mut fmap = Map::new();
            map_insert(&mut fmap, "feature", Value::String(name.to_string()));
            map_insert(&mut fmap, "reason", Value::String("silent-drop".to_string()));
            map_insert(&mut fmap, "source", number_from_i64(before));
            map_insert(&mut fmap, "converted", number_from_i64(after));
            failures.push(Value::Object(fmap));
            let mut cmap = Map::new();
            map_insert(&mut cmap, "feature", Value::String(name.to_string()));
            map_insert(&mut cmap, "status", Value::String("FAIL".to_string()));
            checks.push(Value::Object(cmap));
        } else if before > after {
            let mut wmap = Map::new();
            map_insert(&mut wmap, "feature", Value::String(name.to_string()));
            map_insert(&mut wmap, "reason", Value::String("partial-loss".to_string()));
            map_insert(&mut wmap, "source", number_from_i64(before));
            map_insert(&mut wmap, "converted", number_from_i64(after));
            warnings.push(Value::Object(wmap));
            let mut cmap = Map::new();
            map_insert(&mut cmap, "feature", Value::String(name.to_string()));
            map_insert(&mut cmap, "status", Value::String("WARN".to_string()));
            checks.push(Value::Object(cmap));
        } else {
            let mut cmap = Map::new();
            map_insert(&mut cmap, "feature", Value::String(name.to_string()));
            map_insert(&mut cmap, "status", Value::String("OK".to_string()));
            checks.push(Value::Object(cmap));
        }
    }
    let converted_fonts: BTreeSet<String> = converted.fonts.iter().cloned().collect();
    let mut by_name: BTreeMap<String, &Value> = BTreeMap::new();
    for d in decisions {
        let font = d.get("font").and_then(|v| v.as_str()).unwrap_or("");
        by_name.insert(font.to_string(), d);
    }
    let source_fonts: BTreeSet<String> = source.fonts.iter().cloned().collect();
    for font in source_fonts.difference(&converted_fonts) {
        let decision = match by_name.get(font) {
            Some(d) => Value::clone(*d),
            None => Value::Object(Map::new()),
        };
        let fallback = decision.get("fallback").cloned().unwrap_or(Value::Null);
        let fallback_str = fallback.as_str().unwrap_or("");
        let warning = decision
            .get("warning")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let documented = warning
            && !fallback_str.is_empty()
            && converted_fonts.contains(fallback_str);
        let strategy = decision
            .get("strategy")
            .and_then(|v| v.as_str())
            .unwrap_or("none");
        if documented {
            let mut wmap = Map::new();
            map_insert(&mut wmap, "feature", Value::String("fonts".to_string()));
            map_insert(&mut wmap, "font", Value::String(String::clone(font)));
            map_insert(
                &mut wmap,
                "reason",
                Value::String("documented-substitution".to_string()),
            );
            map_insert(&mut wmap, "fallback", fallback);
            map_insert(&mut wmap, "strategy", Value::String(strategy.to_string()));
            warnings.push(Value::Object(wmap));
            let mut cmap = Map::new();
            map_insert(&mut cmap, "feature", Value::String("fonts".to_string()));
            map_insert(&mut cmap, "font", Value::String(String::clone(font)));
            map_insert(&mut cmap, "status", Value::String("WARN".to_string()));
            checks.push(Value::Object(cmap));
        } else {
            let mut fmap = Map::new();
            map_insert(&mut fmap, "feature", Value::String("fonts".to_string()));
            map_insert(&mut fmap, "font", Value::String(String::clone(font)));
            map_insert(&mut fmap, "reason", Value::String("silent-drop".to_string()));
            map_insert(&mut fmap, "fallback", fallback);
            map_insert(&mut fmap, "strategy", Value::String(strategy.to_string()));
            failures.push(Value::Object(fmap));
            let mut cmap = Map::new();
            map_insert(&mut cmap, "feature", Value::String("fonts".to_string()));
            map_insert(&mut cmap, "font", Value::String(String::clone(font)));
            map_insert(&mut cmap, "status", Value::String("FAIL".to_string()));
            checks.push(Value::Object(cmap));
        }
    }
    let mut gate = Map::new();
    map_insert(&mut gate, "passed", Value::Bool(failures.is_empty()));
    map_insert(
        &mut gate,
        "required_features",
        Value::Array(
            COUNT_FEATURES
                .iter()
                .map(|f| Value::String((*f).to_string()))
                .collect(),
        ),
    );
    map_insert(&mut gate, "failures", Value::Array(failures));
    map_insert(&mut gate, "warnings", Value::Array(warnings));
    map_insert(&mut gate, "checks", Value::Array(checks));
    Value::Object(gate)
}

fn build_report(
    source_extract: &Extracted,
    converted_extract: &Extracted,
    source_name: &str,
    converted_name: &str,
    synthetic_only: bool,
) -> Value {
    let source = &source_extract.features;
    let converted = &converted_extract.features;
    let decisions = decide_all(&source.fonts);
    let losses = count_losses(source, converted, &decisions);
    let gate = compute_gate(source, converted, &decisions);
    let mut source_obj = Map::new();
    map_insert(
        &mut source_obj,
        "name",
        Value::String(source_name.to_string()),
    );
    map_insert(
        &mut source_obj,
        "kind",
        Value::String(source_extract.kind.clone()),
    );
    map_insert(&mut source_obj, "features", source.to_value());
    let mut converted_obj = Map::new();
    map_insert(
        &mut converted_obj,
        "name",
        Value::String(converted_name.to_string()),
    );
    map_insert(
        &mut converted_obj,
        "kind",
        Value::String(converted_extract.kind.clone()),
    );
    map_insert(&mut converted_obj, "features", converted.to_value());
    let mut report = Map::new();
    map_insert(&mut report, "schema", Value::String(SCHEMA.to_string()));
    map_insert(&mut report, "issue", number_from_i64(ISSUE));
    map_insert(&mut report, "generator", Value::String(GENERATOR.to_string()));
    map_insert(
        &mut report,
        "synthetic_only",
        Value::Bool(synthetic_only),
    );
    map_insert(&mut report, "source", Value::Object(source_obj));
    map_insert(&mut report, "converted", Value::Object(converted_obj));
    map_insert(&mut report, "losses", Value::Array(losses));
    map_insert(
        &mut report,
        "font_decisions",
        Value::Array(decisions),
    );
    map_insert(&mut report, "gate", gate);
    Value::Object(report)
}

fn render_json(report: &Value) -> String {
    let mut s = json_pretty(report);
    s.push('\n');
    s
}

fn features_from_value(entry: &Value) -> Result<Features, String> {
    let features = entry
        .get("features")
        .ok_or_else(|| "missing features".to_string())?;
    if !features.is_object() {
        return Err("features must be an object".to_string());
    }
    let get_count = |name: &str| -> Result<i64, String> {
        let v = features
            .get(name)
            .ok_or_else(|| format!("missing feature {}", name))?;
        if let Some(b) = v.as_bool() {
            return Ok(if b { 1 } else { 0 });
        }
        if let Some(i) = v.as_i64() {
            if i < 0 {
                return Err(format!("feature {} must be a non-negative int", name));
            }
            return Ok(i);
        }
        Err(format!("feature {} must be a non-negative int", name))
    };
    let headings = get_count("headings")?;
    let tables = get_count("tables")?;
    let images = get_count("images")?;
    let formulas = get_count("formulas")?;
    let fonts_val = features
        .get("fonts")
        .ok_or_else(|| "missing fonts".to_string())?;
    let arr = fonts_val
        .as_array()
        .ok_or_else(|| "feature fonts must be a list".to_string())?;
    let mut fonts = Vec::new();
    for item in arr {
        if let Some(s) = item.as_str() {
            fonts.push(s.to_string());
        }
    }
    Ok(Features {
        headings,
        tables,
        images,
        formulas,
        fonts,
    })
}

struct ValidateResult {
    ok: bool,
    errors: Vec<String>,
    gate: Option<Value>,
}

fn validate_report(report: &Value) -> ValidateResult {
    let shape = (|| -> Result<(Features, Features), ()> {
        if !report.is_object() {
            return Err(());
        }
        if report.get("schema").and_then(|v| v.as_str()) != Some(SCHEMA) {
            return Err(());
        }
        let source_entry = report.get("source").ok_or(())?;
        let converted_entry = report.get("converted").ok_or(())?;
        if !source_entry.is_object() || !converted_entry.is_object() {
            return Err(());
        }
        let source = features_from_value(source_entry).map_err(|_| ())?;
        let converted = features_from_value(converted_entry).map_err(|_| ())?;
        for key in ["losses", "font_decisions", "gate"] {
            match report.get(key) {
                Some(v) if v.is_array() || v.is_object() => {}
                _ => return Err(()),
            }
        }
        if !report
            .get("gate")
            .map(|v| v.is_object())
            .unwrap_or(false)
        {
            return Err(());
        }
        Ok((source, converted))
    })();
    let (source, converted) = match shape {
        Ok(v) => v,
        Err(()) => {
            return ValidateResult {
                ok: false,
                errors: vec!["invalid schema or feature vectors".to_string()],
                gate: None,
            }
        }
    };
    let decisions = decide_all(&source.fonts);
    let losses = count_losses(&source, &converted, &decisions);
    let gate = compute_gate(&source, &converted, &decisions);
    let mut errors = Vec::new();
    let stored_losses = report.get("losses").cloned().unwrap_or(Value::Null);
    if !json_equals(&stored_losses, &Value::Array(losses)) {
        errors.push("losses do not match recomputed structural losses".to_string());
    }
    let stored_decisions = report
        .get("font_decisions")
        .cloned()
        .unwrap_or(Value::Null);
    if !json_equals(&stored_decisions, &Value::Array(decisions)) {
        errors.push("font_decisions do not match recomputed decisions".to_string());
    }
    let stored_gate = report.get("gate").cloned().unwrap_or(Value::Null);
    if !json_equals(&stored_gate, &gate) {
        errors.push("gate does not match recomputed verdict".to_string());
    }
    ValidateResult {
        ok: errors.is_empty(),
        errors,
        gate: Some(gate),
    }
}

// ---------------------------------------------------------------------------
// self-test + CLI
// ---------------------------------------------------------------------------

fn check_result(results: &mut Vec<bool>, name: &str, condition: bool, detail: &str) {
    let verdict = if condition { "PASS" } else { "FAIL" };
    if detail.is_empty() {
        println!("[{}] {}", verdict, name);
    } else {
        println!("[{}] {} - {}", verdict, name, detail);
    }
    results.push(condition);
}

fn decision_python_repr(d: &Value) -> String {
    let font = d.get("font").and_then(|v| v.as_str()).unwrap_or("");
    let status = d.get("status").and_then(|v| v.as_str()).unwrap_or("");
    let fallback = match d.get("fallback") {
        Some(Value::String(s)) => python_repr_str(s),
        _ => "None".to_string(),
    };
    let strategy = d.get("strategy").and_then(|v| v.as_str()).unwrap_or("");
    let warning = d
        .get("warning")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let compatible = d
        .get("compatible")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let reason = d.get("reason").and_then(|v| v.as_str()).unwrap_or("");
    format!(
        "{{'font': {}, 'status': {}, 'fallback': {}, 'strategy': {}, 'warning': {}, 'compatible': {}, 'reason': {}}}",
        python_repr_str(font),
        python_repr_str(status),
        fallback,
        python_repr_str(strategy),
        if warning { "True" } else { "False" },
        if compatible { "True" } else { "False" },
        python_repr_str(reason)
    )
}

fn str_list(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_string()).collect()
}

fn build_fixture_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(path, bytes).map_err(|e| e.to_string())
}

fn temp_path(root: &Path, name: &str) -> PathBuf {
    root.join(name)
}

fn extract_matches(extracted: &Result<Extracted, String>, expected: &Features, kind: &str) -> bool {
    match extracted {
        Ok(e) => e.kind.as_str() == kind && e.features == *expected,
        Err(_) => false,
    }
}

fn self_test() -> bool {
    let base = Path::new(SELF_TEST_DIR);
    let root = match unique_temp_dir(base, "interop-") {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: cannot create fixture dir: {}", e);
            return false;
        }
    };
    let mut results: Vec<bool> = Vec::new();
    let fonts_doc = str_list(&["Calibri", "Arial"]);
    let fonts_one = str_list(&["Calibri"]);
    let docx_bytes = build_docx(3, 2, 1, 4, &fonts_doc);
    let docx = temp_path(&root, "source.docx");
    let _ = build_fixture_file(&docx, &docx_bytes);
    let pptx_bytes = build_pptx(1, 2, 3, 1, &fonts_one);
    let pptx = temp_path(&root, "source.pptx");
    let _ = build_fixture_file(&pptx, &pptx_bytes);
    let xlsx_bytes = build_xlsx(5, 2, 1, &fonts_doc);
    let xlsx = temp_path(&root, "source.xlsx");
    let _ = build_fixture_file(&xlsx, &xlsx_bytes);

    let doc_expected = expected_features("docx", 3, 2, 1, 4, &fonts_doc);
    let doc_extracted = extract(&docx);
    let doc_detail = match &doc_extracted {
        Ok(e) => e.features.python_repr(),
        Err(_) => "{}".to_string(),
    };
    check_result(
        &mut results,
        "extract docx feature vector",
        extract_matches(&doc_extracted, &doc_expected, "docx"),
        &doc_detail,
    );
    let pptx_expected = expected_features("pptx", 1, 2, 3, 1, &fonts_one);
    check_result(
        &mut results,
        "extract pptx feature vector",
        extract_matches(&extract(&pptx), &pptx_expected, "pptx"),
        "",
    );
    let xlsx_expected = expected_features("xlsx", 0, 2, 1, 5, &fonts_doc);
    check_result(
        &mut results,
        "extract xlsx feature vector",
        extract_matches(&extract(&xlsx), &xlsx_expected, "xlsx"),
        "",
    );
    check_result(
        &mut results,
        "fixtures are deterministic",
        build_docx(3, 2, 1, 4, &fonts_doc) == docx_bytes,
        "",
    );

    let doc_ext = match extract(&docx) {
        Ok(e) => e,
        Err(_) => {
            println!("fixtures: {}", root.display());
            return false;
        }
    };
    let identical = build_report(
        &doc_ext,
        &doc_ext,
        "source.docx",
        "converted.docx",
        true,
    );
    let gate_passed = |r: &Value| {
        r.get("gate")
            .and_then(|g| g.get("passed"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    };
    let losses_len = |r: &Value| {
        r.get("losses")
            .and_then(|l| l.as_array())
            .map(|a| a.len())
            .unwrap_or(0)
    };
    let failures_len = |r: &Value| {
        r.get("gate")
            .and_then(|g| g.get("failures"))
            .and_then(|l| l.as_array())
            .map(|a| a.len())
            .unwrap_or(0)
    };
    check_result(
        &mut results,
        "identical conversion passes",
        gate_passed(&identical) && losses_len(&identical) == 0 && failures_len(&identical) == 0,
        "",
    );

    let stripped_bytes = build_docx(0, 0, 0, 0, &fonts_doc);
    let stripped = temp_path(&root, "stripped.docx");
    let _ = build_fixture_file(&stripped, &stripped_bytes);
    let stripped_ext = extract(&stripped);
    let dropped = match stripped_ext {
        Ok(e) => build_report(&doc_ext, &e, "source.docx", "stripped.docx", true),
        Err(_) => Value::Null,
    };
    check_result(
        &mut results,
        "dropped count features fail gate",
        !gate_passed(&dropped) && failures_len(&dropped) == 4,
        &format!("failures={}", failures_len(&dropped)),
    );
    let mut severities: BTreeSet<String> = BTreeSet::new();
    if let Some(losses) = dropped.get("losses").and_then(|v| v.as_array()) {
        for item in losses {
            if item.get("type").and_then(|v| v.as_str()) == Some("count") {
                if let Some(sev) = item.get("severity").and_then(|v| v.as_str()) {
                    severities.insert(sev.to_string());
                }
            }
        }
    }
    check_result(
        &mut results,
        "losses record dropped severity",
        severities.len() == 1 && severities.contains("dropped"),
        "",
    );

    let partial_bytes = build_docx(1, 2, 1, 4, &fonts_doc);
    let partial_doc = temp_path(&root, "partial.docx");
    let _ = build_fixture_file(&partial_doc, &partial_bytes);
    let partial = match extract(&partial_doc) {
        Ok(e) => build_report(&doc_ext, &e, "source.docx", "partial.docx", true),
        Err(_) => Value::Null,
    };
    let has_warning_reason = |r: &Value, reason: &str| {
        r.get("gate")
            .and_then(|g| g.get("warnings"))
            .and_then(|w| w.as_array())
            .map(|arr| {
                arr.iter()
                    .any(|item| item.get("reason").and_then(|v| v.as_str()) == Some(reason))
            })
            .unwrap_or(false)
    };
    check_result(
        &mut results,
        "partial loss warns but passes",
        gate_passed(&partial) && has_warning_reason(&partial, "partial-loss"),
        "",
    );

    let calbri_bytes = build_docx(3, 2, 1, 4, &str_list(&["Calibri"]));
    let calbri = temp_path(&root, "calibri.docx");
    let _ = build_fixture_file(&calbri, &calbri_bytes);
    let carlito_bytes = build_docx(3, 2, 1, 4, &str_list(&["Carlito"]));
    let carlito = temp_path(&root, "carlito.docx");
    let _ = build_fixture_file(&carlito, &carlito_bytes);
    let substituted = match (extract(&calbri), extract(&carlito)) {
        (Ok(a), Ok(b)) => build_report(&a, &b, "calibri.docx", "carlito.docx", true),
        _ => Value::Null,
    };
    let decision = substituted
        .get("font_decisions")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .cloned()
        .unwrap_or(Value::Null);
    let dec_status = decision.get("status").and_then(|v| v.as_str()).unwrap_or("");
    let dec_fallback = decision
        .get("fallback")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let dec_strategy = decision
        .get("strategy")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let dec_compatible = decision
        .get("compatible")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let dec_warning = decision
        .get("warning")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    check_result(
        &mut results,
        "metric-compatible fallback decision",
        dec_status == "substituted"
            && dec_fallback == "Carlito"
            && dec_strategy == "metric-compatible"
            && dec_compatible
            && dec_warning,
        &decision_python_repr(&decision),
    );
    check_result(
        &mut results,
        "documented substitution is a WARN not FAIL",
        gate_passed(&substituted)
            && has_warning_reason(&substituted, "documented-substitution"),
        "",
    );

    let wingdings_bytes = build_docx(3, 2, 1, 4, &str_list(&["Wingdings"]));
    let wingdings = temp_path(&root, "wingdings.docx");
    let _ = build_fixture_file(&wingdings, &wingdings_bytes);
    let none_bytes = build_docx(3, 2, 1, 4, &[]);
    let none_fonts = temp_path(&root, "none.docx");
    let _ = build_fixture_file(&none_fonts, &none_bytes);
    let unresolved = match (extract(&wingdings), extract(&none_fonts)) {
        (Ok(a), Ok(b)) => build_report(&a, &b, "wingdings.docx", "none.docx", true),
        _ => Value::Null,
    };
    let has_failure_reason = |r: &Value, reason: &str| {
        r.get("gate")
            .and_then(|g| g.get("failures"))
            .and_then(|w| w.as_array())
            .map(|arr| {
                arr.iter()
                    .any(|item| item.get("reason").and_then(|v| v.as_str()) == Some(reason))
            })
            .unwrap_or(false)
    };
    check_result(
        &mut results,
        "unresolved font drop fails gate",
        !gate_passed(&unresolved) && has_failure_reason(&unresolved, "silent-drop"),
        "",
    );

    let verdana_bytes = build_docx(3, 2, 1, 4, &str_list(&["Verdana"]));
    let verdana = temp_path(&root, "verdana.docx");
    let _ = build_fixture_file(&verdana, &verdana_bytes);
    let dejavu_bytes = build_docx(3, 2, 1, 4, &str_list(&["DejaVu Sans"]));
    let dejavu = temp_path(&root, "dejavu.docx");
    let _ = build_fixture_file(&dejavu, &dejavu_bytes);
    let approx = match (extract(&verdana), extract(&dejavu)) {
        (Ok(a), Ok(b)) => build_report(&a, &b, "verdana.docx", "dejavu.docx", true),
        _ => Value::Null,
    };
    let approx_decision = approx
        .get("font_decisions")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .cloned()
        .unwrap_or(Value::Null);
    check_result(
        &mut results,
        "approximate fallback is documented WARN",
        approx_decision.get("strategy").and_then(|v| v.as_str()) == Some("approximate")
            && approx_decision
                .get("compatible")
                .and_then(|v| v.as_bool())
                == Some(false)
            && gate_passed(&approx),
        "",
    );

    let again = build_report(
        &doc_ext,
        &doc_ext,
        "source.docx",
        "converted.docx",
        true,
    );
    check_result(
        &mut results,
        "report json is deterministic",
        render_json(&identical) == render_json(&again),
        "",
    );

    let ok_report = validate_report(&identical);
    let ok_drop = validate_report(&dropped);
    let ok_gate_passed = ok_report
        .gate
        .as_ref()
        .and_then(|g| g.get("passed"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    check_result(
        &mut results,
        "validator accepts a valid report",
        ok_report.ok && ok_gate_passed && ok_drop.ok,
        "",
    );
    let tampered = match serde_json::from_str::<Value>(&render_json(&identical)) {
        Ok(mut v) => {
            if let Some(gate_val) = v.get_mut("gate") {
                if let Some(gate) = gate_val.as_object_mut() {
                    let newval = match gate.get("passed").and_then(|p| p.as_bool()) {
                        Some(b) => !b,
                        None => true,
                    };
                    gate.insert("passed".to_string(), Value::Bool(newval));
                }
            }
            v
        }
        Err(_) => Value::Null,
    };
    let tamper_res = validate_report(&tampered);
    check_result(
        &mut results,
        "validator rejects tampered gate",
        !tamper_res.ok && !tamper_res.errors.is_empty(),
        "",
    );
    let bad = match serde_json::from_str::<Value>(&render_json(&identical)) {
        Ok(mut v) => {
            if let Some(obj) = v.as_object_mut() {
                obj.insert("schema".to_string(), Value::String("other/9".to_string()));
            }
            v
        }
        Err(_) => Value::Null,
    };
    let bad_res = validate_report(&bad);
    check_result(
        &mut results,
        "validator rejects bad schema",
        !bad_res.ok,
        "",
    );

    check_result(&mut results, "stdlib-only imports", stdlib_only(), "");
    println!("fixtures: {}", root.display());
    results.iter().all(|b| *b)
}

fn stdlib_only() -> bool {
    let sources = [
        ("bottest-interop.rs", include_str!("bottest-interop.rs")),
        (
            "bottest_support/mod.rs",
            include_str!("bottest_support/mod.rs"),
        ),
    ];
    let allowed = [
        "std", "core", "alloc", "serde_json", "regex", "toml", "url", "support", "crate", "super",
        "self",
    ];
    for (filename, text) in sources {
        for line in text.lines() {
            let trimmed = line.trim_start();
            let rest = if let Some(r) = trimmed.strip_prefix("use ") {
                r
            } else if let Some(r) = trimmed.strip_prefix("pub use ") {
                r
            } else if let Some(r) = trimmed.strip_prefix("extern crate ") {
                r
            } else {
                continue;
            };
            let root = rest
                .trim_start_matches("::")
                .split(|c: char| c == ':' || c == ';' || c == '{' || c == ' ')
                .next()
                .unwrap_or("");
            if !root.is_empty() && !allowed.contains(&root) {
                println!("  non-stdlib import in {}: {}", filename, root);
                return false;
            }
        }
    }
    true
}

fn report_gate(report: &Value) -> Option<&Value> {
    report.get("gate")
}

fn print_summary(report: &Value) {
    let gate = match report_gate(report) {
        Some(g) => g,
        None => return,
    };
    let losses = report
        .get("losses")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let dropped = losses
        .iter()
        .filter(|item| {
            item.get("type").and_then(|v| v.as_str()) == Some("count")
                && item.get("severity").and_then(|v| v.as_str()) == Some("dropped")
        })
        .count();
    let partial = losses
        .iter()
        .filter(|item| {
            item.get("type").and_then(|v| v.as_str()) == Some("count")
                && item.get("severity").and_then(|v| v.as_str()) == Some("partial")
        })
        .count();
    let fonts = losses
        .iter()
        .filter(|item| item.get("type").and_then(|v| v.as_str()) == Some("font"))
        .count();
    let passed = gate
        .get("passed")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let verdict = if passed { "PASS" } else { "FAIL" };
    let source = report.get("source").cloned().unwrap_or(Value::Null);
    let converted = report.get("converted").cloned().unwrap_or(Value::Null);
    println!(
        "source: {} ({})",
        source.get("name").and_then(|v| v.as_str()).unwrap_or(""),
        source.get("kind").and_then(|v| v.as_str()).unwrap_or("")
    );
    println!(
        "converted: {} ({})",
        converted.get("name").and_then(|v| v.as_str()).unwrap_or(""),
        converted.get("kind").and_then(|v| v.as_str()).unwrap_or("")
    );
    println!(
        "losses: {} (dropped={}, partial={}, missing_fonts={})",
        losses.len(),
        dropped,
        partial,
        fonts
    );
    let decisions_len = report
        .get("font_decisions")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    println!("font_decisions: {}", decisions_len);
    let failures = gate
        .get("failures")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let warnings = gate
        .get("warnings")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    println!(
        "gate: {} (failures={}, warnings={})",
        verdict,
        failures.len(),
        warnings.len()
    );
    for failure in &failures {
        println!(
            "  FAIL {}: {}",
            failure.get("feature").and_then(|v| v.as_str()).unwrap_or(""),
            failure.get("reason").and_then(|v| v.as_str()).unwrap_or("")
        );
    }
    for warning in &warnings {
        println!(
            "  WARN {}: {}",
            warning.get("feature").and_then(|v| v.as_str()).unwrap_or(""),
            warning.get("reason").and_then(|v| v.as_str()).unwrap_or("")
        );
    }
}

struct Opts {
    source: Option<String>,
    converted: Option<String>,
    json_path: Option<String>,
    validate: Option<String>,
    self_test: bool,
}

fn parser_error(message: &str) -> i32 {
    eprintln!("usage: bottest-interop [options]");
    eprintln!("error: {}", message);
    2
}

fn parse_args(args: &[String]) -> Result<Opts, i32> {
    let mut opts = Opts {
        source: None,
        converted: None,
        json_path: None,
        validate: None,
        self_test: false,
    };
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--self-test" {
            opts.self_test = true;
            i += 1;
            continue;
        }
        if arg == "-h" || arg == "--help" {
            println!("usage: bottest-interop --source FILE --converted FILE [--json PATH] | --validate REPORT | --self-test");
            return Err(-1);
        }
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) => (f, Some(v.to_string())),
            None => (arg.as_str(), None),
        };
        if matches!(flag, "--source" | "--converted" | "--json" | "--validate") {
            let value = match inline {
                Some(v) => {
                    i += 1;
                    v
                }
                None => {
                    if i + 1 >= args.len() {
                        return Err(parser_error(&format!(
                            "argument {}: expected one argument",
                            flag
                        )));
                    }
                    let v = args[i + 1].clone();
                    i += 2;
                    v
                }
            };
            match flag {
                "--source" => opts.source = Some(value),
                "--converted" => opts.converted = Some(value),
                "--json" => opts.json_path = Some(value),
                "--validate" => opts.validate = Some(value),
                _ => {}
            }
            continue;
        }
        return Err(parser_error(&format!("unrecognized arguments: {}", arg)));
    }
    Ok(opts)
}

fn load_report_file(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read report {}: {}", path.display(), e))?;
    serde_json::from_str::<Value>(&text)
        .map_err(|e| format!("cannot read report {}: {}", path.display(), e))
}

fn write_text_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    fs::write(path, text).map_err(|e| e.to_string())
}

fn run() -> i32 {
    let mut args: Vec<String> = env::args().skip(1).collect();
    if let Some(first) = args.first().cloned() {
        match first.as_str() {
            "self-test" | "self_test" => {
                args.remove(0);
                args.insert(0, "--self-test".to_string());
            }
            "validate" => {
                args.remove(0);
                if let Some(next) = args.first().cloned() {
                    if !next.starts_with('-') {
                        args.remove(0);
                        let mut repl = vec!["--validate".to_string(), next];
                        repl.extend(args.into_iter());
                        args = repl;
                    }
                }
            }
            "report"
            | "generate"
            | "compare"
            | "convert"
            | "interop"
            | "ix_extract"
            | "ix_fixtures"
            | "ix_fonts"
            | "ix_report" => {
                args.remove(0);
            }
            _ => {}
        }
    }
    let opts = match parse_args(&args) {
        Ok(o) => o,
        Err(-1) => return 0,
        Err(code) => return code,
    };
    if opts.self_test {
        return if self_test() { 0 } else { 1 };
    }
    if let Some(validate_path) = &opts.validate {
        let report = match load_report_file(Path::new(validate_path)) {
            Ok(r) => r,
            Err(msg) => {
                eprintln!("error: {}", msg);
                return 2;
            }
        };
        let res = validate_report(&report);
        if !res.ok {
            for error in &res.errors {
                eprintln!("error: {}", error);
            }
            return 2;
        }
        let gate = match res.gate {
            Some(g) => g,
            None => return 2,
        };
        let passed = gate
            .get("passed")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let verdict = if passed { "PASS" } else { "FAIL" };
        let failures = gate
            .get("failures")
            .and_then(|v| v.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        let warnings = gate
            .get("warnings")
            .and_then(|v| v.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        println!(
            "validation: OK; gate: {} (failures={}, warnings={})",
            verdict, failures, warnings
        );
        return if passed { 0 } else { 1 };
    }
    let source_path = match &opts.source {
        Some(v) => PathBuf::from(v.as_str()),
        None => {
            return parser_error(
                "--source and --converted are required (or --validate / --self-test)",
            )
        }
    };
    let converted_path = match &opts.converted {
        Some(v) => PathBuf::from(v.as_str()),
        None => {
            return parser_error(
                "--source and --converted are required (or --validate / --self-test)",
            )
        }
    };
    let source_extract = match extract(&source_path) {
        Ok(e) => e,
        Err(code) => {
            eprintln!("error: cannot extract features: {}", code);
            return 2;
        }
    };
    let converted_extract = match extract(&converted_path) {
        Ok(e) => e,
        Err(code) => {
            eprintln!("error: cannot extract features: {}", code);
            return 2;
        }
    };
    if source_extract.kind != converted_extract.kind {
        eprintln!(
            "error: source and converted kinds differ ({} vs {})",
            source_extract.kind, converted_extract.kind
        );
        return 2;
    }
    let source_name = source_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let converted_name = converted_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let report = build_report(
        &source_extract,
        &converted_extract,
        &source_name,
        &converted_name,
        false,
    );
    let text = render_json(&report);
    if let Some(json_path) = &opts.json_path {
        if let Err(e) = write_text_file(Path::new(json_path), &text) {
            eprintln!("error: cannot write report: {}", e);
            return 2;
        }
        print_summary(&report);
    } else {
        print!("{}", text);
    }
    let passed = report
        .get("gate")
        .and_then(|g| g.get("passed"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if passed {
        0
    } else {
        1
    }
}

fn main() {
    std::process::exit(run());
}
