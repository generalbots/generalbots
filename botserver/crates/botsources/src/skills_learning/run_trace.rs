//! The executed run a learned skill is derived from, and the proposal derived
//! from it (#3090).
//!
//! The derivation is deliberately mechanical: it reads what actually ran, not
//! what the model intended to run. A run shorter than
//! [`MIN_LEARNED_STEPS`] steps is not a procedure worth remembering, and a run
//! without summaries cannot be written down at all.

use serde::{Deserialize, Serialize};

use super::diff::{line_diff, SkillDiff};
use super::learned_skill::{render_markdown, LearnedSkill, Provenance, LEARNED_AUTHOR};

/// A run shorter than this is not a procedure worth remembering.
pub const MIN_LEARNED_STEPS: usize = 3;

/// Keeps a runaway trace from producing an unbounded skill.
const MAX_LEARNED_STEPS: usize = 24;

/// Longest generated skill id.
const MAX_SKILL_ID_CHARS: usize = 48;

/// Longest generated one-line description.
const MAX_DESCRIPTION_CHARS: usize = 180;

/// How one executed step ended.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepOutcome {
    #[default]
    Succeeded,
    /// The step was retried: the retry is the part worth teaching.
    Retried,
    Skipped,
}

/// One step of a finished run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutedStep {
    /// 1-based position in the run.
    pub order: u32,
    /// Tool that ran, for example `sheets.query`.
    pub tool: String,
    /// What the step did, in the agent's own words.
    pub summary: String,
    /// True when a later run changed this step: the rewrite targets it.
    #[serde(default)]
    pub edited: bool,
    #[serde(default)]
    pub outcome: StepOutcome,
}

/// A finished multi-step run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunTrace {
    /// Id of the run the steps came from.
    pub run_id: String,
    /// What the user asked for.
    pub task: String,
    pub steps: Vec<ExecutedStep>,
}

/// Why a run cannot be turned into a skill proposal.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LearnError {
    #[error("a learned skill needs at least {min} executed steps, got {found}")]
    TooFewSteps { min: usize, found: usize },
    #[error("the run trace carries more than {max} steps")]
    TooManySteps { max: usize },
    #[error("the run trace has no task description")]
    MissingTask,
    #[error("the task cannot be turned into a skill id")]
    UnusableTask,
    #[error("step {order} has no summary, so the procedure cannot be written down")]
    MissingSummary { order: u32 },
    #[error("the proposal is not agent-authored")]
    NotAgentAuthored,
    #[error("the proposed version {proposed} does not follow the stored version {stored}")]
    VersionNotIncreasing { proposed: u32, stored: u32 },
    #[error("the proposal markdown is not a valid skill document")]
    UnreadableMarkdown,
    #[error("the run called no tool, so there is no procedure to reuse")]
    NoToolsUsed,
    #[error(
        "skill {skill_id} v{version} already stores this procedure, so there is nothing to learn"
    )]
    DuplicateProposal { skill_id: String, version: u32 },
}

impl LearnError {
    /// Stable machine-readable code for this reason. The HTTP response and the
    /// chat surface both carry it, so a caller can branch without parsing the
    /// human message.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::TooFewSteps { .. } => "too_few_steps",
            Self::TooManySteps { .. } => "too_many_steps",
            Self::MissingTask => "missing_task",
            Self::UnusableTask => "unusable_task",
            Self::MissingSummary { .. } => "missing_summary",
            Self::NotAgentAuthored => "not_agent_authored",
            Self::VersionNotIncreasing { .. } => "version_not_increasing",
            Self::UnreadableMarkdown => "unreadable_markdown",
            Self::NoToolsUsed => "no_tools_used",
            Self::DuplicateProposal { .. } => "duplicate_proposal",
        }
    }
}

/// A skill the agent proposes to learn, before anything is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillProposal {
    /// Stable id: the same task derives the same id, so a later run improves
    /// the stored skill instead of creating a second one.
    pub skill_id: String,
    pub name: String,
    pub description: String,
    /// Version the proposal would store.
    pub version: u32,
    /// Version currently stored for this id, when there is one.
    pub previous_version: Option<u32>,
    /// Always [`LEARNED_AUTHOR`]: a derived proposal is never hand-written.
    pub author: String,
    /// Run the proposal was derived from.
    pub run_id: String,
    /// The task, verbatim.
    pub task: String,
    /// Tools the run called, in order of first use.
    pub tools: Vec<String>,
    /// Worked examples lifted from the run.
    pub examples: Vec<String>,
    /// Steps a later run edited, so the reviewer sees what moved.
    pub edited_steps: Vec<u32>,
    pub step_count: usize,
    /// The `SKILL.md` document the proposal would store.
    pub markdown: String,
    /// Visible diff against the stored version.
    pub diff: SkillDiff,
}

