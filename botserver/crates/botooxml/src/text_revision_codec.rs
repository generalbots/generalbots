//! Bounded line codec for the shared text-revision resolver (#4830).

use crate::bridge::{hex_decode, hex_encode};
use crate::text_revision::{
    MarkedRun, ResolvedRun, ResolveAction, ResolveRevisionRequest, ResolveRevisionResult,
    RevisionDecision, RevisionError, RevisionKind, RevisionMark, RevisionView,
    MAX_TEXT_REVISION_BYTES,
};

fn flags_of(run_flags: (bool, bool, bool), protected: bool) -> String {
    format!(
        "{}{}{}{}",
        if run_flags.0 { 1 } else { 0 },
        if run_flags.1 { 1 } else { 0 },
        if run_flags.2 { 1 } else { 0 },
        if protected { 1 } else { 0 }
    )
}

fn parse_flags(value: &str) -> Result<(bool, bool, bool, bool), RevisionError> {
    if value.len() != 4 {
        return Err(RevisionError::InvalidEncoding);
    }
    let mut bits = [false; 4];
    for (index, ch) in value.chars().enumerate() {
        bits[index] = match ch {
            '0' => false,
            '1' => true,
            _ => return Err(RevisionError::InvalidEncoding),
        };
    }
    Ok((bits[0], bits[1], bits[2], bits[3]))
}

fn mark_fields(run: &MarkedRun) -> (&'static str, String) {
    match &run.mark {
        None => ("p", String::new()),
        Some(mark) => (
            match mark.kind {
                RevisionKind::Insert => "i",
                RevisionKind::Delete => "d",
            },
            hex_encode(mark.id.as_bytes()),
        ),
    }
}

fn parse_mark(token: &str, revision_hex: &str) -> Result<Option<RevisionMark>, RevisionError> {
    match token {
        "p" => {
            if revision_hex.is_empty() {
                Ok(None)
            } else {
                Err(RevisionError::InvalidEncoding)
            }
        }
        "i" | "d" => {
            if revision_hex.is_empty() {
                return Err(RevisionError::InvalidEncoding);
            }
            let bytes = hex_decode(revision_hex).map_err(|_| RevisionError::InvalidEncoding)?;
            let id = String::from_utf8(bytes).map_err(|_| RevisionError::InvalidEncoding)?;
            Ok(Some(RevisionMark {
                kind: if token == "i" {
                    RevisionKind::Insert
                } else {
                    RevisionKind::Delete
                },
                id,
            }))
        }
        _ => Err(RevisionError::InvalidEncoding),
    }
}

pub fn encode_resolve_request(request: &ResolveRevisionRequest) -> Vec<u8> {
    let mut lines = vec![
        "GBRV1".to_string(),
        format!(
            "selection={}:{}",
            request.selection_start, request.selection_end
        ),
    ];
    match &request.action {
        ResolveAction::View(view) => {
            lines.push("action=view".to_string());
            lines.push(format!("view={}", view.as_str()));
        }
        ResolveAction::Decide {
            kind,
            revision_id,
            decision,
        } => {
            lines.push("action=decide".to_string());
            lines.push(format!("kind={}", kind.as_str()));
            lines.push(format!("decision={}", decision.as_str()));
            lines.push(format!("revision={}", hex_encode(revision_id.as_bytes())));
        }
    }
    for run in &request.runs {
        let metadata = flags_of(
            (run.bold, run.italic, run.underline),
            run.protected,
        );
        let (mark, revision) = mark_fields(run);
        lines.push(format!(
            "run={},{mark},{revision},{}",
            metadata,
            hex_encode(run.text.as_bytes())
        ));
    }
    let mut out = lines.join("\n").into_bytes();
    out.push(b'\n');
    out
}

