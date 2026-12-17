use super::support::{count_matches, find_index, ordered, read, require_text, span};

const UNDO_STORE: &str = "botserver/src/core/bot/undo/store.rs";
const CONSENT_GATE: &str = "botserver/src/core/bot/consent_gate.rs";
const CONSENT_UI: &str = "botui/ui/suite/chat/modules/40_consent_cards.js";
#[test]
fn undo_store_persists_to_consent_audit_and_ui_uses_explicit_batch_id() {
    let src = read(UNDO_STORE);
    let gate = read(CONSENT_GATE);
    let ui = read(CONSENT_UI);

    assert!(
        src.chars().count() > 8000,
        "undo store source must be non-trivial"
    );
    assert!(
        gate.chars().count() > 12000,
        "consent gate source must be non-trivial"
    );
    assert!(
        ui.chars().count() > 14000,
        "consent card source must be non-trivial"
    );
    require_text(
        &src,
        "use botschema::consent_audit;",
        "store re-exports the shared audit table",
    );
    require_text(
        &src,
        "pub const OUTCOME_ACTIVE: &str = \"undo_batch_active\";",
        "active outcome marker ships",
    );
    require_text(
        &src,
        "pub const OUTCOME_UNDONE: &str = \"undo_batch_undone\";",
        "undone outcome marker ships",
    );
    require_text(&src, "pub trait UndoStore {", "single-use contract ships");
    require_text(
        &src,
        "fn consume(&self, key: &BatchKey) -> Result<UndoBatch, UndoError>;",
        "consume is part of the contract",
    );
    require_text(&src, "fn record(", "record is part of the contract");

    let pg = span(
        &src,
        "impl UndoStore for PgUndoStore {",
        "    fn find(&self, key: &BatchKey)",
        "PgUndoStore impl",
    );
    require_text(
        pg,
        "diesel::insert_into(consent_audit::table)",
        "batch is persisted into consent_audit",
    );
    require_text(pg, ".values(&row)", "typed audit row is inserted");
    require_text(
        pg,
        "outcome: OUTCOME_ACTIVE.to_string()",
        "insert marks the row active",
    );
    require_text(
        pg,
        "UndoRecord::new(batch.clone())",
        "typed envelope is stored in the request column",
    );
    require_text(
        pg,
        "user_id: Some(key.scope.user_id)",
        "audit row carries the owning user",
    );
    ordered(
        pg,
        "UndoRecord::new(batch.clone())",
        "diesel::insert_into(consent_audit::table)",
        "the envelope must be built before the insert",
    );

    let impl_start = find_index(&src, "impl UndoStore for PgUndoStore {", "PgUndoStore impl");
    let consume_src = &src[impl_start..];
    assert!(
        consume_src.chars().count() > 2000,
        "non-vacuity: pg store impl must be non-trivial"
    );
    let consume_at = find_index(
        consume_src,
        "fn consume(&self, key: &BatchKey)",
        "pg consume",
    );
    let consume = &consume_src[consume_at..];
    assert!(
        consume.chars().count() > 400,
        "non-vacuity: pg consume body must be non-trivial"
    );
    require_text(
        consume,
        "Conditional UPDATE is the single-use guard",
        "single-use rationale ships at the call site",
    );
    require_text(consume, "diesel::update(", "consume performs an UPDATE, not an INSERT");
    require_text(
        consume,
        ".filter(dsl::id.eq(row_id))",
        "UPDATE is keyed by the exact audit row",
    );
    require_text(
        consume,
        ".filter(dsl::outcome.eq(OUTCOME_ACTIVE))",
        "UPDATE is conditional on active",
    );
    require_text(
        consume,
        ".set(dsl::outcome.eq(OUTCOME_UNDONE))",
        "UPDATE flips to the undone marker",
    );
    require_text(consume, "if changed == 0 {", "zero changed rows is handled");
    require_text(
        consume,
        "return Err(UndoError::AlreadyUndone);",
        "second consume fails typed",
    );
    ordered(
        consume,
        ".filter(dsl::outcome.eq(OUTCOME_ACTIVE))",
        ".set(dsl::outcome.eq(OUTCOME_UNDONE))",
        "the active filter must precede the state flip",
    );
    ordered(
        consume,
        ".set(dsl::outcome.eq(OUTCOME_UNDONE))",
        "if changed == 0 {",
        "the row-count check must follow the conditional update",
    );
    assert!(
        count_matches(&src, "UndoError::AlreadyUndone") >= 2,
        "both store implementations must reject a second undo"
    );

    require_text(
        &gate,
        "#[path = \"undo/mod.rs\"]",
        "undo model is mounted in the consent gate",
    );
    require_text(&gate, "pub mod undo;", "undo module is public");
    require_text(
        &gate,
        "pub fn shared_service()",
        "undo store shares the process-wide pool",
    );
    let marker = span(
        &gate,
        "// #2448 criterion 4 — carry only an explicit batch id",
        "let encoded =",
        "marker batch id",
    );
    require_text(marker, "serde_json::Value::as_str", "batch id must be a string");
    require_text(
        marker,
        "supplied.filter(|id| !id.trim().is_empty())",
        "empty batch ids are dropped",
    );
    require_text(
        marker,
        "payload[\"batch_id\"]",
        "batch id is carried in the marker payload",
    );
    ordered(
        marker,
        ".pointer(\"/params/batch_id\")",
        "payload[\"batch_id\"]",
        "the explicit param must be read before it is emitted",
    );

    require_text(&ui, "function batchIdFrom(req) {", "batch-id resolver ships");
    require_text(
        &ui,
        "window.GBConsentBatchId = batchIdFrom;",
        "resolver is exposed for the renderer",
    );
    let batch_id = span(
        &ui,
        "function batchIdFrom(req) {",
        "window.GBConsentBatchId = batchIdFrom;",
        "batchIdFrom",
    );
    require_text(
        batch_id,
        "if (!req || !isConfirmGate(req)) return \"\";",
        "only confirm-gate cards carry a batch id",
    );
    require_text(
        batch_id,
        "req.batch_id || (d.params || d).batch_id",
        "only an explicit batch id is accepted",
    );
    require_text(
        batch_id,
        "typeof id === \"string\" && id.trim()",
        "the batch id is validated",
    );
    require_text(batch_id, "return \"\";", "a missing batch id yields no attribute");
    assert!(
        !batch_id.contains("request_id"),
        "a consent request id must never become a batch id"
    );
    require_text(
        &ui,
        "card.setAttribute(\"data-request-id\", String(req.request_id));",
        "request id remains a separate attribute",
    );
    require_text(&ui, "var b = batchIdFrom(req);", "card resolves the batch id");
    require_text(
        &ui,
        "card.setAttribute(\"data-batch-id\", b);",
        "card attaches the batch id",
    );
    ordered(
        &ui,
        "var b = batchIdFrom(req);",
        "card.setAttribute(\"data-batch-id\", b);",
        "the attribute must be derived from the resolver, not from the request id",
    );
}

