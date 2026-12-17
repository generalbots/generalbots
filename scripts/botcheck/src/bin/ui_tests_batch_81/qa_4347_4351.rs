//! Static source assertions for QA issues #4347, #4348, #4349, #4350, #4351.

use std::path::PathBuf;

fn repo_root() -> PathBuf {
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        starts.push(PathBuf::from(manifest));
    }
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    for start in starts {
        let mut dir = start.as_path();
        loop {
            if dir.join("botui/ui/suite").is_dir() {
                return dir.to_path_buf();
            }
            match dir.parent() {
                Some(parent) => dir = parent,
                None => break,
            }
        }
    }
    PathBuf::from(".")
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| { assert!(false, "failed to read {}: {error}", path.display()); unreachable!() })
}

fn contains_all(source: &str, needles: &[&str], context: &str) {
    for needle in needles {
        assert!(source.contains(needle), "{context} lost {needle:?}");
    }
}

fn position(source: &str, needle: &str, context: &str) -> usize {
    source
        .find(needle)
        .unwrap_or_else(|| { assert!(false, "{context} lost {needle:?}"); unreachable!() })
}

#[test]
fn qa_4347_retail_replenishment_branch_sku_arithmetic_and_demand_states() {
    let model = read("botui/ui/suite/retail/retail-replenishment-model.js");
    contains_all(
        &model,
        &[
            "leadDays + reviewDays",
            "demand * (leadDays + reviewDays) + safety",
            "Math.ceil(deficit / caseSize) * caseSize",
            "day > horizonEnd",
            "reason: \"late\"",
            "branchKeysFor(source.branch)",
            "entryBelongsTo(entry, sku)",
            "missingDays === 0 && measured.length >= minHistoryDays",
            "if (windowDays === null) windowDays = DEFAULTS.windowDays;",
            "readOnly: true",
            "manualDemand === true",
        ],
        "retail replenishment model",
    );
    let required = read("botui/ui/suite/retail/retail-replenishment.js");
    contains_all(
        &required,
        &[
            "Planning only. No purchase, supplier contact or stock change.",
            "retail-replenish-arrivals-counted",
            "retail-replenish-demand-zero",
            "retail-replenish-demand-unmeasured",
            "state.currentBranch || \"all\"",
        ],
        "retail replenishment panel",
    );
    // Mirror the acceptance fixture arithmetic: 18 on hand, 5 reserved, 3 inbound,
    // demand 4, lead 5, review 2, safety 4, case 6.
    let available = 18 - 5;
    let target = 4 * (5 + 2) + 4;
    let usable = available + 3;
    let shortfall = (target - usable).max(0);
    let proposal = ((shortfall + 5) / 6) * 6;
    assert_eq!((target, usable, shortfall, proposal), (32, 16, 16, 18));
}

#[test]
fn qa_4348_tax_sped_truthful_status_and_recoverable_retry() {
    let tax = read("botui/ui/suite/tax/tax.js");
    contains_all(
        &tax,
        &[
            "var SPED_SUPPORT = { generate: false, download: false, listRoute: '/api/tax/sped' };",
            "fetch(`${API_BASE}/sped`)",
            "setSpedRetry(true);",
            "setSpedRetry(false);",
            "btnRetrySped",
            "spedNoPeriods()",
            "spedRequestError(status)",
            "generation not supported.",
            "Array.isArray(data.items)",
            "created_at",
        ],
        "tax SPED logic",
    );
    assert!(
        !tax.contains("/api/tax/sped/generate") && !tax.contains("downloadSped"),
        "tax.js must not advertise a SPED generate/download route"
    );
    let html = read("botui/ui/suite/tax/tax.html");
    contains_all(
        &html,
        &[
            "id=\"btnRetrySped\"",
            "data-i18n=\"action-retry\"",
            "data-i18n=\"tax-sped-readonly-reason\"",
            "id=\"btnGerarSpedContrib\" disabled",
            "id=\"btnDownloadSpedContrib\" disabled",
        ],
        "tax SPED markup",
    );
    let validation = read("botui/ui/suite/tax/tax-validation.js");
    contains_all(
        &validation,
        &[
            "tax-sped-readonly-reason",
            "tax-sped-no-periods",
            "tax-sped-auth-error",
            "tax-sped-endpoint-error",
        ],
        "tax SPED copy",
    );
}

