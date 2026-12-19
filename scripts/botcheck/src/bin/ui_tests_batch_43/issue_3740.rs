use super::support::{css_block, matches, require_match, require_text, suite};

fn css_and_source() -> (String, String, String) {
    (
        suite("xrm/xrm-pipeline-partials/03_stage_move.css"),
        suite("xrm/xrm-pipeline-move-panel.js"),
        suite("xrm/xrm.html"),
    )
}

#[test]
fn mobile_sheet_layout_uses_single_scroll_owner_and_sticky_actions() {
    let (css, _, _) = css_and_source();
    let mobile = css_block(&css, "@media (max-width: 767px)", 1, "mobile media");
    let mobile_panel = css_block(&mobile, ".xrm-stage-panel {", 1, "mobile panel");
    let mobile_head = css_block(&mobile, ".xrm-stage-panel .xrm-stage-panel-head {", 1, "mobile head");
    let mobile_head_foot = css_block(
        &mobile,
        ".xrm-stage-panel .xrm-stage-panel-head,",
        1,
        "mobile head/foot sticky",
    );
    let mobile_body = css_block(&mobile, ".xrm-stage-panel .xrm-stage-panel-body {", 1, "mobile body");
    let mobile_foot = css_block(
        &mobile,
        ".xrm-stage-panel .xrm-stage-panel-foot {",
        2,
        "mobile foot",
    );
    let mobile_targets = css_block(&mobile, ".xrm-stage-panel-close,", 1, "mobile targets");
    let short_panel = css_block(
        &css,
        ".xrm-stage-panel.xrm-stage-panel-short {",
        1,
        "short panel",
    );
    let short_body = css_block(
        &css,
        ".xrm-stage-panel.xrm-stage-panel-short .xrm-stage-panel-body {",
        1,
        "short body",
    );
    let select_rule = css_block(&css, ".xrm-stage-select {", 1, "select rule");
    let foot_rule = css_block(&css, ".xrm-stage-panel-foot {", 1, "foot rule");
    let actions_rule = css_block(&css, ".xrm-stage-panel-actions {", 1, "actions rule");

    assert!(matches(&mobile_panel, r"overflow-y:\s*auto"), "mobile sheet owns vertical scroll");
    assert!(
        matches(&mobile_panel, r"max-height:\s*var\(--xrm-stage-panel-max-h"),
        "mobile sheet height comes from viewport variable"
    );
    assert!(
        matches(&mobile_body, r"flex:\s*0 0 auto") && matches(&mobile_body, r"overflow:\s*visible"),
        "mobile body keeps natural height"
    );
    assert!(!matches(&mobile_body, r"overflow-y:\s*auto"), "body is not a second scroll owner");
    assert!(
        matches(&mobile_head_foot, r"position:\s*sticky") && matches(&mobile_head, r"top:\s*0"),
        "mobile header stays reachable"
    );
    assert!(
        matches(&mobile_head_foot, r"position:\s*sticky") && matches(&mobile_foot, r"bottom:\s*0"),
        "action footer stays reachable"
    );
    assert!(matches(&short_panel, r"overflow-y:\s*auto"), "short sheet is one scroll owner");
    assert!(
        matches(&short_panel, r"max-height:\s*var\(--xrm-stage-panel-max-h"),
        "short sheet uses visualViewport max-height"
    );
    assert!(
        matches(&short_body, r"flex:\s*0 0 auto") && matches(&short_body, r"overflow:\s*visible"),
        "short body never scrolls on its own"
    );

    let fixed_height = r"max-height:\s*\d+(?:\.\d+)?(?:px|vh|dvh|rem)\s*;";
    assert!(!matches(&mobile_panel, fixed_height), "mobile sheet has no fixed max-height");
    assert!(!matches(&short_panel, fixed_height), "short sheet has no fixed max-height");

    assert!(matches(&actions_rule, r"flex-wrap:\s*wrap"), "actions may wrap");
    assert!(matches(&mobile, r"flex-wrap:\s*wrap"), "mobile actions wrap");
    assert!(!mobile.contains("column-reverse"), "mobile actions are not a tall column");
    assert!(matches(&mobile, r"flex:\s*1 1 128px"), "action keeps wrap width");
    assert!(matches(&foot_rule, r"flex:\s*0 0 auto"), "footer keeps natural height");

    assert!(
        matches(&mobile_targets, r"min-width:\s*44px") && matches(&mobile_targets, r"min-height:\s*44px"),
        "Close/Cancel/Move are at least 44px"
    );
    assert!(
        matches(&select_rule, r"min-height:\s*36px") && matches(&select_rule, r"flex:\s*0 0 auto"),
        "36px stage selector keeps height"
    );
}

