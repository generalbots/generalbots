use super::super::*;
use super::commands::{handler_result, handles, learned_listing, MAX_LEARNED_LIST};
use super::*;

use botsources::skills_learning::learned_skill::{is_agent_authored, parse_markdown, LearnedSkill};

fn learned(id: &str, version: u32, run: &str) -> LearnedSkill {
    let document = format!(
        "---\nname: {id}\ndescription: Learned from a run.\nversion: {version}\n\
         author: agent\nsource: learned\nlearned-from: {run}\n---\n\n> body\n"
    );
    parse_markdown(&document).expect("a learned document parses")
}

/// #3099 — the learning loop is discoverable: every route is listed with its
/// method, path, parameters and the JSON it answers, and the writes are gated.
#[test]
fn the_learning_loop_is_advertised_with_params_and_shape() {
    let catalog = learning_catalog();
    assert_eq!(catalog.len(), 6, "four loop routes plus the two toggles");
    for entry in &catalog {
        assert!(entry["method"].is_string());
        assert!(entry["path"]
            .as_str()
            .is_some_and(|path| path.starts_with("/api/sources/skills")));
        assert!(entry["params"].as_array().is_some_and(|p| !p.is_empty()));
        assert!(entry["returns"].is_string());
        assert!(entry["admin_only"].is_boolean());
    }
    let accept = catalog
        .iter()
        .find(|entry| entry["path"] == "/api/sources/skills/proposals/accept")
        .expect("the accept route is listed");
    assert_eq!(accept["method"], "POST");
    assert_eq!(
        accept["admin_only"], true,
        "storing a proposal is admin-only"
    );
    let learned_route = catalog
        .iter()
        .find(|entry| entry["path"] == "/api/sources/skills/learned")
        .expect("the learned route is listed");
    assert_eq!(learned_route["method"], "GET");
    assert_eq!(
        learned_route["admin_only"], false,
        "reading is open to every caller"
    );
    let proposal = catalog
        .iter()
        .find(|entry| entry["path"] == "/api/sources/skills/proposals")
        .expect("the proposal route is listed");
    assert_eq!(proposal["method"], "POST");
    assert_eq!(
        proposal["admin_only"], false,
        "deriving a proposal stores nothing, so it stays open"
    );
    for path in [
        "/api/sources/skills/:id/enable",
        "/api/sources/skills/:id/disable",
    ] {
        let toggle = catalog
            .iter()
            .find(|entry| entry["path"] == path)
            .expect("both toggles are listed");
        assert_eq!(
            toggle["admin_only"], true,
            "{path} changes what every later session loads"
        );
    }
}

/// #3099 — the five chat commands exist, are chat-executable and carry the
/// admin flag the executor enforces before the handler runs.
#[test]
fn the_learned_commands_are_catalogued_and_gated() {
    for (name, admin_only) in [
        ("skills.learned.list", false),
        ("skills.proposals.create", false),
        ("skills.proposals.accept", true),
        ("skills.enable", true),
        ("skills.disable", true),
    ] {
        let command = command_by_name(name).expect("the command is catalogued");
        assert_eq!(command.admin_only, admin_only, "{name} admin flag");
        assert!(
            super::super::chat_executable::is_chat_executable(name),
            "{name} must be executable from chat"
        );
    }
}

/// #3099 — a learned listing stays inside the turn budget and reports the
/// counts a short answer needs.
#[test]
fn the_learned_listing_is_bounded_and_counts_toggles() {
    let entries = vec![
        (true, learned("close-books", 2, "run-7")),
        (false, learned("triage-inbox", 1, "run-9")),
    ];
    let listing = learned_listing(entries);
    assert_eq!(listing["total"], 2);
    assert_eq!(listing["listed"], 2);
    assert_eq!(listing["disabled"], 1);
    assert_eq!(listing["truncated"], false);
    assert_eq!(listing["skills"][0]["run_id"], "run-7");
    assert_eq!(listing["skills"][1]["enabled"], false);

    let many: Vec<(bool, LearnedSkill)> = (0..MAX_LEARNED_LIST + 5)
        .map(|index| (true, learned(&format!("skill-{index}"), 1, "run-1")))
        .collect();
    let capped = learned_listing(many);
    assert_eq!(capped["listed"], MAX_LEARNED_LIST);
    assert_eq!(capped["truncated"], true);
}

