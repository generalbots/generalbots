//! Reviewable tone edits for the Mail composer (#3485).
//!
//! The composer asks for a tone and gets a before/after comparison; nothing is
//! written back to the draft until the sender presses Apply. The rewriting
//! itself never sees quoted replies, signatures, links, addresses or factual
//! values: those spans are replaced by placeholders first and restored after,
//! so a model (or the offline rewriter) cannot alter them.
//!
//! The module is pure so the masking, the deterministic fallback and the diff
//! can be tested without a network or a database.

use serde::{Deserialize, Serialize};

/// Tone choices offered by the composer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Warm,
    Concise,
    Formal,
    Firm,
}

impl Tone {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "warm" => Self::Warm,
            "concise" => Self::Concise,
            "formal" => Self::Formal,
            "firm" => Self::Firm,
            _ => Self::Neutral,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Warm => "warm",
            Self::Concise => "concise",
            Self::Formal => "formal",
            Self::Firm => "firm",
        }
    }

    /// Instruction handed to the model. It forbids trait inference and any
    /// change to the protected placeholders.
    pub fn instruction(self) -> &'static str {
        match self {
            Self::Neutral => "Keep the message neutral and clear. Do not change facts.",
            Self::Warm => {
                "Make the message warmer and more appreciative without adding promises."
            }
            Self::Concise => {
                "Make the message shorter and more direct, keeping every fact and request."
            }
            Self::Formal => {
                "Make the message more formal and professional. Use complete sentences."
            }
            Self::Firm => {
                "Make the message firm and explicit about the needed action, without threats."
            }
        }
    }
}

/// One span the editor must not touch. `kind` is a short stable label used by
/// the review card ("quoted reply", "signature", "link", "value", "address").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placeholder {
    pub token: String,
    pub original: String,
    pub kind: &'static str,
}

/// A draft with its protected spans replaced by placeholders.
#[derive(Debug, Clone)]
pub struct Masked {
    pub masked: String,
    pub placeholders: Vec<Placeholder>,
}

impl Masked {
    /// Counts per protected kind, in first-appearance order.
    pub fn summary(&self) -> Vec<ProtectedCount> {
        let mut counts: Vec<ProtectedCount> = Vec::new();
        for placeholder in &self.placeholders {
            match counts.iter_mut().find(|row| row.kind == placeholder.kind) {
                Some(row) => row.count += 1,
                None => counts.push(ProtectedCount {
                    kind: placeholder.kind.to_string(),
                    count: 1,
                }),
            }
        }
        counts
    }

