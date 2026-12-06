//! The learning loop as the chat catalog advertises it (#3099).
//!
//! `skills.list` answers with this table beside the installed skills, so a chat
//! turn sees the method, path, parameters and returned JSON of every learning
//! route without inventing a REST path. The routes themselves live in
//! `botsources/src/routes.rs`; the reads are open and the three writes into the
//! store are admin-only.

use super::super::*;

/// One learning-loop endpoint as the chat catalog advertises it.
struct LearningEndpoint {
    method: &'static str,
    path: &'static str,
    summary: &'static str,
    params: &'static [(&'static str, &'static str)],
    returns: &'static str,
    /// A write into the skill store. The catalog marks it, and the executor
    /// denies the command for a non-admin caller before it runs.
    admin_only: bool,
}

const SKILLS_LEARNING_ENDPOINTS: &[LearningEndpoint] = &[
    LearningEndpoint {
        method: "GET",
        path: "/api/sources/skills",
        summary: "installed skills of one bot, each marked agent_authored with its author and version",
        params: &[("bot_id", "bot uuid or name; omitted means the default bot")],
        returns: "{ok, skills:[{id, name, description, hash, version, enabled, agent_authored, author}]}",
        admin_only: false,
    },
    LearningEndpoint {
        method: "GET",
        path: "/api/sources/skills/learned",
        summary: "agent-authored skills of one bot with version, originating run id and markdown",
        params: &[("bot_id", "bot uuid or name; omitted means the default bot")],
        returns: "{ok, bot_id, total, skills:[{id, name, description, version, author, learned_from, enabled, hash, agent_authored, markdown}]}",
        admin_only: false,
    },
    LearningEndpoint {
        method: "POST",
        path: "/api/sources/skills/proposals",
        summary: "derive a skill proposal from a finished run and answer with its line-level diff; nothing is stored",
        params: &[
            ("bot_id", "bot uuid or name; omitted means the default bot"),
            ("run", "the finished run: {run_id, task, steps:[{order, tool, summary, edited}]}, 3 steps or more"),
        ],
        returns: "{ok, bot_id, proposal:{skill_id, name, description, version, previous_version, author, run_id, task, tools, examples, edited_steps, step_count, markdown, diff}, diff_text}",
        admin_only: false,
    },
    LearningEndpoint {
        method: "POST",
        path: "/api/sources/skills/proposals/accept",
        summary: "store a reviewed proposal as a new agent-authored, versioned skill",
        params: &[
            ("bot_id", "bot uuid or name; omitted means the default bot"),
            ("proposal", "the reviewed proposal object, as derived or after the reviewer edited it"),
        ],
        returns: "{ok, bot_id, skill:{id, name, description, version, previous_version, author, run_id, edited_steps, diff_added, diff_removed, agent_authored}}",
        admin_only: true,
    },
    LearningEndpoint {
        method: "POST",
        path: "/api/sources/skills/:id/enable",
        summary: "advertise a stored skill again in the prompt block",
        params: &[
            ("id", "the skill id"),
            ("bot_id", "bot uuid or name; omitted means the default bot"),
        ],
        returns: "{ok, skill, enabled}",
        admin_only: true,
    },
    LearningEndpoint {
        method: "POST",
        path: "/api/sources/skills/:id/disable",
        summary: "stop advertising a stored skill, keeping its row and provenance",
        params: &[
            ("id", "the skill id"),
            ("bot_id", "bot uuid or name; omitted means the default bot"),
        ],
        returns: "{ok, skill, enabled}",
        admin_only: true,
    },
];

/// The learning surface, rendered for the model: what each route is called
/// with, what it answers and whether it needs the admin role.
pub(crate) fn learning_catalog() -> Vec<Value> {
    SKILLS_LEARNING_ENDPOINTS
        .iter()
        .map(|endpoint| {
            json!({
                "method": endpoint.method,
                "path": endpoint.path,
                "summary": endpoint.summary,
                "params": endpoint
                    .params
                    .iter()
                    .map(|(name, description)| json!({"name": name, "description": description}))
                    .collect::<Vec<_>>(),
                "returns": endpoint.returns,
                "admin_only": endpoint.admin_only,
            })
        })
        .collect()
}
