//! The `SKILL.md` a learned skill is stored as, and the agent-authored markers
//! that make a learned skill reviewable (#3090).
//!
//! The document keeps the ordinary package shape (`name`, `description`,
//! `version` front-matter plus instructions) so an imported package and a
//! learned one load through the same path. Two extra front-matter keys carry
//! the provenance — `author: agent` and `learned-from: <run id>` — and a
//! marker line opens the body, so the origin is visible without parsing.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::run_trace::ExecutedStep;

/// Value written into the `author:` front-matter key of every learned skill.
pub const LEARNED_AUTHOR: &str = "agent";

/// Marker line at the top of a learned body, so a reader sees the provenance
/// without parsing front-matter.
const BODY_MARKER: &str = "> Learned skill — agent-authored; review, edit or delete it freely.";

/// Longest one step summary kept in a learned body, so a chatty run cannot
/// push the package past the on-demand body budget.
const MAX_SUMMARY_CHARS: usize = 240;

/// Longest run id kept in the front-matter.
const MAX_RUN_ID_CHARS: usize = 64;

/// A learned skill as it is stored in the skill store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LearnedSkill {
    pub skill_id: String,
    pub name: String,
    pub description: String,
    pub version: u32,
    pub author: String,
    pub run_id: String,
    /// Full `SKILL.md` document, front-matter included.
    pub markdown: String,
}

/// Where a learned skill came from. The proposal carries it before anything is
/// written, and a stored skill reports the same values from its front-matter,
/// so provenance survives the round-trip through the store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    /// Id of the run the procedure was observed in.
    pub run_id: String,
    /// Who derived the skill: always [`LEARNED_AUTHOR`].
    pub derived_by: String,
}

impl LearnedSkill {
    /// Provenance recorded in this skill's front-matter.
    #[must_use]
    pub fn provenance(&self) -> Provenance {
        Provenance {
            run_id: self.run_id.clone(),
            derived_by: self.author.clone(),
        }
    }
}

/// Reads one front-matter value from a `SKILL.md` document.
#[must_use]
pub fn front_matter_value(markdown: &str, key: &str) -> Option<String> {
    let mut lines = markdown.lines();
    if lines.next().map(str::trim) != Some("---") {
        return None;
    }
    for line in lines {
        let trimmed = line.trim();
        if trimmed == "---" {
            return None;
        }
        if let Some((found, value)) = trimmed.split_once(':') {
            if found.trim() != key {
                continue;
            }
            let value = value.trim().trim_matches('"').trim_matches('\'');
            if value.is_empty() {
                return None;
            }
            return Some(value.to_string());
        }
    }
    None
}

/// True when the document carries the agent-authored marker.
#[must_use]
pub fn is_agent_authored(markdown: &str) -> bool {
    front_matter_value(markdown, "author").as_deref() == Some(LEARNED_AUTHOR)
}

/// Parses a stored document back into a learned skill. Returns `None` for an
/// imported package or any document without the learned front-matter.
#[must_use]
pub fn parse_markdown(markdown: &str) -> Option<LearnedSkill> {
    let name = front_matter_value(markdown, "name")?;
    let author = front_matter_value(markdown, "author")?;
    if author != LEARNED_AUTHOR {
        return None;
    }
    let version = front_matter_value(markdown, "version")
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(1);
    Some(LearnedSkill {
        skill_id: name.clone(),
        name,
        description: front_matter_value(markdown, "description").unwrap_or_else(Default::default),
        version,
        author,
        run_id: front_matter_value(markdown, "learned-from").unwrap_or_else(Default::default),
        markdown: markdown.to_string(),
    })
}

