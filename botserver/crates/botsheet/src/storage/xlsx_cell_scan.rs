//! Worksheet source scanner for the preserve path (#4249).
//!
//! Locates spreadsheet-namespace `<c>`, `<row>`, `<sheetData>` and `<f>`
//! elements by resolved local name and namespace, retaining the original
//! qualified names and byte spans. Arbitrary prefixes, reordered attributes and
//! multiline start tags are supported; same-local-name extension elements in a
//! foreign namespace are ignored.

use std::collections::HashMap;

use super::xlsx_xml::{is_spreadsheet_ns, xml_unescape, XmlScanner};

#[derive(Debug, Clone)]
pub(crate) struct ScannedFormula {
    pub body_start: usize,
    pub body_end: usize,
    pub self_closing: bool,
    pub formula_type: Option<String>,
    pub si: Option<String>,
    pub shared_ref: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone)]
pub(crate) struct ScannedCell {
    pub reference: String,
    pub row: u32,
    pub col: u32,
    pub start: usize,
    pub end: usize,
    pub prefix: String,
    pub qname: String,
    pub formula: Option<ScannedFormula>,
}

#[derive(Debug, Clone)]
pub(crate) struct ScannedRow {
    pub row: u32,
    pub prefix: String,
    pub qname: String,
    pub start: usize,
    pub open_end: usize,
    pub content_start: usize,
    pub content_end: usize,
    pub close_end: usize,
    pub self_closing: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct ScannedSheetData {
    pub prefix: String,
    pub qname: String,
    pub open_start: usize,
    pub open_end: usize,
    pub close_start: Option<usize>,
    pub close_end: Option<usize>,
    pub self_closing: bool,
}

pub(crate) struct ScannedSheet {
    pub cells: Vec<ScannedCell>,
    pub rows: HashMap<u32, ScannedRow>,
    pub sheet_data: Option<ScannedSheetData>,
    pub main_prefix: String,
}

struct PendingFormula {
    body_start: usize,
    self_closing: bool,
    formula_type: Option<String>,
    si: Option<String>,
    shared_ref: Option<String>,
}

struct PendingCell {
    start: usize,
    open_end: usize,
    prefix: String,
    qname: String,
    reference: Option<String>,
    formula: Option<ScannedFormula>,
    pending_formula: Option<PendingFormula>,
}

struct PendingRow {
    row: Option<u32>,
    start: usize,
    open_end: usize,
    prefix: String,
    qname: String,
    self_closing: bool,
}

pub(crate) fn scan_sheet(xml: &str) -> Result<ScannedSheet, String> {
    let mut scanner = XmlScanner::new(xml);
    let mut cells = Vec::new();
    let mut rows = HashMap::new();
    let mut sheet_data = None;
    let mut pending_sheet_data: Option<ScannedSheetData> = None;
    let mut main_prefix = String::new();
    let mut saw_root = false;
    let mut cell: Option<PendingCell> = None;
    let mut row: Option<PendingRow> = None;

    loop {
        let tag = match scanner.next_tag() {
            Ok(Some(tag)) => tag,
            Ok(None) => break,
            Err(reason) => return Err(reason),
        };
        if !saw_root && !tag.closing && tag.local == "worksheet" {
            main_prefix = tag.prefix.clone();
            saw_root = true;
        }
        let spreadsheet = is_spreadsheet_ns(tag.ns.as_deref());
        if tag.closing {
            if spreadsheet && tag.local == "f" {
                if let Some(pending) = cell.as_mut().and_then(|c| c.pending_formula.take()) {
                    let body = &xml[pending.body_start..tag.start];
                    cell.as_mut().map(|c| {
                        c.formula = Some(ScannedFormula {
                            body_start: pending.body_start,
                            body_end: tag.start,
                            self_closing: pending.self_closing,
                            formula_type: pending.formula_type,
                            si: pending.si,
                            shared_ref: pending.shared_ref,
                            text: xml_unescape(body),
                        })
                    });
                }
                continue;
            }
            if spreadsheet && tag.local == "c" {
                if let Some(pending) = cell.take() {
                    if let Some(reference) = pending.reference {
                        if let Some((row, col)) = parse_reference(&reference) {
                            cells.push(ScannedCell {
                                reference,
                                row,
                                col,
                                start: pending.start,
                                end: tag.end,
                                prefix: pending.prefix,
                                qname: pending.qname,
                                formula: pending.formula,
                            });
                        }
                    }
                }
                continue;
            }
            if spreadsheet && tag.local == "row" {
                if let Some(pending) = row.take() {
                    if let Some(row_number) = pending.row {
                        rows.insert(
                            row_number,
                            ScannedRow {
                                row: row_number,
                                prefix: pending.prefix,
                                qname: pending.qname,
                                start: pending.start,
                                open_end: pending.open_end,
                                content_start: pending.open_end,
                                content_end: tag.start,
                                close_end: tag.end,
                                self_closing: false,
                            },
                        );
                    }
                }
                continue;
            }
            if spreadsheet && tag.local == "sheetData" && !tag.self_closing {
                if let Some(mut pending) = pending_sheet_data.take() {
                    pending.close_start = Some(tag.start);
                    pending.close_end = Some(tag.end);
                    sheet_data = Some(pending);
                }
            }
            continue;
        }
        if !spreadsheet {
            continue;
        }
        if tag.local == "f" {
            if let Some(current) = cell.as_mut() {
                let pending = PendingFormula {
                    body_start: tag.end,
                    self_closing: tag.self_closing,
                    formula_type: plain(&tag, "t"),
                    si: plain(&tag, "si"),
                    shared_ref: plain(&tag, "ref"),
                };
                if tag.self_closing {
                    current.formula = Some(ScannedFormula {
                        body_start: tag.end,
                        body_end: tag.end,
                        self_closing: true,
                        formula_type: pending.formula_type,
                        si: pending.si,
                        shared_ref: pending.shared_ref,
                        text: String::new(),
                    });
                } else {
                    current.pending_formula = Some(pending);
                }
            }
            continue;
        }
        if tag.local == "c" {
            let prefix = tag.prefix.clone();
            let qname = tag.qname.clone();
            if tag.self_closing {
                if let Some(reference) = plain(&tag, "r") {
                    if let Some((row, col)) = parse_reference(&reference) {
                        cells.push(ScannedCell {
                            reference,
                            row,
                            col,
                            start: tag.start,
                            end: tag.end,
                            prefix,
                            qname,
                            formula: None,
                        });
                    }
                }
            } else {
                cell = Some(PendingCell {
                    start: tag.start,
                    open_end: tag.end,
                    prefix,
                    qname,
                    reference: plain(&tag, "r"),
                    formula: None,
                    pending_formula: None,
                });
            }
            continue;
        }
        if tag.local == "row" {
            let row_number = plain(&tag, "r").and_then(|r| r.parse::<u32>().ok()).map(|r| r.saturating_sub(1));
            if tag.self_closing {
                if let Some(row_number) = row_number {
                    rows.insert(
                        row_number,
                        ScannedRow {
                            row: row_number,
                            prefix: tag.prefix.clone(),
                            qname: tag.qname.clone(),
                            start: tag.start,
                            open_end: tag.end,
                            content_start: tag.end,
                            content_end: tag.end,
                            close_end: tag.end,
                            self_closing: true,
                        },
                    );
                }
            } else {
                row = Some(PendingRow {
                    row: row_number,
                    start: tag.start,
                    open_end: tag.end,
                    prefix: tag.prefix.clone(),
                    qname: tag.qname.clone(),
                    self_closing: false,
                });
            }
            continue;
        }
        if tag.local == "sheetData" {
            let data = ScannedSheetData {
                prefix: tag.prefix.clone(),
                qname: tag.qname.clone(),
                open_start: tag.start,
                open_end: tag.end,
                close_start: None,
                close_end: None,
                self_closing: tag.self_closing,
            };
            if tag.self_closing {
                sheet_data = Some(data);
            } else {
                pending_sheet_data = Some(data);
            }
        }
    }

    if sheet_data.is_none() {
        if let Some(mut pending) = pending_sheet_data {
            pending.close_start = Some(xml.len());
            pending.close_end = Some(xml.len());
            sheet_data = Some(pending);
        }
    }
    if main_prefix.is_empty() {
        if let Some(data) = sheet_data.as_ref() {
            main_prefix = data.prefix.clone();
        }
    }
    cells.sort_by(|a, b| (a.row, a.col).cmp(&(b.row, b.col)));
    Ok(ScannedSheet {
        cells,
        rows,
        sheet_data,
        main_prefix,
    })
}

fn plain(tag: &super::xlsx_xml::XmlTag, local: &str) -> Option<String> {
    tag.attrs
        .iter()
        .find(|attr| attr.ns.is_none() && attr.local == local)
        .map(|attr| attr.value.clone())
}

pub(crate) fn parse_reference(reference: &str) -> Option<(u32, u32)> {
    let split = reference
        .find(|c: char| c.is_ascii_digit())
        .filter(|position| *position > 0)?;
    let (letters, digits) = reference.split_at(split);
    if !letters.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut col: u32 = 0;
    for letter in letters.chars() {
        col = col
            .checked_mul(26)?
            .checked_add(u32::from(letter.to_ascii_uppercase()) - u32::from('A') + 1)?;
    }
    let row = digits.parse::<u32>().ok()?.checked_sub(1)?;
    Some((row, col.saturating_sub(1)))
}
