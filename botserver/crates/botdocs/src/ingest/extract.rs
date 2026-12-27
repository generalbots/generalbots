//! Offline extraction of legacy `.docx`, `.xlsx`, `.ods` and markdown into
//! normalized HTML/Markdown while keeping headings, tables and row provenance.

use std::io::{Cursor, Read};

use calamine::{open_workbook_from_rs, Data, Ods, Reader, Xls, Xlsb, Xlsx};
use serde::{Deserialize, Serialize};

use super::types::{Heading, SheetData, SheetRow};
use crate::utils_markdown::markdown_to_html;

const MAX_SHEET_ROWS: usize = 2_000;
const MAX_SHEET_COLUMNS: usize = 80;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawExtract {
    pub format: String,
    pub title: String,
    pub author: String,
    pub created: String,
    pub modified: String,
    pub html: String,
    pub markdown: String,
    pub text: String,
    pub headings: Vec<Heading>,
    pub sheets: Vec<SheetData>,
}

/// Extract one supported document by filename extension. Unsupported formats
/// are refused with a stable, non-secret message so the caller can archive them.
pub fn extract(path: &str, bytes: &[u8]) -> Result<RawExtract, String> {
    let extension = extension_of(path);
    let stem = file_stem(path);
    let mut raw = match extension.as_str() {
        "md" | "markdown" => extract_markdown(bytes),
        "docx" => extract_docx(bytes)?,
        "xlsx" | "xls" | "xlsb" | "ods" => extract_sheet(&extension, bytes)?,
        _ => return Err("unsupported-document-format".to_string()),
    };
    raw.format = extension;
    if raw.title.trim().is_empty() {
        raw.title = stem;
    }
    Ok(raw)
}

