//! Text protocol for the shared block-delta normalizer (#4833).
//!
//! Native tests and the WASM Web Worker exchange the same deterministic
//! `gb-docs-block-delta-v1` request and `gb-docs-block-delta-response-v1`
//! response. Fields are tab-separated with backslash escaping so HTML and
//! UTF-8 text survive unchanged without a JSON dependency in the leaf build.

use super::block_delta::{
    normalize_block_delta, BlockDeltaEntry, BlockDeltaRequest, BlockDeltaResult, BlockReplacement,
    RejectedBlockReplacement,
};

pub const REQUEST_HEADER: &str = "gb-docs-block-delta-v1";
pub const RESPONSE_HEADER: &str = "gb-docs-block-delta-response-v1";

pub fn escape_field(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

pub fn unescape_field(value: &str) -> Result<String, String> {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            _ => return Err("malformed-encoding".to_string()),
        }
    }
    Ok(out)
}

fn parse_u64(raw: &str) -> Result<u64, String> {
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("malformed-encoding".to_string());
    }
    raw.parse::<u64>().map_err(|_| "malformed-encoding".to_string())
}

fn parse_usize(raw: &str) -> Result<usize, String> {
    let value = parse_u64(raw)?;
    usize::try_from(value).map_err(|_| "malformed-encoding".to_string())
}

pub fn encode_block_delta_request(request: &BlockDeltaRequest) -> String {
    let mut out = String::new();
    out.push_str(REQUEST_HEADER);
    out.push('\n');
    out.push_str("META\t");
    out.push_str(&escape_field(&request.actor));
    out.push('\t');
    out.push_str(&request.base_version.to_string());
    out.push('\t');
    out.push_str(&request.entries.len().to_string());
    out.push('\n');
    for entry in &request.entries {
        out.push_str("ENTRY\t");
        out.push_str(&escape_field(&entry.block_id));
        out.push('\t');
        out.push_str(&escape_field(&entry.actor));
        out.push('\t');
        out.push_str(&entry.base_version.to_string());
        out.push('\t');
        out.push_str(&entry.seq.to_string());
        out.push('\t');
        out.push_str(&escape_field(&entry.html));
        out.push('\n');
    }
    out
}

pub fn decode_block_delta_request(input: &str) -> Result<BlockDeltaRequest, String> {
    let mut lines = input.lines();
    if lines.next() != Some(REQUEST_HEADER) {
        return Err("malformed-encoding".to_string());
    }
    let mut meta: Option<(String, u64, usize)> = None;
    let mut entries = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.first().copied() {
            Some("META") => {
                if fields.len() != 4 || meta.is_some() {
                    return Err("malformed-encoding".to_string());
                }
                meta = Some((
                    unescape_field(fields[1])?,
                    parse_u64(fields[2])?,
                    parse_usize(fields[3])?,
                ));
            }
            Some("ENTRY") => {
                if fields.len() != 6 {
                    return Err("malformed-encoding".to_string());
                }
                entries.push(BlockReplacement {
                    block_id: unescape_field(fields[1])?,
                    actor: unescape_field(fields[2])?,
                    base_version: parse_u64(fields[3])?,
                    seq: parse_u64(fields[4])?,
                    html: unescape_field(fields[5])?,
                });
            }
            _ => return Err("malformed-encoding".to_string()),
        }
    }
    let (actor, base_version, count) = meta.ok_or_else(|| "malformed-encoding".to_string())?;
    if entries.len() != count {
        return Err("malformed-encoding".to_string());
    }
    Ok(BlockDeltaRequest {
        actor,
        base_version,
        entries,
    })
}

