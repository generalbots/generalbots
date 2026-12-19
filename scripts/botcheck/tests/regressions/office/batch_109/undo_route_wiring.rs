use super::support::{
    count_matches, count_regex, forbid_text, ordered, read, require_text, slice_from, span,
};

const ROUTE: &str = "botserver/src/main_module/routes/collab_routes/undo.rs";
const MOD: &str = "botserver/src/main_module/routes/collab_routes/mod.rs";
const MODEL: &str = "botserver/src/core/bot/undo/mod.rs";
const STORE: &str = "botserver/src/core/bot/undo/store.rs";
const RESTORE_PLAN: &str = "botserver/src/core/bot/undo/restore_plan.rs";
const CARD: &str = "botui/ui/suite/chat/modules/40_consent_cards.js";

#[test]
fn undo_route_mounted_and_typed_body_carries_only_batch_id() {
    let route = read(ROUTE);
    let module = read(MOD);
    assert!(route.len() > 8000, "undo route source must be non-trivial");
    require_text(&module, "mod undo;", "undo route module declared");
    require_text(&module, "pub use undo::*;", "undo handlers re-exported");
    require_text(
        &module,
        ".route(\"/api/collab/undo\", post(undo_batch))",
        "POST /api/collab/undo mounted",
    );

    require_text(&route, "pub struct UndoBody {", "typed undo body");
    let body = span(
        &route,
        "pub struct UndoBody {",
        "/// Build the ownership scope",
        "undo body",
    );
    require_text(&body, "pub batch_id: String,", "explicit batch id field");
    assert_eq!(
        count_regex(&body, r"pub\s+\w+\s*:", "undo fields"),
        1,
        "undo body has exactly one public field"
    );
    for forbidden in ["user_id", "bot_id", "session_id", "owner", "actor", "scope"] {
        forbid_text(&body, forbidden, "client must not supply identity fields");
    }

    require_text(&route, "pub async fn undo_batch(", "undo handler ships");
    let handler = span(&route, "pub async fn undo_batch(", "#[cfg(test)]", "undo handler");
    require_text(
        &handler,
        "Extension(user): Extension<AuthenticatedUser>",
        "verified session principal extracted",
    );
    require_text(&handler, "Json(body): Json<UndoBody>", "only typed body accepted");
    require_text(
        &handler,
        "undo_plan_for(&store, &scope, &body.batch_id)",
        "delegates to scoped single-use core",
    );
    ordered(
        &handler,
        "verified_scope(&user)",
        "undo_plan_for(&store, &scope, &body.batch_id)",
        "scope resolved before batch consumed",
    );
}

#[test]
fn verified_scope_derives_identity_from_authenticated_session_only() {
    let route = read(ROUTE);
    require_text(
        &route,
        "pub(crate) fn verified_scope(user: &AuthenticatedUser)",
        "scope resolver ships",
    );
    let scope_fn = span(
        &route,
        "pub(crate) fn verified_scope(user: &AuthenticatedUser)",
        "/// Single-use + LIFO core",
        "verified_scope",
    );
    assert!(scope_fn.len() > 600, "scope resolver non-trivial");
    require_text(&scope_fn, "user.is_authenticated()", "anonymous fails closed");
    require_text(&scope_fn, "Err(UndoError::InvalidScope)", "typed rejection");
    require_text(&scope_fn, ".current_bot_id", "bot id from verified session");
    require_text(&scope_fn, "user.accessible_bot_ids()", "alternate verified grants");
    require_text(&scope_fn, "user.session_id.as_deref()", "session id from session");
    require_text(
        &scope_fn,
        "UndoScope::new(user.user_id, bot_id, &session_id)",
        "scope built from verified claims",
    );
    require_text(&scope_fn, "scope.validate()?;", "scope validated before lookup");
    ordered(
        &scope_fn,
        "user.is_authenticated()",
        "scope.validate()?;",
        "authentication precedes scope construction",
    );
    for forbidden in ["body.", "req.", "Query(", "HeaderMap", "headers()"] {
        forbid_text(&scope_fn, forbidden, "scope resolver must not read request");
    }
}