pub fn decode_resolve_request(input: &[u8]) -> Result<ResolveRevisionRequest, RevisionError> {
    if input.len() > MAX_TEXT_REVISION_BYTES {
        return Err(RevisionError::TooLarge);
    }
    let text = std::str::from_utf8(input).map_err(|_| RevisionError::InvalidEncoding)?;
    let mut lines = text.trim_end_matches('\n').split('\n');
    if lines.next() != Some("GBRV1") {
        return Err(RevisionError::InvalidEncoding);
    }
    let selection = lines.next().ok_or(RevisionError::InvalidEncoding)?;
    let selection = selection
        .strip_prefix("selection=")
        .ok_or(RevisionError::InvalidEncoding)?;
    let (start, end) = selection
        .split_once(':')
        .ok_or(RevisionError::InvalidEncoding)?;
    let selection_start = start
        .parse::<usize>()
        .map_err(|_| RevisionError::InvalidEncoding)?;
    let selection_end = end
        .parse::<usize>()
        .map_err(|_| RevisionError::InvalidEncoding)?;
    let action_line = lines.next().ok_or(RevisionError::InvalidEncoding)?;
    let action = match action_line {
        "action=view" => {
            let view_line = lines.next().ok_or(RevisionError::InvalidEncoding)?;
            let view = view_line
                .strip_prefix("view=")
                .ok_or(RevisionError::InvalidEncoding)?;
            ResolveAction::View(
                RevisionView::parse(view.trim()).ok_or(RevisionError::InvalidView)?,
            )
        }
        "action=decide" => {
            let kind_line = lines.next().ok_or(RevisionError::InvalidEncoding)?;
            let kind = kind_line
                .strip_prefix("kind=")
                .and_then(RevisionKind::parse)
                .ok_or(RevisionError::InvalidEncoding)?;
            let decision_line = lines.next().ok_or(RevisionError::InvalidEncoding)?;
            let decision = decision_line
                .strip_prefix("decision=")
                .and_then(RevisionDecision::parse)
                .ok_or(RevisionError::InvalidDecision)?;
            let revision_line = lines.next().ok_or(RevisionError::InvalidEncoding)?;
            let revision_hex = revision_line
                .strip_prefix("revision=")
                .ok_or(RevisionError::InvalidEncoding)?;
            let revision_id = String::from_utf8(
                hex_decode(revision_hex).map_err(|_| RevisionError::InvalidEncoding)?,
            )
            .map_err(|_| RevisionError::InvalidEncoding)?;
            ResolveAction::Decide {
                kind,
                revision_id,
                decision,
            }
        }
        _ => return Err(RevisionError::InvalidEncoding),
    };
    let mut runs = Vec::new();
    for line in lines {
        let payload = line
            .strip_prefix("run=")
            .ok_or(RevisionError::InvalidEncoding)?;
        let mut parts = payload.split(',');
        let metadata = parts.next().ok_or(RevisionError::InvalidEncoding)?;
        let mark_token = parts.next().ok_or(RevisionError::InvalidEncoding)?;
        let revision_hex = parts.next().ok_or(RevisionError::InvalidEncoding)?;
        let text_hex = parts.next().ok_or(RevisionError::InvalidEncoding)?;
        if parts.next().is_some() {
            return Err(RevisionError::InvalidEncoding);
        }
        let (bold, italic, underline, protected) = parse_flags(metadata)?;
        let mark = parse_mark(mark_token, revision_hex)?;
        let run_text = String::from_utf8(
            hex_decode(text_hex).map_err(|_| RevisionError::InvalidEncoding)?,
        )
        .map_err(|_| RevisionError::InvalidEncoding)?;
        runs.push(MarkedRun {
            text: run_text,
            bold,
            italic,
            underline,
            protected,
            mark,
        });
    }
    Ok(ResolveRevisionRequest {
        runs,
        selection_start,
        selection_end,
        action,
    })
}

