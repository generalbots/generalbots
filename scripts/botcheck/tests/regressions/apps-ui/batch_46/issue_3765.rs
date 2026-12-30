use super::support::OrAssert;
use super::issue_3765_model::{Call, MailSearch, CURSOR};
use super::support::{query_of, require_match, require_text, suite};

const SOURCE: &str = "mail/modules/04_search_accounts.js";
const FILTER_NAMES: &[&str] = &[
    "q",
    "from",
    "folder",
    "account",
    "unread_only",
    "has_attachment",
    "date_from",
    "limit",
];

fn assert_same_continuation(first: &Call, second: &Call) {
    let a = query_of(&first.url);
    let b = query_of(&second.url);
    assert_eq!(
        b.get("cursor").map(String::as_str),
        Some(CURSOR),
        "retry reuses failed cursor: {}",
        second.url
    );
    for name in FILTER_NAMES {
        assert_eq!(
            a.get(*name),
            b.get(*name),
            "retry keeps the {name} filter: {}",
            second.url
        );
    }
}

#[test]
fn source_keeps_rows_footer_and_retry_contract() {
    let source = suite(SOURCE);
    for event_name in [
        "htmx:beforeSwap",
        "htmx:afterRequest",
        "htmx:responseError",
        "htmx:sendError",
        "htmx:timeout",
        "htmx:sendAbort",
    ] {
        require_text(&source, event_name, "continuation event listener");
    }
    require_text(&source, "function loadMoreSearch(cursor, sentinel)", "load more implementation");
    require_text(&source, "function setContinuationState(footer, mode)", "footer state renderer");
    require_text(&source, "status.setAttribute(\"role\", \"status\");", "inline status role");
    require_text(&source, "status.setAttribute(\"aria-live\", \"polite\");", "polite live status");
    require_text(&source, "footer.setAttribute(\"aria-busy\", loading ? \"true\" : \"false\");", "footer busy toggle");
    require_text(&source, "button.disabled = loading;", "control disabled in flight");
    require_text(&source, "status.className = \"search-more-status mail-status is-error\";", "error styling");
    require_text(&source, "\"There was an error. Please try again later.\"", "inline error copy");
    require_text(&source, "if (loading) {", "loading branch");
    require_text(&source, "button.textContent = mailT(\"action-retry\", \"Retry\");", "retry label");
    require_text(&source, "function finishContinuation(record, failed)", "settlement helper");
    require_text(&source, "if (!failed) {", "success branch");
    require_match(
        &source,
        r"removeContinuationFooter\(record\);[\s\S]*?return;[\s\S]*?if \(!isCurrentSearch\(record\.key\)\) return;",
        "failed continuation only paints when current",
    );
    require_text(&source, "if (detail.isError || detail.shouldSwap === false) return;", "beforeSwap respects error detail");
    require_text(&source, "finishContinuation(record, true);", "network error fails continuation");
    require_text(&source, "headers[\"X-GB-Mail-More\"] = String(record.id);", "continuation request token");
    require_text(&source, "request = htmx.ajax(\"GET\", \"/api/ui/email/search-all?\" + params.toString(), {", "continuation request path");
    require_text(&source, "params.set(\"cursor\", record.cursor);", "cursor reused");
    require_match(
        &source,
        r"if \(mailSearchContinuation && !mailSearchContinuation\.settled\) \{[\s\S]*?if \(mailSearchContinuation\.cursor === cursor && mailSearchContinuation\.key === key\) return false;",
        "duplicate in-flight continuation rejected",
    );
    require_text(&source, "function cancelContinuation()", "new search cancels old continuation");
    require_text(&source, "loadMore: loadMoreSearch,", "loadMore exported");
}

