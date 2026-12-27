//! Bounded line codec for the shared formatted-range planner (#4845).

use crate::bridge::{hex_decode, hex_encode};
use crate::formatted_range::{
    replace_formatted_range, FormattedFragment, FormattedRangeError, FormattedRangeRequest,
    FormattedRangeResult, FormattedRun, MAX_FORMATTED_RANGE_BYTES, MAX_FORMATTED_RANGE_RUNS,
};

const HEADER: &str = "GBFR1";

fn parse_usize(value: &str) -> Result<usize, FormattedRangeError> {
    value
        .parse::<usize>()
        .map_err(|_| FormattedRangeError::InvalidEncoding)
}

fn parse_optional_u64(value: &str) -> Result<Option<u64>, FormattedRangeError> {
    if value == "-" {
        return Ok(None);
    }
    value
        .parse::<u64>()
        .map(Some)
        .map_err(|_| FormattedRangeError::InvalidEncoding)
}

fn decode_hex_text(value: &str) -> Result<String, FormattedRangeError> {
    let bytes = hex_decode(value).map_err(|_| FormattedRangeError::InvalidEncoding)?;
    String::from_utf8(bytes).map_err(|_| FormattedRangeError::InvalidEncoding)
}

fn decode_hex_style(value: &str) -> Result<String, FormattedRangeError> {
    decode_hex_text(value)
}

fn encode_flags(run: &FormattedRun) -> String {
    format!(
        "{}{}{}",
        if run.field { 1 } else { 0 },
        if run.link { 1 } else { 0 },
        if run.line_break_before { 1 } else { 0 }
    )
}

fn decode_flags(value: &str) -> Result<(bool, bool, bool), FormattedRangeError> {
    if value.len() != 3 {
        return Err(FormattedRangeError::InvalidEncoding);
    }
    let mut bits = [false; 3];
    for (index, ch) in value.chars().enumerate() {
        bits[index] = match ch {
            '0' => false,
            '1' => true,
            _ => return Err(FormattedRangeError::InvalidEncoding),
        };
    }
    Ok((bits[0], bits[1], bits[2]))
}

/// Encodes one planner request as bounded `GBFR1` text.
pub fn encode_formatted_range_request(request: &FormattedRangeRequest) -> Vec<u8> {
    let mut lines = vec![
        HEADER.to_string(),
        format!(
            "selection={}:{}:{}:{}",
            request.start_run,
            request.end_run,
            request.start_utf16,
            request.end_utf16
        ),
        format!(
            "revision={}:{}",
            request
                .expected_revision
                .map(|value| value.to_string())
                .unwrap_or_else(|| "-".to_string()),
            request
                .current_revision
                .map(|value| value.to_string())
                .unwrap_or_else(|| "-".to_string())
        ),
        format!("replacement={}", hex_encode(request.replacement.as_bytes())),
    ];
    for run in &request.runs {
        lines.push(format!(
            "run={},{},{},{}",
            run.run_id,
            encode_flags(run),
            hex_encode(run.style_id.as_bytes()),
            hex_encode(run.text.as_bytes())
        ));
    }
    let mut out = lines.join("\n").into_bytes();
    out.push(b'\n');
    out
}

