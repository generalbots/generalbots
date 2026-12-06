//! Learned-skill commands in the chat api catalog (#3099 follow-up to #3090).
//!
//! #3090 keeps a learned skill in the same `bot_skills` row an imported
//! package uses: the document front-matter carries `author: agent` and
//! `learned-from: <run id>`, and the loop (derive → diff → accept) is served by
//! `botsources/src/skills_learning/`. This module is the chat half — the four
//! routes it advertises, and the five catalog commands that execute them.
//!
//! Two rules hold the surface together:
//!
//! * **One bot.** Every command acts on the session's `bot_uuid`; none takes a
//!   `bot_id` parameter, so a turn cannot read or rewrite another tenant's
//!   store. The REST routes accept `?bot_id=` for the suite and the API; chat
//!   does not.
//! * **Only what was reviewed is written.** Deriving a proposal stores
//!   nothing; accepting one is admin-only in the catalog and the executor
//!   (`command_auth::authorize_admin_command`) denies a non-admin caller before
//!   this code runs.
//!
//! A refusal is a typed [`SkillRefusal`] with fixed text: a database error is
//! logged, never echoed into the conversation.

use super::*;

mod catalog;
mod commands;

pub(super) use catalog::learning_catalog;
pub(super) use commands::{execute, handles};

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

/// Why a learned-skill command was refused. Fixed text per variant, so a turn
/// never renders a database error or reflects caller input back into chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SkillRefusal {
    MissingSkillId,
    SkillNotInstalled,
    StorageUnavailable,
    MissingRun,
    InvalidRun,
    MissingProposal,
    InvalidProposal,
    Refused,
}

impl SkillRefusal {
    pub(super) fn message(self) -> &'static str {
        match self {
            Self::MissingSkillId => "params.skill_id is required: the id from skills.learned.list",
            Self::SkillNotInstalled => "no skill with that id is installed for this bot",
            Self::StorageUnavailable => "the skill store is unavailable; try again in a moment",
            Self::MissingRun => {
                "params.run is required: the finished run as {run_id, task, steps[{order, tool, summary}]}"
            }
            Self::InvalidRun => {
                "params.run is not a run trace: run_id, task and steps with order, tool and summary are required"
            }
            Self::MissingProposal => {
                "params.proposal is required: derive it with skills.proposals.create, review it, then pass it back"
            }
            Self::InvalidProposal => {
                "params.proposal is not a skill proposal: pass the object skills.proposals.create answered"
            }
            Self::Refused => "the learning loop refused the proposal",
        }
    }
}

impl From<SkillRefusal> for String {
    fn from(refusal: SkillRefusal) -> Self {
        refusal.message().to_string()
    }
}
