//! Port of webtest-office-fidelity/27_kb_backfill.js.

use super::support::{
    between, find_after, find_index, forbid_match, read, require_text,
};

const KB_BACKFILL: &str = "botserver/crates/botdocs/src/handlers_api/kb_backfill.rs";
const DOC_STATE: &str = "botserver/crates/botdocs/src/state.rs";
const BOOT: &str = "botserver/src/main_module/routes/feature_merge_office/sub_routes.rs";
const FN_MARKER: &str = "pub async fn reindex_persisted_documents(state: &DocState) -> usize {";

#[test]
fn kb_backfill_lists_user_docs_keys_and_projects_each_html_document() {
    let source = read(KB_BACKFILL);
    require_text(
        &source,
        "const USERS_PREFIX: &str = \"users/\";",
        "Drive namespace prefix stays users/",
    );
    require_text(
        &source,
        ".list_objects(&state.bucket_name, Some(USERS_PREFIX))",
        "backfill lists persisted objects under the users/ prefix",
    );

    let parser = between(
        &source,
        "fn parse_document_key(key: &str)",
        "#[cfg(test)]",
        "parse_document_key span",
    );
    require_text(
        parser,
        "if segments.next()? != \"docs\" {",
        "key parser requires the docs path segment",
    );
    require_text(
        parser,
        "file.strip_suffix(\".html\")?",
        "key parser accepts only .html documents",
    );
    require_text(
        parser,
        "segments.next().is_some()",
        "key parser rejects extra path segments",
    );
    require_text(
        &source,
        "parse_document_key(\"users/owner-1/docs/doc-1.meta.json\").is_none()",
        "unit test pins sidecar rejection",
    );

    let body = between(&source, FN_MARKER, "/// Extract", "backfill function span");
    require_text(body, "for key in objects {", "listed keys are iterated");
    require_text(
        body,
        "let Some((owner, doc_id)) = parse_document_key(&key)",
        "each key goes through the strict parser",
    );
    require_text(
        body,
        "state.project_to_kb(",
        "each parsed document is projected into the KB",
    );
    require_text(body, "indexed += 1;", "projected documents are counted");
}

#[test]
fn kb_backfill_listing_and_read_failures_warn_and_never_fail_startup() {
    let source = read(KB_BACKFILL);
    let body = between(&source, FN_MARKER, "/// Extract", "backfill function span");
    assert!(
        body.starts_with(FN_MARKER),
        "backfill returns a plain usize count, not Result"
    );

    let list_err = find_index(body, "Err(error) => {", "listing error branch");
    let list_warn = find_after(body, "log::warn!(", list_err, "listing warning");
    let list_return = find_after(body, "return 0;", list_err, "listing graceful bailout");
    assert!(list_err < list_warn && list_warn < list_return,
        "listing error branch warns before bailing out gracefully");
    require_text(
        &source,
        "docs: KB backfill could not list persisted documents",
        "listing failure is logged as a warning",
    );

    require_text(
        body,
        "Err(_) => failed += 1,",
        "unreadable documents are counted and skipped",
    );
    require_text(body, "if failed > 0 {", "skipped reads are reported once");
    require_text(
        &source,
        "docs: KB backfill skipped {failed} persisted document(s)",
        "read failures are logged as a warning",
    );

    let forbidden = [
        "?",
        concat!("un", "wrap("),
        concat!("ex", "pect("),
        concat!("panic", "!("),
        concat!("to", "do!("),
        concat!("unimple", "mented!("),
    ];
    for needle in forbidden {
        assert!(
            !body.contains(needle),
            "boot path must not contain <{needle}>"
        );
    }

    let state_src = read(DOC_STATE);
    require_text(
        &state_src,
        "pub async fn reindex_persisted_documents(&self) -> usize {",
        "state delegate also returns a plain count",
    );
    require_text(
        &state_src,
        "crate::handlers_api::kb_backfill::reindex_persisted_documents(self).await",
        "state delegate awaits the backfill without propagating an error",
    );
}

#[test]
fn boot_invocation_binds_and_logs_the_reindexed_document_count() {
    let src = read(BOOT);
    let spawn = find_index(&src, "tokio::spawn(async move {", "boot task present");
    let end = find_after(&src, "\n        });", spawn, "boot task closing");
    let block = &src[spawn..end];

    let call = find_index(
        block,
        "let reindexed = legacy_state.reindex_persisted_documents().await;",
        "reindex result is bound, not discarded",
    );
    let guard = find_index(block, "if reindexed > 0 {", "positive count guard");
    let log = find_index(
        block,
        "log::info!(\"botdocs: reindexed {reindexed} persisted documents into KB\");",
        "reindex count log",
    );
    assert!(
        call < guard && guard < log,
        "call must precede the guard and the log"
    );
}

#[test]
fn kb_backfill_runs_once_at_router_merge_boot_not_per_request() {
    let src = read(BOOT);
    let merge_fn = find_index(
        &src,
        "pub(super) async fn merge_office_sub_routes(",
        "router-merge boot function present",
    );
    let cfg_docs = find_index(&src, "#[cfg(feature = \"docs\")]", "docs feature block");
    let spawn = find_index(&src, "tokio::spawn(async move {", "boot spawn");
    let call = find_index(&src, "reindex_persisted_documents().await", "backfill call");
    let docs_merge = find_index(
        &src,
        "crate::apps_ui::batch_11::folder_impl_src::docs::configure_docs_routes()",
        "docs router registration",
    );
    assert!(
        merge_fn < cfg_docs && cfg_docs < spawn && spawn < call && call < docs_merge,
        "backfill must sit in the docs boot block before route registration"
    );
    let adopt = find_after(
        &src,
        "botdocs::legacy::adopt_legacy_namespace",
        spawn,
        "legacy adopt maintenance",
    );
    let audit = find_after(
        &src,
        "botdocs::legacy::audit_legacy_namespace",
        spawn,
        "legacy audit maintenance",
    );
    assert!(
        adopt < call && audit < call,
        "backfill runs alongside the one-shot legacy namespace maintenance"
    );
    let prelude = &src[spawn..call];
    forbid_match(
        prelude,
        r"\.route\(|axum::extract|Request<Body>",
        "no request handler wraps the boot-time backfill",
    );
}
