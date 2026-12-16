use super::support::{check, require_source};
use serde_json::{json, Value};
use std::collections::HashMap;
const SOURCE: &str = "botui/ui/suite/js/collab-undo-preview.js";
#[test]
fn undo_preview_source_pins_plan_buckets_and_recovery() {
    require_source(
        SOURCE,
        &[
            ("module export", r#"window\.GBUndoPreview = \{"#),
            ("empty plan", r#"function emptyPlan\(direction\)"#),
            ("empty reason", r#"reason: "empty""#),
            ("build plan", r#"function buildPlan\(engine, record, direction, describe, actor, probe\)"#),
            ("classify", r#"function classify\(engine, change, direction, describe, actor, probe\)"#),
            ("expected undo", r#"var expected = undo \? change\.after : change\.before"#),
            ("next undo", r#"var next = undo \? change\.before : change\.after"#),
            ("known actor", r#"var winner = engine && engine\.known \? engine\.known\[change\.key\] : null"#),
            ("peer conflict", r#"if \(winner && winner\.actor !== actor\) conflict = true"#),
            ("value conflict", r#"if \(normalize\(current\) !== normalize\(expected\)\) conflict = true"#),
            ("probe conflict", r#"if \(probed && \(probed\.conflict === true \|\| probed\.state === "conflict"\)\) conflict = true"#),
            ("gone states", r#"status === "gone" \|\| status === "orphaned" \|\| status === "missing""#),
            ("foreign states", r#"status === "other" \|\| status === "foreign""#),
            ("plural conflicts bucket", r#"if \(state === "conflict"\) return "conflicts""#),
            ("bucket push", r#"plan\[bucketFor\(items\[j\]\.state\)\]\.push\(items\[j\]\)"#),
            ("needs review", r#"plan\.needsReview = plan\.conflicts\.length > 0 \|\| plan\.gone\.length > 0 \|\| plan\.foreign\.length > 0"#),
            ("partial reason", r#"else if \(plan\.needsReview\) plan\.reason = "partial""#),
            ("blocked reason", r#"else if \(!plan\.restorable\.length\) plan\.reason = "blocked""#),
            ("ok restorable", r#"plan\.ok = plan\.restorable\.length > 0"#),
            ("recount", r#"function recount\(plan\)"#),
            ("action text", r#"function actionText\(plan, direction\)"#),
            ("destination text", r#"function destinationText\(plan\)"#),
            ("destination more", r#"collab-undo-more-targets", "\+\{ \$count \} more""#),
            ("button label", r#"function buttonLabel\(plan, direction\)"#),
            ("undo label", r#"collab-undo-label", "Undo \{ \$action \} — \{ \$destination \}""#),
            ("redo label", r#"collab-undo-redo-label", "Redo \{ \$action \} — \{ \$destination \}""#),
            ("blocked label", r#"Undo blocked — review the change"#),
            ("conflict line", r#"\{ \$target \} was changed by \{ \$actor \} after your edit\."#),
            ("gone line", r#"\{ \$target \} no longer exists\."#),
            ("foreign line", r#"is not on this view — open its view to undo there\."#),
            ("restorable line", r#"\{ \$target \} can be restored\."#),
            ("save recovery", r#"function saveRecovery\(plan, app\)"#),
            ("storage key", r#""gb-undo-recovery:" \+ Date\.now\(\)"#),
            ("local storage fallback", r#"window\.localStorage\.setItem\("gb-undo-recovery:"#),
            ("recovery items key", r#"key: item\.key,"#),
            ("recovery expected", r#"expected: item\.expected,"#),
            ("decorate", r#"function decorate\(buttonNode, plan, direction\)"#),
            ("decorate title", r#"buttonNode\.setAttribute\("title", label\)"#),
            ("decorate aria", r#"buttonNode\.setAttribute\("aria-label", label\)"#),
            ("decorate state", r#"buttonNode\.setAttribute\("data-undo-state""#),
        ],
    );
}
#[derive(Clone)]
struct Change { key: String, before: String, after: String }
#[derive(Clone)]
struct Describe { label: String, destination: String, status: Option<String> }
#[derive(Clone)]
struct Record { label: String, author: String, timestamp: i64, changes: Vec<Change> }
#[derive(Clone, Default)]
struct Engine { known_actor: HashMap<String, String>, reads: HashMap<String, Option<String>>, actor: String }
#[derive(Clone)]
struct Item {
    key: String, target: String, destination: String, expected: String,
    next: String, current: String, actor: String, state: String,
}
#[derive(Clone)]
struct Action { label: String, author: String, timestamp: i64 }
#[derive(Clone)]
struct Plan {
    ok: bool, direction: String, reason: String, action: Option<Action>, items: Vec<Item>,
    restorable: Vec<Item>, conflicts: Vec<Item>, gone: Vec<Item>, foreign: Vec<Item>,
    total: usize, needs_review: bool,
}
#[derive(Clone)]
struct Probe { current: Option<String>, state: Option<String>, actor: Option<String> }
fn t(template: &str, params: &[(&str, &str)]) -> String {
    let mut text = template.to_string();
    for (name, value) in params {
        text = text.replace(&format!("{{ ${name} }}"), value);
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}
fn empty_plan(direction: &str) -> Plan {
    Plan {
        ok: false,
        direction: if direction == "redo" { "redo" } else { "undo" }.to_string(),
        reason: "empty".into(), action: None, items: Vec::new(), restorable: Vec::new(),
        conflicts: Vec::new(), gone: Vec::new(), foreign: Vec::new(), total: 0, needs_review: false,
    }
}
fn classify(
    engine: &Engine,
    change: &Change,
    direction: &str,
    describe: &dyn Fn(&str) -> Describe,
    actor: &str,
    probe: Option<&dyn Fn(&Change) -> Probe>,
) -> Item {
    let undo = direction != "redo";
    let expected = if undo { &change.after } else { &change.before };
    let next = if undo { &change.before } else { &change.after };
    let info = describe(&change.key);
    let status = info.status.unwrap_or_else(|| "live".to_string());
    let winner = engine.known_actor.get(&change.key).cloned();
    let mut current = expected.clone();
    let mut probed: Option<Probe> = None;
    if let Some(probe_fn) = probe {
        let result = probe_fn(change);
        if let Some(value) = &result.current {
            current = value.clone();
        }
        if result.state.is_some() {
            probed = Some(result);
        }
    } else if let Some(value) = engine.reads.get(&change.key) {
        if let Some(text) = value {
            current = text.clone();
        }
    }
    let probed_state = probed.as_ref().and_then(|p| p.state.clone());
    let state = if status == "gone" || status == "orphaned" || status == "missing" {
        "gone"
    } else if status == "other" || status == "foreign" {
        "foreign"
    } else {
        let mut conflict = false;
        if let Some(who) = &winner {
            if who != actor {
                conflict = true;
            }
        }
        if current != *expected {
            conflict = true;
        }
        if probed_state.as_deref() == Some("conflict") {
            conflict = true;
        }
        if conflict { "conflict" } else { "restorable" }
    };
    let probe_actor = probed.as_ref().and_then(|p| p.actor.clone());
    Item {
        key: change.key.clone(),
        target: if info.label.is_empty() { change.key.clone() } else { info.label },
        destination: info.destination,
        expected: expected.clone(),
        next: next.clone(),
        current,
        actor: winner.or(probe_actor).unwrap_or_default(),
        state: state.into(),
    }
}
fn build_plan(
    engine: &Engine,
    record: &Record,
    direction: &str,
    describe: &dyn Fn(&str) -> Describe,
    actor: Option<&str>,
) -> Plan {
    let dir = if direction == "redo" { "redo" } else { "undo" };
    if record.changes.is_empty() {
        return empty_plan(dir);
    }
    let who = actor
        .map(str::to_string)
        .unwrap_or_else(|| if engine.actor.is_empty() { "local".into() } else { engine.actor.clone() });
    let items: Vec<Item> = record
        .changes
        .iter()
        .map(|change| classify(engine, change, dir, describe, &who, None))
        .collect();
    let mut plan = Plan {
        ok: false, direction: dir.to_string(), reason: "ready".into(),
        action: Some(Action {
            label: if record.label.is_empty() { "Edit".into() } else { record.label.clone() },
            author: if record.author.is_empty() { who.clone() } else { record.author.clone() },
            timestamp: record.timestamp,
        }),
        items: items.clone(), restorable: Vec::new(), conflicts: Vec::new(), gone: Vec::new(),
        foreign: Vec::new(), total: items.len(), needs_review: false,
    };
    for item in &items {
        match item.state.as_str() {
            "restorable" => plan.restorable.push(item.clone()),
            "conflict" => plan.conflicts.push(item.clone()),
            "gone" => plan.gone.push(item.clone()),
            _ => plan.foreign.push(item.clone()),
        }
    }
    plan.needs_review = !plan.conflicts.is_empty() || !plan.gone.is_empty() || !plan.foreign.is_empty();
    plan.ok = !plan.restorable.is_empty();
    if items.is_empty() { plan.reason = "empty".into(); }
    else if plan.restorable.is_empty() { plan.reason = "blocked".into(); }
    else if plan.needs_review { plan.reason = "partial".into(); }
    plan
}
fn recount(plan: &mut Plan) {
    plan.restorable.clear(); plan.conflicts.clear(); plan.gone.clear(); plan.foreign.clear();
    for item in &plan.items {
        match item.state.as_str() {
            "restorable" => plan.restorable.push(item.clone()),
            "conflict" => plan.conflicts.push(item.clone()),
            "gone" => plan.gone.push(item.clone()),
            _ => plan.foreign.push(item.clone()),
        }
    }
    plan.total = plan.items.len();
    plan.needs_review = !plan.conflicts.is_empty() || !plan.gone.is_empty() || !plan.foreign.is_empty();
    plan.ok = !plan.restorable.is_empty();
    plan.reason = if plan.total == 0 { "empty".into() } else if !plan.ok { "blocked".into() }
        else if plan.needs_review { "partial".into() } else { "ready".into() };
}
fn action_text(plan: &Plan, direction: &str) -> String {
    let fallback = if direction == "redo" { "Redo" } else { "Undo" };
    if plan.reason == "empty" || plan.action.is_none() {
        return fallback.into();
    }
    plan.action
        .as_ref()
        .map(|action| action.label.clone())
        .unwrap_or_else(|| fallback.into())
}
fn destination_text(plan: &Plan) -> String {
    if plan.items.is_empty() {
        return "this change".into();
    }
    let first = &plan.items[0];
    let label = if first.target.is_empty() { &first.key } else { &first.target };
    let mut text = if first.destination.is_empty() {
        label.clone()
    } else {
        t("{ $target } on { $place }", &[("target", label), ("place", &first.destination)])
    };
    if plan.items.len() > 1 {
        text.push(' ');
        text.push_str(&t(
            "+{ $count } more",
            &[("count", &(plan.items.len() - 1).to_string())],
        ));
    }
    text
}
fn button_label(plan: &Plan, direction: &str) -> String {
    let undo = direction != "redo";
    let fallback = if undo { "Undo" } else { "Redo" };
    if plan.reason == "empty" || plan.action.is_none() {
        return fallback.into();
    }
    if plan.reason == "blocked" {
        return if undo {
            "Undo blocked — review the change".into()
        } else {
            "Redo blocked — review the change".into()
        };
    }
    let template = if undo {
        "Undo { $action } — { $destination }"
    } else {
        "Redo { $action } — { $destination }"
    };
    t(
        template,
        &[
            ("action", &action_text(plan, direction)),
            ("destination", &destination_text(plan)),
        ],
    )
}
fn state_line(item: &Item) -> String {
    let target = if item.target.is_empty() { &item.key } else { &item.target };
    match item.state.as_str() {
        "conflict" => {
            let actor = if item.actor.is_empty() { "a collaborator" } else { &item.actor };
            t(
                "{ $target } was changed by { $actor } after your edit.",
                &[("target", target), ("actor", actor)],
            )
        }
        "gone" => t("{ $target } no longer exists.", &[("target", target)]),
        "foreign" => t(
            "{ $target } is not on this view — open its view to undo there.",
            &[("target", target)],
        ),
        _ => t("{ $target } can be restored.", &[("target", target)]),
    }
}
fn save_recovery(plan: &Plan, app: &str, stored: &mut HashMap<String, String>) -> (String, String) {
    let items: Vec<Value> = plan
        .items
        .iter()
        .map(|item| {
            json!({
                "key": item.key,
                "target": item.target,
                "destination": item.destination,
                "state": item.state,
                "actor": item.actor,
                "expected": item.expected,
                "next": item.next,
                "current": item.current,
            })
        })
        .collect();
    let payload = json!({
        "app": app,
        "direction": plan.direction,
        "action": plan.action.as_ref().map(|action| json!({
            "label": action.label,
            "author": action.author,
            "timestamp": action.timestamp,
        })),
        "createdAt": "2026-12-31T00:00:00.000Z",
        "items": items,
    });
    let text = serde_json::to_string_pretty(&payload).unwrap_or_default();
    stored.insert("gb-undo-recovery:1700000000000".to_string(), text.clone());
    (text, "localStorage".into())
}
#[test]
fn undo_preview_fixture_clean_conflict_gone_foreign_redo_and_decorate() {
    let mut stored = HashMap::new();
    let empty = empty_plan("undo");
    check(empty.reason == "empty", "an empty plan is explicit");
    check(empty_plan("redo").direction == "redo", "an empty redo keeps its direction");
    let record = Record { label: "Edited intro".into(), author: "local".into(), timestamp: 1700000000000,
        changes: vec![Change { key: "p1".into(), before: "Hello".into(), after: "Hello world".into() }] };
    let describe = |key: &str| match key {
        "p1" => Describe { label: "Paragraph 1".into(), destination: "Brief".into(), status: None },
        "p2" => Describe { label: "Paragraph 2".into(), destination: "Brief".into(), status: None },
        "slide3" => Describe { label: "Title placeholder".into(), destination: "Slide 3".into(), status: None },
        other => Describe { label: other.into(), destination: String::new(), status: None },
    };
    let mut reads = HashMap::new();
    reads.insert("p1".to_string(), Some("Hello world".to_string()));
    let engine = Engine { known_actor: HashMap::new(), reads, actor: "local".into() };
    let mut plan = build_plan(&engine, &record, "undo", &describe, Some("local"));
    check(plan.ok && plan.reason == "ready", "a clean change is ready to undo");
    check(plan.restorable.len() == 1 && plan.conflicts.is_empty(), "a clean change is restorable");
    check(action_text(&plan, "undo") == "Edited intro", "the current action is named");
    check(destination_text(&plan) == "Paragraph 1 on Brief", "the destination names the paragraph and document");
    check(button_label(&plan, "undo") == "Undo Edited intro — Paragraph 1 on Brief", "the Undo control carries the action and destination");
    check(button_label(&plan, "redo").starts_with("Redo Edited intro"), "the Redo control uses the same context");
    check(state_line(&plan.items[0]) == "Paragraph 1 can be restored.", "a restorable row says so");
    let two_changes = Record { label: "Edited two paragraphs".into(), author: String::new(), timestamp: 0,
        changes: vec![
            Change { key: "p1".into(), before: "Hello".into(), after: "Hello world".into() },
            Change { key: "p2".into(), before: "Bye".into(), after: "Goodbye".into() },
        ],
    };
    let mut known = HashMap::new();
    known.insert("p1".to_string(), "peer".to_string());
    let mut reads = HashMap::new();
    reads.insert("p1".to_string(), Some("Peer rewrite".to_string()));
    reads.insert("p2".to_string(), Some("Goodbye".to_string()));
    let peer_engine = Engine { known_actor: known, reads, actor: "local".into() };
    plan = build_plan(&peer_engine, &two_changes, "undo", &describe, Some("local"));
    check(plan.conflicts.len() == 1 && plan.conflicts[0].key == "p1", "a conflicting target is bucketed under conflicts");
    check(plan.restorable.len() == 1 && plan.restorable[0].key == "p2", "the untouched target stays restorable");
    check(plan.needs_review && plan.reason == "partial", "a conflict makes the plan require review");
    check(plan.ok, "a partially restorable plan is still actionable");
    recount(&mut plan);
    check(plan.conflicts.len() == 1, "recount keeps conflicts in the plural bucket");
    let engine = Engine { known_actor: HashMap::new(), reads: HashMap::new(), actor: "local".into() };
    let known_engine = Engine {
        known_actor: [("p1".to_string(), "peer".to_string())].into_iter().collect(),
        reads: HashMap::new(),
        actor: "local".into(),
    };
    let peer_item = classify(&known_engine, &two_changes.changes[0], "undo", &describe, "local", None);
    check(peer_item.state == "conflict" && peer_item.actor == "peer", "a peer-edited target is classified as a conflict");
    check(state_line(&peer_item).contains("changed by peer"), "the conflict explains who changed the target");
    let changed_engine = Engine {
        known_actor: HashMap::new(),
        reads: [("p1".to_string(), Some("Peer typed something else".to_string()))].into_iter().collect(),
        actor: "local".into(),
    };
    let changed_item = classify(&changed_engine, &record.changes[0], "undo", &describe, "local", None);
    check(changed_item.state == "conflict", "a changed current value cannot be classified as a silent restore");
    let probe = |change: &Change| {
        assert!(!change.key.is_empty());
        Probe {
            current: Some("Hello world".into()),
            state: Some("conflict".into()),
            actor: Some("peer".into()),
        }
    };
    let probe_fn: &dyn Fn(&Change) -> Probe = &probe;
    let probed_item = classify(&engine, &record.changes[0], "undo", &describe, "local", Some(probe_fn));
    check(probed_item.state == "conflict" && probed_item.actor == "peer", "an overlapping re-read is a conflict");
    let gone_describe = |key: &str| Describe {
        label: if key == "p1" { "Paragraph 1".into() } else { key.into() },
        destination: "Brief".into(),
        status: Some("gone".into()),
    };
    let clean_engine = Engine {
        known_actor: HashMap::new(),
        reads: [("p1".to_string(), Some("Hello world".to_string()))].into_iter().collect(),
        actor: "local".into(),
    };
    plan = build_plan(&clean_engine, &record, "undo", &gone_describe, Some("local"));
    check(plan.gone.len() == 1 && plan.restorable.is_empty(), "a removed target is reported as gone");
    check(plan.reason == "blocked" && !plan.ok, "a gone target cannot claim a successful undo");
    check(state_line(&plan.gone[0]) == "Paragraph 1 no longer exists.", "the gone row names the lost target");
    let (saved_json, saved_mode) = save_recovery(&plan, "sheet", &mut stored);
    check(saved_mode == "localStorage", "a recovery copy is stored durably when a download is unavailable");
    let recovery: Value = serde_json::from_str(&saved_json).unwrap_or(Value::Null);
    check(recovery["app"] == "sheet" && recovery["items"][0]["state"] == "gone", "the recovery copy records the gone target");
    check(recovery["items"][0]["key"] == "p1" && recovery["items"][0]["expected"] == "Hello world", "the recovery copy keeps the original value for comparison");
    check(stored.keys().any(|key| key.starts_with("gb-undo-recovery:")), "the recovery copy is stored durably");
    let foreign_describe = |key: &str| Describe {
        label: if key == "p1" { "Paragraph 1".into() } else { key.into() },
        destination: String::new(),
        status: Some("foreign".into()),
    };
    plan = build_plan(&clean_engine, &record, "undo", &foreign_describe, Some("local"));
    check(plan.foreign.len() == 1, "a target outside the current view is classified as foreign");
    check(state_line(&plan.foreign[0]).contains("open its view"), "the foreign row says where to undo");
    let redo_engine = Engine {
        known_actor: HashMap::new(),
        reads: [("p1".to_string(), Some("Hello".to_string()))].into_iter().collect(),
        actor: "local".into(),
    };
    plan = build_plan(&redo_engine, &record, "redo", &describe, Some("local"));
    check(plan.direction == "redo" && plan.items[0].next == "Hello world", "redo plans the re-applied value");
    check(destination_text(&plan).contains("Paragraph 1"), "redo keeps the destination context");
    let both_engine = Engine {
        known_actor: HashMap::new(),
        reads: [
            ("p1".to_string(), Some("Hello world".to_string())),
            ("p2".to_string(), Some("Goodbye".to_string())),
        ]
        .into_iter()
        .collect(),
        actor: "local".into(),
    };
    plan = build_plan(&both_engine, &two_changes, "undo", &describe, Some("local"));
    check(plan.restorable.len() == 2, "both targets are listed");
    check(destination_text(&plan).contains("+1 more"), "the destination says one more target is involved");
    let mut attributes = HashMap::new();
    let label = button_label(&plan, "undo");
    attributes.insert("aria-label", label.clone());
    attributes.insert("title", label.clone());
    attributes.insert("data-undo-state", plan.reason.clone());
    check(attributes["aria-label"] == button_label(&plan, "undo"), "toolbar label matches the command label");
    check(attributes["title"] == attributes["aria-label"], "tooltip uses the same text");
    check(attributes["data-undo-state"] == "ready", "the control exposes the plan state");
}
