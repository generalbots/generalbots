//! Fast row skip for deep viewport reads (#4180).
//!
//! Streaming with `quick_xml` from row 1 to row 50,000 parses every skipped
//! cell and materialises attribute strings along the way. The worksheet XML
//! carries `<row r="N">` markers, so the reader can scan raw bytes to the
//! requested row and hand only the remaining stream to the XML scanner. Any
//! row without an explicit `r` attribute falls back to the full scan.
//!
//! The matched row slice keeps the worksheet's original opening preamble
//! (`<?xml?>`, `<worksheet ...>`, `<dimension .../>`, `<sheetData ...>`), so
//! the scanner always sees well-formed XML rooted at the real worksheet.

use std::io::BufRead;

/// Bounded worksheet preamble kept for the deep-window scanner. Normal
/// worksheet headers are tiny; a hostile file with a giant header falls back
/// to the full streaming scan instead of materialising the header.
const MAX_PREAMBLE_BYTES: usize = 512 * 1024;

/// Result of skipping whole rows before the requested window.
pub(super) enum SkipOutcome {
    /// The stream is positioned at the requested row's opening tag (already
    /// consumed into `prefix`) and `skipped` row elements were passed.
    Found { prefix: Vec<u8>, skipped: u32 },
    /// The sheet ended before the requested row.
    PastEnd { skipped: u32 },
    /// The fast path cannot prove row numbers; the caller reopens and scans.
    NeedsFullScan,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Idle,
    Tag,
    Comment,
    Cdata,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RowTag {
    Row(u32),
    MissingNumber,
    NotRow,
}

/// Consumes whole `<row r="N">` elements whose 0-based row is below
/// `start_row`. The reader is left after the requested opening tag.
pub(super) fn skip_rows_before<R: BufRead>(
    reader: &mut R,
    start_row: u32,
) -> Result<SkipOutcome, String> {
    let mut skipped = 0u32;
    let mut mode = Mode::Idle;
    let mut tag: Vec<u8> = Vec::with_capacity(128);
    let mut quote: Option<u8> = None;
    let mut terminator_index = 0usize;
    let mut preamble: Vec<u8> = Vec::new();
    let mut preamble_complete = false;

    loop {
        let (position, next_mode, found, special) = {
            let buf = reader
                .fill_buf()
                .map_err(|error| format!("worksheet XML is not readable: {error}"))?;
            if buf.is_empty() {
                if mode == Mode::Tag && !tag.is_empty() {
                    return Ok(SkipOutcome::NeedsFullScan);
                }
                return Ok(SkipOutcome::PastEnd { skipped });
            }
            let mut index = 0usize;
            let mut next_mode = mode;
            let mut found: Option<SkipOutcome> = None;
            let mut special: Option<Mode> = None;
            let mut preamble_overflow = false;

            while index < buf.len() {
                let byte = buf[index];
                match next_mode {
                    Mode::Idle => {
                        if byte == b'<' {
                            tag.clear();
                            tag.push(byte);
                            quote = None;
                            next_mode = Mode::Tag;
                        }
                        index += 1;
                    }
                    Mode::Comment | Mode::Cdata => {
                        let (pattern, next) = if next_mode == Mode::Comment {
                            (&b"-->"[..], Mode::Idle)
                        } else {
                            (&b"]]>"[..], Mode::Idle)
                        };
                        if byte == pattern[terminator_index] {
                            terminator_index += 1;
                            if terminator_index == pattern.len() {
                                terminator_index = 0;
                                next_mode = next;
                            }
                        } else if byte == pattern[0] {
                            terminator_index = 1;
                        } else {
                            terminator_index = 0;
                        }
                        index += 1;
                    }
                    Mode::Tag => {
                        tag.push(byte);
                        // XML comments and CDATA can carry `<`/`>` bytes inside
                        // text; skip them without treating their contents as
                        // worksheet tags.
                        if tag.len() <= 9
                            && (&b"<!--"[..].starts_with(tag.as_slice())
                                || &b"<![CDATA["[..].starts_with(tag.as_slice()))
                        {
                            if tag.as_slice() == &b"<!--"[..] {
                                special = Some(Mode::Comment);
                            } else if tag.as_slice() == &b"<![CDATA["[..] {
                                special = Some(Mode::Cdata);
                            }
                            index += 1;
                            if special.is_some() {
                                break;
                            }
                            continue;
                        }
                        if let Some(active) = quote {
                            if byte == active {
                                quote = None;
                            }
                        } else if byte == b'"' || byte == b'\'' {
                            quote = Some(byte);
                        } else if byte == b'>' {
                            if !preamble_complete && is_sheet_data_start(&tag) {
                                let end = index + 1;
                                if preamble.len().saturating_add(end) > MAX_PREAMBLE_BYTES {
                                    preamble_overflow = true;
                                    found = Some(SkipOutcome::NeedsFullScan);
                                } else {
                                    preamble.extend_from_slice(&buf[..end]);
                                    preamble_complete = true;
                                }
                            }
                            if !preamble_overflow {
                                match classify_row_tag(&tag) {
                                    RowTag::Row(row0) => {
                                        if row0 >= start_row {
                                            if preamble_complete {
                                                let mut prefix = std::mem::take(&mut preamble);
                                                prefix.extend_from_slice(&tag);
                                                found = Some(SkipOutcome::Found {
                                                    prefix,
                                                    skipped,
                                                });
                                            } else {
                                                found = Some(SkipOutcome::NeedsFullScan);
                                            }
                                        } else {
                                            skipped = skipped.saturating_add(1);
                                        }
                                    }
                                    RowTag::MissingNumber => {
                                        found = Some(SkipOutcome::NeedsFullScan);
                                    }
                                    RowTag::NotRow => {}
                                }
                            }
                            tag.clear();
                            quote = None;
                            next_mode = Mode::Idle;
                        }
                        index += 1;
                    }
                }
                if found.is_some() || special.is_some() {
                    break;
                }
            }
            if !preamble_complete && !preamble_overflow && found.is_none() {
                if index > 0 {
                    if preamble.len().saturating_add(index) > MAX_PREAMBLE_BYTES {
                        found = Some(SkipOutcome::NeedsFullScan);
                    } else {
                        preamble.extend_from_slice(&buf[..index]);
                    }
                }
            }
            (index, next_mode, found, special)
        };
        if position > 0 {
            reader.consume(position);
        }
        if let Some(special_mode) = special {
            mode = special_mode;
            terminator_index = 0;
            tag.clear();
            continue;
        }
        if let Some(outcome) = found {
            return Ok(outcome);
        }
        mode = next_mode;
        if position == 0 {
            return Ok(SkipOutcome::NeedsFullScan);
        }
    }
}

fn is_sheet_data_start(tag: &[u8]) -> bool {
    if tag.len() < 4 || tag[0] != b'<' || tag[tag.len() - 1] != b'>' {
        return false;
    }
    let mut end = tag.len() - 1;
    if end > 1 && tag[end - 1] == b'/' {
        return false;
    }
    let body = &tag[1..end];
    let name_end = body
        .iter()
        .position(|byte| byte.is_ascii_whitespace() || *byte == b'/')
        .unwrap_or(body.len());
    let raw_name = &body[..name_end];
    let local = match raw_name.iter().rposition(|byte| *byte == b':') {
        Some(index) => &raw_name[index + 1..],
        None => raw_name,
    };
    local == b"sheetData"
}

fn classify_row_tag(tag: &[u8]) -> RowTag {
    if tag.len() < 4 || tag[0] != b'<' || tag[tag.len() - 1] != b'>' {
        return RowTag::NotRow;
    }
    let mut end = tag.len() - 1;
    if end > 1 && tag[end - 1] == b'/' {
        end -= 1;
    }
    let body = &tag[1..end];
    let name_end = body
        .iter()
        .position(|byte| byte.is_ascii_whitespace() || *byte == b'/')
        .unwrap_or(body.len());
    let raw_name = &body[..name_end];
    let local = match raw_name.iter().rposition(|byte| *byte == b':') {
        Some(index) => &raw_name[index + 1..],
        None => raw_name,
    };
    if local != b"row" {
        return RowTag::NotRow;
    }
    parse_row_number(&body[name_end..])
}

fn parse_row_number(attributes: &[u8]) -> RowTag {
    let mut index = 0usize;
    while index < attributes.len() {
        while index < attributes.len() && attributes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= attributes.len() {
            break;
        }
        let name_start = index;
        while index < attributes.len()
            && !attributes[index].is_ascii_whitespace()
            && attributes[index] != b'='
            && attributes[index] != b'/'
        {
            index += 1;
        }
        let name = &attributes[name_start..index];
        while index < attributes.len() && attributes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= attributes.len() || attributes[index] != b'=' {
            return RowTag::MissingNumber;
        }
        index += 1;
        while index < attributes.len() && attributes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= attributes.len() {
            return RowTag::MissingNumber;
        }
        let quote = attributes[index];
        if quote != b'"' && quote != b'\'' {
            return RowTag::MissingNumber;
        }
        index += 1;
        let value_start = index;
        while index < attributes.len() && attributes[index] != quote {
            index += 1;
        }
        let value = &attributes[value_start..index];
        if index < attributes.len() {
            index += 1;
        }
        let local = match name.iter().rposition(|byte| *byte == b':') {
            Some(at) => &name[at + 1..],
            None => name,
        };
        if local == b"r" {
            return match std::str::from_utf8(value)
                .ok()
                .and_then(|text| text.trim().parse::<u32>().ok())
            {
                Some(number) if number > 0 => RowTag::Row(number - 1),
                _ => RowTag::MissingNumber,
            };
        }
    }
    RowTag::MissingNumber
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn skips_rows_and_keeps_target_tag() {
        let xml = b"<worksheet><sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row><row r=\"2\"><c r=\"A2\"><v>2</v></c></row><row r=\"3\"><c r=\"A3\"><v>3</v></c></row></sheetData></worksheet>";
        let mut reader = Cursor::new(xml.as_slice());
        match skip_rows_before(&mut reader, 2).expect("skip") {
            SkipOutcome::Found { prefix, skipped } => {
                assert_eq!(skipped, 2);
                let text = String::from_utf8_lossy(&prefix);
                assert!(
                    text.starts_with("<worksheet><sheetData>"),
                    "worksheet opening tags must wrap the row slice: {text}"
                );
                assert!(text.ends_with("<row r=\"3\">"), "target row tag kept: {text}");
                let mut rest = Vec::new();
                std::io::Read::read_to_end(&mut reader, &mut rest).expect("rest");
                assert!(String::from_utf8_lossy(&rest).contains("</sheetData>"));
            }
            _ => panic!("expected target row"),
        }
    }

    #[test]
    fn handles_quotes_cdata_and_comments_across_small_chunks() {
        let xml = b"<worksheet><sheetData><!-- <row r=\"7\"> --><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t><![CDATA[<row r=\"8\">]]></t></is></c></row><row r=\"2\"><c r=\"A2\"><v>2</v></c></row></sheetData></worksheet>";
        for chunk in [1usize, 2, 3, 7, 64] {
            let mut reader = std::io::BufReader::with_capacity(
                chunk,
                Cursor::new(xml.as_slice()),
            );
            match skip_rows_before(&mut reader, 1).expect("skip") {
                SkipOutcome::Found { prefix, skipped } => {
                    assert_eq!(skipped, 1, "chunk {chunk}");
                    let text = String::from_utf8_lossy(&prefix);
                    assert!(
                        text.starts_with("<worksheet><sheetData>"),
                        "chunk {chunk}: {text}"
                    );
                    assert!(
                        text.ends_with("<row r=\"2\">"),
                        "chunk {chunk}: {text}"
                    );
                }
                _ => panic!("expected target row for chunk {chunk}"),
            }
        }
    }

    #[test]
    fn missing_row_number_falls_back_and_past_end_is_reported() {
        let mut reader = Cursor::new(b"<worksheet><sheetData><row><c/></row></sheetData></worksheet>".as_slice());
        assert!(matches!(
            skip_rows_before(&mut reader, 1),
            Ok(SkipOutcome::NeedsFullScan)
        ));
        let mut reader = Cursor::new(b"<worksheet><sheetData><row r=\"1\"/><row r=\"2\"/></sheetData></worksheet>".as_slice());
        match skip_rows_before(&mut reader, 10).expect("skip") {
            SkipOutcome::PastEnd { skipped } => assert_eq!(skipped, 2),
            _ => panic!("expected past end"),
        }
    }

    #[test]
    fn keeps_prefixed_preamble_and_quoted_multi_char_rows() {
        let xml = b"<?xml version=\"1.0\"?><x:worksheet xmlns:x=\"urn:x\"><x:dimension ref=\"A1:C50000\"/><x:sheetData><x:row r='1'><x:c r='A1'><x:v>1</x:v></x:c></x:row><x:row spans='1:3' r='50000'><x:c r='A50000'><x:v>9</x:v></x:c></x:row></x:sheetData></x:worksheet>";
        for chunk in [1usize, 2, 5, 17, 512] {
            let mut reader = std::io::BufReader::with_capacity(
                chunk,
                Cursor::new(xml.as_slice()),
            );
            match skip_rows_before(&mut reader, 49_999).expect("skip") {
                SkipOutcome::Found { prefix, skipped } => {
                    assert_eq!(skipped, 1, "chunk {chunk}");
                    let text = String::from_utf8_lossy(&prefix);
                    assert!(
                        text.contains("<?xml version=\"1.0\"?>")
                            && text.contains("<x:worksheet xmlns:x=\"urn:x\">")
                            && text.contains("<x:dimension ref=\"A1:C50000\"/>")
                            && text.contains("<x:sheetData>"),
                        "chunk {chunk}: {text}"
                    );
                    assert!(
                        text.ends_with("<x:row spans='1:3' r='50000'>"),
                        "chunk {chunk}: {text}"
                    );
                }
                _ => panic!("expected target row for chunk {chunk}"),
            }
        }
    }

    #[test]
    fn row_before_sheet_data_or_oversized_preamble_uses_full_scan() {
        let mut reader = Cursor::new(b"<worksheet><row r=\"2\"/></worksheet>".as_slice());
        assert!(matches!(
            skip_rows_before(&mut reader, 1),
            Ok(SkipOutcome::NeedsFullScan)
        ));
        let mut xml = b"<worksheet>".to_vec();
        xml.resize(MAX_PREAMBLE_BYTES + 16, b' ');
        xml.extend_from_slice(b"<sheetData><row r=\"2\"/></sheetData></worksheet>");
        let mut reader = Cursor::new(xml.as_slice());
        assert!(matches!(
            skip_rows_before(&mut reader, 1),
            Ok(SkipOutcome::NeedsFullScan)
        ));
    }
}
