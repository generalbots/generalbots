//! Workbook-level helpers for the first-viewport reader (#3701).
//!
//! Opens the zip parts, resolves worksheet names to parts and runs the cheap
//! row/cell preflight. Kept separate so the streaming scanner stays bounded.

use super::xml::{attr_value, local_name};
use super::{WorkbookSheet, FULL_CELL_CAP};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashMap;
use std::io::{Cursor, Read};
use zip::ZipArchive;

pub(super) struct WorkbookMeta {
    pub(super) sheets: Vec<WorkbookSheet>,
    pub(super) parts: Vec<String>,
}

pub(super) fn open_archive(bytes: &[u8]) -> Result<ZipArchive<Cursor<&[u8]>>, String> {
    ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Failed to open xlsx zip: {e}"))
}

fn entry_bytes(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
    limit: usize,
) -> Result<Option<Vec<u8>>, String> {
    let mut entry = match archive.by_name(name) {
        Ok(entry) => entry,
        Err(_) => return Ok(None),
    };
    let mut data = Vec::new();
    entry
        .take(limit as u64)
        .read_to_end(&mut data)
        .map_err(|e| format!("Failed to read {name}: {e}"))?;
    Ok(Some(data))
}

pub(super) fn read_workbook_meta(bytes: &[u8]) -> Result<WorkbookMeta, String> {
    let mut archive = open_archive(bytes)?;
    let workbook = entry_bytes(&mut archive, "xl/workbook.xml", 8 * 1024 * 1024)?
        .ok_or_else(|| "xl/workbook.xml is missing".to_string())?;
    let rels = entry_bytes(&mut archive, "xl/_rels/workbook.xml.rels", 4 * 1024 * 1024)?
        .unwrap_or_default();
    let targets = parse_relationships(&rels);
    let refs = parse_sheet_refs(&workbook)?;
    if refs.is_empty() {
        return Err("workbook declares no worksheets".to_string());
    }
    let sheets = refs
        .iter()
        .map(|(name, state, _)| WorkbookSheet {
            name: name.clone(),
            state: state.clone(),
        })
        .collect();
    let parts = refs
        .iter()
        .enumerate()
        .map(|(index, (_, _, rid))| {
            targets
                .get(rid)
                .map(|target| normalize_target(target))
                .unwrap_or_else(|| format!("xl/worksheets/sheet{}.xml", index + 1))
        })
        .collect();
    Ok(WorkbookMeta { sheets, parts })
}

fn parse_sheet_refs(xml: &[u8]) -> Result<Vec<(String, Option<String>, String)>, String> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut sheets = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e))
                if local_name(e.name().as_ref()) == b"sheet" =>
            {
                let mut name = None;
                let mut state = None;
                let mut rid = String::new();
                for attr in e.attributes().flatten() {
                    match local_name(attr.key.as_ref()) {
                        b"name" => name = Some(attr_value(&attr)),
                        b"state" => state = Some(attr_value(&attr)),
                        b"id" => rid = attr_value(&attr),
                        _ => {}
                    }
                }
                if let Some(name) = name {
                    sheets.push((name, state, rid));
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => return Err(format!("workbook.xml is not readable: {e}")),
        }
        buf.clear();
    }
    Ok(sheets)
}

