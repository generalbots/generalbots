//! Shared-string lookup for the first-viewport reader (#3701).
//!
//! Only the entries the kept cells reference are read; the table is not
//! materialised as a whole.

use super::book::open_archive;
use super::scan::push_limited;
use super::xml::local_name;
use crate::types::CellData;
use botsheet_core::engine::value::CellValue;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::{HashMap, HashSet};
use std::io::BufReader;

/// Matches the workbook-level scan cap: a hostile shared-string table cannot
/// turn one deep-window preview into an unbounded parse.
const MAX_SHARED_STRING_ENTRIES: usize = 250_000;

pub(super) fn fill_shared_strings(
    bytes: &[u8],
    cells: &mut HashMap<String, CellData>,
    refs: &[(String, usize)],
) -> Result<(usize, bool, bool), String> {
    if refs.is_empty() {
        return Ok((0, false, false));
    }
    let needed: HashSet<usize> = refs.iter().map(|(_, index)| *index).collect();
    let max_needed = needed.iter().copied().max().unwrap_or(0);
    let mut archive = open_archive(bytes)?;
    let Some(entry) = archive.by_name("xl/sharedStrings.xml").ok() else {
        for (key, _) in refs {
            cells.remove(key);
        }
        return Ok((0, false, false));
    };

    let mut reader = Reader::from_reader(BufReader::new(entry));
    let mut buf = Vec::new();
    let mut index = 0usize;
    let mut in_si = false;
    let mut in_text = false;
    let mut text = String::new();
    let mut found: HashMap<usize, String> = HashMap::new();
    let mut bounded_out = false;
    let mut text_truncated = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match local_name(e.name().as_ref()) {
                b"si" => {
                    in_si = true;
                    in_text = false;
                    text.clear();
                }
                b"t" => in_text = true,
                _ => {}
            },
            Ok(Event::Empty(ref e)) => {
                if local_name(e.name().as_ref()) == b"si" {
                    if needed.contains(&index) {
                        found.insert(index, String::new());
                    }
                    index = index.saturating_add(1);
                    if index > max_needed {
                        break;
                    }
                    if index >= MAX_SHARED_STRING_ENTRIES {
                        bounded_out = true;
                        break;
                    }
                }
            }
            Ok(Event::Text(ref value)) => {
                if in_si && in_text {
                    push_limited(&mut text, &value.xml10_content(), &mut text_truncated);
                }
            }
            Ok(Event::GeneralRef(ref reference)) => {
                if in_si && in_text {
                    let raw = format!("&{};", reference.as_ref());
                    if let Ok(decoded) = quick_xml::escape::unescape(&raw) {
                        push_limited(&mut text, &decoded, &mut text_truncated);
                    }
                }
            }
            Ok(Event::CData(ref value)) => {
                if in_si && in_text {
                    push_limited(&mut text, &value.xml10_content(), &mut text_truncated);
                }
            }
            Ok(Event::End(ref e)) => match local_name(e.name().as_ref()) {
                b"t" => in_text = false,
                b"si" => {
                    if needed.contains(&index) {
                        found.insert(index, botsheet_core::engine::cell_input::normalize_newlines(&text));
                    }
                    index = index.saturating_add(1);
                    in_si = false;
                    in_text = false;
                    if index > max_needed {
                        break;
                    }
                    if index >= MAX_SHARED_STRING_ENTRIES {
                        bounded_out = true;
                        break;
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("sharedStrings.xml is not readable: {e}")),
            _ => {}
        }
        buf.clear();
    }

    for (key, value_index) in refs {
        match found.get(value_index) {
            Some(value) if !value.is_empty() => {
                if let Some(cell) = cells.get_mut(key) {
                    cell.value = Some(value.clone());
                    cell.typed = Some(CellValue::Text(value.clone()));
                }
            }
            _ => {
                cells.remove(key);
            }
        }
    }
    Ok((index, bounded_out, text_truncated))
}

