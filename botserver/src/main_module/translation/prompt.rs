//! Prompt construction and reply parsing (#3096).
//!
//! The model is asked for the smallest, most parseable answer: the source
//! slices numbered exactly as sent, one translation per line, no commentary.
//! That shape keeps the cost of a batch predictable and lets the workspace show
//! a segment as soon as its line arrives, which is what the streaming draft
//! needs.

use super::glossary::GlossaryTerm;
use super::strategy::Strategy;

/// Instruction block sent with every batch.
#[must_use]
pub fn system_instruction(
    strategy: Strategy,
    source_language: &str,
    target_language: &str,
) -> String {
    format!(
        "You translate text for a professional reviewer. \
         Translate from {source_language} to {target_language}. \
         {instruction}\n\
         Reply with one line per numbered segment, starting with its number, \
         and nothing else: no introduction, no explanation, no quotation marks.",
        instruction = strategy.instruction(),
    )
}

/// The numbered segments of one batch.
#[must_use]
pub fn batch(
    instruction: &str,
    terms: &[GlossaryTerm],
    sources: &[String],
    offset: usize,
) -> String {
    let mut prompt = String::from(instruction);
    if !terms.is_empty() {
        prompt.push_str("\n\nTerminology — use exactly as written:\n");
        for term in terms {
            let source = &term.source;
            let target = &term.target;
            prompt.push_str(&format!("{source} -> {target}\n"));
        }
    }
    prompt.push_str("\n\nSegments:\n");
    for (index, source) in sources.iter().enumerate() {
        let number = index + offset;
        prompt.push_str(&format!("{number}. {source}\n"));
    }
    prompt
}

/// Maps the missed source terms back to the exact glossary rules the retry
/// must apply. Reporting only the source term would ask the model to repeat
/// the untranslated word instead of the required target form.
#[must_use]
pub fn correction_rules(terms: &[GlossaryTerm], missing: &[String]) -> Vec<String> {
    terms
        .iter()
        .filter(|term| missing.iter().any(|source| source == &term.source))
        .map(|term| format!("{} -> {}", term.source, term.target))
        .collect()
}

/// Follow-up for the terms a batch missed, with the segment repeated so the
/// model answers the same slice it was shown.
#[must_use]
pub fn correction(sources: &[String], offset: usize, missing: &[String]) -> String {
    let mut prompt = String::from(
        "Your previous translation ignored these terms, which must appear \
         exactly as written:\n",
    );
    for term in missing {
        prompt.push_str(&format!("- {term}\n"));
    }
    prompt.push_str("\nTranslate again, one line per numbered segment:\n");
    for (index, source) in sources.iter().enumerate() {
        let number = index + offset;
        prompt.push_str(&format!("{number}. {source}\n"));
    }
    prompt
}

/// One follow-up pass: the numbered segments with the text produced so far.
///
/// The reply is numbered exactly like a first pass, so both the single-shot and
/// the streaming runner parse a follow-up with the same code.
#[must_use]
pub fn stage(instruction: &str, sources: &[String], current: &[String], offset: usize) -> String {
    let mut prompt = String::from(instruction);
    prompt.push_str("\n\nReply with one line per numbered segment and nothing else.\n");
    for (index, (source, draft)) in sources.iter().zip(current.iter()).enumerate() {
        let number = index + offset;
        prompt.push_str(&format!("{number}. source: {source}\n"));
        prompt.push_str(&format!("{number}. draft: {draft}\n"));
    }
    prompt
}

/// Parses a numbered reply. A `None` slot means the model did not answer that
/// segment: the caller retries it or leaves it pending rather than guessing.
#[must_use]
pub fn parse_reply(raw: &str, expected: usize) -> Vec<Option<String>> {
    if expected == 0 {
        return Vec::new();
    }
    let numbered = parse_numbered(raw, expected);
    if numbered.iter().flatten().count() == expected {
        return numbered;
    }
    // The model ignored the numbering: fall back to line order, which is what
    // a straight list of translations looks like.
    let lines: Vec<&str> = raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if lines.len() == expected {
        return lines.iter().map(|line| Some(strip_marker(line))).collect();
    }
    numbered
}

fn parse_numbered(raw: &str, expected: usize) -> Vec<Option<String>> {
    let mut slots: Vec<Option<String>> = vec![None; expected];
    let mut current: Option<usize> = None;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match leading_index(trimmed) {
            Some(index) if index < expected => {
                let text = strip_marker(trimmed);
                if text.is_empty() {
                    continue;
                }
                slots[index] = Some(text);
                current = Some(index);
            }
            // A wrapped line continues the segment it belongs to.
            _ => {
                if let Some(index) = current {
                    if let Some(slot) = slots[index].as_mut() {
                        slot.push(' ');
                        slot.push_str(trimmed);
                    }
                }
            }
        }
    }
    slots
}

/// One streamed line: the zero-based segment index and its translation.
///
/// `None` means the line carries no marker, so the streaming reader keeps it
/// as a continuation of the segment before it.
#[must_use]
pub fn parse_line(line: &str) -> Option<(usize, String)> {
    let index = leading_index(line)?;
    let text = strip_marker(line);
    (!text.is_empty()).then_some((index, text))
}

