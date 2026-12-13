//! Statements that were advertised by `get_all_keywords()` but never had a
//! registration behind them (issues #3567, #3568).
//!
//! The four governance phrases are product descriptions: approval, impact
//! simulation, constraint checking and audit recording live in the API and the
//! compliance tables, not in the BASIC engine. The two multi-bot phrases are
//! likewise not statements: `BROADCAST` exists only with an explicit recipient
//! collection, and only `TRANSFER TO HUMAN` exists on the transfer side.
//!
//! A script that uses one of these forms must stop before dispatch with an
//! explicit diagnostic. Leaving it to Rhai produced an opaque "variable not
//! found" (or, worse, could look like an accepted guard) and did not tell the
//! author which form is supported.
//!
//! `ADD TOOL` belongs here too (issue #3559): it was a pre-release spelling of
//! `USE TOOL` and never had a registration, so a legacy script compiled to a
//! call that did not exist. The shipped templates were migrated to `USE TOOL`;
//! a Drive/ALM copy that still uses `ADD TOOL` stops here with the replacement
//! instead of silently missing the tool association.

use crate::basic_errors::BasicError;

/// Phrases that must never be emitted as executable BASIC, with the reason
/// printed in the compile diagnostic. The canonical form is
/// `BROADCAST message TO recipients` (recipients must be a list); a bare
/// `TO BOTS` is not a recipient collection.
pub const UNAVAILABLE_STATEMENTS: &[(&str, &str)] = &[
    (
        "ADD TOOL",
        "use `USE TOOL` followed by the tool name as its single argument; \
         `ADD TOOL` never had a registration, so no tool was associated with \
         the session",
    ),
    (
        "AUDIT LOG",
        "audit entries are written by the compliance/audit API after an action \
         succeeds; a BASIC statement cannot record an event that did not happen",
    ),
    (
        "BROADCAST TO BOTS",
        "use `BROADCAST message TO recipients` with an explicit list of \
         recipients; `BOTS` is not a recipient collection, so nothing is delivered",
    ),
    (
        "CHECK CONSTRAINTS",
        "constraint checks belong to the validation API; there is no runtime \
         statement with this name",
    ),
    (
        "ON CHANGE",
        "folder and record monitoring is configured in the app/API; no Rhai \
         statement or compiler directive with this name exists",
    ),
    (
        "REQUIRE APPROVAL",
        "approval is requested through the human-approval tool and its \
         `approval_*` functions; a comment or this phrase is not an approval",
    ),
    (
        "SIMULATE IMPACT",
        "impact simulation is a preview API and has no BASIC statement; a \
         preview must never be executed as the real action",
    ),
    (
        "TRANSFER CONVERSATION",
        "use `TRANSFER TO HUMAN` to hand a conversation to a person; no bot-to-bot \
         conversation ownership transfer is registered",
    ),
];

const CODE: &str = "E-BAS-0002";

/// Return an explicit diagnostic for the first unavailable statement in
/// `source`, or `None` when the source is clean.
///
/// The scan is statement-aware: whole-line comments (`'`, `REM`, `//`) and
/// quoted strings are ignored, and a phrase only matches at the start of a
/// statement (line start or an inline `THEN`/`ELSE` branch). A longer keyword
/// (`AUDIT LOGS`) or an expression use (`x = AUDIT LOG`) never matches.
pub fn diagnose(source: &str) -> Option<BasicError> {
    for (index, line) in source.lines().enumerate() {
        if is_comment_line(line) {
            continue;
        }
        let code = masked_code(line);
        for start in statement_starts(&code) {
            let statement = &code[start..];
            for (phrase, reason) in UNAVAILABLE_STATEMENTS {
                if matches_statement(statement, phrase) {
                    return Some(BasicError::new(
                        CODE,
                        format!(
                            "line {}: `{phrase}` is not a registered BASIC statement. {reason}",
                            index + 1
                        ),
                    ));
                }
            }
        }
    }
    None
}

fn is_comment_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    let upper = trimmed.to_ascii_uppercase();
    upper.starts_with('\'')
        || upper.starts_with("//")
        || (upper.starts_with("REM") && upper[3..].chars().next().is_none_or(|c| !is_ident_char(c)))
}