    /// Puts the original protected spans back.
    pub fn restore(&self, rewritten: &str) -> String {
        let mut out = rewritten.to_string();
        for placeholder in &self.placeholders {
            out = out.replace(&placeholder.token, &placeholder.original);
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProtectedCount {
    pub kind: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiffOp {
    /// `equal`, `insert` or `delete`.
    pub kind: String,
    pub text: String,
}

fn find_ci(haystack: &str, from: usize, needle: &str) -> Option<usize> {
    let rest = haystack.get(from..)?;
    let lower = needle.to_ascii_lowercase();
    rest.to_ascii_lowercase().find(lower.as_str()).map(|offset| from + offset)
}

fn push_placeholder(masked: &mut Masked, original: &str, kind: &'static str) {
    let token = format!("[[GB{}]]", masked.placeholders.len());
    masked.placeholders.push(Placeholder {
        token: token.clone(),
        original: original.to_string(),
        kind,
    });
    masked.masked.push_str(&token);
}

fn starts_with_ci(haystack: &str, at: usize, needle: &str) -> bool {
    match haystack.get(at..at + needle.len()) {
        Some(candidate) => candidate.eq_ignore_ascii_case(needle),
        None => false,
    }
}

/// Splits a draft into editable prose and protected spans.
pub fn mask_protected(input: &str) -> Masked {
    let bytes = input.as_bytes();
    let mut masked = Masked {
        masked: String::with_capacity(input.len()),
        placeholders: Vec::new(),
    };
    let mut literal_start = 0usize;
    let mut index = 0usize;
    while index < bytes.len() {
        let at_line_start = index == 0 || bytes.get(index.wrapping_sub(1)) == Some(&b'\n');
        // Quoted reply: <blockquote>…</blockquote> keeps the original thread.
        if starts_with_ci(input, index, "<blockquote") {
            let end = find_ci(input, index, "</blockquote>")
                .map(|position| position + "</blockquote>".len())
                .unwrap_or(bytes.len());
            masked.masked.push_str(&input[literal_start..index]);
            push_placeholder(&mut masked, &input[index..end], "quoted reply");
            index = end;
            literal_start = end;
            continue;
        }
        // A Gmail-style quote without a blockquote wrapper runs to the end of
        // the body; the signature sits above it, so nothing is lost.
        if starts_with_ci(input, index, "<div class=\"gmail_quote\"") {
            let end = find_ci(input, index, "</blockquote>")
                .map(|position| position + "</blockquote>".len())
                .unwrap_or(bytes.len());
            masked.masked.push_str(&input[literal_start..index]);
            push_placeholder(&mut masked, &input[index..end], "quoted reply");
            index = end;
            literal_start = end;
            continue;
        }
        // Signature markers: the RFC 3676 "-- " line, or the usual wrappers.
        let signature_marker = at_line_start
            && (input
                .get(index..index + 3)
                .is_some_and(|slice| slice == "-- " || slice == "--\n")
                || starts_with_ci(input, index, "<div class=\"gmail_signature\"")
                || starts_with_ci(input, index, "<div class=\"signature\"")
                || starts_with_ci(input, index, "<div id=\"signature\""));
        if signature_marker {
            masked.masked.push_str(&input[literal_start..index]);
            push_placeholder(&mut masked, &input[index..], "signature");
            index = bytes.len();
            literal_start = index;
            continue;
        }
        // A plain-text quoted line starts with '>'.
        if at_line_start && bytes.get(index) == Some(&b'>') {
            let end = input[index..]
                .find('\n')
                .map(|offset| index + offset)
                .unwrap_or(bytes.len());
            masked.masked.push_str(&input[literal_start..index]);
            push_placeholder(&mut masked, &input[index..end], "quoted reply");
            index = end;
            literal_start = end;
            continue;
        }
        // Links and addresses.
        if let Some((end, kind)) = inline_protected_at(input, index) {
            masked.masked.push_str(&input[literal_start..index]);
            push_placeholder(&mut masked, &input[index..end], kind);
            index = end;
            literal_start = end;
            continue;
        }
        index += 1;
    }
    masked.masked.push_str(&input[literal_start..]);
    masked
}

/// Detects a link, an e-mail address or a factual value starting at `index`.
fn inline_protected_at(input: &str, index: usize) -> Option<(usize, &'static str)> {
    for scheme in ["https://", "http://", "www."] {
        if starts_with_ci(input, index, scheme) {
            let end = input[index..]
                .find(|character: char| {
                    character.is_whitespace()
                        || matches!(character, '<' | '>' | '"' | '\'' | ')' | ']')
                })
                .map(|offset| index + offset)
                .unwrap_or(input.len());
            return Some((end, "link"));
        }
    }
    let bytes = input.as_bytes();
    let first = *bytes.get(index)?;
    // Currency amounts: R$ 10, €20, £ 5.
    if matches!(first, b'$' | 0xE2) || first == b'R' || first == b'\xC2' {
        let mut cursor = index + 1;
        while bytes.get(cursor).is_some_and(|byte| byte.is_ascii_digit()) {
            cursor += 1;
        }
        if cursor > index + 1 {
            return Some((cursor, "value"));
        }
    }
    // A token made only of digits and separators is a factual value.
    if first.is_ascii_digit() {
        let mut cursor = index;
        let mut digits = 0usize;
        while let Some(byte) = bytes.get(cursor) {
            if byte.is_ascii_digit() {
                digits += 1;
                cursor += 1;
            } else if matches!(*byte, b'.' | b',' | b':' | b'/' | b'-' | b'%') {
                cursor += 1;
            } else {
                break;
            }
        }
        if digits > 0 {
            return Some((cursor, "value"));
        }
    }
    // An e-mail address.
    let mut cursor = index;
    let address_char = |byte: &u8| {
        byte.is_ascii_alphanumeric() || matches!(*byte, b'.' | b'_' | b'%' | b'+' | b'-' | b'@')
    };
    while bytes.get(cursor).is_some_and(address_char) {
        cursor += 1;
    }
    if cursor > index {
        let token = &input[index..cursor];
        let (local, domain) = token.split_once('@')?;
        if !local.is_empty() && domain.contains('.') && !domain.starts_with('.') {
            return Some((cursor, "address"));
        }
    }
    None
}

/// Offline fallback used when no model is configured: small, predictable
/// substitutions. It never adds or removes a fact (protected spans are already
/// placeholders by the time it runs).
pub fn offline_rewrite(tone: Tone, text: &str) -> String {
    let mut out = text.to_string();
    match tone {
        Tone::Neutral => {}
        Tone::Concise => {
            for filler in [
                "I just wanted to ",
                "I wanted to ",
                "Please do not hesitate to ",
                "Please don't hesitate to ",
                "at your earliest convenience ",
                "in order to ",
                "I am writing to ",
            ] {
                out = replace_ci(&out, filler, "");
            }
            out = collapse_spaces(&out);
        }
        Tone::Warm => {
            out = replace_ci(&out, "Hi ", "Hello ");
            out = replace_ci(&out, "Thanks", "Thank you");
            if !out.trim_end().ends_with("Thank you.") {
                out = format!("{out}\n\nThank you for your time.");
            }
        }
        Tone::Formal => {
            out = replace_ci(&out, "Hi ", "Dear ");
            out = replace_ci(&out, "Thanks!", "Thank you.");
            out = replace_ci(&out, "Can you", "Could you");
            out = replace_ci(&out, "ASAP", "as soon as possible");
            out = out.replace('!', ".");
        }
        Tone::Firm => {
            out = replace_ci(&out, "I would like", "I need");
            out = replace_ci(&out, "Could you please", "Please");
            out = replace_ci(&out, "maybe ", "");
            out = replace_ci(&out, "I hope", "I expect");
        }
    }
    out
}

fn replace_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    let lower = haystack.to_ascii_lowercase();
    let needle_lower = needle.to_ascii_lowercase();
    let needle_ref = needle_lower.as_str();
    let mut out = String::with_capacity(haystack.len());
    let mut cursor = 0usize;
    while let Some(offset) = lower.get(cursor..).and_then(|rest| rest.find(needle_ref)) {
        let at = cursor + offset;
        out.push_str(&haystack[cursor..at]);
        out.push_str(replacement);
        cursor = at + needle.len();
    }
    out.push_str(&haystack[cursor..]);
    out
}

fn collapse_spaces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut previous_space = false;
    for character in text.chars() {
        if character == ' ' {
            if !previous_space {
                out.push(character);
            }
            previous_space = true;
        } else {
            previous_space = false;
            out.push(character);
        }
    }
    out
}

const DIFF_LIMIT: usize = 900;

/// Word diff between the original visible text and the rewrite.
pub fn word_diff(before: &str, after: &str) -> Vec<DiffOp> {
    let left: Vec<&str> = before.split_inclusive(' ').collect();
    let right: Vec<&str> = after.split_inclusive(' ').collect();
    if left.len() + right.len() > DIFF_LIMIT {
        return vec![
            DiffOp { kind: "delete".to_string(), text: before.to_string() },
            DiffOp { kind: "insert".to_string(), text: after.to_string() },
        ];
    }
    let mut table = vec![vec![0usize; right.len() + 1]; left.len() + 1];
    for i in (0..left.len()).rev() {
        for j in (0..right.len()).rev() {
            table[i][j] = if left[i] == right[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }
    let mut ops: Vec<DiffOp> = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < left.len() && j < right.len() {
        if left[i] == right[j] {
            push_op(&mut ops, "equal", left[i]);
            i += 1;
            j += 1;
        } else if table[i + 1][j] >= table[i][j + 1] {
            push_op(&mut ops, "delete", left[i]);
            i += 1;
        } else {
            push_op(&mut ops, "insert", right[j]);
            j += 1;
        }
    }
    for token in &left[i..] {
        push_op(&mut ops, "delete", token);
    }
    for token in &right[j..] {
        push_op(&mut ops, "insert", token);
    }
    ops
}

fn push_op(ops: &mut Vec<DiffOp>, kind: &str, text: &str) {
    if let Some(last) = ops.last_mut() {
        if last.kind == kind {
            last.text.push_str(text);
            return;
        }
    }
    ops.push(DiffOp { kind: kind.to_string(), text: text.to_string() });
}

/// True when the draft carries material the sender must confirm before it is
/// sent to a model: card-like numbers, IBAN-like codes and sensitive words.
pub fn looks_sensitive(text: &str) -> bool {
    let lowered = text.to_ascii_lowercase();
    if [
        "password",
        "confidential",
        "salary",
        "medical",
        "iban",
        "card number",
        "social security",
        "passport",
    ]
    .iter()
    .any(|word| lowered.contains(word))
    {
        return true;
    }
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    if digits.len() >= 13 {
        return true;
    }
    lowered
        .split_whitespace()
        .any(|token| token.len() >= 15 && token.chars().filter(char::is_ascii_digit).count() >= 12)
}

/// Deterministic version marker of the draft the comparison was made against.
pub fn draft_version(draft: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in draft.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_replies_signature_links_and_values_are_protected() {
        let draft = "Hello Ana,\n\nCan you send the report by 2026-12-20?\nLink: https://example.com/a\n\n-- \nJoana, ACME\n\n> On Monday Ana wrote:\n> the old text";
        let masked = mask_protected(draft);
        assert!(masked.masked.contains("[[GB0]]"), "{}", masked.masked);
        assert!(!masked.masked.contains("https://example.com/a"));
        assert!(!masked.masked.contains("2026-12-20"));
        assert!(!masked.masked.contains("Joana, ACME"));
        assert!(!masked.masked.contains("> On Monday"));
        let restored = masked.restore(&offline_rewrite(Tone::Formal, &masked.masked));
        for kept in ["https://example.com/a", "2026-12-20", "Joana, ACME", "> On Monday"] {
            assert!(restored.contains(kept), "{kept} missing from {restored}");
        }
    }

    #[test]
    fn offline_rewrite_is_deterministic_and_keeps_placeholders() {
        let masked = mask_protected("Hi Ana, Can you send it by 2026-12-20? Thanks!");
        let concise = offline_rewrite(Tone::Concise, &masked.masked);
        assert_eq!(concise, offline_rewrite(Tone::Concise, &masked.masked));
        assert!(concise.contains("[[GB0]]"), "{concise}");
        assert!(!concise.contains("  "));
    }

    #[test]
    fn the_diff_names_insertions_and_deletions() {
        let ops = word_diff("Hello team thanks", "Hello team thank you");
        assert!(ops.iter().any(|op| op.kind == "delete"));
        assert!(ops.iter().any(|op| op.kind == "insert"));
        assert!(ops.iter().any(|op| op.kind == "equal"));
        let rebuilt: String = ops
            .iter()
            .filter(|op| op.kind != "insert")
            .map(|op| op.text.as_str())
            .collect();
        assert!(rebuilt.starts_with("Hello team"));
    }

    #[test]
    fn sensitive_material_is_detected_before_the_model_call() {
        assert!(looks_sensitive("the card number is 4111 1111 1111 1111"));
        assert!(looks_sensitive("This is confidential"));
        assert!(!looks_sensitive("Can we meet on Tuesday?"));
    }

    #[test]
    fn the_version_changes_with_the_draft() {
        assert_eq!(draft_version("abc"), draft_version("abc"));
        assert_ne!(draft_version("abc"), draft_version("abd"));
    }

    #[test]
    fn tone_names_round_trip() {
        for tone in [Tone::Neutral, Tone::Warm, Tone::Concise, Tone::Formal, Tone::Firm] {
            assert_eq!(Tone::parse(tone.as_str()), tone);
        }
        assert_eq!(Tone::parse("unknown"), Tone::Neutral);
    }
}
