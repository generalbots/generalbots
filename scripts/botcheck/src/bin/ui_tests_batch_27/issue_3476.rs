//! Port of `botui/ui/suite/tests/issue_3476_offline.js` (#3476).

#[cfg(test)]
mod tests {
    use crate::batch::read_repo;
    use regex::Regex;

    #[test]
    fn approvals_offline_contract() {
        let html = read_repo("botui/ui/suite/approvals/approvals.html");
        let render = read_repo("botui/ui/suite/approvals/modules/03_render.js");
        let events = read_repo("botui/ui/suite/approvals/modules/04_events.js");
        let revision = read_repo("botui/ui/suite/approvals/modules/05_revision.js");
        let review = read_repo("botui/ui/suite/approvals/modules/07_review.js");
        let chat = read_repo("botui/ui/suite/approvals/modules/06_chat.js");
        let state = read_repo("botui/ui/suite/approvals/modules/01_state.js");
        let route = read_repo("botui/ui/suite/approvals/modules/08_route.js");

        /* Queue by due date, revision and active step in one view */
        assert!(
            render.contains("function dueBucket(record)")
                && render.contains("var DUE_ORDER = [\"overdue\", \"today\", \"week\", \"later\", \"none\"]"),
            "the queue groups by overdue/today/week/later/no-date"
        );
        assert!(
            render.contains("records.slice().sort") && render.contains("dueBucket(a)"),
            "records sort by the due bucket before the date"
        );
        assert!(
            render.contains("function activeStep") || render.contains("current_step"),
            "the active reviewer step is rendered beside the request"
        );
        assert!(
            html.contains("id=\"apprDetail\"") && html.contains("id=\"apprRoute\""),
            "revision preview and the approval route share one view"
        );
        assert!(
            revision.contains("function seenKey")
                && revision.contains("boundCall")
                && revision.contains("liveCall")
                && revision.contains("sha256"),
            "the document snapshot is compared with the routed revision"
        );
        assert!(
            revision.contains("approvals-revision-diff")
                && revision.contains("Changes since your last comparison"),
            "changes since the last review are highlighted"
        );
        assert!(
            revision.contains("approvals-revision-fetched") && revision.contains("state.fetchedAt"),
            "the comparison timestamp is shown"
        );

        /* Change in another session: block stale approval, offer comparison */
        assert!(
            revision.contains("blocked: function ()")
                && revision.contains("state.available && state.stale"),
            "the revision module exposes a stale/blocked state"
        );
        assert!(
            revision.contains("approvals-revision-blocked")
                && Regex::new("Approve, request changes and sign stay blocked")
                    .expect("valid regex")
                    .is_match(&revision),
            "a changed document blocks approval until a fresh comparison"
        );
        assert!(
            revision.contains("approvals-revision-refresh")
                && revision.contains("Refresh comparison"),
            "a fresh comparison is offered"
        );
        assert!(
            render.contains("var stale = Boolean(A.revision && A.revision.blocked && A.revision.blocked())"),
            "the action renderer reads the stale state"
        );
        assert!(
            render.contains("staleBlock(\"approve\")") && render.contains("staleBlock(\"sign\")"),
            "approve and sign are disabled while the revision is stale"
        );

        /* Distinct decisions with impact previews */
        assert!(
            render.contains("data-action=\"approve\"")
                && render.contains("data-action=\"changes\"")
                && render.contains("data-action=\"reject\""),
            "Approve, Request changes and Reject are distinct actions"
        );
        assert!(
            html.contains("id=\"apprDelegateForm\"") && html.contains("id=\"apprDelegateTo\""),
            "Delegate has its own form and target"
        );
        assert!(
            render.contains("approvals-impact")
                && Regex::new("Approve advances the route; Request changes returns it to the owner; Delegate reassigns")
                    .expect("valid regex")
                    .is_match(&state),
            "each decision states its impact before it is used"
        );
        assert!(
            state.contains("\"approvals-impact\""),
            "the impact text is localized"
        );

        /* Comments survive failures; one timeline event per decision */
        assert!(
            events.contains("A denied or failed decision must not erase what the reviewer typed")
                && events.contains("fields = { apprActor: draft.actor, apprReason: draft.reason"),
            "a denied or failed decision restores the typed reason and comment"
        );
        assert!(
            events.contains("Your note is preserved")
                && events.contains("Review the current revision"),
            "a stale decision keeps the note and asks for a fresh review"
        );
        assert!(
            render.contains("var seenDecisions = {}")
                && render.contains("if (seenDecisions[key]) return false"),
            "a re-read timeline cannot duplicate a confirmed decision"
        );
        assert!(
            render.contains("One timeline entry per confirmed decision"),
            "the single-entry rule is documented at the renderer"
        );
        assert!(
            review.contains("state.dirty = typed !== savedText")
                && review.contains("Another reviewer acted. Your note is preserved"),
            "the private note is saved before a decision and preserved on conflict"
        );

        /* Contextual Chat: request + revision, authority stays in the app */
        assert!(
            html.contains("/suite/js/entity-chat.js")
                && html.contains("/suite/css/entity-chat.css"),
            "Approvals uses the shared Assistant panel style"
        );
        assert!(
            chat.contains("controller = window.GBEntityChat.attach"),
            "the handoff mounts through GBEntityChat"
        );
        assert!(
            !chat.contains("approval_id")
                && chat.contains("record.id")
                && chat.contains("record.version_hash"),
            "the context carries the request and its revision"
        );
        assert!(
            chat.contains("Summarize changes and outstanding conditions."),
            "the requested question is offered"
        );
        assert!(
            chat.contains("Authority to sign or decide stays in the app")
                || state.contains("Authority to sign or decide stays in the app"),
            "deciding authority stays outside Chat"
        );
        assert!(
            chat.contains("record.id !== lastId") && chat.contains("next.question ="),
            "editing the question survives a refresh of the same case"
        );
        assert!(
            chat.contains("recheck") && chat.contains("getApproval"),
            "access is rechecked before resolving"
        );
        assert!(
            !Regex::new("sendMessage\\s*\\(|\\.send\\s*\\(|requestSubmit\\s*\\(|fetch\\s*\\(\\s*[\"']/api/approvals/[^\"']*/decide")
                .expect("valid regex")
                .is_match(&chat),
            "the handoff never decides or sends"
        );
        assert!(
            chat.contains("controller.update")
                && !Regex::new("postMessage").expect("valid regex").is_match(&chat),
            "the context is handed over in memory"
        );

        /* Assistant style, keyboard, focus and inline guidance */
        assert!(
            html.contains("modules/08_route.js") && route.contains("aria-keyshortcuts"),
            "decision shortcuts are declared"
        );
        assert!(
            route.contains("restoreFocus"),
            "focus is restored after a decision render"
        );
        let combined = format!("{html}{render}{events}{revision}{review}");
        assert!(
            !Regex::new("(^|[^.\\w$])alert\\s*\\(")
                .expect("valid regex")
                .is_match(&combined),
            "no blocking browser alert is used"
        );
        assert!(
            html.contains("@media")
                || Regex::new("@media")
                    .expect("valid regex")
                    .is_match(&read_repo("botui/ui/suite/approvals/approvals.css")),
            "the queue and preview have narrow-window rules"
        );
    }
}