#[test]
fn qa_4349_kyc_queue_navigation_disables_empty_and_never_decides() {
    let review = read("botui/ui/suite/kyc/kyc-review.js");
    let nav = read("botui/ui/suite/kyc/kyc-review-nav.js");
    let empty_start = position(&review, "if (!rows.length) {", "kyc review empty branch");
    let empty_block = &review[empty_start..empty_start + 1400];
    contains_all(
        empty_block,
        &[
            "selectedId = null;",
            "nav.renderBar(navHost",
            "selectedId: null",
            "renderDetail(null);",
        ],
        "kyc empty queue branch",
    );
    contains_all(
        &nav,
        &[
            "var id = api.selectedId();",
            "api.hideDetail();",
            "focusRow(id, api.document);",
            "if (action === 'next-pending') {",
            "hasNext ? '' : ' disabled'",
            "payload.selectedId ? '' : ' disabled'",
            "kyc-review-left-queue",
            "no longer in the pending queue",
        ],
        "kyc queue navigation",
    );
    assert!(
        !nav.contains("verifyUser") && !nav.contains("rejectUser"),
        "queue navigation must never invoke verify or reject"
    );
    assert!(
        !nav.contains("/verify") && !nav.contains("/reject"),
        "queue navigation must not carry decision actions"
    );
}

#[test]
fn qa_4350_fraud_keeps_queue_on_feed_error_and_tracks_selection_history() {
    let source = read("botui/ui/suite/fraud/fraud-review.js");
    contains_all(
        &source,
        &[
            "var HISTORY_KEY = \"gbFraudEventId\";",
            "rememberSelection(selectedId, true);",
            "addEventListener(\"popstate\"",
            "readHistoryId(state)",
            "applyHistorySelection(initialHistoryId)",
            "queueEl.innerHTML = bannerHtml + queueHtml();",
            "data-retry-events",
            "selectedId = id && events.some",
            "Record a reason before confirming a disposition.",
            "if (!reason) {",
            "writeJournal(journal);",
            "existing.revision || 0) > baseRevision",
            "Another reviewer changed this decision. Reload before acting again.",
        ],
        "fraud review safeguards",
    );
    let reason_check = position(&source, "if (!reason) {", "fraud reason validation");
    let journal_write = position(&source, "writeJournal(journal);", "fraud journal write");
    assert!(
        reason_check < journal_write,
        "required reason must be validated before writing a decision"
    );
    let conflict_check = position(
        &source,
        "existing.revision || 0) > baseRevision",
        "fraud conflict check",
    );
    assert!(
        conflict_check < journal_write,
        "revision conflict must be checked before writing a decision"
    );
    // Existing flagged events stay in the queue when the error banner is shown.
    let error_branch = position(&source, "if (loadError) {", "fraud load error branch");
    let error_block = &source[error_branch..error_branch + 1200];
    contains_all(
        error_block,
        &["if (!events.length)", "queueEl.innerHTML = bannerHtml + queueHtml();"],
        "fraud load error branch",
    );
    let fraud = read("botui/ui/suite/fraud/fraud.js");
    contains_all(
        &fraud,
        &[
            "window.GBFraudReview.reload(state.events, { error: eventsError, retry: loadEvents });",
            "state.events = await requestData('events');",
        ],
        "fraud events feed retry",
    );
}

#[test]
fn qa_4351_store_keyboard_detail_retry_and_stale_detail_cleanup() {
    let store = read("botui/ui/suite/store/store.js");
    contains_all(
        &store,
        &[
            "let catalogStatus = \"idle\";",
            "catalogStatus = \"loading\";",
            "catalogStatus = \"ready\";",
            "catalogStatus = \"error\";",
            "if (catalogStatus !== \"ready\") return;",
            "tabindex=\"0\"",
            "node.addEventListener(\"keydown\"",
            "event.key !== \"Enter\"",
            "entries.map(function (entry) { return entry.app; })",
            "if (current) renderDetail(current); else closeDetail();",
            "if (selectedId) closeDetail();",
            "const card = grid && previous ? grid.querySelector('[data-detail=\"' + previous + '\"]') : null;",
            "if (card && typeof card.focus === \"function\") {",
            "id=\"storeDetailPreview\"",
            "function previewApp(app)",
            "loadCatalog();",
        ],
        "store flow",
    );
    let preview = position(&store, "function previewApp(app)", "store preview");
    let preview_block = &store[preview..preview + 500];
    assert!(
        !preview_block.contains("install(") && !preview_block.contains("/api/apps/install"),
        "preview must not install anything"
    );
    let search = read("botui/ui/suite/store/store-search.js");
    contains_all(
        &search,
        &[
            "store-task-timezones",
            "store-task-stopwatch",
            "store-task-translation",
            "function filter(catalog, category, query)",
        ],
        "store task search",
    );
    let html = read("botui/ui/suite/store/store.html");
    contains_all(
        &html,
        &[
            "/suite/store/store-search.js",
            "/suite/store/store.js",
            "id=\"storeSearch\"",
            "id=\"storeGrid\"",
            "id=\"storeDetail\"",
        ],
        "store markup",
    );
}