#[test]
fn undo_consumes_once_and_reverts_lifo_before_states_through_restore() {
    let route = read(ROUTE);
    let model = read(MODEL);
    let store = read(STORE);
    require_text(
        &route,
        "pub(crate) fn undo_plan_for<S: UndoStore>(",
        "single-use core ships",
    );
    let core = span(
        &route,
        "pub(crate) fn undo_plan_for<S: UndoStore>(",
        "/// Typed failures map to existing localized error bodies",
        "undo_plan_for",
    );
    require_text(&core, "let batch = store.consume(&key)?;", "consume is single-use gate");
    require_text(&core, "Ok(batch.revert_plan())", "plan is LIFO revert plan");
    ordered(
        &core,
        "store.consume(&key)?",
        "batch.revert_plan()",
        "consume precedes revert plan",
    );

    require_text(
        &model,
        "pub fn revert_plan(&self) -> Vec<RevertOperation> {",
        "model revert plan",
    );
    let plan = span(
        &model,
        "pub fn revert_plan(&self) -> Vec<RevertOperation> {",
        "pub struct RevertOperation {",
        "revert_plan",
    );
    require_text(&plan, ".rev()", "plan reversed LIFO");
    require_text(&plan, "before: op.before.clone(),", "plan carries before-state");
    forbid_text(&plan, "after:", "after-state never a revert source");

    require_text(
        &store,
        "Conditional UPDATE is the single-use guard",
        "conditional single-use store",
    );
    require_text(&store, "if changed == 0 {", "zero-row update handled");

    let restore_plan = read(RESTORE_PLAN);
    require_text(
        &restore_plan,
        "pub fn before_version_id(before: &Value)",
        "restore target reader ships",
    );
    let reader = span(
        &restore_plan,
        "pub fn before_version_id(before: &Value)",
        "/// Version-history probe for idempotent restore",
        "before_version_id",
    );
    require_text(&reader, ".get(\"version_id\")", "before-state selects version");
    forbid_text(&reader, "after", "after-state cannot select restore target");

    let handler = span(&route, "pub async fn undo_batch(", "#[cfg(test)]", "undo handler");
    require_text(
        &handler,
        "super::restore_version(",
        "restore routed through existing handler",
    );
    require_text(
        &handler,
        "Extension(user.clone())",
        "verified session forwarded",
    );
    require_text(&handler, "Path(version_id)", "only recorded version id passed");
    require_text(&handler, "let plan = peek(&store, &key)", "read-only peek feeds restore");
    ordered(
        &handler,
        "let plan = peek(&store, &key)",
        "let restored = restore_plan(&state, &user, locale, &plan).await?;",
        "peek before restore",
    );
    ordered(
        &handler,
        "let restored = restore_plan(&state, &user, locale, &plan).await?;",
        "undo_plan_for(&store, &scope, &body.batch_id)",
        "restore before single-use consume",
    );
    forbid_text(&handler, "store.consume", "handler does not consume before restore");
    for forbidden in ["req.user_id", "body.user_id", "body.bot_id", "body.owner"] {
        forbid_text(&handler, forbidden, "restore must not receive caller identity");
    }
}

#[test]
fn deterministic_tests_and_chat_card_contract() {
    let route = read(ROUTE);
    let ui = read(CARD);
    let tests = slice_from(&route, "#[cfg(test)]", "route test module");
    assert!(tests.len() > 3000, "non-vacuity: route tests non-trivial");
    assert!(
        count_matches(tests, "#[test]") >= 4,
        "four deterministic route tests ship"
    );

    let names = [
        "fn cross_session_undo_is_denied_and_leaves_the_batch_active()",
        "fn double_undo_is_denied_by_the_single_use_core()",
        "fn revert_uses_before_state_only_never_the_after_state()",
        "fn verified_scope_never_accepts_anonymous_or_botless_identities()",
    ];
    for name in names {
        require_text(tests, name, "route test must ship");
    }

    let next_double = format!("#[test]\n    {}", names[1]);
    let cross = span(tests, names[0], &next_double, "cross-session test");
    require_text(&cross, "scope(\"session-2\")", "foreign session exercised");
    require_text(&cross, "Err(UndoError::ScopeMismatch)", "foreign session denied");
    require_text(&cross, "BatchStatus::Active", "denied batch stays active");

    let next_before = format!("#[test]\n    {}", names[2]);
    let double = span(tests, names[1], &next_before, "double undo test");
    assert_eq!(
        count_matches(&double, "undo_plan_for(&store"),
        2,
        "double undo attempted twice"
    );
    require_text(&double, "Err(UndoError::AlreadyUndone)", "second consume denied");

    let next_scope = format!("#[test]\n    {}", names[3]);
    let before = span(tests, names[2], &next_scope, "before-state test");
    require_text(
        &before,
        "before_version_id(&plan[0].before)",
        "restore target comes from before",
    );
    require_text(
        &before,
        "encoded[0].get(\"after\").is_none()",
        "after-state never reaches plan",
    );
    require_text(&before, "assert_ne!(", "different after version rejected");

    require_text(&ui, "function batchIdFrom(req) {", "UI batch-id resolver");
    require_text(
        &ui,
        "card.setAttribute(\"data-batch-id\", b);",
        "card carries explicit batch id",
    );
    require_text(
        &ui,
        "card.getAttribute(\"data-batch-id\")",
        "undo affordance reads batch id",
    );
    require_text(
        &ui,
        "body: JSON.stringify({ batch_id: id })",
        "UI sends only batch id",
    );
    require_text(&ui, "fetch(\"/api/collab/undo\"", "UI calls typed undo endpoint");
    require_text(&ui, "t(\"action-undo\", \"Undo\")", "undo affordance i18n key");
    let undo_ui = span(
        &ui,
        "  function undoBatch(id, button, card) {",
        "  window.GBUndoBatch = undoBatch;",
        "undoBatch UI",
    );
    for forbidden in ["user_id", "bot_id", "session_id", "request_id"] {
        forbid_text(undo_ui, forbidden, "UI must not send identity fields");
    }
}
