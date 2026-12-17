use super::common::*;
use super::tickets_pane_model::*;
use serde_json::json;

const PANE: &str = "botui/ui/suite/tickets/tickets-pane.js";

#[test]
fn issue_3515_pane_exports_and_mount() {
    let pane = read(PANE);
    check(
        pane.contains("function mount()") && pane.contains("window.GBTicketsPane = {"),
        "the pane module exported its API",
    );
    for entry in [
        "mount: mount",
        "commentRequest: commentRequest",
        "statusFromUrl: statusFromUrl",
        "refreshCase: refreshCase",
        "submitComment: submitComment",
    ] {
        check(
            pane.contains(entry),
            "the pane module exported its API",
        );
    }
    check(
        pane.contains(r#"document.addEventListener("submit", onSubmitCapture, true)"#)
            && pane.contains(r#"document.body.addEventListener("htmx:afterRequest", onAfterRequest)"#),
        "mount registers the capture submit and afterRequest listeners",
    );
}

#[test]
fn issue_3515_internal_note_request_is_json_with_boolean_flag() {
    let pane = read(PANE);
    check(
        pane.contains("function commentRequest(ticketId, content, internal, author)")
            && pane.contains(r#"url: "/api/tickets/" + ticketId + "/comments""#)
            && pane.contains(r#"method: "POST""#)
            && pane.contains(r#"credentials: "same-origin""#)
            && pane.contains(r#""Content-Type": "application/json""#)
            && pane.contains(r#""Accept": "application/json""#)
            && pane.contains("body: JSON.stringify({")
            && pane.contains("content: content,")
            && pane.contains("is_internal: internal === true,")
            && pane.contains(r#"author_name: author || "User""#),
        "internal note request is JSON with a boolean is_internal",
    );

    let request = model_comment_request(
        "t-1",
        "  Investigating the timeout.  ",
        true,
        Some("agent@example.com"),
    );
    check(
        request.url == "/api/tickets/t-1/comments",
        "internal note request is JSON with a boolean is_internal",
    );
    check(
        request.method == "POST",
        "internal note request is JSON with a boolean is_internal",
    );
    check(
        request.credentials == "same-origin",
        "internal note request is JSON with a boolean is_internal",
    );
    check(
        request.content_type == "application/json",
        "internal note request is JSON with a boolean is_internal",
    );
    check(
        request.body["is_internal"].is_boolean(),
        "is_internal must not be a string",
    );
    check(
        request.body
            == json!({
                "content": "  Investigating the timeout.  ",
                "is_internal": true,
                "author_name": "agent@example.com",
            }),
        "internal note request is JSON with a boolean is_internal",
    );
}

#[test]
fn issue_3515_reply_sends_false_and_default_author() {
    let pane = read(PANE);
    check(
        pane.contains("is_internal: internal === true,")
            && pane.contains(r#"author_name: author || "User""#),
        "a reply sends is_internal:false",
    );
    let request = model_comment_request("t-1", "On it", false, None);
    check(
        request.body["is_internal"] == json!(false),
        "a reply sends is_internal:false",
    );
    check(
        request.body["author_name"] == json!("User"),
        "a reply sends is_internal:false",
    );
}

#[test]
fn issue_3515_status_urls_are_recognised() {
    let pane = read(PANE);
    check(
        pane.contains(
            r#"var match = /^\/api\/tickets\/([^/?#]+)\/(resolve|close|reopen)$/.exec(String(url || ""));"#,
        ),
        "status URLs from the pane and the cards are recognised",
    );
    check(
        model_status_from_url("/api/tickets/abc/resolve")
            == Some(("abc".to_string(), "resolve".to_string())),
        "status URLs from the pane and the cards are recognised",
    );
    check(
        model_status_from_url("/api/tickets/abc/close")
            == Some(("abc".to_string(), "close".to_string())),
        "status URLs from the pane and the cards are recognised",
    );
    check(
        model_status_from_url("/api/tickets/abc/reopen")
            == Some(("abc".to_string(), "reopen".to_string())),
        "status URLs from the pane and the cards are recognised",
    );
    check(
        model_status_from_url("/api/tickets/abc/status").is_none(),
        "status URLs from the pane and the cards are recognised",
    );
    check(
        model_status_from_url("/api/ui/tickets/abc").is_none(),
        "status URLs from the pane and the cards are recognised",
    );
}

#[test]
fn issue_3515_submitting_note_posts_json_and_refreshes_pane_and_list() {
    let pane = read(PANE);
    check(
        pane.contains("function submitComment(form)")
            && pane.contains("return fetch(request.url, request.options).then(function (response) {")
            && pane.contains(r#"if (!response.ok) throw new Error("HTTP " + response.status);"#)
            && pane.contains(r#"textarea.value = "";"#)
            && pane.contains(r##"pendingFocus = "#ticket-detail .comment-form textarea";"##)
            && pane.contains("refreshCase(ticketId);")
            && pane.contains(r##"window.htmx.ajax("GET", "/api/ui/tickets/" + ticketId, "#ticket-detail");"##)
            && pane.contains("window.refreshTicketsList();")
            && pane.contains(r#"function refreshCase(ticketId) {"#)
            && pane.contains(r#"function refreshList() {"#),
        "submitting a note posts JSON and refreshes the pane + list",
    );

    let sent = model_comment_request("abc", "Internal note body", true, Some("agent@example.com"));
    check(
        sent.url == "/api/tickets/abc/comments",
        "internal note request is JSON with a boolean is_internal",
    );
    check(
        sent.content_type == "application/json",
        "submitting a note posts JSON and refreshes the pane + list",
    );
    check(
        sent.body
            == json!({
                "content": "Internal note body",
                "is_internal": true,
                "author_name": "agent@example.com",
            }),
        "submitting a note posts JSON and refreshes the pane + list",
    );
}

#[test]
fn issue_3515_failed_note_keeps_draft_and_does_not_refresh() {
    let pane = read(PANE);
    let reject_block = between(
        &pane,
        "function reportRejected(fetchError) {",
        "return fetch(request.url, request.options)",
    );
    let finally_block = between(
        &pane,
        "}, reportRejected).finally(function () {",
        "// Capture phase on document",
    );
    check(
        finally_block.contains("if (submit) submit.disabled = false;")
            && finally_block.contains("textarea.readOnly = false;")
            && finally_block.contains("checkbox.disabled = false;"),
        "the editor is usable again",
    );
    check(
        reject_block.contains(r#"if (banner && banner.dataset) banner.dataset.mode = internal ? "internal" : "reply";"#),
        "a failed note keeps the draft and does not refresh",
    );
    check(
        reject_block.contains("t(\"tickets-reply-failed\", \"Could not save the reply\")"),
        "Could not save the reply",
    );
    check(
        reject_block.contains("window.gbLogError(fetchError, \"submitTicketReply\");"),
        "logs a failed save",
    );
    check(
        !reject_block.contains("refreshCase(")
            && !reject_block.contains("refreshList(")
            && !reject_block.contains("refreshTicketsList(")
            && !reject_block.contains("refreshSlaQueue(")
            && !finally_block.contains("refreshCase(")
            && !finally_block.contains("refreshList(")
            && !finally_block.contains("refreshTicketsList(")
            && !finally_block.contains("refreshSlaQueue("),
        "a failure refreshes nothing",
    );
}

#[test]
fn issue_3515_successful_status_refreshes_and_restores_focus() {
    let pane = read(PANE);
    check(
        pane.contains("function statusRequestSucceeded(detail)")
            && pane.contains("if (detail.successful === true) return true;")
            && pane.contains("if (detail.successful === false || detail.failed === true) return false;")
            && pane.contains("return !!(xhr && xhr.status >= 200 && xhr.status < 400);")
            && pane.contains("function onAfterRequest(event)")
            && pane.contains("pendingFocus = statusFocusSelector(status, inPane);")
            && pane.contains("refreshCase(status.id);"),
        "a successful status request refreshes pane and list, then focuses the button",
    );
    check(
        pane.contains("function statusFocusSelector(status, inPane)")
            && pane.contains(r#"var button = '#ticket-detail [hx-put="/api/tickets/' + status.id + '/' + status.action + '"]';"#)
            && pane.contains(".ticket-card[data-id=\"' + status.id + '\"] [hx-put=\"/api/tickets/'"),
        "the pane selector restores focus to Resolve",
    );
    check(
        pane.contains(r#"if (target.id === "ticket-detail") {"#)
            && pane.contains("if (swapOwnsFocus(target.id)) {")
            && pane.contains("safely(\"restoreTicketFocus\", restoreFocus);")
            && pane.contains("target.focus();"),
        "focus returns to Resolve",
    );

    check(
        model_status_request_succeeded(Some(true), false, Some(200)),
        "a successful status request refreshes pane and list, then focuses the button",
    );
    check(
        model_swap_owns_focus(Some("#ticket-detail [hx-put=\"/api/tickets/abc/resolve\"]"), "ticket-detail"),
        "focus returns to Resolve",
    );
    check(
        model_status_focus_selector("abc", "resolve", true)
            == "#ticket-detail [hx-put=\"/api/tickets/abc/resolve\"]",
        "focus returns to Resolve",
    );
}

#[test]
fn issue_3515_card_status_action_refreshes_list_and_keeps_card_focus() {
    let pane = read(PANE);
    check(
        pane.contains("if (window.htmx && ticketId && currentTicketId() === ticketId) {"),
        "a card action must not hijack the open pane",
    );
    check(
        pane.contains(r#"button = '.ticket-card[data-id="' + status.id + '"] [hx-put="/api/tickets/' +"#)
            && pane.contains(r#"if (targetId === "tickets-list-body") return pendingFocus.indexOf(".ticket-card") === 0;"#),
        "focus stays on the card action",
    );
    check(
        model_status_focus_selector("xyz", "reopen", false)
            == ".ticket-card[data-id=\"xyz\"] [hx-put=\"/api/tickets/xyz/reopen\"]",
        "focus stays on the card action",
    );
    check(
        model_swap_owns_focus(
            Some(".ticket-card[data-id=\"xyz\"] [hx-put=\"/api/tickets/xyz/reopen\"]"),
            "tickets-list-body",
        ),
        "focus stays on the card action",
    );
    check(
        !model_swap_owns_focus(
            Some(".ticket-card[data-id=\"xyz\"] [hx-put=\"/api/tickets/xyz/reopen\"]"),
            "ticket-detail",
        ),
        "a card action must not hijack the open pane",
    );
}

#[test]
fn issue_3515_unsuccessful_status_request_refreshes_nothing() {
    let pane = read(PANE);
    check(
        pane.contains("if (detail.successful === true) return true;")
            && pane.contains("if (detail.successful === false || detail.failed === true) return false;")
            && pane.contains("return !!(xhr && xhr.status >= 200 && xhr.status < 400);"),
        "an unsuccessful status request refreshes nothing",
    );
    check(
        !model_status_request_succeeded(Some(false), false, Some(200)),
        "an unsuccessful status request refreshes nothing",
    );
    check(
        !model_status_request_succeeded(None, true, Some(200)),
        "an unsuccessful status request refreshes nothing",
    );
    check(
        !model_status_request_succeeded(None, false, Some(500)),
        "an unsuccessful status request refreshes nothing",
    );
}

#[test]
fn issue_3515_status_without_successful_flag_refreshes_on_2xx() {
    let pane = read(PANE);
    check(
        pane.contains("return !!(xhr && xhr.status >= 200 && xhr.status < 400);"),
        "a status response without the successful flag still refreshes on 2xx",
    );
    check(
        model_status_request_succeeded(None, false, Some(200)),
        "a status response without the successful flag still refreshes on 2xx",
    );
    check(
        model_status_request_succeeded(None, false, Some(204)),
        "a status response without the successful flag still refreshes on 2xx",
    );
}

#[test]
fn issue_3515_note_submit_is_claimed_in_capture_phase() {
    let pane = read(PANE);
    check(
        pane.contains(r#"document.addEventListener("submit", onSubmitCapture, true)"#),
        "capture listener registered",
    );
    check(
        pane.contains("event.preventDefault()"),
        "native submit cancelled",
    );
    check(
        pane.contains("event.stopPropagation()"),
        "htmx never sees the event",
    );
    check(
        !pane.contains("URLSearchParams"),
        "no form-encoded body",
    );
    check(
        !pane.contains("FormData"),
        "no multipart body",
    );
}

#[test]
fn issue_3515_rendered_pane_opts_into_json_enc_fallback() {
    let page = read("botui/ui/suite/tickets/tickets.html");
    check(
        page.contains(r#"id="ticket-detail" hx-ext="json-enc""#),
        "#ticket-detail carries hx-ext=json-enc",
    );
    check(
        page.contains("tickets-pane.js?v=3"),
        "the fixed pane is served",
    );
}