/// Blank out comments and the contents of string literals so quoted text and
/// trailing comments cannot be mistaken for a statement.
fn masked_code(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = bytes.to_vec();
    let mut in_string = false;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'"' {
            in_string = !in_string;
            out[index] = b' ';
        } else if in_string {
            out[index] = b' ';
        } else if byte == b'\'' {
            out[index..].fill(b' ');
            break;
        } else if byte == b'/' && bytes.get(index + 1) == Some(&b'/') {
            out[index..].fill(b' ');
            break;
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Offsets where a statement starts: the first non-space character and the
/// first non-space character after an inline `THEN` or `ELSE`.
fn statement_starts(code: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    if let Some(first) = first_non_space(code) {
        starts.push(first);
    }
    let upper = code.to_ascii_uppercase();
    for token in ["THEN", "ELSE"] {
        for (offset, _) in upper.match_indices(token) {
            if !is_word_boundary(&upper, offset, token.len()) {
                continue;
            }
            if let Some(start) = first_non_space(&code[offset + token.len()..]) {
                starts.push(offset + token.len() + start);
            }
        }
    }
    starts.sort_unstable();
    starts.dedup();
    starts
}

fn first_non_space(text: &str) -> Option<usize> {
    text.char_indices()
        .find_map(|(index, c)| (!c.is_whitespace()).then_some(index))
}

fn is_word_boundary(text: &str, offset: usize, len: usize) -> bool {
    let before = text[..offset].chars().next_back();
    let after = text[offset + len..].chars().next();
    !before.is_some_and(is_ident_char) && !after.is_some_and(is_ident_char)
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn matches_statement(statement: &str, phrase: &str) -> bool {
    if phrase == "BROADCAST TO BOTS" {
        return is_broadcast_to_bots(statement);
    }
    starts_with_phrase(statement, phrase)
}

fn starts_with_phrase(statement: &str, phrase: &str) -> bool {
    let upper = statement.to_ascii_uppercase();
    if !upper.starts_with(phrase) {
        return false;
    }
    upper[phrase.len()..]
        .chars()
        .next()
        .is_none_or(|c| !is_ident_char(c))
}

/// `BROADCAST ... TO BOTS` — the destination is the advertised phrase, not the
/// `recipients` collection the registered form requires.
fn is_broadcast_to_bots(statement: &str) -> bool {
    if !starts_with_phrase(statement, "BROADCAST") {
        return false;
    }
    let upper = statement.to_ascii_uppercase();
    let trimmed = upper.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ';' | ')'));
    match trimmed.rfind("TO BOTS") {
        Some(offset) => {
            let before = trimmed[..offset].chars().next_back();
            let after = trimmed[offset + "TO BOTS".len()..].chars().next();
            !before.is_some_and(is_ident_char) && !after.is_some_and(is_ident_char)
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(source: &str) -> String {
        match diagnose(source) {
            Some(error) => error.message,
            None => String::new(),
        }
    }

    #[test]
    fn every_governance_phrase_is_rejected() {
        for phrase in [
            "AUDIT LOG \"user.login\"",
            "CHECK CONSTRAINTS",
            "ON CHANGE \"inbox\"",
            "REQUIRE APPROVAL",
            "SIMULATE IMPACT",
        ] {
            let text = message(phrase);
            assert!(
                text.contains("not a registered BASIC statement"),
                "{phrase}: {text}"
            );
            assert!(text.starts_with("line 1:"), "{phrase}: {text}");
        }
    }

    #[test]
    fn add_tool_is_retired_with_the_use_tool_replacement() {
        // #3559: the old spelling must stop compilation with the replacement,
        // and it must not match the registered `USE TOOL` form.
        for source in [
            "ADD TOOL \"weather\"",
            "add tool \"weather\"",
            "IF ready THEN ADD TOOL \"weather\"",
        ] {
            let text = message(source);
            assert!(text.contains("`ADD TOOL`"), "{source}: {text}");
            assert!(text.contains("USE TOOL"), "{source}: {text}");
            assert!(text.starts_with("line 1:"), "{source}: {text}");
        }
        for source in [
            "USE TOOL \"weather\"",
            "use tool \"weather\"",
            "TALK \"ADD TOOL is retired\"",
            "' ADD TOOL was the old spelling",
            "ADD TOOLBOX \"x\"",
        ] {
            assert!(diagnose(source).is_none(), "{source}");
        }
    }

    #[test]
    fn comments_and_quoted_text_are_not_statements() {
        for source in [
            "' AUDIT LOG is only a comment",
            "REM TRANSFER CONVERSATION is only a comment",
            "// REQUIRE APPROVAL is only a comment",
            "' ON CHANGE describes a setting, not a statement",
            "TALK \"AUDIT LOG\"",
            "TALK \"ON CHANGE\"",
            "TALK \"IF ready THEN AUDIT LOG\"",
            "BROADCAST \"TO BOTS\"",
            "message = \"TRANSFER CONVERSATION TO billing\"",
        ] {
            assert!(diagnose(source).is_none(), "{source}");
        }
    }

    #[test]
    fn longer_names_and_expressions_do_not_match() {
        for source in [
            "AUDIT LOGS \"x\"",
            "result = AUDIT LOG",
            "TALK str(REQUIRE APPROVAL)",
            "count = CHECK CONSTRAINTS + 1",
        ] {
            assert!(diagnose(source).is_none(), "{source}");
        }
    }

    #[test]
    fn inline_then_branch_is_still_a_statement() {
        let text = message("IF ready THEN AUDIT LOG \"approved\"");
        assert!(text.contains("`AUDIT LOG`"), "{text}");
    }

    #[test]
    fn broadcast_requires_an_explicit_recipient_list() {
        let text = message("BROADCAST \"maintenance\" TO BOTS");
        assert!(text.contains("`BROADCAST TO BOTS`"), "{text}");
        assert!(text.contains("nothing is delivered"), "{text}");
        let inline = message("IF ready THEN BROADCAST \"maintenance\" TO BOTS");
        assert!(inline.contains("`BROADCAST TO BOTS`"), "{inline}");
        let commented = message("BROADCAST \"maintenance\" TO BOTS ' all bots");
        assert!(commented.contains("`BROADCAST TO BOTS`"), "{commented}");
        for source in [
            "BROADCAST \"maintenance\" TO recipients",
            "BROADCAST \"TO BOTS\" TO recipients",
            "BROADCAST \"maintenance\" TO BOTS_EXTRA",
        ] {
            assert!(diagnose(source).is_none(), "{source}");
        }
    }

    #[test]
    fn transfer_conversation_is_rejected_but_transfer_to_human_is_not() {
        let text = message("TRANSFER CONVERSATION TO \"billing\"");
        assert!(text.contains("TRANSFER TO HUMAN"), "{text}");
        assert!(diagnose("TRANSFER TO HUMAN").is_none());
    }

    #[test]
    fn diagnostic_reports_the_offending_line() {
        let text = message("TALK \"hello\"\n\nAUDIT LOG \"done\"");
        assert!(text.starts_with("line 3:"), "{text}");
    }
}
