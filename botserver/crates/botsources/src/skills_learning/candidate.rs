//! Deriving at most one candidate skill from a finished run, and scoring it
//! against what the store already holds (#3090).
//!
//! [`learn_from_run`] is the loop's entry point. It answers either that the run
//! taught nothing — carrying a typed [`LearnError`] reason — or one candidate
//! [`SkillProposal`] scored as `new`, `duplicate` or `supersedes`. Nothing is
//! written here. [`check_acceptance`] then refuses a duplicate at review time:
//! re-running the same procedure must never bump a version for no change, and a
//! stale rewrite must never overwrite a newer one.

use serde::{Deserialize, Serialize};

use super::learned_skill::LearnedSkill;
use super::run_trace::{derive_proposal, LearnError, RunTrace, SkillProposal};

/// How a candidate relates to the skill already stored under the same id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalScore {
    /// No skill is stored for the derived id: accepting creates version 1.
    New,
    /// The stored skill already records this exact procedure: nothing to learn.
    Duplicate,
    /// The run changed the stored skill: the proposal is its next version.
    Supersedes,
}

impl ProposalScore {
    /// Stable machine-readable code carried in the HTTP and chat responses.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Duplicate => "duplicate",
            Self::Supersedes => "supersedes",
        }
    }
}

/// What one finished run taught.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LearnOutcome {
    /// Nothing reusable: the typed reason says why.
    Nothing { reason: LearnError },
    /// At most one candidate, scored against the stored skill.
    Candidate {
        proposal: Box<SkillProposal>,
        score: ProposalScore,
    },
}

impl LearnOutcome {
    /// True when the run produced a skill worth reviewing.
    #[must_use]
    pub fn learned(&self) -> bool {
        matches!(self, Self::Candidate { .. })
    }

    /// The candidate, when there is one.
    #[must_use]
    pub fn candidate(&self) -> Option<&SkillProposal> {
        match self {
            Self::Candidate { proposal, .. } => Some(proposal),
            Self::Nothing { .. } => None,
        }
    }

    /// How the candidate relates to the store, when there is one.
    #[must_use]
    pub fn score(&self) -> Option<ProposalScore> {
        match self {
            Self::Candidate { score, .. } => Some(*score),
            Self::Nothing { .. } => None,
        }
    }

    /// Why the run taught nothing, when it did not.
    #[must_use]
    pub fn reason(&self) -> Option<&LearnError> {
        match self {
            Self::Nothing { reason } => Some(reason),
            Self::Candidate { .. } => None,
        }
    }
}

/// Derives the one candidate a finished run is worth, or says why there is none.
///
/// The derivation is mechanical: it reads the steps that actually ran. A run
/// with too few steps, a missing summary, no task or no tool call is not a
/// reusable procedure and yields [`LearnOutcome::Nothing`] with the reason.
/// `existing` is the skill already stored for the derived id, so a second run
/// is scored as a rewrite instead of a new skill.
#[must_use]
pub fn learn_from_run(trace: &RunTrace, existing: Option<&LearnedSkill>) -> LearnOutcome {
    match derive_proposal(trace, existing) {
        Ok(proposal) => {
            let score = score_against_store(&proposal, existing);
            LearnOutcome::Candidate {
                proposal: Box::new(proposal),
                score,
            }
        }
        Err(reason) => LearnOutcome::Nothing { reason },
    }
}

/// Scores a proposal against the stored skill for the same id.
///
/// Only the procedure (the document body) decides a duplicate: the version and
/// the run id live in the front-matter and always change between proposals, so
/// comparing whole documents would mark every re-run as an improvement.
#[must_use]
pub fn score_against_store(
    proposal: &SkillProposal,
    existing: Option<&LearnedSkill>,
) -> ProposalScore {
    match existing {
        None => ProposalScore::New,
        Some(skill) if procedure_of(&skill.markdown) == procedure_of(&proposal.markdown) => {
            ProposalScore::Duplicate
        }
        Some(_) => ProposalScore::Supersedes,
    }
}

