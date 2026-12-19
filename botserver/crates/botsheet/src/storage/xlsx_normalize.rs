//! OOXML repairs applied before the reader sees a package.
//!
//! `umya-spreadsheet` 3.1 parses `<mergeCell>` with a strict start/end-tag pair
//! and panics on the self-closing form (`<mergeCell ref="B6:C6"/>`) that
//! `rust_xlsxwriter` — and most generators, including our own export — emit.
//! A workbook exported here could therefore not be re-imported (#2152).

/// Repairs `<mergeCell ref="B6:C6"/<mergeCell …` — a tag that lost its `>`
/// because an older layout patcher wrote `"` where it meant `"">` (#2152).
/// Without this a workbook patched by the previous build cannot be opened at
/// all, and `"/>` never appears in valid XML text, so the rewrite is safe.
pub fn repair_missing_tag_end(xml: &str) -> String {
    xml.replace("\"/<", "\"/><")
}

/// Expands `<mergeCell …/>` into `<mergeCell …></mergeCell>` inside a single
/// worksheet XML document. Any other markup is copied verbatim.
pub fn expand_merge_cells(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len() + 32);
    let mut rest = xml;
    while let Some(position) = rest.find("<mergeCell ref=") {
        out.push_str(&rest[..position]);
        let tail = &rest[position..];
        let Some(end) = tail.find('>') else {
            out.push_str(tail);
            return out;
        };
        let tag = &tail[..=end];
        if tag.ends_with("/>") {
            out.push_str(&tag[..tag.len() - 2]);
            out.push_str("></mergeCell>");
        } else {
            out.push_str(tag);
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Rebuilds the package with repaired namespace-prefixed SpreadsheetML tag
/// names for the legacy reader (#4249).
///
/// Parts whose XML is already unprefixed are left untouched. Every other entry
/// keeps its bytes; only changed parts are re-emitted.
pub fn normalise_spreadsheetml_namespaces(bytes: &[u8]) -> Result<Option<Vec<u8>>, String> {
    use super::xlsx_xml::{XmlScanner, SPREADSHEET_MAIN_NS, SPREADSHEET_STRICT_NS};

    fn is_spreadsheet_ns(ns: Option<&str>) -> bool {
        matches!(ns, Some(SPREADSHEET_MAIN_NS) | Some(SPREADSHEET_STRICT_NS))
    }

    fn rewrite(xml: &str) -> Option<String> {
        let mut scanner = XmlScanner::new(xml);
        let mut edits: Vec<(usize, usize, String)> = Vec::new();
        loop {
            let tag = match scanner.next_tag() {
                Ok(Some(tag)) => tag,
                Ok(None) => break,
                Err(_) => return None,
            };
            if is_spreadsheet_ns(tag.ns.as_deref()) && !tag.prefix.is_empty() {
                let name_start = tag.start + if tag.closing { 2 } else { 1 };
                let name_end = name_start.saturating_add(tag.qname.len());
                if name_end <= tag.end && name_end <= xml.len() {
                    edits.push((name_start, name_end, tag.local.clone()));
                }
            }
            for attr in &tag.attrs {
                if attr.prefix.is_empty() || attr.prefix == "xmlns" || attr.name == "xmlns" {
                    continue;
                }
                if is_spreadsheet_ns(attr.ns.as_deref()) {
                    let name_end = attr.start.saturating_add(attr.prefix.len()).saturating_add(1);
                    if name_end <= attr.end && name_end <= xml.len() {
                        edits.push((attr.start, name_end, String::new()));
                    }
                }
            }
        }
        if edits.is_empty() {
            return None;
        }
        edits.sort_by_key(|edit| edit.0);
        let mut out = String::with_capacity(xml.len());
        let mut cursor = 0usize;
        for (start, end, replacement) in edits {
            if start < cursor || end > xml.len() {
                return None;
            }
            out.push_str(&xml[cursor..start]);
            out.push_str(&replacement);
            cursor = end;
        }
        out.push_str(&xml[cursor..]);
        Some(out)
    }

    if !bytes.starts_with(b"PK\x03\x04") {
        return Ok(None);
    }
    let mut parts = super::xlsx_zip_preserve::read_entries(bytes)?;
    let mut changed = false;
    for (name, buffer) in parts.iter_mut() {
        let lower = name.to_ascii_lowercase();
        if !(lower.starts_with("xl/") && lower.ends_with(".xml")) {
            continue;
        }
        // Worksheets are already namespace-normalised by the reader.
        if lower.starts_with("xl/worksheets/") {
            continue;
        }
        let Ok(text) = std::str::from_utf8(buffer) else {
            continue;
        };
        if let Some(patched) = rewrite(text) {
            *buffer = patched.into_bytes();
            changed = true;
        }
    }
    if !changed {
        return Ok(None);
    }
    super::xlsx_zip_preserve::write_package(bytes, &parts).map(Some)
}

/// Rebuilds the package with the repaired worksheet parts. Returns the input
/// untouched when nothing needed fixing.
///
/// A repair rewrites one worksheet part; every other entry — charts, media,
/// macros, custom XML — is copied as raw compressed data by the shared rewriter
/// (#3266), so fixing one sheet no longer re-deflates and re-stamps the whole
/// workbook.
pub fn normalise_merge_cells(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if !bytes.starts_with(b"PK\x03\x04") {
        return Ok(bytes.to_vec());
    }
    let mut parts = super::xlsx_zip_preserve::read_entries(bytes)?;
    let mut repaired = false;
    for (name, buffer) in parts.iter_mut() {
        if !(name.starts_with("xl/worksheets/") && name.ends_with(".xml")) {
            continue;
        }
        let patched = match std::str::from_utf8(buffer) {
            Ok(text) => {
                let patched = expand_merge_cells(&repair_missing_tag_end(text));
                (patched.len() != text.len()).then(|| patched.into_bytes())
            }
            Err(_) => None,
        };
        if let Some(patched) = patched {
            repaired = true;
            *buffer = patched;
        }
    }
    if !repaired {
        return Ok(bytes.to_vec());
    }
    super::xlsx_zip_preserve::write_package(bytes, &parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_self_closing_merge_cells() {
        let xml = r#"<worksheet><mergeCells count="2"><mergeCell ref="B6:C6"/><mergeCell ref="D6:E6"></mergeCell></mergeCells></worksheet>"#;
        let patched = expand_merge_cells(xml);
        assert!(patched.contains(r#"<mergeCell ref="B6:C6"></mergeCell>"#));
        assert!(patched.contains(r#"<mergeCell ref="D6:E6"></mergeCell>"#));
        assert_eq!(patched.matches("</mergeCell>").count(), 2);
    }

    #[test]
    fn repairs_tags_that_lost_their_closing_bracket() {
        let xml =
            r#"<mergeCells count="2"><mergeCell ref="D6:E6"/<mergeCell ref="B6:C6"/</mergeCells>"#;
        let patched = expand_merge_cells(&repair_missing_tag_end(xml));
        assert_eq!(
            patched,
            r#"<mergeCells count="2"><mergeCell ref="D6:E6"></mergeCell><mergeCell ref="B6:C6"></mergeCell></mergeCells>"#
        );
    }

    #[test]
    fn leaves_documents_without_merges_untouched() {
        let xml = r#"<worksheet><sheetData/></worksheet>"#;
        assert_eq!(expand_merge_cells(xml), xml);
    }

    #[test]
    fn non_zip_input_passes_through() {
        let bytes = b"not a package";
        assert_eq!(normalise_merge_cells(bytes).expect("ok"), bytes.to_vec());
    }

    /// #3266 — a repair rewrites the worksheet part only. Every other entry is
    /// copied as raw compressed data, so fixing one sheet cannot re-deflate or
    /// re-stamp the rest of the workbook.
    #[test]
    fn a_repair_keeps_the_untouched_parts_raw() {
        use std::io::{Cursor, Read, Write};
        use zip::write::SimpleFileOptions;
        use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

        const MEDIA: &str = "xl/media/logo.png";
        const SHEET: &str = "xl/worksheets/sheet1.xml";
        const COMMENT: &str = "normalise must keep this comment";
        let mtime = DateTime::from_date_and_time(1993, 5, 17, 9, 41, 23).expect("timestamp");
        let deflated = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(mtime);
        let stored = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .last_modified_time(mtime)
            .unix_permissions(0o100644);

        let mut buffer = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buffer);
            zip.start_file("xl/workbook.xml", deflated)
                .expect("workbook");
            zip.write_all(b"<workbook/>").expect("write");
            zip.start_file(MEDIA, stored).expect("media");
            zip.write_all(b"\x89PNG\r\n\x1a\n\x00\x01payload")
                .expect("write");
            zip.start_file(SHEET, stored).expect("sheet");
            zip.write_all(
                br#"<worksheet><mergeCells count="1"><mergeCell ref="B6:C6"/></mergeCells></worksheet>"#,
            )
            .expect("write");
            zip.set_raw_comment(COMMENT.as_bytes().to_vec().into_boxed_slice())
                .expect("comment");
            zip.finish().expect("finish");
        }
        let original = buffer.into_inner();

        let repaired = normalise_merge_cells(&original).expect("repair");

        let raw = |bytes: &[u8], name: &str| {
            let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
            let entry = archive.by_name(name).expect("entry");
            let start = entry.header_start() as usize;
            let end = entry.data_start().expect("data") as usize + entry.compressed_size() as usize;
            bytes[start..end].to_vec()
        };
        assert_eq!(
            raw(&original, MEDIA),
            raw(&repaired, MEDIA),
            "media stays raw"
        );
        assert_eq!(
            raw(&original, "xl/workbook.xml"),
            raw(&repaired, "xl/workbook.xml"),
            "an untouched part is not re-emitted"
        );
        assert_ne!(raw(&original, SHEET), raw(&repaired, SHEET));
        let archive = ZipArchive::new(Cursor::new(repaired.clone())).expect("zip");
        assert_eq!(archive.comment(), COMMENT.as_bytes());
        drop(archive);
        let mut archive = ZipArchive::new(Cursor::new(repaired)).expect("zip");
        let mut xml = String::new();
        archive
            .by_name(SHEET)
            .expect("sheet")
            .read_to_string(&mut xml)
            .expect("read");
        assert!(xml.contains(r#"<mergeCell ref="B6:C6"></mergeCell>"#));
    }
}