/// A learned document round-trips with its provenance: the chat listing quotes
/// the run a skill came from, which is what "what did you learn" answers with.
#[test]
fn a_learned_skill_keeps_its_run_id_and_version() {
    let parsed = learned("close-books", 2, "run-7");
    assert_eq!(parsed.skill_id, "close-books");
    assert_eq!(parsed.version, 2);
    assert_eq!(parsed.run_id, "run-7");
    assert_eq!(parsed.author, "agent");
    assert!(is_agent_authored(&parsed.markdown));
}

/// An imported package is not a learned skill, so the chat listing skips it.
#[test]
fn an_imported_package_is_not_learned() {
    let imported = "---\nname: docx\ndescription: Office files\nversion: 1.0.0\n---\n\nBody.\n";
    assert!(!is_agent_authored(imported));
    assert!(parse_markdown(imported).is_none());
}

/// #3099 — a refusal is fixed text per variant, so nothing from the store or
/// the caller leaks into the reply.
#[test]
fn refusals_are_typed_and_stable() {
    for refusal in [
        SkillRefusal::MissingSkillId,
        SkillRefusal::SkillNotInstalled,
        SkillRefusal::StorageUnavailable,
        SkillRefusal::MissingRun,
        SkillRefusal::InvalidRun,
        SkillRefusal::MissingProposal,
        SkillRefusal::InvalidProposal,
        SkillRefusal::Refused,
    ] {
        assert_eq!(String::from(refusal), refusal.message());
        assert!(!refusal.message().is_empty());
    }
    assert!(!SkillRefusal::StorageUnavailable
        .message()
        .contains("postgres"));
}

/// #3099 — the dispatch guard covers exactly the five learned commands: the
/// older `skills.list` / `skills.find` arms stay where they are.
#[test]
fn the_dispatch_covers_the_learned_commands_only() {
    for name in [
        "skills.learned.list",
        "skills.proposals.create",
        "skills.proposals.accept",
        "skills.enable",
        "skills.disable",
    ] {
        assert!(handles(name), "{name} must reach the learned dispatcher");
    }
    for name in ["skills.list", "skills.find", "drive.list"] {
        assert!(!handles(name), "{name} is not a learned command");
    }
}

/// #3099 — every catalogued `skills.*` command is offered to chat, so a name
/// cannot be added to the catalogue and left unreachable.
#[test]
fn every_skills_command_is_chat_executable() {
    let skills: Vec<&str> = commands_list()
        .iter()
        .map(|command| command.name)
        .filter(|name| name.starts_with("skills."))
        .collect();
    assert!(skills.len() >= 5, "the skill surface is catalogued");
    for name in skills {
        assert!(
            super::super::chat_executable::is_chat_executable(name),
            "{name} is catalogued but not executable from chat"
        );
    }
}

/// #3099 — a handler refusal travels as its own typed reason, and a success
/// hands the value through untouched.
#[test]
fn a_handler_answer_becomes_ok_or_a_typed_reason() {
    let ok = handler_result(axum::http::StatusCode::OK, json!({"ok": true, "total": 1}));
    assert_eq!(ok.expect("a success is passed through")["total"], 1);
    let refused = handler_result(
        axum::http::StatusCode::BAD_REQUEST,
        json!({"ok": false, "error": "the proposed version 2 does not follow the stored version 3"}),
    )
    .expect_err("a refusal is an error");
    assert!(refused.contains("version 2"), "{refused}");
    let opaque = handler_result(axum::http::StatusCode::INTERNAL_SERVER_ERROR, json!({}))
        .expect_err("a bodyless failure is still a refusal");
    assert_eq!(opaque, SkillRefusal::Refused.message());
}

/// #3099 — no learned command takes a bot identifier: the executor passes the
/// session's bot, so a turn cannot address another tenant's skill store. The
/// REST routes keep `?bot_id=` for the suite; chat deliberately does not.
#[test]
fn no_learned_command_takes_a_bot_identifier() {
    for name in [
        "skills.learned.list",
        "skills.proposals.create",
        "skills.proposals.accept",
        "skills.enable",
        "skills.disable",
    ] {
        let command = command_by_name(name).expect("declared");
        assert!(
            !command
                .params
                .iter()
                .any(|(key, _)| *key == "bot_id" || *key == "bot"),
            "{name} must not accept a bot identifier"
        );
    }
}