fn parse_relationships(xml: &[u8]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e))
                if local_name(e.name().as_ref()) == b"Relationship" =>
            {
                let mut id = String::new();
                let mut target = String::new();
                for attr in e.attributes().flatten() {
                    match local_name(attr.key.as_ref()) {
                        b"Id" => id = attr_value(&attr),
                        b"Target" => target = attr_value(&attr),
                        _ => {}
                    }
                }
                if !id.is_empty() && !target.is_empty() && !target.contains("://") {
                    map.insert(id, target);
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    map
}

fn normalize_target(target: &str) -> String {
    if let Some(rest) = target.strip_prefix('/') {
        return rest.to_string();
    }
    if target.starts_with("xl/") {
        return target.to_string();
    }
    format!("xl/{target}")
}

pub(super) fn exceeds_row_or_cell_cap(bytes: &[u8], max_rows: u64) -> Result<bool, String> {
    let mut archive = open_archive(bytes)?;
    Ok(exceeds_archive_caps(&mut archive, max_rows, FULL_CELL_CAP))
}

/// Streaming preflight shared by `needs_first_window` and the focused tests.
///
/// Row counts accumulate across worksheets, while the cell cap is cumulative
/// per worksheet (matching the per-sheet import cap). `MarkerCounter::feed`
/// returns only the delta for this chunk so a cumulative total is never added
/// twice.
fn exceeds_archive_caps(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    max_rows: u64,
    max_cells: u64,
) -> bool {
    let mut total_rows = 0u64;
    for index in 0..archive.len() {
        let entry = match archive.by_index(index) {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        let name = match entry.name() {
            Ok(name) => name.into_owned(),
            Err(_) => continue,
        };
        if !name.starts_with("xl/worksheets/") || !name.ends_with(".xml") {
            continue;
        }
        if scan_part_caps(entry, &mut total_rows, max_rows, max_cells, 8192) {
            return true;
        }
    }
    false
}

fn scan_part_caps<R: Read>(
    mut reader: R,
    total_rows: &mut u64,
    max_rows: u64,
    max_cells: u64,
    chunk_size: usize,
) -> bool {
    let chunk_size = chunk_size.max(1);
    let mut row_counter = MarkerCounter::new(b"<row");
    let mut cell_counter = MarkerCounter::new(b"<c");
    let mut buffer = vec![0u8; chunk_size];
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(size) => size,
            Err(_) => break,
        };
        let chunk = &buffer[..read];
        *total_rows = total_rows.saturating_add(row_counter.feed(chunk));
        if *total_rows > max_rows {
            return true;
        }
        cell_counter.feed(chunk);
        if cell_counter.total() > max_cells {
            return true;
        }
    }
    false
}

/// Constant-memory marker counter with the same split-chunk carry as the import
/// row preflight (#2530).
struct MarkerCounter {
    marker: &'static [u8],
    carry: Vec<u8>,
    total: u64,
}

impl MarkerCounter {
    fn new(marker: &'static [u8]) -> Self {
        Self {
            marker,
            carry: Vec::new(),
            total: 0,
        }
    }

    /// Counts markers in `chunk` and returns only the newly seen markers, never
    /// the running total. The running total is available through [`Self::total`].
    ///
    /// A marker that ends in a tag name (for example `<c` or `<row`) must be
    /// followed by an XML name boundary (`>`, `/`, or whitespace), so `<cols`
    /// and `<cfRule` are not counted as cells while `<c>`, `<c/>`, `<row>`,
    /// `<row/>` and attributed forms all are.
    fn feed(&mut self, chunk: &[u8]) -> u64 {
        let before = self.total;
        let marker = self.marker;
        let boundary_required = marker_ends_in_tag_name(marker);
        let mut combined = Vec::with_capacity(self.carry.len().saturating_add(chunk.len()));
        combined.extend_from_slice(&self.carry);
        combined.extend_from_slice(chunk);
        let mut index = 0usize;
        let mut pending_start = None;
        while index + marker.len() <= combined.len() {
            if &combined[index..index + marker.len()] == marker {
                if boundary_required {
                    let next = index + marker.len();
                    if next == combined.len() {
                        pending_start = Some(index);
                        break;
                    }
                    if !is_tag_boundary(combined[next]) {
                        index += 1;
                        continue;
                    }
                }
                self.total = self.total.saturating_add(1);
                index += marker.len();
            } else {
                index += 1;
            }
        }
        self.carry.clear();
        if let Some(start) = pending_start {
            self.carry.extend_from_slice(&combined[start..]);
        } else {
            let keep = marker.len().saturating_sub(1).min(combined.len());
            let start = combined.len().saturating_sub(keep);
            self.carry.extend_from_slice(&combined[start..]);
        }
        self.total.saturating_sub(before)
    }

    fn total(&self) -> u64 {
        self.total
    }
}

fn marker_ends_in_tag_name(marker: &[u8]) -> bool {
    matches!(
        marker.last(),
        Some(byte) if byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'-' || *byte == b':'
    )
}

