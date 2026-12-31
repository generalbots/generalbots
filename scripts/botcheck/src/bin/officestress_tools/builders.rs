//! Synthetic OOXML / ODS / CSV content builders for officestress (#2531).

use crate::matrix::Config;
use crate::rng::PythonRandom;
use crate::zip::{adler32, crc32};

pub const VOCABULARY: [&str; 8] = [
    "alpha", "bravo", "delta", "echo", "foxtrot", "gamma", "lambda", "nova",
];
pub const MARKER: &str = "SYNTHETIC-OFFICESTRESS-GENERALBOTS-NOT-REAL-DATA";
pub const MARKER_PREFIX: &str = "OSF-";
pub const XLSX_SHEET_NAME: &str = "OFFICESTRESS";

pub fn marker(feature: &str) -> String {
    format!("{MARKER_PREFIX}{}-", feature.to_uppercase())
}

fn tag(feature: &str, index: i64) -> String {
    format!("<!-- {}{index} -->", marker(feature))
}

fn word(rng: &mut PythonRandom) -> String {
    rng.choice_word(&VOCABULARY)
}

fn num(rng: &mut PythonRandom) -> i64 {
    rng.randrange(1, 1_000_000)
}

fn xml(body: &str) -> Vec<u8> {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>");
    out.push_str(body);
    out.into_bytes()
}

struct BitWriter {
    bytes: Vec<u8>,
    current: u8,
    bits: u8,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            current: 0,
            bits: 0,
        }
    }

    fn push_bit(&mut self, bit: u8) {
        self.current |= bit << self.bits;
        self.bits += 1;
        if self.bits == 8 {
            self.bytes.push(self.current);
            self.current = 0;
            self.bits = 0;
        }
    }

    fn put_bits(&mut self, value: u32, count: u32) {
        for index in 0..count {
            self.push_bit(((value >> index) & 1) as u8);
        }
    }

    fn put_huffman(&mut self, code: u32, length: u32) {
        for index in (0..length).rev() {
            self.push_bit(((code >> index) & 1) as u8);
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.bytes.push(self.current);
        }
        self.bytes
    }
}

fn zlib_compress_fixed(raw: &[u8]) -> Vec<u8> {
    let mut writer = BitWriter::new();
    writer.put_bits(1, 1);
    writer.put_bits(1, 2);
    for byte in raw {
        let value = *byte as u32;
        if value < 144 {
            writer.put_huffman(0x30 + value, 8);
        } else {
            writer.put_huffman(0x190 + value - 144, 9);
        }
    }
    writer.put_huffman(0, 7);
    let deflate = writer.finish();
    let mut out = Vec::with_capacity(2 + deflate.len() + 4);
    out.push(0x78);
    out.push(0xda);
    out.extend_from_slice(&deflate);
    out.extend_from_slice(&adler32(raw).to_be_bytes());
    out
}

fn png_chunk(kind: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + data.len());
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(kind.len() + data.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
    out
}

fn png(rng: &mut PythonRandom) -> Vec<u8> {
    let mut raw = Vec::with_capacity(4);
    raw.push(0);
    for _ in 0..3 {
        raw.push(rng.randrange(0, 256) as u8);
    }
    let ihdr: [u8; 13] = [0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0];
    let mut out = Vec::new();
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n']);
    out.extend_from_slice(&png_chunk(b"IHDR", &ihdr));
    out.extend_from_slice(&png_chunk(b"IDAT", &zlib_compress_fixed(&raw)));
    out.extend_from_slice(&png_chunk(b"IEND", &[]));
    out
}

fn content_types_typed(overrides: &[(String, String)]) -> Vec<u8> {
    let mut parts = vec![
        "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">".to_string(),
        "<Default Extension=\"xml\" ContentType=\"application/xml\"/>".to_string(),
        "<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>".to_string(),
        "<Default Extension=\"png\" ContentType=\"image/png\"/>".to_string(),
        "<Default Extension=\"bin\" ContentType=\"application/octet-stream\"/>".to_string(),
    ];
    for (target, kind) in overrides {
        parts.push(format!(
            "<Override PartName=\"/{target}\" ContentType=\"{kind}\"/>"
        ));
    }
    parts.push("</Types>".to_string());
    xml(&parts.concat())
}

