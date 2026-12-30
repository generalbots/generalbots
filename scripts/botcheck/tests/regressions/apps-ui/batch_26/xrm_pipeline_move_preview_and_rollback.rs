use super::common::{check, regex_match, root_file, suite_file};

#[test]
fn issue_3473_xrm_pipeline_move_preview_and_rollback() {
    let panel = suite_file("xrm/xrm-pipeline-move-panel.js");
    let board = suite_file("xrm/xrm-pipeline-move.js");
    let css = suite_file("xrm/xrm-pipeline-partials/03_stage_move.css");
    let preview = root_file("botserver/crates/botxrm/src/handlers/stage_preview.rs");
    let deals = root_file("botserver/crates/botxrm/src/handlers/deals.rs");
    let relationships = suite_file("xrm/xrm-relationships.js");
    let board_refresh = suite_file("xrm/xrm-pipeline.js");

    check(
        regex_match(r"xrm-stage-panel-preview", &panel)
            && regex_match(r"weighted_delta", &panel)
            && regex_match(r"xrm-stage-delta", &panel),
        "the side panel renders the weighted forecast delta",
    );
    check(
        regex_match(r"probability_before.*probability_after", &panel)
            || regex_match(r"probability_before. → .*probability_after", &panel),
        "the stage probability change is visible",
    );
    check(
        regex_match(r"required_fields", &panel)
            && regex_match(r"missing_fields", &panel)
            && regex_match(r"Required fields", &panel),
        "required and missing fields are listed",
    );
    check(
        regex_match(r"data\.account", &panel) && regex_match(r"xrm-stage-context-row", &panel),
        "the originating account stays visible",
    );
    check(
        regex_match(r"expected_close", &panel) && regex_match(r"can_move", &panel),
        "expected close and move eligibility are shown before confirming",
    );
    check(
        regex_match(r"xrm-move-same-stage", &panel),
        "same-stage is not offered as a move",
    );
    check(
        regex_match(r"data-gb-send-email", &panel),
        "Email is offered from an eligible contact",
    );

    check(
        preview.contains("weighted_delta: weights.after - weights.before"),
        "the server computes the same weighted delta",
    );
    check(
        regex_match(r"can_move: !same_stage && missing_fields\.is_empty\(\)", &preview),
        "the server refuses the same missing fields",
    );
    check(
        preview.contains("catalog.target_for(&to_stage, pipeline_id)?")
            && preview.contains("required_fields: self.required_fields_for(stage, pipeline_id)")
            && preview.contains("let required_fields = target.required_fields;"),
        "preview reads required fields from the shared source",
    );
    check(
        deals.contains("catalog.target_for(&stage, pipeline_id)?")
            && deals.contains("let required = target.required_fields;"),
        "the write path uses the same required-field source",
    );
    check(
        regex_match(r"StatusCode::UNPROCESSABLE_ENTITY", &deals)
            && regex_match(r"missing required fields for stage", &deals),
        "the server rejects a move that lacks required fields",
    );
    check(
        preview.contains("probability: self.probability_for(stage, pipeline_id)")
            && preview.contains("let probability_after = target.probability;")
            && deals.contains("let probability = target.probability;"),
        "probability is resolved once from the same pipeline",
    );

    check(
        regex_match(r"targetCards\.appendChild\(card\)", &panel)
            && regex_match(r"X\.updateCount\(sourceColumn, -1\)", &panel),
        "the card and counts move before the response",
    );
    check(
        regex_match(r"sourceCards\.insertBefore\(card, nextSibling\)", &panel)
            && regex_match(r"X\.updateCount\(sourceColumn, 1\)", &panel),
        "a rejection puts the card back at its original sibling slot and count",
    );
    check(
        regex_match(r"X\.selectCard\(card\)", &panel)
            && regex_match(r"data-deal-stage', fromStage", &panel),
        "the original stage and selection are restored",
    );
    check(
        regex_match(r"if \(!response\.ok\) throw new Error", &panel),
        "a non-2xx never shows a successful move",
    );
    check(
        regex_match(
            r"document\.body\.dispatchEvent\(new CustomEvent\('xrm:stage-changed'\)\)",
            &panel,
        ),
        "one event refreshes the board after success",
    );
    check(
        regex_match(r"addEventListener\('xrm:stage-changed'", &board_refresh),
        "the board listens for that single refresh event",
    );

    check(
        board.contains("Dropping opens the preview; the move only happens on confirm"),
        "drag opens the same reviewed preview, never a bare move",
    );
    check(
        regex_match(r"openForCard\(card, stage\)", &board),
        "the preview opens for the dragged card and stage",
    );
    check(
        regex_match(r"event\.altKey && \(key === 'ArrowLeft'", &board),
        "keyboard can reach the next/previous stage",
    );
    check(
        regex_match(r"key === 'm' \|\| key === 'M'", &board),
        "a Move to stage keyboard equivalent exists",
    );
    check(
        regex_match(r"selectCard", &board) && regex_match(r"aria-current", &board),
        "selection is visible and accessible",
    );
    check(
        regex_match(r"max-width: 767px", &css) && regex_match(r"max-width: 420px", &css),
        "the board and panel adapt to 390px",
    );
    check(
        regex_match(r"prefers-reduced-motion", &css),
        "motion respects the user preference",
    );

    check(
        relationships.contains("${Object.entries(portfolios()).map")
            && relationships.contains(r#"aria-pressed="${key === category}""#),
        "portfolio tabs are separate views over the category metadata",
    );
    check(
        relationships.contains(r#"investor_fund: label("funds""#)
            && relationships.contains(r#"partner: label("partners""#)
            && relationships.contains(r#"customer: label("customers""#),
        "investor, partner and customer views are named explicitly",
    );
    check(
        relationships.contains(r#"/api/xrm/" + path"#)
            && relationships.contains("X-Total-Count"),
        "one record query (paged) backs the views, so accounts are not duplicated client-side",
    );

    check(
        panel.contains("Summarize recent activity and suggest the next follow-up")
            && regex_match(r"recheck: function", &panel),
        "Chat offers the reviewed summary and rechecks access",
    );
}