/// Checks a reviewed proposal against the store before it is accepted.
///
/// Refuses a duplicate (nothing would change), a rewrite whose
/// `previous_version` no longer matches, and a first proposal for a skill that
/// already exists. Returns the score so the caller can report what happened.
pub fn check_acceptance(
    proposal: &SkillProposal,
    existing: Option<&LearnedSkill>,
) -> Result<ProposalScore, LearnError> {
    let score = score_against_store(proposal, existing);
    if score == ProposalScore::Duplicate {
        let version = existing.map_or(proposal.version, |skill| skill.version);
        return Err(LearnError::DuplicateProposal {
            skill_id: proposal.skill_id.clone(),
            version,
        });
    }
    match existing {
        Some(skill) => {
            if proposal.previous_version != Some(skill.version)
                || proposal.version != skill.version.saturating_add(1)
            {
                return Err(LearnError::VersionNotIncreasing {
                    proposed: proposal.version,
                    stored: skill.version,
                });
            }
        }
        None => {
            if proposal.previous_version.is_some() || proposal.version != 1 {
                return Err(LearnError::VersionNotIncreasing {
                    proposed: proposal.version,
                    stored: 0,
                });
            }
        }
    }
    Ok(score)
}

/// The procedure part of a `SKILL.md`: everything after the front-matter.
#[must_use]
fn procedure_of(markdown: &str) -> &str {
    let document = markdown.trim_start();
    if !document.starts_with("---") {
        return document.trim();
    }
    let mut fences = 0usize;
    let mut offset = 0usize;
    for line in document.split_inclusive('\n') {
        offset += line.len();
        if line.trim() != "---" {
            continue;
        }
        fences += 1;
        if fences == 2 {
            return document[offset..].trim();
        }
    }
    document.trim()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills_learning::learned_skill::{parse_markdown, LEARNED_AUTHOR};
    use crate::skills_learning::run_trace::{ExecutedStep, StepOutcome};

    fn trace(run_id: &str, steps: &[(&str, &str)]) -> RunTrace {
        let steps = steps
            .iter()
            .enumerate()
            .map(|(index, (tool, summary))| ExecutedStep {
                order: index as u32 + 1,
                tool: (*tool).to_string(),
                summary: (*summary).to_string(),
                edited: false,
                outcome: StepOutcome::Succeeded,
            })
            .collect();
        RunTrace {
            run_id: run_id.into(),
            task: "close the monthly books".into(),
            steps,
        }
    }

    fn books() -> Vec<(&'static str, &'static str)> {
        vec![
            ("sheets.query", "read the sales sheet"),
            ("sheets.write", "write the closing rows"),
            ("mail.send", "email the accountant"),
        ]
    }

    fn stored(proposal: &SkillProposal) -> LearnedSkill {
        LearnedSkill {
            skill_id: proposal.skill_id.clone(),
            name: proposal.name.clone(),
            description: proposal.description.clone(),
            version: proposal.version,
            author: proposal.author.clone(),
            run_id: proposal.run_id.clone(),
            markdown: proposal.markdown.clone(),
        }
    }

    #[test]
    fn a_run_without_tools_yields_nothing() {
        let outcome = learn_from_run(
            &trace(
                "run-1",
                &[("", "open the book"), ("", "read it"), ("", "close it")],
            ),
            None,
        );
        assert!(matches!(
            &outcome,
            LearnOutcome::Nothing {
                reason: LearnError::NoToolsUsed
            }
        ));
        assert!(!outcome.learned());
        assert_eq!(outcome.score(), None);
        let reason = outcome.reason().expect("a typed reason");
        assert_eq!(reason.code(), "no_tools_used");
    }

    #[test]
    fn a_short_run_yields_nothing_with_a_typed_reason() {
        let outcome = learn_from_run(
            &trace(
                "run-1",
                &[("sheets.query", "read"), ("sheets.write", "write")],
            ),
            None,
        );
        assert!(matches!(
            &outcome,
            LearnOutcome::Nothing {
                reason: LearnError::TooFewSteps { found: 2, .. }
            }
        ));
        assert_eq!(
            outcome.reason().map(LearnError::code),
            Some("too_few_steps")
        );
    }

    #[test]
    fn an_unprecedented_run_is_one_new_candidate() {
        let outcome = learn_from_run(&trace("run-1", &books()), None);
        assert!(outcome.learned());
        assert_eq!(outcome.score(), Some(ProposalScore::New));
        let candidate = outcome.candidate().expect("one candidate");
        assert_eq!(candidate.skill_id, "close-monthly-books");
        assert_eq!(candidate.version, 1);
        assert_eq!(candidate.tools.len(), 3);
    }

    #[test]
    fn the_same_procedure_run_twice_is_a_duplicate() {
        let first_outcome = learn_from_run(&trace("run-1", &books()), None);
        let first = first_outcome.candidate().expect("candidate").clone();
        let store = stored(&first);
        // A second run of the same procedure, under its own run id.
        let second_outcome = learn_from_run(&trace("run-2", &books()), Some(&store));
        assert_eq!(second_outcome.score(), Some(ProposalScore::Duplicate));
        let second = second_outcome.candidate().expect("a candidate");
        assert_eq!(second.skill_id, first.skill_id);
        assert_eq!(second.run_id, "run-2");
        let error = check_acceptance(second, Some(&store)).expect_err("a duplicate is refused");
        assert!(matches!(
            &error,
            LearnError::DuplicateProposal { skill_id, version: 1 }
                if skill_id.as_str() == "close-monthly-books"
        ));
        assert_eq!(error.code(), "duplicate_proposal");
    }

    #[test]
    fn a_changed_rerun_supersedes_the_stored_skill() {
        let first_outcome = learn_from_run(&trace("run-1", &books()), None);
        let store = stored(first_outcome.candidate().expect("candidate"));
        let mut steps = books();
        steps[1].1 = "write the closing rows with the fixed formula";
        let mut rerun = trace("run-2", &steps);
        rerun.steps[1].edited = true;
        let outcome = learn_from_run(&rerun, Some(&store));
        assert_eq!(outcome.score(), Some(ProposalScore::Supersedes));
        let proposal = outcome.candidate().expect("candidate");
        assert_eq!(proposal.version, 2);
        assert_eq!(proposal.previous_version, Some(1));
        assert_eq!(proposal.edited_steps, vec![2]);
        assert_eq!(
            check_acceptance(proposal, Some(&store)),
            Ok(ProposalScore::Supersedes)
        );
    }

    #[test]
    fn a_stale_rewrite_is_refused() {
        let first_outcome = learn_from_run(&trace("run-1", &books()), None);
        let store = stored(first_outcome.candidate().expect("candidate"));
        let mut steps = books();
        steps[2].1 = "email the accountant and the auditor";
        let rerun = trace("run-2", &steps);
        let mut proposal = learn_from_run(&rerun, Some(&store))
            .candidate()
            .expect("candidate")
            .clone();
        proposal.previous_version = Some(0);
        let error =
            check_acceptance(&proposal, Some(&store)).expect_err("a stale rewrite is refused");
        assert!(matches!(
            error,
            LearnError::VersionNotIncreasing {
                proposed: 2,
                stored: 1
            }
        ));
    }

    #[test]
    fn the_provenance_round_trips_through_the_document() {
        let outcome = learn_from_run(&trace("run-42", &books()), None);
        let proposal = outcome.candidate().expect("candidate");
        let parsed = parse_markdown(&proposal.markdown).expect("the document parses back");
        assert_eq!(parsed.provenance(), proposal.provenance());
        assert_eq!(parsed.provenance().run_id, "run-42");
        assert_eq!(parsed.provenance().derived_by, LEARNED_AUTHOR);
        assert_eq!(parsed.skill_id, proposal.skill_id);
        assert_eq!(parsed.version, proposal.version);
    }
}