pub fn encode_resolve_result(result: &ResolveRevisionResult) -> Vec<u8> {
    let mut lines = vec![
        "GBRV1".to_string(),
        "status=ok".to_string(),
        format!("original={}", hex_encode(result.original_text.as_bytes())),
        format!("final={}", hex_encode(result.final_text.as_bytes())),
    ];
    for id in &result.dropped_revisions {
        lines.push(format!("dropped={}", hex_encode(id.as_bytes())));
    }
    for id in &result.pending_revisions {
        lines.push(format!("pending={}", hex_encode(id.as_bytes())));
    }
    for run in &result.runs {
        let metadata = flags_of((run.bold, run.italic, run.underline), run.protected);
        let (mark_token, revision) = match &run.mark {
            None => ("p", String::new()),
            Some(mark) => (
                match mark.kind {
                    RevisionKind::Insert => "i",
                    RevisionKind::Delete => "d",
                },
                hex_encode(mark.id.as_bytes()),
            ),
        };
        lines.push(format!(
            "run={},{mark_token},{revision},{}",
            metadata,
            hex_encode(run.text.as_bytes())
        ));
    }
    let mut out = lines.join("\n").into_bytes();
    out.push(b'\n');
    out
}

pub fn encode_resolve_error(error: RevisionError) -> Vec<u8> {
    format!("GBRV1\nstatus=error\ncode={}\n", error.code()).into_bytes()
}

pub fn decode_resolve_result(input: &[u8]) -> Result<ResolveRevisionResult, RevisionError> {
    let text = std::str::from_utf8(input).map_err(|_| RevisionError::InvalidEncoding)?;
    let mut lines = text.trim_end_matches('\n').split('\n');
    if lines.next() != Some("GBRV1") {
        return Err(RevisionError::InvalidEncoding);
    }
    match lines.next() {
        Some("status=ok") => {}
        Some("status=error") => return Err(RevisionError::InvalidEncoding),
        _ => return Err(RevisionError::InvalidEncoding),
    }
    let original_line = lines.next().ok_or(RevisionError::InvalidEncoding)?;
    let final_line = lines.next().ok_or(RevisionError::InvalidEncoding)?;
    let decode_hex_text = |line: &str, prefix: &str| -> Result<String, RevisionError> {
        let value = line.strip_prefix(prefix).ok_or(RevisionError::InvalidEncoding)?;
        String::from_utf8(hex_decode(value).map_err(|_| RevisionError::InvalidEncoding)?)
            .map_err(|_| RevisionError::InvalidEncoding)
    };
    let original_text = decode_hex_text(original_line, "original=")?;
    let final_text = decode_hex_text(final_line, "final=")?;
    let mut dropped_revisions = Vec::new();
    let mut pending_revisions = Vec::new();
    let mut runs = Vec::new();
    for line in lines {
        if let Some(value) = line.strip_prefix("dropped=") {
            let id = String::from_utf8(
                hex_decode(value).map_err(|_| RevisionError::InvalidEncoding)?,
            )
            .map_err(|_| RevisionError::InvalidEncoding)?;
            dropped_revisions.push(id);
        } else if let Some(value) = line.strip_prefix("pending=") {
            let id = String::from_utf8(
                hex_decode(value).map_err(|_| RevisionError::InvalidEncoding)?,
            )
            .map_err(|_| RevisionError::InvalidEncoding)?;
            pending_revisions.push(id);
        } else if let Some(payload) = line.strip_prefix("run=") {
            let mut parts = payload.split(',');
            let metadata = parts.next().ok_or(RevisionError::InvalidEncoding)?;
            let mark_token = parts.next().ok_or(RevisionError::InvalidEncoding)?;
            let revision_hex = parts.next().ok_or(RevisionError::InvalidEncoding)?;
            let text_hex = parts.next().ok_or(RevisionError::InvalidEncoding)?;
            if parts.next().is_some() {
                return Err(RevisionError::InvalidEncoding);
            }
            let (bold, italic, underline, protected) = parse_flags(metadata)?;
            let mark = parse_mark(mark_token, revision_hex)?;
            let run_text = decode_hex_text(&format!("t={text_hex}"), "t=")?;
            runs.push(ResolvedRun {
                text: run_text,
                bold,
                italic,
                underline,
                protected,
                mark,
            });
        } else {
            return Err(RevisionError::InvalidEncoding);
        }
    }
    Ok(ResolveRevisionResult {
        runs,
        original_text,
        final_text,
        dropped_revisions,
        pending_revisions,
    })
}