#[test]
fn failure_503_keeps_50_rows_and_exposes_retry_with_same_cursor() {
    let mut ui = MailSearch::boot();
    let rows_before = ui.count_items();
    assert_eq!(rows_before, 50, "page 1 has 50 rows");
    assert!(ui.load_more(CURSOR), "continuation starts");
    assert_eq!(ui.calls.len(), 1, "one continuation request sent");
    assert!(ui.footer(0).button_disabled, "control disabled in flight");
    assert!(ui.footer(0).attached, "footer stays while in flight");

    ui.emit_failure(0, "htmx:afterRequest");
    assert_eq!(ui.count_items(), rows_before, "failed page did not remove loaded rows");
    assert!(ui.footer(0).attached, "failed page did not detach footer");
    assert_eq!(ui.count_items(), 50, "list not replaced by error");
    assert_eq!(ui.footer(0).button_cursor, CURSOR, "retry keeps same cursor");
    assert!(!ui.footer(0).button_disabled, "retry is usable again");
    assert_eq!(ui.footer(0).button_text, "Retry", "control says Retry");
    let status = ui.status_of(0).or_assert("inline status present");
    assert_eq!(status.role, "status", "inline status announced politely");
    assert_eq!(status.aria_live, "polite", "inline status live region");
    assert!(status.class_name.contains("is-error"), "status marked error");
    assert!(!status.text.is_empty(), "inline error has copy");
    assert_eq!(ui.footer(0).aria_busy, "false", "footer no longer busy");
}

#[test]
fn retry_reuses_cursor_and_filters_then_appends_final_five_rows_once() {
    let mut ui = MailSearch::boot();
    assert!(ui.load_more(CURSOR));
    ui.emit_failure(0, "htmx:afterRequest");
    let failed_call = ui.calls[0].clone();
    assert!(ui.status_of(0).is_some(), "failure state visible before retry");

    assert!(ui.load_more(CURSOR), "Retry starts continuation");
    assert_eq!(ui.calls.len(), 2, "Retry sends exactly one more request");
    assert_same_continuation(&failed_call, &ui.calls[1]);
    assert!(
        !ui.status_of(0).or_assert("status").class_name.contains("is-error"),
        "retry clears error styling"
    );
    assert!(ui.footer(0).button_disabled, "retry control disabled in flight");

    assert!(!ui.load_more(CURSOR), "rapid repeat clicks issue at most one request");
    assert_eq!(ui.calls.len(), 2, "repeat click added no request");

    ui.add_five_rows_and_next_footer();
    ui.succeed_call(1);
    assert_eq!(ui.count_items(), 55, "final five rows appended exactly once");
    assert!(!ui.footer(0).attached, "old footer removed only after page swaps");
    assert!(ui.footer(1).attached, "server next footer kept");
    assert_eq!(ui.calls.len(), 2, "success does not replay same cursor");
}

#[test]
fn network_send_error_keeps_rows_and_retry_affordance() {
    let mut ui = MailSearch::boot();
    assert!(ui.load_more(CURSOR));
    ui.emit_failure(0, "htmx:sendError");
    assert_eq!(ui.count_items(), 50, "network rejection keeps loaded rows");
    assert!(ui.footer(0).attached, "network rejection keeps footer");
    assert_eq!(ui.footer(0).button_text, "Retry", "network rejection leaves Retry");
    assert_eq!(ui.footer(0).button_cursor, CURSOR, "Retry still carries cursor");
    assert!(
        !ui.status_of(0).or_assert("status").text.is_empty(),
        "network rejection shows inline copy"
    );
}

#[test]
fn late_failure_from_old_search_never_paints_into_new_results() {
    let mut ui = MailSearch::boot();
    assert!(ui.load_more(CURSOR));
    ui.search("refund");
    ui.clear_results();
    ui.emit_failure(0, "htmx:afterRequest");
    assert_eq!(ui.count_items(), 0, "stale failure leaves new list empty");
    assert!(ui.results_footers.is_empty(), "stale failure adds no status/footer");
    assert_eq!(ui.calls.len(), 2, "new search was still requested");
    let query = query_of(&ui.calls[1].url);
    assert_eq!(
        query.get("q").map(String::as_str),
        Some("refund"),
        "new query is current request"
    );
}
