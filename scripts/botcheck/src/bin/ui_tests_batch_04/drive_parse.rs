//! Rust reimplementation of `botui/ui/suite/drive/modules/08_preview_parse.js`.
//! The JS module is a browser global (`window.DrivePreviewParse`); these
//! functions mirror its parsing, classification and highlighting contract so
//! the ported tests run without a JS VM.

use regex::Regex;

fn regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "invalid regex {pattern}: {error}");
            loop {}
        }
    }
}

#[path = "drive_parse_part2.rs"]
mod drive_parse_part2;
pub use drive_parse_part2::*;

#[derive(Clone, Debug, Default)]
pub struct ParseCsvOptions {
    pub max_rows: Option<usize>,
    pub max_cols: Option<usize>,
    pub max_chars: Option<usize>,
    pub delimiter: Option<char>,
}

impl ParseCsvOptions {
    pub fn max_rows(mut self, value: usize) -> Self {
        self.max_rows = Some(value);
        self
    }
    pub fn max_cols(mut self, value: usize) -> Self {
        self.max_cols = Some(value);
        self
    }
    pub fn max_chars(mut self, value: usize) -> Self {
        self.max_chars = Some(value);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseCsvResult {
    pub delimiter: char,
    pub delimiter_label: String,
    pub rows: Vec<Vec<String>>,
    pub header: Vec<String>,
    pub body: Vec<Vec<String>>,
    pub columns: usize,
    pub total_cols: usize,
    pub total_rows: usize,
    pub shown_rows: usize,
    pub truncated_rows: bool,
    pub truncated_cols: bool,
    pub ragged_rows: usize,
    pub source_truncated: bool,
    pub max_rows: usize,
    pub max_cols: usize,
    pub max_chars: usize,
}

struct Records {
    rows: Vec<Vec<String>>,
    total_rows: usize,
    total_cols: usize,
    ended_at_record_boundary: bool,
}

fn parse_records(text: &str, delimiter: char, max_rows: usize, max_cols: usize) -> Records {
    let chars: Vec<char> = text.chars().collect();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut fields_in_row: usize = 0;
    let mut total_rows: usize = 0;
    let mut total_cols: usize = 0;
    let mut ended_at_record_boundary = true;
    let mut in_quotes = false;
    let mut index = 0usize;
    let length = chars.len();

    fn push_field(field: &mut String, row: &mut Vec<String>, fields_in_row: &mut usize, max_cols: usize) {
        *fields_in_row += 1;
        if row.len() < max_cols {
            row.push(std::mem::take(field));
        } else {
            field.clear();
        }
    }

    fn push_row(
        row: &mut Vec<String>,
        rows: &mut Vec<Vec<String>>,
        fields_in_row: &mut usize,
        total_rows: &mut usize,
        total_cols: &mut usize,
        max_rows: usize,
    ) {
        *total_rows += 1;
        if *fields_in_row > *total_cols {
            *total_cols = *fields_in_row;
        }
        if rows.len() < max_rows {
            rows.push(std::mem::take(row));
        } else {
            row.clear();
        }
        *fields_in_row = 0;
    }

    while index < length {
        let ch = chars[index];
        if in_quotes {
            if ch == '"' {
                if index + 1 < length && chars[index + 1] == '"' {
                    field.push('"');
                    index += 2;
                    continue;
                }
                in_quotes = false;
                index += 1;
                ended_at_record_boundary = false;
                continue;
            }
            field.push(ch);
            index += 1;
            continue;
        }
        if ch == '"' && field.is_empty() {
            in_quotes = true;
            index += 1;
            ended_at_record_boundary = false;
            continue;
        }
        if ch == delimiter {
            push_field(&mut field, &mut row, &mut fields_in_row, max_cols);
            index += 1;
            ended_at_record_boundary = false;
            continue;
        }
        if ch == '\r' {
            push_field(&mut field, &mut row, &mut fields_in_row, max_cols);
            push_row(
                &mut row,
                &mut rows,
                &mut fields_in_row,
                &mut total_rows,
                &mut total_cols,
                max_rows,
            );
            index += if index + 1 < length && chars[index + 1] == '\n' {
                2
            } else {
                1
            };
            ended_at_record_boundary = true;
            continue;
        }
        if ch == '\n' {
            push_field(&mut field, &mut row, &mut fields_in_row, max_cols);
            push_row(
                &mut row,
                &mut rows,
                &mut fields_in_row,
                &mut total_rows,
                &mut total_cols,
                max_rows,
            );
            index += 1;
            ended_at_record_boundary = true;
            continue;
        }
        field.push(ch);
        index += 1;
        ended_at_record_boundary = false;
    }

    if !field.is_empty() || fields_in_row > 0 {
        push_field(&mut field, &mut row, &mut fields_in_row, max_cols);
        push_row(
            &mut row,
            &mut rows,
            &mut fields_in_row,
            &mut total_rows,
            &mut total_cols,
            max_rows,
        );
        ended_at_record_boundary = false;
    }

    Records {
        rows,
        total_rows,
        total_cols,
        ended_at_record_boundary,
    }
}

pub fn strip_bom(value: &str) -> String {
    value.strip_prefix('\u{feff}').unwrap_or(value).to_string()
}

pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn format_count(value: i64) -> String {
    let negative = value < 0;
    let digits = value.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if negative {
        out.push('-');
    }
    let len = digits.len();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (len - index) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn delimiter_label(delimiter: char) -> String {
    match delimiter {
        ',' => "comma".to_string(),
        ';' => "semicolon".to_string(),
        '\t' => "tab".to_string(),
        '|' => "pipe".to_string(),
        _ => "delimiter".to_string(),
    }
}

fn detect_delimiter(text: &str) -> char {
    let stripped = strip_bom(text);
    let sample: String = stripped.chars().take(8192).collect();
    let mut best = (',', -1isize);
    for candidate in [',', ';', '\t', '|'] {
        let probe = parse_records(&sample, candidate, 20, 200);
        let mut tally: Vec<(usize, usize)> = Vec::new();
        for record in &probe.rows {
            if record.len() < 2 {
                continue;
            }
            if let Some(entry) = tally.iter_mut().find(|(width, _)| *width == record.len()) {
                entry.1 += 1;
            } else {
                tally.push((record.len(), 1));
            }
        }
        let mut frequency = 0isize;
        let mut mode = 0isize;
        for (width, count) in tally {
            if count as isize > frequency {
                frequency = count as isize;
                mode = width as isize;
            }
        }
        let score = frequency * (mode - 1);
        if score > best.1 {
            best = (candidate, score);
        }
    }
    best.0
}

pub fn parse_csv(text: &str, options: ParseCsvOptions) -> ParseCsvResult {
    let max_rows = options.max_rows.filter(|v| *v > 0).unwrap_or(500);
    let max_cols = options.max_cols.filter(|v| *v > 0).unwrap_or(100);
    let max_chars = options.max_chars.filter(|v| *v > 0).unwrap_or(2_000_000);

    let mut source = strip_bom(text);
    let source_truncated = source.chars().count() > max_chars;
    if source_truncated {
        source = source.chars().take(max_chars).collect();
    }

    let delimiter = options.delimiter.unwrap_or_else(|| detect_delimiter(&source));
    let parsed = parse_records(&source, delimiter, max_rows, max_cols);
    let mut rows = parsed.rows;
    let mut total_rows = parsed.total_rows;
    if source_truncated && !parsed.ended_at_record_boundary && total_rows > 0 {
        total_rows -= 1;
        if rows.len() > total_rows {
            rows.pop();
        }
    }

    let header_width = rows.first().map(|row| row.len()).unwrap_or(0);
    let columns = header_width.max(parsed.total_cols).min(max_cols);
    let mut ragged_rows = 0usize;
    let mut normalized: Vec<Vec<String>> = Vec::new();
    for (row_index, cells) in rows.iter().enumerate() {
        if row_index > 0 && cells.len() != header_width {
            ragged_rows += 1;
        }
        let mut padded: Vec<String> = cells.iter().take(columns).cloned().collect();
        while padded.len() < columns {
            padded.push(String::new());
        }
        normalized.push(padded);
    }

    let header = normalized.first().cloned().unwrap_or_default();
    let body = if normalized.len() > 1 {
        normalized[1..].to_vec()
    } else {
        Vec::new()
    };
    let shown_rows = normalized.len();

    ParseCsvResult {
        delimiter,
        delimiter_label: delimiter_label(delimiter),
        rows: normalized,
        header,
        body,
        columns,
        total_cols: parsed.total_cols,
        total_rows,
        shown_rows,
        truncated_rows: total_rows > shown_rows,
        truncated_cols: parsed.total_cols > columns,
        ragged_rows,
        source_truncated,
        max_rows,
        max_cols,
        max_chars,
    }
}

fn format_bytes_label(chars: usize) -> String {
    if chars >= 1_048_576 {
        format!("{:.1} MB", chars as f64 / 1_048_576.0)
    } else if chars >= 1024 {
        format!("{} KB", ((chars as f64) / 1024.0).round() as usize)
    } else {
        format!("{} characters", format_count(chars as i64))
    }
}

pub fn truncation_notes(result: &ParseCsvResult) -> Vec<String> {
    let mut notes = Vec::new();
    let shown_data = result.shown_rows.saturating_sub(1);
    let total_data = result.total_rows.saturating_sub(1);
    if result.truncated_rows {
        notes.push(format!(
            "Showing first {} of {} rows.",
            format_count(shown_data as i64),
            format_count(total_data as i64)
        ));
    }
    if result.truncated_cols {
        notes.push(format!(
            "Showing first {} of {} columns.",
            format_count(result.columns as i64),
            format_count(result.total_cols as i64)
        ));
    }
    if result.ragged_rows > 0 {
        notes.push(format!(
            "{} row(s) had a different field count and were padded.",
            format_count(result.ragged_rows as i64)
        ));
    }
    if result.source_truncated {
        notes.push(format!(
            "Only the first {} were parsed.",
            format_bytes_label(result.max_chars)
        ));
    }
    notes
}