pub fn encode_block_delta_response(result: &BlockDeltaResult) -> String {
    let mut out = String::new();
    out.push_str(RESPONSE_HEADER);
    out.push('\n');
    if result.ok {
        out.push_str("STATUS\tok\t");
        out.push_str(&escape_field(&result.actor));
        out.push('\t');
        out.push_str(&result.base_version.to_string());
        out.push('\n');
        for entry in &result.delta {
            out.push_str("DELTA\t");
            out.push_str(&escape_field(&entry.block_id));
            out.push('\t');
            out.push_str(&entry.seq.to_string());
            out.push('\t');
            out.push_str(&escape_field(&entry.actor));
            out.push('\t');
            out.push_str(&entry.base_version.to_string());
            out.push('\t');
            out.push_str(&escape_field(&entry.html));
            out.push('\t');
            out.push_str(
                &entry
                    .covered_sequences
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
            );
            out.push('\n');
        }
        for seq in &result.covered {
            out.push_str("COVERED\t");
            out.push_str(&seq.to_string());
            out.push('\n');
        }
        for rejected in &result.rejected {
            out.push_str("REJECTED\t");
            out.push_str(&escape_field(&rejected.block_id));
            out.push('\t');
            out.push_str(&rejected.seq.to_string());
            out.push('\t');
            out.push_str(&rejected.code);
            out.push('\t');
            out.push_str(&escape_field(&rejected.detail));
            out.push('\n');
        }
    } else {
        out.push_str("STATUS\trefused\t");
        out.push_str(&result.code);
        out.push('\t');
        out.push_str(&escape_field(&result.detail));
        out.push('\n');
    }
    out
}

pub fn decode_block_delta_response(input: &str) -> Result<BlockDeltaResult, String> {
    let mut lines = input.lines();
    if lines.next() != Some(RESPONSE_HEADER) {
        return Err("malformed-encoding".to_string());
    }
    let mut result = BlockDeltaResult::default();
    let mut status_seen = false;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.first().copied() {
            Some("STATUS") => {
                if status_seen {
                    return Err("malformed-encoding".to_string());
                }
                status_seen = true;
                match fields.get(1).copied() {
                    Some("ok") if fields.len() == 4 => {
                        result.ok = true;
                        result.actor = unescape_field(fields[2])?;
                        result.base_version = parse_u64(fields[3])?;
                    }
                    Some("refused") if fields.len() == 4 => {
                        return Ok(BlockDeltaResult {
                            ok: false,
                            code: fields[2].to_string(),
                            detail: unescape_field(fields[3])?,
                            ..Default::default()
                        });
                    }
                    _ => return Err("malformed-encoding".to_string()),
                }
            }
            Some("DELTA") => {
                if fields.len() != 7 {
                    return Err("malformed-encoding".to_string());
                }
                let covered_sequences = if fields[6].is_empty() {
                    Vec::new()
                } else {
                    fields[6]
                        .split(',')
                        .map(parse_u64)
                        .collect::<Result<Vec<_>, _>>()?
                };
                result.delta.push(BlockDeltaEntry {
                    block_id: unescape_field(fields[1])?,
                    seq: parse_u64(fields[2])?,
                    actor: unescape_field(fields[3])?,
                    base_version: parse_u64(fields[4])?,
                    html: unescape_field(fields[5])?,
                    covered_sequences,
                });
            }
            Some("COVERED") => {
                if fields.len() != 2 {
                    return Err("malformed-encoding".to_string());
                }
                result.covered.push(parse_u64(fields[1])?);
            }
            Some("REJECTED") => {
                if fields.len() != 5 {
                    return Err("malformed-encoding".to_string());
                }
                result.rejected.push(RejectedBlockReplacement {
                    block_id: unescape_field(fields[1])?,
                    seq: parse_u64(fields[2])?,
                    code: fields[3].to_string(),
                    detail: unescape_field(fields[4])?,
                });
            }
            _ => return Err("malformed-encoding".to_string()),
        }
    }
    if !status_seen {
        return Err("malformed-encoding".to_string());
    }
    Ok(result)
}

pub fn normalize_block_delta_text(input: &str) -> Result<String, String> {
    let request = decode_block_delta_request(input)?;
    Ok(encode_block_delta_response(&normalize_block_delta(&request)))
}

#[cfg(test)]
#[path = "block_delta_codec_tests.rs"]
mod tests;
