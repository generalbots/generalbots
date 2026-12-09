//! #3228 — the draft plumbing: parameter parsing, the marker payload and the
//! refusals that offer no card. Split from `goals_automation_draft.rs` so both
//! files stay well under the file-size limit.

use super::*;

use botautotask::program::authoring::{self, AuthoringRequest};
use serde_json::json;
use uuid::Uuid;

fn params(pairs: &[(&str, Value)]) -> serde_json::Map<String, Value> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_string(), value.clone()))
        .collect()
}

/// The card cannot approve a run it cannot bind: an objective is required,
/// and a malformed id is refused with the parameter's name.
#[test]
fn the_objective_id_is_required_and_validated() {
    let empty = params(&[]);
    assert_eq!(
        uuid_param(&empty, "objective_id").unwrap_err(),
        "params.objective_id is required"
    );
    let bad = params(&[("objective_id", json!("not-a-uuid"))]);
    assert_eq!(
        uuid_param(&bad, "objective_id").unwrap_err(),
        "params.objective_id must be a uuid"
    );
    let ok = params(&[(
        "objective_id",
        json!("7f0e2b4c-4dd0-4a51-9d4f-3a1c1d5a9b10"),
    )]);
    assert!(uuid_param(&ok, "objective_id").is_ok());
    assert_eq!(optional_uuid_param(&ok, "key_result_id"), Ok(None));
}

/// A body may arrive as `program`, `code` or `body`: the model picks one of
/// three vocabularies and every one of them must author a draft.
#[test]
fn the_program_body_is_recognised_under_each_name() {
    for key in ["program", "code", "body"] {
        let obj = params(&[(key, json!("TALK \"olá\""))]);
        assert_eq!(
            text_param(&obj, &["program", "code", "body"]),
            Some("TALK \"olá\"")
        );
    }
    let blank = params(&[("program", json!("   "))]);
    assert_eq!(text_param(&blank, &["program", "code", "body"]), None);
}

/// The marker the card decodes carries the ids and the exact code it must post
/// back for approval.
#[test]
fn the_marker_payload_is_the_approval_payload() {
    let request = AuthoringRequest {
        objective: "Receita",
        key_result: Some("Crescer 20%"),
        key_result_id: Some(Uuid::nil()),
        description: "crescer a receita",
    };
    let draft = authoring::draft(&request, "TALK \"olá\"").expect("the draft renders");
    let objective_id = Uuid::nil();
    let encoded = marker(
        DRAFT_MARKER,
        &marker_payload(&draft, objective_id, 60, true),
    );
    let payload = encoded
        .strip_prefix(DRAFT_MARKER)
        .and_then(|rest| {
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(rest)
                .ok()
        })
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .expect("the marker decodes");
    assert_eq!(payload["objective_id"], objective_id.to_string());
    assert_eq!(payload["objective"], "Receita");
    assert_eq!(payload["code"], draft.code());
    assert_eq!(payload["hash"], draft.hash());
    assert_eq!(payload["auto_check_in"], true);
    // The model never receives the source: it is the card's payload.
    let visible = draft_json(&draft);
    assert!(visible.get("code").is_none());
    assert!(visible.get("hash").is_some());
    assert_eq!(visible["objective"], "Receita");
}

/// A refusal is an answer without a marker: no card is offered for work the
/// server already knows it cannot bind.
#[test]
fn a_refusal_offers_no_card() {
    let answer = refusal("Nothing was written.");
    assert!(answer.get(MARKER_KEY).is_none());
    assert_eq!(answer["success"], false);
    assert!(
        answer["message"].as_str().is_some_and(|m| !m.is_empty()),
        "a refusal still has to say why"
    );
}

/// A cadence the deployment cannot honour is clamped here, not at approval:
/// the card then shows the cadence the run will actually use.
#[test]
fn the_cadence_is_clamped_before_it_reaches_the_card() {
    assert_eq!(botanalytics::goals::clamp_interval(0), 5);
    assert_eq!(botanalytics::goals::clamp_interval(60), 60);
    assert_eq!(botanalytics::goals::clamp_interval(u64::MAX), 24 * 60 * 60);
}
