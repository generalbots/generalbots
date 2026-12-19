use super::office_zip::make_zip_stored;

pub const XLSX_MIME: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
pub const DOCX_MIME: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
pub const PPTX_MIME: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.presentation";

#[derive(Clone, Debug)]
pub struct Exported {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
}

pub fn escape_xml(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

pub fn col_letter(mut index: usize) -> String {
    let mut out = String::new();
    loop {
        let letter = (b'A' + (index % 26) as u8) as char;
        out.insert(0, letter);
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }
    out
}

pub fn col_to_idx(letters: &str) -> usize {
    let mut n: usize = 0;
    for ch in letters.chars() {
        if ch.is_ascii_uppercase() {
            n = n * 26 + (ch as usize - 64);
        }
    }
    n.saturating_sub(1)
}

fn canonical_number(value: &str) -> Option<String> {
    let trimmed = value.trim();
    let parsed = match trimmed.parse::<f64>() {
        Ok(number) => number,
        Err(_) => return None,
    };
    if !parsed.is_finite() {
        return None;
    }
    let rendered = format!("{parsed}");
    if rendered == trimmed {
        Some(rendered)
    } else {
        None
    }
}

fn text_file(name: &str, content: String) -> (String, Vec<u8>) {
    (name.to_string(), content.into_bytes())
}

pub fn build_xlsx(rows: &[Vec<String>]) -> Exported {
    let mut shared: Vec<String> = Vec::new();
    let mut shared_index: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let mut rows_xml = String::new();
    for (ri, row) in rows.iter().enumerate() {
        let mut cells = String::new();
        for (ci, value) in row.iter().enumerate() {
            if value.is_empty() {
                continue;
            }
            let reference = format!("{}{}", col_letter(ci), ri + 1);
            match canonical_number(value) {
                Some(number) => {
                    cells.push_str(&format!(
                        "<c r=\"{reference}\"><v>{number}</v></c>"
                    ));
                }
                None => {
                    let index = match shared_index.get(value) {
                        Some(found) => *found,
                        None => {
                            let next = shared.len();
                            shared.push(value.clone());
                            shared_index.insert(value.clone(), next);
                            next
                        }
                    };
                    cells.push_str(&format!(
                        "<c r=\"{reference}\" t=\"s\"><v>{index}</v></c>"
                    ));
                }
            }
        }
        rows_xml.push_str(&format!("<row r=\"{}\">{cells}</row>", ri + 1));
    }
    let header = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
    let sheet_xml = format!(
        "{header}<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>{rows_xml}</sheetData></worksheet>"
    );
    let shared_xml = format!(
        "{header}<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" count=\"{0}\" uniqueCount=\"{0}\">{1}</sst>",
        shared.len(),
        shared
            .iter()
            .map(|entry| format!(
                "<si><t xml:space=\"preserve\">{}</t></si>",
                escape_xml(entry)
            ))
            .collect::<String>()
    );
    let workbook_xml = format!(
        "{header}<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"
    );
    let workbook_rels = format!(
        "{header}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>"
    );
    let root_rels = format!(
        "{header}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"
    );
    let content_types = format!(
        "{header}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/><Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml\"/></Types>"
    );
    let files = vec![
        text_file("[Content_Types].xml", content_types),
        text_file("_rels/.rels", root_rels),
        text_file("xl/workbook.xml", workbook_xml),
        text_file("xl/_rels/workbook.xml.rels", workbook_rels),
        text_file("xl/worksheets/sheet1.xml", sheet_xml),
        text_file("xl/sharedStrings.xml", shared_xml),
    ];
    Exported {
        bytes: make_zip_stored(&files),
        mime: XLSX_MIME,
    }
}

pub fn export_docx(blocks: &[(&str, &str)]) -> Exported {
    let header = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
    let mut paragraphs = String::new();
    for (tag, text) in blocks {
        let lower = tag.to_lowercase();
        let style = if let Some(rest) = lower.strip_prefix('h') {
            let mut chars = rest.chars();
            match (chars.next(), chars.next()) {
                (Some(digit), None) if digit.is_ascii_digit() => {
                    format!("Heading{digit}")
                }
                _ => "Normal".to_string(),
            }
        } else if lower == "blockquote" {
            "Quote".to_string()
        } else {
            "Normal".to_string()
        };
        paragraphs.push_str(&format!(
            "<w:p><w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
            escape_xml(text)
        ));
    }
    if paragraphs.is_empty() {
        paragraphs.push_str("<w:p><w:r><w:t xml:space=\"preserve\"></w:t></w:r></w:p>");
    }
    let document = format!(
        "{header}<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{paragraphs}</w:body></w:document>"
    );
    let content_types = format!(
        "{header}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"{DOCX_MIME}\"/></Types>"
    );
    let root_rels = format!(
        "{header}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>"
    );
    let files = vec![
        text_file("[Content_Types].xml", content_types),
        text_file("_rels/.rels", root_rels),
        text_file("word/document.xml", document),
    ];
    Exported {
        bytes: make_zip_stored(&files),
        mime: DOCX_MIME,
    }
}

pub fn export_doc(blocks: &[(&str, &str)]) -> String {
    let mut inner = String::new();
    for (tag, text) in blocks {
        let lower = tag.to_lowercase();
        inner.push_str(&format!("<{lower}>{text}</{lower}>"));
    }
    format!(
        "<!DOCTYPE html><html><head><meta charset='utf-8'></head><body><article>{inner}</article></body></html>"
    )
}

pub fn export_markdown(blocks: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (tag, text) in blocks {
        match tag.to_lowercase().as_str() {
            "h1" => out.push_str(&format!("# {text}\n\n")),
            "h2" => out.push_str(&format!("## {text}\n\n")),
            "h3" => out.push_str(&format!("### {text}\n\n")),
            "p" => out.push_str(&format!("{text}\n\n")),
            _ => out.push_str(text),
        }
    }
    out
}