pub fn extension_of(path: &str) -> String {
    path.rsplit('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

pub fn file_stem(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rsplit_once('.') {
        Some((stem, _)) => stem.to_string(),
        None => name.to_string(),
    }
}

fn extract_markdown(bytes: &[u8]) -> RawExtract {
    let markdown = String::from_utf8_lossy(bytes).to_string();
    let html = markdown_to_html(&markdown);
    let headings = headings_from_markdown(&markdown);
    let text = strip_tags(&html);
    RawExtract {
        format: "md".to_string(),
        title: headings
            .first()
            .map(|heading| heading.text.clone())
            .unwrap_or_default(),
        author: String::new(),
        created: String::new(),
        modified: String::new(),
        html,
        markdown,
        text,
        headings,
        sheets: Vec::new(),
    }
}

fn extract_docx(bytes: &[u8]) -> Result<RawExtract, String> {
    let html = crate::storage::convert_docx_to_html(bytes)?;
    let markdown = crate::utils_markdown::html_to_markdown(&html);
    let headings = headings_from_html(&html);
    let (title, author, created, modified) = office_core_metadata(bytes);
    let text = strip_tags(&html);
    Ok(RawExtract {
        format: "docx".to_string(),
        title,
        author,
        created,
        modified,
        html,
        markdown,
        text,
        headings,
        sheets: Vec::new(),
    })
}

/// Reads `docProps/core.xml` from an OOXML/ODF package for provenance.
fn office_core_metadata(bytes: &[u8]) -> (String, String, String, String) {
    let mut archive = match zip::ZipArchive::new(Cursor::new(bytes)) {
        Ok(archive) => archive,
        Err(_) => return (String::new(), String::new(), String::new(), String::new()),
    };
    let mut xml = String::new();
    for name in ["docProps/core.xml", "meta.xml"] {
        if let Ok(mut entry) = archive.by_name(name) {
            let mut buffer = String::new();
            if entry.take(256 * 1024).read_to_string(&mut buffer).is_ok() {
                xml = buffer;
                break;
            }
        }
    }
    if xml.is_empty() {
        return (String::new(), String::new(), String::new(), String::new());
    }
    (
        xml_tag_text(&xml, "dc:title")
            .or_else(|| xml_tag_text(&xml, "title"))
            .unwrap_or_default(),
        xml_tag_text(&xml, "dc:creator")
            .or_else(|| xml_tag_text(&xml, "creator"))
            .unwrap_or_default(),
        xml_tag_text(&xml, "dcterms:created")
            .or_else(|| xml_tag_text(&xml, "creation-date"))
            .unwrap_or_default(),
        xml_tag_text(&xml, "dcterms:modified")
            .or_else(|| xml_tag_text(&xml, "date"))
            .unwrap_or_default(),
    )
}

fn xml_tag_text(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let start = xml.find(&open)?;
    let after_open = &xml[start..];
    let content_start = after_open.find('>')? + 1;
    let content = &after_open[content_start..];
    let close = format!("</{tag}>");
    let end = content.find(&close)?;
    let value = content[..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(unescape_xml(value))
    }
}

fn unescape_xml(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

macro_rules! read_sheets {
    ($workbook:expr) => {{
        let mut sheets = Vec::new();
        for name in $workbook.sheet_names().to_owned() {
            let Ok(range) = $workbook.worksheet_range(&name) else {
                continue;
            };
            let mut rows = Vec::new();
            for (offset, row) in range.rows().take(MAX_SHEET_ROWS).enumerate() {
                let cells: Vec<String> = row
                    .iter()
                    .take(MAX_SHEET_COLUMNS)
                    .map(cell_text)
                    .collect();
                if cells.iter().all(|cell| cell.trim().is_empty()) {
                    continue;
                }
                rows.push(SheetRow {
                    row: offset + 1,
                    cells,
                });
            }
            sheets.push(SheetData { name, rows });
        }
        sheets
    }};
}

fn extract_sheet(extension: &str, bytes: &[u8]) -> Result<RawExtract, String> {
    let cursor = Cursor::new(bytes);
    let sheets = match extension {
        "xls" => {
            let mut workbook: Xls<_> =
                open_workbook_from_rs(cursor).map_err(|error| format!("xls: {error}"))?;
            read_sheets!(workbook)
        }
        "xlsb" => {
            let mut workbook: Xlsb<_> =
                open_workbook_from_rs(cursor).map_err(|error| format!("xlsb: {error}"))?;
            read_sheets!(workbook)
        }
        "ods" => {
            let mut workbook: Ods<_> =
                open_workbook_from_rs(cursor).map_err(|error| format!("ods: {error}"))?;
            read_sheets!(workbook)
        }
        _ => {
            let mut workbook: Xlsx<_> =
                open_workbook_from_rs(cursor).map_err(|error| format!("xlsx: {error}"))?;
            read_sheets!(workbook)
        }
    };
    let (title, author, created, modified) = office_core_metadata(bytes);
    let mut html = String::new();
    let mut markdown = String::new();
    let mut plain = String::new();
    let mut headings = Vec::new();
    for sheet in &sheets {
        let escaped_name = crate::utils_format::html_escape(&sheet.name);
        headings.push(Heading {
            level: 2,
            text: sheet.name.clone(),
        });
        html.push_str(&format!(
            r#"<h2 data-sheet="{escaped_name}">{escaped_name}</h2><table data-sheet="{escaped_name}">"#
        ));
        markdown.push_str(&format!("## {}\n\n", sheet.name));
        for (index, row) in sheet.rows.iter().enumerate() {
            html.push_str(&format!(r#"<tr data-row="{}">"#, row.row));
            for cell in &row.cells {
                html.push_str(&format!("<td>{}</td>", crate::utils_format::html_escape(cell)));
            }
            html.push_str("</tr>");
            if index == 0 {
                markdown.push_str("| ");
                markdown.push_str(&row.cells.join(" | "));
                markdown.push_str(" |\n| --- |\n");
            } else {
                markdown.push_str("| ");
                markdown.push_str(&row.cells.join(" | "));
                markdown.push_str(" |\n");
            }
            plain.push_str(&row.cells.join(" "));
            plain.push('\n');
        }
        html.push_str("</table>");
        markdown.push('\n');
    }
    Ok(RawExtract {
        format: extension.to_string(),
        title,
        author,
        created,
        modified,
        html,
        markdown,
        text: plain,
        headings,
        sheets,
    })
}

fn cell_text(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(value) => value.clone(),
        Data::Int(value) => value.to_string(),
        Data::Float(value) => {
            if value.fract() == 0.0 {
                format!("{value:.0}")
            } else {
                value.to_string()
            }
        }
        Data::Bool(value) => {
            if *value {
                "TRUE".to_string()
            } else {
                "FALSE".to_string()
            }
        }
        Data::DateTime(value) => value.to_string(),
        Data::DateTimeIso(value) | Data::DurationIso(value) => value.clone(),
        Data::Error(_) => String::new(),
    }
}

pub fn headings_from_markdown(markdown: &str) -> Vec<Heading> {
    let mut headings = Vec::new();
    for line in markdown.lines() {
        let trimmed = line.trim_start();
        let level = trimmed.chars().take_while(|ch| *ch == '#').count();
        if level == 0 || level > 6 {
            continue;
        }
        let text = trimmed[level..].trim();
        if !text.is_empty() {
            headings.push(Heading {
                level,
                text: text.to_string(),
            });
        }
    }
    headings
}

fn headings_from_html(html: &str) -> Vec<Heading> {
    let mut headings = Vec::new();
    let bytes = html.as_bytes();
    let mut index = 0usize;
    while index + 4 < bytes.len() {
        if bytes[index] == b'<' && bytes[index + 1] == b'h' {
            let level = (bytes[index + 2] as char).to_digit(10).unwrap_or(0) as usize;
            if (1..=6).contains(&level) && bytes[index + 3] == b'>' {
                let start = index + 4;
                if let Some(relative) = html[start..].find("</h") {
                    let text = strip_tags(&html[start..start + relative]);
                    if !text.trim().is_empty() {
                        headings.push(Heading {
                            level,
                            text: text.trim().to_string(),
                        });
                    }
                    index = start + relative + 4;
                    continue;
                }
            }
        }
        index += 1;
    }
    headings
}

pub fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for ch in html.chars() {
        match ch {
            '<' => {
                inside = true;
                if !out.ends_with(' ') {
                    out.push(' ');
                }
            }
            '>' => inside = false,
            _ if !inside => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
