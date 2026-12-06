//! Self-improving skills from experience (#3090).
//!
//! After a complex multi-step run the agent derives a reusable skill from the
//! steps it executed: the procedure becomes the `SKILL.md` body, the tools it
//! called become the declared tools and one worked example is kept. The
//! proposal carries a visible diff against the version already stored, so a
//! human can review, edit, accept or discard it before anything is written.
//! Nothing here executes — a learned skill is data, like an imported package,
//! and it is scoped to one bot so it never crosses tenants.

pub mod candidate;
pub mod diff;
pub mod handlers;
pub mod learned_skill;
pub mod run_trace;

pub use candidate::{
    check_acceptance, learn_from_run, score_against_store, LearnOutcome, ProposalScore,
};
pub use diff::{DiffKind, DiffLine, SkillDiff};
pub use learned_skill::{is_agent_authored, LearnedSkill, Provenance, LEARNED_AUTHOR};
pub use run_trace::{
    derive_proposal, ExecutedStep, LearnError, RunTrace, SkillProposal, StepOutcome,
    MIN_LEARNED_STEPS,
};
