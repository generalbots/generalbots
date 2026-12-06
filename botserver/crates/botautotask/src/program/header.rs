//! #3224 — the generated header of an AutoTask program.
//!
//! Every program generated for a goal names the objective (and, when it is
//! bound to one, the key result) in a fixed comment block at the top of the
//! file, so an operator reading `.gbdialog/{name}.bas` sees what the program is
//! for without cross-referencing the run row.
//!
//! The block is *replaced*, never appended: [`apply`] strips an existing
//! generated header before rendering the new one, so regenerating the same
//! program does not stack headers into the source.
//!
//! Header values come from a conversation, so they are flattened to one line
//! and length-capped: a newline in a header would break out of the comment and
//! inject statements into the program.

/// First line of the generated block; identifies it for replacement.
pub const HEADER_MARKER: &str = "' AUTOTASK PROGRAM (generated) - do not edit this header";
/// Label of the objective line inside the block.
pub const OBJECTIVE_LABEL: &str = "' objective: ";
/// Label of the key-result line inside the block.
pub const KEY_RESULT_LABEL: &str = "' key-result: ";
/// Comment line that closes the block.
pub const HEADER_SEPARATOR: &str = "'";
/// Longest header value kept, in characters.
pub const MAX_VALUE_CHARS: usize = 160;

/// Objective and key result a generated program serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramHeader {
    objective: String,
    key_result: Option<String>,
}

impl ProgramHeader {
    /// Builds a header. Empty values degrade to `unspecified`/`none` instead of
    /// emitting a label with no text.
    #[must_use]
    pub fn new(objective: &str, key_result: Option<&str>) -> Self {
        Self {
            objective: one_line(objective, "unspecified"),
            key_result: key_result.map(|value| one_line(value, "none")),
        }
    }

    /// The objective this program serves.
    #[must_use]
    pub fn objective(&self) -> &str {
        &self.objective
    }

    /// The key result this program serves, when one is bound.
    #[must_use]
    pub fn key_result(&self) -> Option<&str> {
        self.key_result.as_deref()
    }

    /// The comment block as it appears at the top of the file.
    #[must_use]
    pub fn render(&self) -> String {
        format!(
            "{HEADER_MARKER}\n{OBJECTIVE_LABEL}{}\n{KEY_RESULT_LABEL}{}\n{HEADER_SEPARATOR}\n",
            self.objective,
            self.key_result.as_deref().unwrap_or("none")
        )
    }
}

/// Returns `source` with exactly one generated header block on top.
///
/// Idempotent: an existing generated block is removed first, so applying the
/// same header twice yields the same file.
#[must_use]
pub fn apply(source: &str, header: &ProgramHeader) -> String {
    let body = strip(source);
    format!("{}{}", header.render(), body)
}

/// Removes the generated header block, leaving a program that has none alone.
#[must_use]
pub fn strip(source: &str) -> String {
    let mut lines = source.lines();
    match lines.next() {
        Some(first) if first.starts_with(HEADER_MARKER) => {}
        _ => return source.to_string(),
    }
    let mut kept: Vec<&str> = Vec::new();
    let mut inside_block = true;
    for line in source.lines().skip(1) {
        if inside_block {
            let ends_block = line.starts_with(OBJECTIVE_LABEL)
                || line.starts_with(KEY_RESULT_LABEL)
                || line.trim() == HEADER_SEPARATOR;
            if ends_block {
                continue;
            }
            inside_block = false;
        }
        kept.push(line);
    }
    let mut body = kept.join("\n");
    if source.ends_with('\n') && !body.is_empty() {
        body.push('\n');
    }
    body
}

/// Flattens a free-text header value to one line, without control characters.
fn one_line(value: &str, fallback: &str) -> String {
    let mut flat = String::new();
    let mut previous_space = false;
    for c in value.chars() {
        if c.is_control() || c.is_whitespace() {
            if !previous_space && !flat.is_empty() {
                flat.push(' ');
                previous_space = true;
            }
            continue;
        }
        flat.push(c);
        previous_space = false;
    }
    let flat: String = flat.trim().chars().take(MAX_VALUE_CHARS).collect();
    if flat.is_empty() {
        fallback.to_string()
    } else {
        flat
    }
}

#[cfg(test)]
mod tests {
    use super::{apply, strip, ProgramHeader, HEADER_MARKER, MAX_VALUE_CHARS};

    fn header() -> ProgramHeader {
        ProgramHeader::new("Grow repeat sales", Some("Restock low SKUs"))
    }

    #[test]
    fn header_names_the_objective_and_key_result() {
        let rendered = header().render();
        assert!(rendered.starts_with(HEADER_MARKER));
        assert!(rendered.contains("' objective: Grow repeat sales"));
        assert!(rendered.contains("' key-result: Restock low SKUs"));
    }

    #[test]
    fn applying_the_same_header_twice_does_not_stack() {
        let once = apply("TALK \"hi\"\n", &header());
        let twice = apply(&once, &header());
        assert_eq!(once, twice);
        assert_eq!(twice.matches(HEADER_MARKER).count(), 1);
    }

    #[test]
    fn a_changed_key_result_replaces_the_old_header() {
        let first = apply("TALK \"hi\"\n", &header());
        let second = apply(&first, &ProgramHeader::new("Grow repeat sales", Some("Raise NPS")));
        assert_eq!(second.matches(HEADER_MARKER).count(), 1);
        assert!(second.contains("Raise NPS"));
        assert!(!second.contains("Restock low SKUs"));
    }

    #[test]
    fn stripping_restores_the_original_body() {
        let body = "TALK \"hi\"\nRETURN 1\n";
        let with_header = apply(body, &header());
        assert_eq!(strip(&with_header), body);
    }

    #[test]
    fn a_program_without_a_generated_header_is_untouched() {
        let source = "' my own comment\nTALK \"hi\"\n";
        assert_eq!(strip(source), source);
    }

    #[test]
    fn header_values_cannot_break_out_of_the_comment() {
        let header = ProgramHeader::new(
            "objective\r\nTALK \"injected\"\nDELETE ALL",
            Some(&"k".repeat(MAX_VALUE_CHARS + 40)),
        );
        let rendered = header.render();
        // A newline in a value would emit a live statement; every line of the
        // block must stay a comment.
        assert!(rendered.lines().all(|line| line.starts_with('\'')), "{rendered}");
        assert_eq!(rendered.lines().count(), 4, "{rendered}");
        // The long value is capped, not dropped.
        assert!(header.key_result().unwrap_or("").chars().count() <= MAX_VALUE_CHARS);
    }

    #[test]
    fn empty_values_degrade_to_placeholders() {
        let header = ProgramHeader::new("   ", None);
        assert_eq!(header.objective(), "unspecified");
        assert!(header.render().contains("' key-result: none"));
    }
}