#[test]
fn panel_source_recomputes_on_viewport_changes_and_preserves_state() {
    let (_, panel, html) = css_and_source();
    require_match(&panel, r"window\.visualViewport", "panel reads visualViewport");
    require_match(
        &panel,
        r"visualViewport\.addEventListener\('resize', scheduleFit\)",
        "visualViewport resize recomputes",
    );
    require_match(
        &panel,
        r"visualViewport\.addEventListener\('scroll', scheduleFit\)",
        "keyboard scroll recomputes",
    );
    require_match(
        &panel,
        r"window\.addEventListener\('resize', scheduleFit\)",
        "window resize recomputes",
    );
    require_match(
        &panel,
        r"window\.addEventListener\('orientationchange'",
        "orientation change recomputes",
    );
    require_match(
        &panel,
        r"setProperty\('--xrm-stage-panel-max-h'",
        "writes max-height variable",
    );
    require_match(
        &panel,
        r"setProperty\('--xrm-stage-panel-bottom'",
        "writes bottom variable",
    );
    require_text(&panel, "xrm-stage-panel-short", "short layout class");
    require_text(&panel, "X.fitPanel = fitPanel", "fitPanel exported");
    require_text(&panel, "Math.max(160, metrics.height - 8)", "fitPanel floor constant");
    require_text(&panel, "metrics.height < 480", "short threshold");

    require_match(
        &panel,
        r"selectOptions\(from, preferred\)",
        "reopen selects retained stage",
    );
    require_match(&panel, r"select\.value = target", "select value applied");
    require_match(
        &panel,
        r"openPanel\(activeCard, select \? select\.value : ''\)",
        "locale reopen carries selection",
    );
    require_match(&panel, r"confirm\.disabled = blocked", "preview disables Move");
    require_text(&panel, "missing_fields", "missing fields block move");
    require_text(&panel, "same_stage", "same stage blocks move");
    require_text(
        &panel,
        "if (!activeCard || !stage || !preview || !preview.can_move) return;",
        "confirmMove refuses blocked preview",
    );
    require_text(
        &panel,
        "if (card && card.isConnected) target = card;",
        "Cancel targets originating card",
    );
    require_text(&panel, "target.focus()", "Cancel restores focus");

    require_match(&html, r"xrm-pipeline\.css\?v=3", "stage-move CSS cache-busted");
    require_match(
        &html,
        r"xrm-pipeline-move-panel\.js\?v=2",
        "panel JS cache-busted",
    );
}

#[derive(Clone, Copy)]
struct Viewport {
    inner_height: f64,
    height: f64,
    offset_top: f64,
}

struct Fit {
    max_height: i64,
    bottom: i64,
    short: bool,
}

fn fit_panel(viewport: Viewport) -> Fit {
    let height = if viewport.height > 0.0 {
        viewport.height
    } else {
        viewport.inner_height
    };
    let bottom = if viewport.inner_height > 0.0 {
        (viewport.inner_height - (height + viewport.offset_top)).max(0.0)
    } else {
        0.0
    };
    let metrics_height = height.round() as i64;
    let metrics_bottom = bottom.round() as i64;
    let max_height = (metrics_height - 8).max(160);
    Fit {
        max_height,
        bottom: metrics_bottom,
        short: metrics_height < 480,
    }
}

#[test]
fn fit_panel_model_matches_short_tall_and_keyboard_inset_viewports() {
    let short = fit_panel(Viewport {
        inner_height: 280.0,
        height: 280.0,
        offset_top: 0.0,
    });
    assert_eq!(short.max_height, 272, "360x280 leaves a 272px sheet");
    assert!(short.short, "280px tall viewport uses short layout");

    let tall = fit_panel(Viewport {
        inner_height: 844.0,
        height: 844.0,
        offset_top: 0.0,
    });
    assert_eq!(tall.max_height, 836, "resize recomputes to 836px");
    assert!(!tall.short, "tall viewport clears short layout");

    let rotated = fit_panel(Viewport {
        inner_height: 400.0,
        height: 360.0,
        offset_top: 40.0,
    });
    assert_eq!(rotated.max_height, 352, "rotated visible area sizes sheet");
    assert_eq!(rotated.bottom, 0, "bottom offset follows visual viewport");

    let floor = fit_panel(Viewport {
        inner_height: 100.0,
        height: 100.0,
        offset_top: 0.0,
    });
    assert_eq!(floor.max_height, 160, "sheet floor stays 160px");
}