fn is_tag_boundary(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn xml(rows: usize, cells_per_row: usize) -> Vec<u8> {
        let mut out = String::from("<worksheet><sheetData>");
        for row in 0..rows {
            out.push_str(&format!("<row r=\"{}\">", row + 1));
            for col in 0..cells_per_row {
                out.push_str(&format!("<c r=\"A{}\"><v>1</v></c>", col + 1));
            }
            out.push_str("</row>");
        }
        out.push_str("</sheetData></worksheet>");
        out.into_bytes()
    }

    #[test]
    fn marker_counter_feeds_deltas_not_cumulative_totals() {
        let mut counter = MarkerCounter::new(b"<row ");
        let mut total = 0;
        for chunk in b"<row r=\"1\"><row r=\"2\"><row r=\"3\">".chunks(4) {
            total += counter.feed(chunk);
        }
        assert_eq!(total, 3);
        assert_eq!(counter.total(), 3);
    }

    #[test]
    fn marker_counter_counts_split_markers_for_several_chunk_sizes() {
        let text = b"<ro<row w r=\"1\"><row r=\"2\"><row r=\"3\">";
        for size in [1usize, 2, 3, 5, 7, 8192] {
            let mut counter = MarkerCounter::new(b"<row ");
            let mut total = 0;
            for chunk in text.chunks(size) {
                total += counter.feed(chunk);
            }
            assert_eq!(total, 3, "chunk size {size}");
            assert_eq!(counter.total(), 3, "chunk size {size}");
        }
    }

    #[test]
    fn preflight_counts_rows_once_across_chunks_and_sheets() {
        let mut total_rows = 0;
        let first = Cursor::new(xml(6, 1));
        assert!(!scan_part_caps(first, &mut total_rows, 10, u64::MAX, 7));
        assert_eq!(total_rows, 6);
        let second = Cursor::new(xml(4, 1));
        assert!(!scan_part_caps(second, &mut total_rows, 10, u64::MAX, 13));
        assert_eq!(total_rows, 10, "6 + 4 rows, not 6 + 10");
        assert!(total_rows <= 10, "exact row limit is allowed");
    }

    #[test]
    fn preflight_trips_at_row_limit_plus_one() {
        let mut total_rows = 0;
        let part = Cursor::new(xml(11, 1));
        assert!(scan_part_caps(part, &mut total_rows, 10, u64::MAX, 3));
    }

    #[test]
    fn preflight_keeps_cell_totals_per_worksheet() {
        let mut total_rows = 0;
        let first = Cursor::new(xml(1, 5));
        assert!(!scan_part_caps(first, &mut total_rows, u64::MAX, 5, 4));
        let second = Cursor::new(xml(1, 5));
        assert!(
            !scan_part_caps(second, &mut total_rows, u64::MAX, 5, 4),
            "each worksheet gets its own cumulative cell count"
        );
    }

    #[test]
    fn preflight_cell_limit_allows_exact_and_refuses_plus_one() {
        let mut total_rows = 0;
        let exact = Cursor::new(xml(1, 5));
        assert!(!scan_part_caps(exact, &mut total_rows, u64::MAX, 5, 2));
        let over = Cursor::new(xml(1, 6));
        assert!(scan_part_caps(over, &mut total_rows, u64::MAX, 5, 2));
    }

    #[test]
    fn preflight_counts_attribute_free_and_self_closing_tags_without_prefix_false_positives() {
        let mut total_rows = 0;
        let body = b"<worksheet><cols><col min=\"1\" max=\"1\"/><cfRule/></cols><sheetData>\
            <row><c/><c/></row><row><c/></row></sheetData></worksheet>";
        assert!(!scan_part_caps(
            Cursor::new(body.to_vec()),
            &mut total_rows,
            u64::MAX,
            3,
            3
        ));
        assert_eq!(total_rows, 2, "only <row> elements count as rows");
        let mut rows = 0;
        assert!(scan_part_caps(
            Cursor::new(body.to_vec()),
            &mut rows,
            u64::MAX,
            2,
            3
        ));
        assert_eq!(rows, 2);
    }

    #[test]
    fn marked_tag_split_at_chunk_boundary_waits_for_its_boundary() {
        for size in [1usize, 2, 3, 4] {
            let mut counter = MarkerCounter::new(b"<row");
            let mut total = 0;
            for chunk in b"<row><row/><row r=\"3\"><rows>".chunks(size) {
                total += counter.feed(chunk);
            }
            assert_eq!(total, 3, "chunk size {size}");
            assert_eq!(counter.total(), 3, "chunk size {size}");
        }
    }
}
