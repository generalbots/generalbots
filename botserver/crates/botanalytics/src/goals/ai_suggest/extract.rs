//! JSON recovery from chatty model answers (#3252 follow-up 3).
//!
//! A reasoning model does not always put the JSON in `content`: the payload may
//! hold prose, a Markdown fence, or the object embedded in an explanation. The
//! contract must therefore be able to find the object before it declares
//! `unreadable_json`. [`json_candidates`] returns every plausible JSON
//! substring, highest priority first:
//!
//! 1. the whole trimmed answer (a clean completion);
//! 2. each fenced block (```` ```json … ``` ````, language tag optional);
//! 3. each balanced `{…}` block found in prose (strings and escapes respected);
//! 4. each balanced `[…]` block (a bare array answer).
//!
//! Candidates are deduplicated and capped, so a pathological answer cannot turn
//! extraction into a quadratic scan. Parsing a candidate is the contract's job:
//! a small object inside the prose simply fails to yield suggestions and the
//! next candidate is tried.

/// Most candidates one answer may offer before extraction gives up.
const MAX_JSON_CANDIDATES: usize = 12;

fn push_unique(candidates: &mut Vec<String>, candidate: &str) {
    let trimmed = candidate.trim();
    if trimmed.is_empty() || candidates.iter().any(|known| known == trimmed) {
        return;
    }
    if candidates.len() < MAX_JSON_CANDIDATES {
        candidates.push(trimmed.to_string());
    }
}

/// Contents of every triple-backtick block, in document order.
fn fenced_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("```") {
        let after_open = &rest[open + 3..];
        // Skip the fence's language tag (`json`, `JSON`, ...), if any.
        let Some(newline) = after_open.find('\n') else {
            break;
        };
        let body = &after_open[newline + 1..];
        let Some(close) = body.find("```") else {
            break;
        };
        blocks.push(body[..close].trim().to_string());
        rest = &body[close + 3..];
    }
    blocks
}

/// Every balanced `open…close` block, in document order.
///
/// String literals and their escapes are respected, so a brace inside a value
/// (`"Use the {team} rubric"`) never opens or closes a block.
fn balanced_blocks(text: &str, open: char, close: char) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (index, character) in text.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }
        if character == '"' {
            in_string = true;
        } else if character == open {
            if depth == 0 {
                start = index;
            }
            depth += 1;
        } else if character == close && depth > 0 {
            depth -= 1;
            if depth == 0 {
                let end = index + character.len_utf8();
                if end > start {
                    blocks.push(text[start..end].to_string());
                }
            }
        }
    }
    blocks
}

/// Candidate JSON substrings of `raw`, highest priority first.
pub(crate) fn json_candidates(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut candidates: Vec<String> = Vec::new();
    push_unique(&mut candidates, trimmed);
    for block in fenced_blocks(trimmed) {
        push_unique(&mut candidates, &block);
    }
    for block in balanced_blocks(trimmed, '{', '}') {
        push_unique(&mut candidates, &block);
    }
    for block in balanced_blocks(trimmed, '[', ']') {
        push_unique(&mut candidates, &block);
    }
    candidates
}