/// Decodes a bounded `GBFR1` request.
pub fn decode_formatted_range_request(
    input: &[u8],
) -> Result<FormattedRangeRequest, FormattedRangeError> {
    if input.len() > MAX_FORMATTED_RANGE_BYTES * 2 + 4096 {
        return Err(FormattedRangeError::TooLarge);
    }
    let text = std::str::from_utf8(input).map_err(|_| FormattedRangeError::InvalidEncoding)?;
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return Err(FormattedRangeError::InvalidEncoding);
    }
    let mut selection: Option<(usize, usize, usize, usize)> = None;
    let mut revision: Option<(Option<u64>, Option<u64>)> = None;
    let mut replacement: Option<String> = None;
    let mut runs = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let Some((kind, value)) = line.split_once('=') else {
            return Err(FormattedRangeError::InvalidEncoding);
        };
        match kind {
            "selection" => {
                if selection.is_some() {
                    return Err(FormattedRangeError::InvalidEncoding);
                }
                let fields: Vec<&str> = value.split(':').collect();
                if fields.len() != 4 {
                    return Err(FormattedRangeError::InvalidEncoding);
                }
                selection = Some((
                    parse_usize(fields[0])?,
                    parse_usize(fields[1])?,
                    parse_usize(fields[2])?,
                    parse_usize(fields[3])?,
                ));
            }
            "revision" => {
                if revision.is_some() {
                    return Err(FormattedRangeError::InvalidEncoding);
                }
                let fields: Vec<&str> = value.split(':').collect();
                if fields.len() != 2 {
                    return Err(FormattedRangeError::InvalidEncoding);
                }
                revision = Some((
                    parse_optional_u64(fields[0])?,
                    parse_optional_u64(fields[1])?,
                ));
            }
            "replacement" => {
                if replacement.is_some() {
                    return Err(FormattedRangeError::InvalidEncoding);
                }
                replacement = Some(decode_hex_text(value)?);
            }
            "run" => {
                let fields: Vec<&str> = value.split(',').collect();
                if fields.len() != 4 {
                    return Err(FormattedRangeError::InvalidEncoding);
                }
                let (field, link, line_break_before) = decode_flags(fields[1])?;
                runs.push(FormattedRun {
                    run_id: parse_usize(fields[0])?,
                    style_id: decode_hex_style(fields[2])?,
                    text: decode_hex_text(fields[3])?,
                    field,
                    link,
                    line_break_before,
                });
            }
            _ => return Err(FormattedRangeError::InvalidEncoding),
        }
    }
    if runs.len() > MAX_FORMATTED_RANGE_RUNS {
        return Err(FormattedRangeError::TooLarge);
    }
    let (start_run, end_run, start_utf16, end_utf16) =
        selection.ok_or(FormattedRangeError::InvalidEncoding)?;
    let (expected_revision, current_revision) =
        revision.ok_or(FormattedRangeError::InvalidEncoding)?;
    let replacement = replacement.ok_or(FormattedRangeError::InvalidEncoding)?;
    Ok(FormattedRangeRequest {
        runs,
        start_run,
        end_run,
        start_utf16,
        end_utf16,
        replacement,
        expected_revision,
        current_revision,
    })
}

/// Encodes a successful planner result as bounded `GBFR1` text.
pub fn encode_formatted_range_result(result: &FormattedRangeResult) -> Vec<u8> {
    let mut lines = vec![
        HEADER.to_string(),
        "status=ok".to_string(),
        format!("combined={}", hex_encode(result.combined_text.as_bytes())),
    ];
    for fragment in &result.fragments {
        lines.push(fragment_line(fragment));
    }
    let mut out = lines.join("\n").into_bytes();
    out.push(b'\n');
    out
}

fn fragment_line(fragment: &FormattedFragment) -> String {
    format!(
        "fragment={},{},{}",
        fragment.run_id,
        hex_encode(fragment.style_id.as_bytes()),
        hex_encode(fragment.text.as_bytes())
    )
}

/// Encodes one refusal code as bounded `GBFR1` text.
pub fn encode_formatted_range_error(error: FormattedRangeError) -> Vec<u8> {
    format!("{HEADER}\nstatus=error\ncode={}\n", error.code()).into_bytes()
}

/// Runs the shared planner over one encoded request, returning encoded output.
pub fn plan_formatted_range_text(input: &str) -> String {
    let outcome = decode_formatted_range_request(input.as_bytes())
        .and_then(|request| replace_formatted_range(&request));
    let bytes = match outcome {
        Ok(result) => encode_formatted_range_result(&result),
        Err(error) => encode_formatted_range_error(error),
    };
    String::from_utf8_lossy(&bytes).into_owned()
}