fn content_types(overrides: &[&str]) -> Vec<u8> {
    let typed: Vec<(String, String)> = overrides
        .iter()
        .map(|target| ((*target).to_string(), "application/xml".to_string()))
        .collect();
    content_types_typed(&typed)
}

fn rels_type(name: &str) -> String {
    format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/{name}")
}

fn relationships_with_root(
    extra: &[(String, String)],
    target: &str,
    root_type: &str,
) -> Vec<u8> {
    let mut entries = Vec::new();
    entries.push("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>".to_string());
    entries.push("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">".to_string());
    entries.push(format!(
        "<Relationship Id=\"rId1\" Type=\"{}\" Target=\"{target}\"/>",
        rels_type(root_type)
    ));
    for (index, (rel_type, rel_target)) in extra.iter().enumerate() {
        let id = index + 2;
        entries.push(format!(
            "<Relationship Id=\"rId{id}\" Type=\"{rel_type}\" Target=\"{rel_target}\"/>"
        ));
    }
    entries.push("</Relationships>".to_string());
    entries.concat().into_bytes()
}

fn relationships(extra: &[(String, String)], target: &str) -> Vec<u8> {
    relationships_with_root(extra, target, "officeDocument")
}

type Parts = Vec<(String, Vec<u8>)>;

fn docx(config: &Config) -> Parts {
    let mut rng = PythonRandom::new(config.seed);
    let mut body: Vec<String> = Vec::new();
    for index in 0..config.count("paragraphs") {
        let w = word(&mut rng);
        let n = num(&mut rng);
        body.push(format!(
            "<w:p>{}<w:r><w:t>{MARKER} {index} {w} {n}</w:t></w:r></w:p>",
            tag("paragraphs", index)
        ));
    }
    for index in 0..config.count("tables") {
        let mut rows = String::new();
        for row in 0..3 {
            let w = word(&mut rng);
            rows.push_str(&format!(
                "<w:tr><w:tc><w:p><w:r><w:t>{w}{index}{row}</w:t></w:r></w:p></w:tc></w:tr>"
            ));
        }
        body.push(format!("<w:tbl>{}{rows}</w:tbl>", tag("tables", index)));
    }
    for index in 0..config.count("tracking") {
        let w = word(&mut rng);
        body.push(format!(
            "<w:ins w:id=\"{index}\">{}<w:r><w:t>{w}</w:t></w:r></w:ins>",
            tag("tracking", index)
        ));
    }
    for index in 0..config.count("comments") {
        let w = word(&mut rng);
        body.push(format!(
            "<w:commentRangeStart w:id=\"{index}\"/><w:r><w:t>{w}</w:t></w:r><w:commentRangeEnd w:id=\"{index}\"/>"
        ));
    }
    for index in 0..config.count("images") {
        body.push(format!(
            "<w:r>{}<w:drawing><a:blip r:embed=\"rIdImg{index}\"/></w:drawing></w:r>",
            tag("images", index)
        ));
    }
    for index in 0..config.count("charts") {
        body.push(format!(
            "<w:r>{}<w:drawing><c:chart r:id=\"rIdChart{index}\"/></w:drawing></w:r>",
            tag("charts", index)
        ));
    }
    let document = xml(&format!(
        "<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{}</w:body></w:document>",
        body.concat()
    ));
    let mut extra: Vec<(String, String)> = Vec::new();
    if config.count("comments") > 0 {
        extra.push((rels_type("comments"), "comments.xml".to_string()));
    }
    for index in 0..config.count("images") {
        extra.push((rels_type("image"), format!("media/image{index}.png")));
    }
    for index in 0..config.count("charts") {
        extra.push((rels_type("chart"), format!("charts/chart{index}.xml")));
    }
    let mut parts: Parts = vec![
        ("[Content_Types].xml".to_string(), content_types(&["word/document.xml"])),
        ("_rels/.rels".to_string(), relationships(&[], "word/document.xml")),
        ("word/document.xml".to_string(), document),
    ];
    if config.count("comments") > 0 {
        let mut comments = String::new();
        for index in 0..config.count("comments") {
            let w = word(&mut rng);
            comments.push_str(&format!(
                "<w:comment w:id=\"{index}\">{}<w:p><w:r><w:t>{w}</w:t></w:r></w:p></w:comment>",
                tag("comments", index)
            ));
        }
        parts.push((
            "word/comments.xml".to_string(),
            xml(&format!(
                "<w:comments xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">{comments}</w:comments>"
            )),
        ));
    }
    for index in 0..config.count("charts") {
        parts.push((
            format!("word/charts/chart{index}.xml"),
            xml("<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart/></c:chartSpace>"),
        ));
    }
    for index in 0..config.count("images") {
        parts.push((format!("word/media/image{index}.png"), png(&mut rng)));
    }
    parts.push((
        "word/_rels/document.xml.rels".to_string(),
        relationships(&extra, "document.xml"),
    ));
    parts
}

fn xlsx(config: &Config) -> Parts {
    const CT_WORKBOOK: &str =
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";
    const CT_WORKSHEET: &str =
        "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml";
    const CT_SHARED_STRINGS: &str =
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml";
    const CT_TABLE: &str =
        "application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml";
    const CT_COMMENTS: &str =
        "application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml";
    const CT_DRAWING: &str =
        "application/vnd.openxmlformats-officedocument.drawing+xml";
    const CT_CHART: &str =
        "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";

    let mut rng = PythonRandom::new(config.seed);
    let formulas = config.count("formulas");
    let shared = config.count("shared_strings");
    let tables = config.count("tables");
    let comments = config.count("comments");
    let charts = config.count("charts");
    let images = config.count("images");
    let mut rows: Vec<String> = Vec::new();
    for row in 1..=config.units {
        let n = num(&mut rng);
        let mut cells = vec![format!(
            "<c r=\"A{row}\">{}<v>{n}</v></c>",
            tag("cells", row - 1)
        )];
        if row <= formulas {
            cells.push(format!(
                "<c r=\"B{row}\">{}<f>SUM(A1:A{row})</f><v>0</v></c>",
                tag("formulas", row - 1)
            ));
        }
        if row <= shared {
            cells.push(format!("<c r=\"C{row}\" t=\"s\"><v>{}</v></c>", row - 1));
        }
        let w = word(&mut rng);
        cells.push(format!(
            "<c r=\"D{row}\" t=\"inlineStr\"><is><t>{MARKER} {row} {w}</t></is></c>"
        ));
        rows.push(format!("<row r=\"{row}\">{}</row>", cells.concat()));
    }
    let sheet = xml(&format!(
        "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>{}</sheetData></worksheet>",
        rows.concat()
    ));
    let workbook = xml(&format!(
        "<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"{XLSX_SHEET_NAME}\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"
    ));
    let mut overrides: Vec<(String, String)> = vec![
        ("xl/workbook.xml".to_string(), CT_WORKBOOK.to_string()),
        (
            "xl/worksheets/sheet1.xml".to_string(),
            CT_WORKSHEET.to_string(),
        ),
    ];
    let mut extras: Vec<(String, String)> = Vec::new();
    let mut parts: Parts = vec![
        (
            "[Content_Types].xml".to_string(),
            Vec::new(),
        ),
        ("_rels/.rels".to_string(), relationships(&[], "xl/workbook.xml")),
        ("xl/workbook.xml".to_string(), workbook),
        ("xl/worksheets/sheet1.xml".to_string(), sheet),
    ];
    if shared > 0 {
        let mut items = String::new();
        for index in 0..shared {
            let w = word(&mut rng);
            items.push_str(&format!(
                "<si>{}<t>{MARKER} {index} {w}</t></si>",
                tag("shared_strings", index)
            ));
        }
        parts.push((
            "xl/sharedStrings.xml".to_string(),
            xml(&format!(
                "<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" count=\"{shared}\" uniqueCount=\"{shared}\">{items}</sst>"
            )),
        ));
        extras.push((
            rels_type("sharedStrings"),
            "sharedStrings.xml".to_string(),
        ));
        overrides.push((
            "xl/sharedStrings.xml".to_string(),
            CT_SHARED_STRINGS.to_string(),
        ));
    }
    for index in 0..tables {
        let target = format!("xl/tables/table{index}.xml");
        parts.push((
            target.clone(),
            xml(&format!(
                "<table xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" id=\"{}\" name=\"T{index}\" displayName=\"T{index}\" ref=\"A1:D{}\">{}<autoFilter ref=\"A1:D{}\"/><tableColumns count=\"4\"><tableColumn id=\"1\" name=\"A\"/><tableColumn id=\"2\" name=\"B\"/><tableColumn id=\"3\" name=\"C\"/><tableColumn id=\"4\" name=\"D\"/></tableColumns></table>",
                index + 1,
                config.units,
                tag("tables", index),
                config.units
            )),
        ));
        extras.push((
            rels_type("table"),
            format!("tables/table{index}.xml"),
        ));
        overrides.push((target, CT_TABLE.to_string()));
    }
    if comments > 0 {
        let mut notes = String::new();
        for index in 0..comments {
            let w = word(&mut rng);
            notes.push_str(&format!(
                "<comment ref=\"A{}\" authorId=\"0\">{}<text><t>{w}</t></text></comment>",
                index + 1,
                tag("comments", index)
            ));
        }
        parts.push((
            "xl/comments1.xml".to_string(),
            xml(&format!(
                "<comments xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><authors><author>officestress</author></authors><commentList>{notes}</commentList></comments>"
            )),
        ));
        extras.push((rels_type("comments"), "comments1.xml".to_string()));
        overrides.push(("xl/comments1.xml".to_string(), CT_COMMENTS.to_string()));
    }
    for index in 0..charts {
        let target = format!("xl/charts/chart{index}.xml");
        parts.push((
            target.clone(),
            xml(&format!(
                "<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">{}<c:chart/></c:chartSpace>",
                tag("charts", index)
            )),
        ));
        extras.push((
            rels_type("chart"),
            format!("charts/chart{index}.xml"),
        ));
        overrides.push((target, CT_CHART.to_string()));
    }
    for index in 0..images {
        let drawing_target = format!("xl/drawings/drawing{index}.xml");
        parts.push((
            drawing_target.clone(),
            xml(&format!(
                "<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\">{}</xdr:wsDr>",
                tag("images", index)
            )),
        ));
        parts.push((format!("xl/media/image{index}.png"), png(&mut rng)));
        extras.push((
            rels_type("drawing"),
            format!("drawings/drawing{index}.xml"),
        ));
        extras.push((
            rels_type("image"),
            format!("media/image{index}.png"),
        ));
        overrides.push((drawing_target, CT_DRAWING.to_string()));
    }
    parts[0].1 = content_types_typed(&overrides);
    parts.push((
        "xl/_rels/workbook.xml.rels".to_string(),
        relationships_with_root(&extras, "worksheets/sheet1.xml", "worksheet"),
    ));
    parts
}

fn pptx(config: &Config) -> Parts {
    let mut rng = PythonRandom::new(config.seed);
    let slides = config.count("slides");
    let mut slide_ids = String::new();
    for index in 0..slides {
        slide_ids.push_str(&format!(
            "<p:sldId id=\"{}\" r:id=\"rIdS{index}\"/>",
            256 + index
        ));
    }
    let presentation = xml(&format!(
        "<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><p:sldIdLst>{slide_ids}</p:sldIdLst></p:presentation>"
    ));
    let mut parts: Parts = vec![
        ("[Content_Types].xml".to_string(), content_types(&["ppt/presentation.xml"])),
        ("_rels/.rels".to_string(), relationships(&[], "ppt/presentation.xml")),
        ("ppt/presentation.xml".to_string(), presentation),
    ];
    let mut pres_rels: Vec<(String, String)> = Vec::new();
    for index in 0..slides {
        let mut shapes = vec![format!(
            "<p:sp>{}<p:nvSpPr><p:cNvPr id=\"1\" name=\"{MARKER}\"/></p:nvSpPr></p:sp>",
            tag("slides", index)
        )];
        for feature in ["tables", "images", "charts", "comments"] {
            if index < config.count(feature) {
                if feature == "images" {
                    shapes.push(format!(
                        "<p:pic>{}<p:blipFill><a:blip r:embed=\"rIdI{index}\"/></p:blipFill></p:pic>",
                        tag("images", index)
                    ));
                } else {
                    shapes.push(format!(
                        "<p:graphicFrame>{}<p:nvGraphicFramePr><p:cNvPr id=\"{}\" name=\"{MARKER}\"/></p:nvGraphicFramePr></p:graphicFrame>",
                        tag(feature, index),
                        index + 2
                    ));
                }
            }
        }
        let slide = xml(&format!(
            "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><p:cSld><p:spTree>{}</p:spTree></p:cSld></p:sld>",
            shapes.concat()
        ));
        parts.push((format!("ppt/slides/slide{index}.xml"), slide));
        pres_rels.push((rels_type("slide"), format!("slides/slide{index}.xml")));
    }
    if config.count("comments") > 0 {
        let mut authors = String::new();
        for index in 0..config.count("comments") {
            authors.push_str(&format!("<p:cmAuthor id=\"{index}\" name=\"{MARKER}\"/>"));
        }
        parts.push((
            "ppt/commentAuthors.xml".to_string(),
            xml(&format!(
                "<p:cmAuthorLst xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">{authors}</p:cmAuthorLst>"
            )),
        ));
    }
    for index in 0..config.count("charts") {
        parts.push((
            format!("ppt/charts/chart{index}.xml"),
            xml("<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart/></c:chartSpace>"),
        ));
    }
    for index in 0..config.count("images") {
        parts.push((format!("ppt/media/image{index}.png"), png(&mut rng)));
    }
    parts.push((
        "ppt/_rels/presentation.xml.rels".to_string(),
        relationships(&pres_rels, "presentation.xml"),
    ));
    parts
}

fn ods(config: &Config) -> Parts {
    let mut rng = PythonRandom::new(config.seed);
    let mut cells: Vec<String> = Vec::new();
    for row in 1..=config.units {
        let n = num(&mut rng);
        let mut row_cells = vec![format!(
            "<table:table-cell office:value-type=\"float\" office:value=\"{n}\">{}</table:table-cell>",
            tag("cells", row - 1)
        )];
        if row <= config.count("formulas") {
            row_cells.push(format!(
                "<table:table-cell table:formula=\"of:=SUM([.A1:.A{row}])\">{}</table:table-cell>",
                tag("formulas", row - 1)
            ));
        }
        cells.push(format!("<table:table-row>{}</table:table-row>", row_cells.concat()));
    }
    let content = xml(&format!(
        "<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\"><office:body><office:spreadsheet><table:table table:name=\"{MARKER}\">{}</table:table></office:spreadsheet></office:body></office:document-content>",
        cells.concat()
    ));
    vec![
        (
            "mimetype".to_string(),
            b"application/vnd.oasis.opendocument.spreadsheet".to_vec(),
        ),
        ("content.xml".to_string(), content),
    ]
}

pub fn build_parts(config: &Config) -> Result<Parts, String> {
    match config.kind.as_str() {
        "docx" => Ok(docx(config)),
        "xlsx" => Ok(xlsx(config)),
        "pptx" => Ok(pptx(config)),
        "ods" => Ok(ods(config)),
        other => Err(format!("kind '{other}' has no ZIP-based builder")),
    }
}

pub fn build_csv(config: &Config) -> Result<Vec<u8>, String> {
    let mut rng = PythonRandom::new(config.seed);
    let mut lines: Vec<String> = vec!["id,name,value,tag".to_string()];
    for index in 0..config.count("rows") {
        let w = word(&mut rng);
        let n = num(&mut rng);
        lines.push(format!(
            "{index},{MARKER} {index} {w},{n},{}{index}",
            marker("rows")
        ));
    }
    let mut blob = (lines.join("\n") + "\n").into_bytes();
    if blob.len() as i64 > config.target_bytes {
        return Err("CSV rows exceed the target size; lower --units".to_string());
    }
    let remainder = config.target_bytes - blob.len() as i64;
    let mut pieces: Vec<String> = Vec::new();
    let mut length: i64 = 0;
    while length < remainder {
        let w = word(&mut rng);
        length += w.len() as i64;
        pieces.push(w);
    }
    let filler = pieces.concat();
    let filler_bytes = filler.as_bytes();
    let take = remainder.min(filler_bytes.len() as i64) as usize;
    blob.extend_from_slice(&filler_bytes[..take]);
    Ok(blob)
}

pub fn verify_feature_counts(
    payloads: &[Vec<u8>],
    config: &Config,
) -> Result<Vec<(String, i64)>, String> {
    let haystack: Vec<u8> = payloads.concat();
    let mut found = Vec::new();
    for (feature, expected) in &config.counts {
        let needle = marker(feature).into_bytes();
        let actual = if needle.is_empty() {
            0
        } else {
            haystack
                .windows(needle.len())
                .filter(|window| *window == needle.as_slice())
                .count() as i64
        };
        if actual != *expected {
            return Err(format!(
                "feature {feature}: expected {expected} markers, found {actual}"
            ));
        }
        found.push((feature.clone(), actual));
    }
    Ok(found)
}