/// sha256 of a document, matching the hash the importer stores.
#[must_use]
pub fn content_hash(markdown: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(markdown.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Version a rewrite would store: one more than the stored skill, or one when
/// nothing is stored yet.
#[must_use]
pub fn next_version(existing: Option<&LearnedSkill>) -> u32 {
    match existing {
        Some(skill) => skill.version.saturating_add(1),
        None => 1,
    }
}

/// Renders the `SKILL.md` document for a learned skill.
#[must_use]
pub fn render_markdown(
    skill_id: &str,
    description: &str,
    version: u32,
    run_id: &str,
    steps: &[&ExecutedStep],
) -> String {
    let mut markdown = String::new();
    markdown.push_str("---\n");
    markdown.push_str(&format!("name: {skill_id}\n"));
    markdown.push_str(&format!("description: {}\n", one_line(description)));
    markdown.push_str(&format!("version: {version}\n"));
    markdown.push_str(&format!("author: {LEARNED_AUTHOR}\n"));
    markdown.push_str("source: learned\n");
    markdown.push_str(&format!(
        "learned-from: {}\n",
        clip(&one_line(run_id), MAX_RUN_ID_CHARS)
    ));
    markdown.push_str("---\n\n");
    markdown.push_str(BODY_MARKER);
    markdown.push_str("\n\n## Instructions\n\n");
    for (index, step) in steps.iter().enumerate() {
        markdown.push_str(&format!(
            "{}. {} (`{}`)\n",
            index + 1,
            clip(&one_line(&step.summary), MAX_SUMMARY_CHARS),
            one_line(&step.tool)
        ));
    }
    markdown.push_str("\n## Tools\n\n");
    let mut tools: Vec<&str> = Vec::new();
    for step in steps {
        let tool = step.tool.trim();
        if !tool.is_empty() && !tools.contains(&tool) {
            tools.push(tool);
        }
    }
    if tools.is_empty() {
        markdown.push_str("- (no tool was recorded for this procedure)\n");
    } else {
        for tool in tools {
            markdown.push_str(&format!("- `{tool}`\n"));
        }
    }
    markdown.push_str("\n## Example\n\n");
    for step in steps.iter().take(3) {
        markdown.push_str(&format!(
            "- `{}` — {}\n",
            one_line(&step.tool),
            clip(&one_line(&step.summary), MAX_SUMMARY_CHARS)
        ));
    }
    markdown
}

/// Flattens a value onto a single line so the front-matter stays parseable.
fn one_line(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Truncates a value on a character boundary, so multi-byte input cannot panic.
fn clip(value: &str, limit: usize) -> String {
    value.chars().take(limit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills_learning::run_trace::StepOutcome;

    fn step(order: u32, tool: &str, summary: &str) -> ExecutedStep {
        ExecutedStep {
            order,
            tool: tool.into(),
            summary: summary.into(),
            edited: false,
            outcome: StepOutcome::Succeeded,
        }
    }

    #[test]
    fn a_rendered_document_round_trips_with_its_markers() {
        let step = step(1, "sheets.query", "read the sales sheet");
        let steps: Vec<&ExecutedStep> = vec![&step];
        let markdown = render_markdown(
            "close-monthly-books",
            "Close the monthly books.",
            2,
            "run-7",
            &steps,
        );
        assert!(is_agent_authored(&markdown));
        let parsed = parse_markdown(&markdown).expect("a learned document parses back");
        assert_eq!(parsed.skill_id, "close-monthly-books");
        assert_eq!(parsed.description, "Close the monthly books.");
        assert_eq!(parsed.version, 2);
        assert_eq!(parsed.author, LEARNED_AUTHOR);
        assert_eq!(parsed.run_id, "run-7");
        assert!(parsed
            .markdown
            .contains("1. read the sales sheet (`sheets.query`)"));
    }

    #[test]
    fn an_imported_package_is_not_agent_authored() {
        let package = "---\nname: docx\ndescription: Office files\nversion: 1.0.0\n---\n\nBody.\n";
        assert!(!is_agent_authored(package));
        assert!(parse_markdown(package).is_none());
    }

    #[test]
    fn a_multiline_description_is_flattened() {
        let step = step(1, "t", "s");
        let steps: Vec<&ExecutedStep> = vec![&step];
        let markdown = render_markdown("flat", "first  line\nsecond\tline", 1, "run 1", &steps);
        assert!(markdown.contains("description: first line second line"));
        assert!(markdown.contains("learned-from: run 1"));
        let parsed = parse_markdown(&markdown).expect("parses");
        assert_eq!(parsed.description, "first line second line");
        assert_eq!(parsed.run_id, "run 1");
    }

    #[test]
    fn a_document_without_a_body_marker_line_still_carries_the_author() {
        let markdown = "---\nname: x\nauthor: agent\nversion: 3\n---\n\nbody\n";
        let parsed = parse_markdown(markdown).expect("parses");
        assert_eq!(parsed.version, 3);
        assert_eq!(parsed.author, LEARNED_AUTHOR);
    }

    #[test]
    fn the_next_version_follows_the_stored_one() {
        assert_eq!(next_version(None), 1);
        let stored = LearnedSkill {
            skill_id: "x".into(),
            name: "x".into(),
            description: String::new(),
            version: 4,
            author: LEARNED_AUTHOR.into(),
            run_id: String::new(),
            markdown: String::new(),
        };
        assert_eq!(next_version(Some(&stored)), 5);
    }

    #[test]
    fn a_long_run_id_and_a_long_summary_are_clipped() {
        let step = step(1, "t", &"x".repeat(900));
        let steps: Vec<&ExecutedStep> = vec![&step];
        let markdown = render_markdown("clip", "d", 1, &"r".repeat(900), &steps);
        let learned = front_matter_value(&markdown, "learned-from").expect("run id is written");
        assert_eq!(learned.len(), MAX_RUN_ID_CHARS);
        let body: String = markdown
            .lines()
            .find(|line| line.starts_with("1. "))
            .expect("the instruction line exists")
            .to_string();
        assert!(body.chars().count() <= MAX_SUMMARY_CHARS + 16);
    }

    #[test]
    fn the_hash_is_stable_and_sixty_four_characters() {
        let hash = content_hash("---\nname: x\n---\n");
        assert_eq!(hash.len(), 64);
        assert_eq!(hash, content_hash("---\nname: x\n---\n"));
    }
}
