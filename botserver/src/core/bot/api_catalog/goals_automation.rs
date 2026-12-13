//! #3228 — conversational AutoTask authoring: the chat door (registration).
//!
//! The consent card (`botui/ui/suite/chat/chat-goals.js`) is inert end to end
//! until two server halves exist, and both were missing: `grep goals
//! botserver/src/core/bot/api_catalog/` returned nothing, so
//! `goals.authorize_automation` was only a deep link to the Runs tab and the
//! model never produced a draft; and nothing appended the
//! `GB-AUTOTASK-DRAFT:` marker, so the card never had a payload to render.
//!
//! This module is the declaration — the command name, whether a chat turn can
//! run it, and the `api.find` entry that names the arguments reaching the
//! authoring pipeline. [`super::goals_automation_draft`] renders the draft;
//! [`super::answer_marker`] carries it to the client.
//!
//! Nothing here writes: the generated header, the exact code and its
//! fingerprint travel to the card, and the card's own
//! `POST /api/goals/automation/approve` is the only write path
//! (`main_module/routes/goal_runs/automation.rs:144`).

use super::*;

/// The catalogue name answered here.
pub(super) const COMMAND: &str = "goals.authorize_automation";

/// One sentence for the injected prompt and for `api.find`.
pub(super) const SUMMARY: &str =
    "Draft an AutoTask program bound to a key result and answer with the consent card; writes nothing";

/// True when `name` is the verb this module executes.
pub(super) fn handles(name: &str) -> bool {
    name == COMMAND
}

/// True when this table describes `name`, so `api.find` answers with the whole
/// parameter list instead of the catalogue row that hides how a program is
/// supplied.
pub(super) fn declares(name: &str) -> bool {
    handles(name)
}

/// The `api.find` entry: the command with every parameter it reads and what it
/// answers, so a conversation can author a draft instead of guessing how the
/// program reaches the command.
///
/// The catalogue row (`apps/commands/app_commands_extra`) names the two ids
/// because it is also the Runs-tab deep link; the authoring arguments are
/// declared only here, next to the code that reads them.
pub(super) fn matches(query: &str) -> Vec<Value> {
    let tokens = tokens_of(query);
    if tokens.is_empty() {
        return Vec::new();
    }
    // Portuguese and Spanish tokens matter here: this deployment's default
    // language is pt-BR, and `api.find` scoring is token overlap, so an English
    // hay returned zero for "rascunho"/"objetivo" and the model fell back to
    // unrelated goals commands (proven live on #3228: the answer listed 16
    // actions and none was this one).
    let hay = format!(
        "{COMMAND} {SUMMARY} objective key result automation program draft authorize bind \
         autotask objetivo resultado-chave resultado chave programa rascunho autorizar vincular \
         tarea clave borrador automatizar"
    )
    .to_lowercase();
    if score_tokens(&hay, &tokens) == 0 {
        return Vec::new();
    }
    vec![json!({
        "kind": "command",
        "name": COMMAND,
        "summary": SUMMARY,
        "params": [
            {"name": "objective_id", "description": "the objective the program serves (uuid)"},
            {"name": "key_result_id", "description": "the key result it binds to (uuid); omitted means the objective alone"},
            {"name": "description", "description": "what the user asked to automate; kept on the consent card"},
            {"name": "program", "description": "the BASIC body the conversation wrote, without the generated header"},
            {"name": "interval_seconds", "description": "checkpoint cadence; the deployment clamps it"},
            {"name": "auto_check_in", "description": "explicit measurement policy; when omitted a measured outcome waits for the owner's review"},
        ],
        "admin_only": false,
        "returns": "{draft:{name, program_ref, relative_path, objective, key_result, key_result_id, description, code_bytes, code_lines, hash}, message}. The chat answer then carries GB-AUTOTASK-DRAFT:<base64url json>; nothing is written until the user approves the card. Without a program the command answers with the Runs-tab deep link instead.",
    })]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `api.find` must propose the command with the parameters that reach the
    /// authoring pipeline — the catalogue row alone names two.
    #[test]
    fn api_find_proposes_the_draft_command_with_its_parameters() {
        let found = matches("draft an automation for this key result");
        assert_eq!(found.len(), 1, "one entry per query");
        let entry = &found[0];
        assert_eq!(entry["name"], COMMAND);
        assert_eq!(entry["admin_only"], false);
        let names: Vec<&str> = entry["params"]
            .as_array()
            .expect("params is an array")
            .iter()
            .filter_map(|row| row["name"].as_str())
            .collect();
        for expected in [
            "objective_id",
            "key_result_id",
            "description",
            "program",
            "interval_seconds",
            "auto_check_in",
        ] {
            assert!(names.contains(&expected), "api.find lost {expected}");
        }
        assert!(
            matches("translate this document").is_empty(),
            "unrelated words must not match"
        );
    }

    /// Drafting is a caller-scoped action, never an admin-only one: the owner
    /// of a key result drafts for it from chat.
    #[test]
    fn the_command_is_visible_to_a_regular_user() {
        let command = command_by_name(COMMAND).expect("the catalogue declares the command");
        assert!(
            !command.admin_only,
            "the key result owner must be able to draft from chat"
        );
        assert!(
            super::super::chat_executable::is_chat_executable(COMMAND),
            "an unreachable command is never proposed to the model"
        );
    }
}