impl SkillProposal {
    /// True when the proposal came from an agent run rather than a human.
    #[must_use]
    pub fn is_agent_authored(&self) -> bool {
        self.author == LEARNED_AUTHOR
    }

    /// Where this proposal came from, in the shape a stored skill reports.
    #[must_use]
    pub fn provenance(&self) -> Provenance {
        Provenance {
            run_id: self.run_id.clone(),
            derived_by: self.author.clone(),
        }
    }
}

/// Turns a task sentence into a stable lowercase skill id.
#[must_use]
pub fn skill_id_from_task(task: &str) -> String {
    const STOP_WORDS: [&str; 12] = [
        "the", "a", "an", "and", "for", "with", "from", "into", "that", "this", "please", "then",
    ];
    let mut words: Vec<String> = Vec::new();
    for raw in task.split(|character: char| !character.is_alphanumeric()) {
        let word = raw.trim().to_lowercase();
        if word.len() < 2 || STOP_WORDS.contains(&word.as_str()) || words.contains(&word) {
            continue;
        }
        words.push(word);
        if words.len() == 4 {
            break;
        }
    }
    let mut id: String = words.join("-").chars().take(MAX_SKILL_ID_CHARS).collect();
    while id.ends_with('-') {
        id.pop();
    }
    id
}

/// One-line description for the skill, taken from the task.
#[must_use]
pub fn description_from_task(task: &str) -> String {
    let flattened: String = task.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut description: String = flattened.chars().take(MAX_DESCRIPTION_CHARS).collect();
    if description.is_empty() {
        return description;
    }
    if !description.ends_with('.') {
        description.push('.');
    }
    description
}