/// Zero-based index of a leading `1.`, `[1]`, `1)` or `1:` marker.
fn leading_index(line: &str) -> Option<usize> {
    let trimmed = line.trim();
    let body = trimmed
        .strip_prefix('[')
        .or_else(|| trimmed.strip_prefix('('))
        .unwrap_or(trimmed);
    let digits: String = body.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    let index: usize = digits.parse().ok()?;
    let after = &body[digits.len()..];
    let separated = after
        .chars()
        .next()
        .is_some_and(|ch| matches!(ch, '.' | ')' | ':' | ']' | '-' | ' ' | '\t'));
    if !separated {
        return None;
    }
    (index >= 1).then_some(index - 1)
}

/// Drops a leading marker, leaving the translation text.
fn strip_marker(line: &str) -> String {
    let trimmed = line.trim();
    let body = trimmed
        .strip_prefix('[')
        .or_else(|| trimmed.strip_prefix('('))
        .unwrap_or(trimmed);
    let digits: String = body.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return trimmed.to_string();
    }
    let rest = &body[digits.len()..];
    let rest =
        rest.trim_start_matches(|ch: char| matches!(ch, '.' | ')' | ':' | ']' | '-' | ' ' | '\t'));
    rest.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources() -> Vec<String> {
        vec![
            "The invoice is late.".to_string(),
            "Please confirm the ledger.".to_string(),
        ]
    }

    #[test]
    fn the_prompt_numbers_the_batch_from_the_offset() {
        let prompt = batch("Translate.", &[], &sources(), 3);
        assert!(prompt.contains("3. The invoice is late."));
        assert!(prompt.contains("4. Please confirm the ledger."));
    }

    #[test]
    fn a_follow_up_pass_shows_source_and_draft_side_by_side() {
        let drafts = vec!["A fatura.".to_string(), "Confirme.".to_string()];
        let prompt = stage("Rewrite.", &sources(), &drafts, 1);
        assert!(prompt.contains("1. source: The invoice is late."));
        assert!(prompt.contains("1. draft: A fatura."));
        assert!(prompt.contains("2. draft: Confirme."));
    }

    #[test]
    fn terminology_is_listed_verbatim_in_the_prompt() {
        let terms = vec![GlossaryTerm {
            source: "invoice".to_string(),
            target: "Fatura".to_string(),
            note: String::new(),
            case_sensitive: false,
        }];
        let prompt = batch("Translate.", &terms, &sources(), 1);
        assert!(prompt.contains("invoice -> Fatura"));
    }

    #[test]
    fn a_numbered_reply_maps_every_line() {
        let raw = "1. A fatura está atrasada.\n2. Confirme o livro razão.";
        let parsed = parse_reply(raw, 2);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].as_deref(), Some("A fatura está atrasada."));
        assert_eq!(parsed[1].as_deref(), Some("Confirme o livro razão."));
    }

    #[test]
    fn bracket_and_colon_markers_are_accepted() {
        let raw = "[1] first one\n2) second one";
        let parsed = parse_reply(raw, 2);
        assert_eq!(parsed[0].as_deref(), Some("first one"));
        assert_eq!(parsed[1].as_deref(), Some("second one"));
    }

    #[test]
    fn a_wrapped_line_continues_its_segment() {
        let raw = "1. first line of the answer\nthat continues here\n2. second";
        let parsed = parse_reply(raw, 2);
        assert_eq!(
            parsed[0].as_deref(),
            Some("first line of the answer that continues here")
        );
        assert_eq!(parsed[1].as_deref(), Some("second"));
    }

    #[test]
    fn an_unnumbered_reply_falls_back_to_line_order() {
        let raw = "primeira linha\nsegunda linha";
        let parsed = parse_reply(raw, 2);
        assert_eq!(parsed[0].as_deref(), Some("primeira linha"));
        assert_eq!(parsed[1].as_deref(), Some("segunda linha"));
    }

    #[test]
    fn a_missing_segment_stays_unanswered() {
        let parsed = parse_reply("1. only the first one", 2);
        assert!(parsed[0].is_some());
        assert!(parsed[1].is_none());
    }

    #[test]
    fn a_number_inside_the_text_is_not_a_marker() {
        let parsed = parse_reply("1. the 2. values are 3.5 today", 1);
        assert_eq!(parsed[0].as_deref(), Some("the 2. values are 3.5 today"));
    }

    #[test]
    fn no_segments_means_no_reply() {
        assert!(parse_reply("anything", 0).is_empty());
    }

    #[test]
    fn a_streamed_line_reports_its_index_and_text() {
        assert_eq!(
            parse_line("2. second one"),
            Some((1, "second one".to_string()))
        );
        assert_eq!(
            parse_line("[3] third one"),
            Some((2, "third one".to_string()))
        );
        assert_eq!(parse_line("no marker here"), None);
        assert_eq!(parse_line("4."), None);
    }

    #[test]
    fn the_correction_names_every_term_that_was_missed() {
        let prompt = correction(&sources(), 1, &["invoice".to_string()]);
        assert!(prompt.contains("invoice"));
        assert!(prompt.contains("1. The invoice is late."));
    }

    #[test]
    fn correction_rules_carry_the_required_target_form() {
        let terms = vec![GlossaryTerm {
            source: "invoice".to_string(),
            target: "Fatura".to_string(),
            note: String::new(),
            case_sensitive: false,
        }];
        let rules = correction_rules(&terms, &["invoice".to_string()]);
        assert_eq!(rules, vec!["invoice -> Fatura".to_string()]);
        let prompt = correction(&sources(), 1, &rules);
        assert!(prompt.contains("invoice -> Fatura"));
    }
}
