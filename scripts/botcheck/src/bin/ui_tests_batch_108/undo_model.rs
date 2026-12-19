use super::support::{count_matches, ordered, read, require_text, span};

const UNDO_MOD: &str = "botserver/src/core/bot/undo/mod.rs";
const UNDO_TESTS: &str = "botserver/src/core/bot/undo/tests.rs";
#[test]
fn undo_scope_validation_and_lifo_revert_plan_tests() {
    let src = read(UNDO_MOD);
    let tests = read(UNDO_TESTS);

    assert!(
        src.chars().count() > 6000,
        "undo model source must be non-trivial"
    );
    assert!(
        tests.chars().count() > 6000,
        "undo unit-test source must be non-trivial"
    );
    require_text(
        &src,
        "//! Durable, session- and bot-scoped agent-batch undo data model (#2448 #4).",
        "undo module names criterion 4",
    );
    require_text(&src, "pub struct UndoScope {", "UndoScope ships");
    require_text(&src, "pub struct BatchKey {", "explicit batch identity ships");
    require_text(&src, "pub struct UndoBatch {", "persisted batch ships");
    require_text(
        &src,
        "pub struct RevertOperation {",
        "typed revert plan ships",
    );

    let scope = span(&src, "pub struct UndoScope {", "impl BatchKey {", "UndoScope");
    require_text(scope, "pub user_id: Uuid,", "scope binds user id");
    require_text(scope, "pub bot_id: Uuid,", "scope binds bot id");
    require_text(scope, "pub session_id: String,", "scope binds session id");
    require_text(
        scope,
        "pub thread_id: Option<String>,",
        "thread id is informational",
    );
    ordered(scope, "pub user_id: Uuid,", "pub bot_id: Uuid,", "scope field order");
    ordered(
        scope,
        "pub bot_id: Uuid,",
        "pub session_id: String,",
        "scope field order",
    );

    let validate = span(
        &src,
        "pub fn validate(&self) -> Result<(), UndoError> {",
        "#[must_use]\n    pub fn matches(",
        "scope validate",
    );
    require_text(validate, "self.user_id.is_nil()", "nil user is refused");
    require_text(validate, "self.bot_id.is_nil()", "nil bot is refused");
    require_text(
        validate,
        "self.session_id.trim().is_empty()",
        "empty session is refused",
    );
    require_text(
        validate,
        "self.session_id.len() > MAX_SESSION_CHARS",
        "oversized session is refused",
    );
    require_text(
        validate,
        "return Err(UndoError::InvalidScope);",
        "typed scope failure",
    );
    ordered(
        validate,
        "self.user_id.is_nil()",
        "self.session_id.trim().is_empty()",
        "identity checks precede the session check",
    );

    let batch_new = span(
        &src,
        "pub fn new(scope: UndoScope, batch_id: &str) -> Result<Self, UndoError> {",
        "/// Unambiguous in-memory key.",
        "batch key new",
    );
    require_text(
        batch_new,
        "scope.validate()?;",
        "a batch can never bypass scope validation",
    );
    require_text(
        batch_new,
        "batch_id.trim().is_empty()",
        "empty batch id is refused",
    );
    require_text(
        batch_new,
        "batch_id.len() > MAX_ID_CHARS",
        "oversized batch id is refused",
    );
    require_text(batch_new, "Err(UndoError::InvalidBatch)", "typed batch failure");
    ordered(
        batch_new,
        "scope.validate()?;",
        "batch_id.trim().is_empty()",
        "scope is validated before the batch id",
    );

    let validate_ops = span(
        &src,
        "pub fn validate_operations(operations: &[UndoOperation]) -> Result<(), UndoError> {",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]",
        "validate_operations",
    );
    require_text(
        validate_ops,
        "if operations.is_empty() {",
        "empty batches are invalid",
    );
    require_text(
        validate_ops,
        "Err(UndoError::InvalidBatch)",
        "empty batch fails typed",
    );
    require_text(
        validate_ops,
        "!operation.is_reversible()",
        "a missing before state invalidates the batch",
    );
    require_text(
        validate_ops,
        "!seen.insert(operation.op_id.as_str())",
        "duplicate op ids are rejected",
    );
    require_text(
        validate_ops,
        "Err(UndoError::NotReversible)",
        "irreversible batch fails typed",
    );
    ordered(
        validate_ops,
        "if operations.is_empty() {",
        "!operation.is_reversible()",
        "emptiness is checked before per-operation validation",
    );

    let plan = span(
        &src,
        "pub fn revert_plan(&self) -> Vec<RevertOperation> {",
        "pub struct RevertOperation {",
        "revert_plan",
    );
    require_text(
        plan,
        "self.operations",
        "plan is derived from recorded operations",
    );
    require_text(plan, ".iter()", "plan walks the operations");
    require_text(plan, ".rev()", "plan is reversed (LIFO)");
    require_text(
        plan,
        "before: op.before.clone(),",
        "plan carries the recorded before state",
    );
    assert!(
        !plan.contains("after: op.after.clone(),"),
        "after state is diagnostic, never a revert source"
    );
    ordered(plan, ".iter()", ".rev()", "iter must precede rev");

    assert!(
        count_matches(&tests, "#[test]") >= 6,
        "non-vacuity: undo tests must ship at least 6 cases"
    );
    require_text(
        &tests,
        "fn lookup_rejects_foreign_user_bot_and_session()",
        "foreign-scope test ships",
    );
    require_text(
        &tests,
        "fn consume_succeeds_once_and_second_undo_is_rejected()",
        "double-undo test ships",
    );
    require_text(
        &tests,
        "fn revert_plan_is_reverse_lifo_and_carries_only_before_states()",
        "LIFO test ships",
    );
    require_text(
        &tests,
        "fn nil_identity_and_empty_ids_are_rejected_before_storage()",
        "nil/empty test ships",
    );

    let foreign = span(
        &tests,
        "fn lookup_rejects_foreign_user_bot_and_session()",
        "#[test]\nfn consume_succeeds_once_and_second_undo_is_rejected()",
        "foreign scope test",
    );
    require_text(foreign, "foreign_user", "foreign user is exercised");
    require_text(foreign, "foreign_bot", "foreign bot is exercised");
    require_text(foreign, "foreign_session", "foreign session is exercised");
    require_text(
        foreign,
        "Err(UndoError::ScopeMismatch)",
        "foreign scope is denied",
    );
    require_text(
        foreign,
        "store.consume(foreign)",
        "foreign scope is denied on consume too",
    );

    let double_undo = span(
        &tests,
        "fn consume_succeeds_once_and_second_undo_is_rejected()",
        "#[test]\nfn operations_without_a_before_state_cannot_form_a_batch()",
        "double undo test",
    );
    require_text(
        double_undo,
        "let consumed = store.consume(&batch_key)?;",
        "first undo succeeds",
    );
    require_text(
        double_undo,
        "consumed.revert_plan().len(), 1",
        "first undo yields a plan",
    );
    require_text(
        double_undo,
        "Err(UndoError::AlreadyUndone)",
        "second undo is rejected",
    );
    ordered(
        double_undo,
        "let consumed = store.consume(&batch_key)?;",
        "Err(UndoError::AlreadyUndone)",
        "the rejection must follow the successful consume",
    );

    let lifo = span(
        &tests,
        "fn revert_plan_is_reverse_lifo_and_carries_only_before_states()",
        "#[test]\nfn latest_undo_targets_only_the_newest_active_batch()",
        "LIFO test",
    );
    require_text(
        lifo,
        "assert_eq!(plan[0].op_id, \"op-2\");",
        "newest op is reverted first",
    );
    require_text(
        lifo,
        "assert_eq!(plan[1].op_id, \"op-1\");",
        "oldest op is reverted last",
    );
    ordered(
        lifo,
        "assert_eq!(plan[0].op_id, \"op-2\");",
        "assert_eq!(plan[1].op_id, \"op-1\");",
        "the plan must be reverse insertion order",
    );
}