/// Derives a skill proposal from a finished run.
///
/// `existing` is the skill already stored for the derived id, when a previous
/// run was accepted: the proposal then becomes a rewrite of that skill and
/// carries the diff against it.
pub fn derive_proposal(
    trace: &RunTrace,
    existing: Option<&LearnedSkill>,
) -> Result<SkillProposal, LearnError> {
    let found = trace.steps.len();
    if found < MIN_LEARNED_STEPS {
        return Err(LearnError::TooFewSteps {
            min: MIN_LEARNED_STEPS,
            found,
        });
    }
    if found > MAX_LEARNED_STEPS {
        return Err(LearnError::TooManySteps {
            max: MAX_LEARNED_STEPS,
        });
    }
    if trace.task.trim().is_empty() {
        return Err(LearnError::MissingTask);
    }
    for step in &trace.steps {
        if step.summary.trim().is_empty() {
            return Err(LearnError::MissingSummary { order: step.order });
        }
    }
    // A run that never called a tool is a conversation, not a procedure: there
    // is nothing a later session could reuse.
    if trace.steps.iter().all(|step| step.tool.trim().is_empty()) {
        return Err(LearnError::NoToolsUsed);
    }
    let skill_id = match existing {
        Some(skill) => skill.skill_id.clone(),
        None => skill_id_from_task(&trace.task),
    };
    if skill_id.len() < 2 {
        return Err(LearnError::UnusableTask);
    }
    let name = match existing {
        Some(skill) => skill.name.clone(),
        None => skill_id.clone(),
    };
    let version = match existing {
        Some(skill) => skill.version.saturating_add(1),
        None => 1,
    };
    let description = description_from_task(&trace.task);
    let mut tools: Vec<String> = Vec::new();
    let mut examples: Vec<String> = Vec::new();
    for step in &trace.steps {
        let tool = step.tool.trim();
        if tool.is_empty() {
            continue;
        }
        if !tools.iter().any(|known| known == tool) {
            tools.push(tool.to_string());
        }
        if examples.len() < 3 {
            examples.push(format!("{} — {}", tool, step.summary.trim()));
        }
    }
    let edited_steps: Vec<u32> = trace
        .steps
        .iter()
        .filter(|step| step.edited)
        .map(|step| step.order)
        .collect();
    let steps: Vec<&ExecutedStep> = trace.steps.iter().collect();
    let markdown = render_markdown(&skill_id, &description, version, &trace.run_id, &steps);
    let diff = line_diff(
        existing.map(|skill| skill.markdown.as_str()),
        &markdown,
        &edited_steps,
    );
    Ok(SkillProposal {
        skill_id,
        name,
        description,
        version,
        previous_version: existing.map(|skill| skill.version),
        author: LEARNED_AUTHOR.to_string(),
        run_id: trace.run_id.clone(),
        task: trace.task.trim().to_string(),
        tools,
        examples,
        edited_steps,
        step_count: trace.steps.len(),
        markdown,
        diff,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trace(step_count: u32) -> RunTrace {
        let steps = (1..=step_count)
            .map(|order| ExecutedStep {
                order,
                tool: format!("tool.{order}"),
                summary: format!("do thing {order}"),
                edited: false,
                outcome: StepOutcome::Succeeded,
            })
            .collect();
        RunTrace {
            run_id: "run-1".into(),
            task: "close the monthly books".into(),
            steps,
        }
    }

    #[test]
    fn a_short_run_is_not_a_procedure() {
        let error = derive_proposal(&trace(2), None).expect_err("two steps is not a procedure");
        assert!(matches!(error, LearnError::TooFewSteps { found: 2, .. }));
    }

    #[test]
    fn a_run_without_summaries_cannot_be_written_down() {
        let mut short = trace(3);
        short.steps[1].summary = "   ".into();
        let error = derive_proposal(&short, None).expect_err("a blank summary is unusable");
        assert!(matches!(error, LearnError::MissingSummary { order: 2 }));
    }

    #[test]
    fn a_run_without_a_task_has_no_id() {
        let mut blank = trace(3);
        blank.task = "  ".into();
        let error = derive_proposal(&blank, None).expect_err("no task, no skill");
        assert_eq!(error, LearnError::MissingTask);
    }

    #[test]
    fn the_task_becomes_a_stable_slug() {
        assert_eq!(
            skill_id_from_task("Close the monthly books, please"),
            "close-monthly-books"
        );
        assert_eq!(skill_id_from_task("a"), "");
        assert_eq!(skill_id_from_task("!!!???"), "");
    }

    #[test]
    fn the_description_is_one_flattened_line() {
        let description = description_from_task("  close the   monthly books\nand file them  ");
        assert_eq!(description, "close the monthly books and file them.");
    }

    #[test]
    fn the_first_proposal_is_version_one_and_agent_authored() {
        let proposal = derive_proposal(&trace(3), None).expect("proposal");
        assert_eq!(proposal.version, 1);
        assert_eq!(proposal.previous_version, None);
        assert!(proposal.is_agent_authored());
        assert_eq!(proposal.tools, vec!["tool.1", "tool.2", "tool.3"]);
        assert_eq!(proposal.examples.len(), 3);
        assert!(proposal.diff.added > 0);
        assert_eq!(proposal.diff.removed, 0);
        assert!(proposal.markdown.contains("1. do thing 1 (`tool.1`)"));
    }

    #[test]
    fn a_second_run_improves_the_stored_skill_and_diffs_it() {
        let first = derive_proposal(&trace(3), None).expect("first proposal");
        let stored = LearnedSkill {
            skill_id: first.skill_id.clone(),
            name: first.name.clone(),
            description: first.description.clone(),
            version: first.version,
            author: LEARNED_AUTHOR.into(),
            run_id: first.run_id.clone(),
            markdown: first.markdown.clone(),
        };
        let mut second_trace = trace(4);
        second_trace.steps[1].edited = true;
        second_trace.steps[1].summary = "do thing 2 with the fixed formula".into();
        let second = derive_proposal(&second_trace, Some(&stored)).expect("second proposal");
        assert_eq!(second.skill_id, first.skill_id);
        assert_eq!(second.version, 2);
        assert_eq!(second.previous_version, Some(1));
        assert_eq!(second.edited_steps, vec![2]);
        assert!(second.diff.added > 0);
        assert!(second.diff.removed > 0);
        assert!(second
            .markdown
            .contains("do thing 2 with the fixed formula"));
    }

    #[test]
    fn an_unusable_id_is_rejected() {
        let mut odd = trace(3);
        odd.task = "??  ..".into();
        let error = derive_proposal(&odd, None).expect_err("no id from punctuation");
        assert_eq!(error, LearnError::UnusableTask);
    }
}
