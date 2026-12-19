use super::common::{check, contains, regex_match, root_file};

#[test]
fn issue_3474_campaigns_audience_guidance_and_chat() {
    let html = root_file("botui/ui/suite/campaigns/campaigns.html");
    let wizard = root_file("botui/ui/suite/campaigns/partials/wizard.html");
    let audience = root_file("botui/ui/suite/js/campaigns/08_audience.js");
    let actions = root_file("botui/ui/suite/js/campaigns/05_actions.js");
    let chat = root_file("botui/ui/suite/js/campaigns/09_chat.js");
    let css = root_file("botui/ui/suite/campaigns/campaigns-studio.css");
    let server = root_file("botserver/crates/botmarketing/src/campaign_audience.rs");

    check(
        wizard.contains(r#"data-i18n="campaign-wizard-audience""#)
            && wizard.contains(r#"data-i18n="dashboards-content""#)
            && wizard.contains(r#"data-i18n="campaign-wizard-review""#)
            && wizard.contains(r#"data-i18n="campaign-wizard-schedule""#),
        "the campaign workspace names Audience, Content, Review and Schedule",
    );
    check(
        wizard.contains(r#"class="wizard-steps""#) && wizard.contains(r#"data-step="5""#),
        "the workspace is an ordered five-step flow",
    );
    check(
        audience.contains("buildPanel:")
            && audience.contains(r#"wrapper.id = "campaign-audience""#),
        "the live audience panel mounts inside the campaign form",
    );
    check(
        audience.contains(r#"querySelector(".studio-editor-area")"#)
            && audience.contains("insertBefore(panel, editor)"),
        "audience sits beside the editable message",
    );
    check(
        css.contains("#campaign-form > .studio-editor-area { grid-column: 1; }")
            && css.contains("#campaign-form > .studio-preview-area { grid-column: 2; }"),
        "message and preview share the grid without nested decorative cards",
    );
    check(
        audience.contains(r#"sample.setAttribute("aria-label""#)
            && audience.contains("campaign-audience-sample"),
        "the recipient preview is labelled and listed",
    );
    check(
        audience.contains("matched_count") && audience.contains("suppressed_count"),
        "eligible and suppressed recipient counts are separate",
    );
    check(
        (audience.contains("previewList(id)")
            && audience.contains(r#"list.addEventListener("change""#))
            || audience.contains(r#"select.addEventListener("change""#),
        "changing the list recalculates eligibility",
    );
    check(
        audience.contains("requestId") && audience.contains("current !== self.requestId"),
        "a late audience response cannot overwrite the latest list",
    );

    check(
        server.contains("suppressed") && server.contains("excluded"),
        "the server audience evaluator reports suppressed recipients",
    );
    check(
        audience.contains(r#"problems.push(this.t("campaigns-validation-content""#),
        "missing content blocks scheduling",
    );
    check(
        audience.contains(r#"this.previewState === "denied""#)
            && audience.contains("campaigns-validation-denied"),
        "a denied audience preview blocks scheduling",
    );
    check(
        audience.contains(r#"this.previewState === "unavailable""#)
            && audience.contains("campaigns-validation-unavailable"),
        "an unavailable eligibility check blocks scheduling",
    );
    check(
        audience.contains("campaigns-validation-approval") && audience.contains("approvalStale"),
        "an outdated approval blocks scheduling",
    );
    check(
        audience.contains("markApprovalStale")
            && audience.contains("this.snapshot() !== this.approvalBase"),
        "the approval is marked stale when the revision changes",
    );
    check(
        audience.contains(r#"stale.setAttribute("role", "alert""#)
            && audience.contains("campaigns-approval-stale"),
        "the stale approval is announced inline",
    );
    check(
        audience.contains(r#"schedule.setAttribute("aria-invalid""#)
            && audience.contains("window.CampStudio.state.validation = result"),
        "the blocked state is published for the publish flow",
    );

    check(
        !regex_match(r"(^|[^.\w$])alert\s*\(", &html),
        "campaigns.html has no bare alert()",
    );
    check(
        !regex_match(r"(^|[^.\w$])confirm\s*\(", &html),
        "campaigns.html has no bare confirm()",
    );
    check(
        actions.contains("GBModal.confirm"),
        "confirmations use the suite dialog",
    );
    check(
        actions.contains("Inline guidance replaces blocking browser alerts"),
        "the workspace documents inline guidance",
    );
    check(
        actions.contains(r#"say(campaignsT("campaigns-live-ack-required""#)
            || actions.contains("campaigns-live-ack-required"),
        "test and live delivery are explicitly separated",
    );
    check(
        actions.contains("campaigns-publish-failed") && actions.contains("status.textContent"),
        "a failed publish is explained in place",
    );
    check(
        html.contains(r#"id="studio-publish-dialog""#)
            && html.contains(r#"id="studio-publish-live-ack""#),
        "live delivery needs an explicit acknowledgement",
    );
    check(
        html.contains("The campaign editor preview is the only test surface")
            && html.contains("This is a live delivery, not a test send"),
        "the preview is named as the test surface and live delivery is separate",
    );

    check(
        html.contains("/suite/js/entity-chat.js") && html.contains("/suite/css/entity-chat.css"),
        "Campaigns uses the shared Assistant panel style",
    );
    check(
        chat.contains("window.GBEntityChat.attach"),
        "the handoff mounts through GBEntityChat",
    );
    check(
        chat.contains("campaign.name")
            && chat.contains("campaign.status")
            && chat.contains("campaign.approval"),
        "the context carries the revision and status",
    );
    check(
        chat.contains("preview.matched_count") && chat.contains("preview.suppressed_count"),
        "the context carries aggregate audience counts",
    );
    check(
        !regex_match(r"\.email\b|recipient\.email|items\s*\[|first_matches", &chat),
        "recipient addresses never enter the Chat context",
    );
    check(
        !regex_match(r"sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(|fetch\s*\(", &chat),
        "the handoff never sends or posts anything",
    );
    check(
        chat.contains("Explain exclusions and suggest a clearer subject"),
        "the requested prompt is offered",
    );
    check(
        chat.contains(r#"question: this.t("campaigns-chat-question""#),
        "the question stays editable in the shared panel",
    );
    check(
        chat.contains("self.update()") && chat.contains("audience-changed"),
        "a new audience revision refreshes the context without sending",
    );
    check(
        chat.contains("Save the campaign once so Chat receives a revision reference"),
        "an unsaved campaign is explained instead of inventing a reference",
    );

    check(
        css.contains("studio-audience button:focus-visible"),
        "audience commands keep a visible focus ring",
    );
    check(
        css.contains("#3474 — no drag-only controls"),
        "no drag-only control is required",
    );
    check(
        regex_match(r"@media \(max-width:", &css),
        "the campaign workspace has narrow-window rules",
    );
    check(
        regex_match(r#"type="button""#, &html) && regex_match(r"onclick=", &html),
        "campaign commands are explicit buttons",
    );

    contains(
        &wizard,
        "wizard-steps",
        "the wizard markup keeps its ordered steps",
    );
}
