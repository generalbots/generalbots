use super::compact_forms_app_layout_and_footers_keep_one_scroll::{assert_re, block, block_nth, token_px};
use super::support::{matches, read};

struct ReviewGeometry {
    body_height: f64,
    layout_height: f64,
    head_action_top: f64,
    head_action_bottom: f64,
    head_block_bottom: f64,
    foot_top: f64,
    foot_action_top: f64,
    foot_action_bottom: f64,
    band: f64,
}

#[test]
fn short_phone_contract_tightens_chrome_and_bounds_sticky_bars() {
    let compact = read("botui/ui/suite/css/compact-forms.css");
    let tokens = read("botui/ui/suite/css/identity-tokens.css");
    let phone = block(&compact, "@media (max-width: 640px)");
    let phone_start = compact.find("@media (max-width: 640px) {").unwrap_or(0);
    let short_media = "@media (max-width: 640px) and (max-height: 600px) {";
    let short_start = compact
        .find(short_media)
        .unwrap_or_else(|| { assert!(false, "missing short-window contract"); loop {} });
    assert!(
        short_start > phone_start,
        "short-window contract extends phone contract instead of replacing it"
    );
    let short = block(&compact, short_media);
    assert!(!short.is_empty(), "short-window block exists");
    assert!(!matches(&phone, r":has\("), "base phone contract keeps app chrome");
    assert!(
        !phone.contains("gb-compact-review-head-size"),
        "base phone contract keeps natural review bar"
    );

    let short_app = block(&short, ":is(.gb-approvals, .gb-translation) {");
    let short_header = block(&short, ".gb-translation > .gb-tr-header {");
    let short_subtitle = block(&short, ".gb-tr-heading p {");
    let short_title = block(&short, ".gb-tr-heading h1 {");
    let short_status = block(&short, ".gb-tr-status:empty {");
    let short_active = block(
        &short,
        ".gb-translation:has(#trDraftMeta:not(:empty)) > .gb-tr-header,",
    );
    let short_status_strip = block(&short, ".gb-tr-status:not(:empty) {");
    let short_order = block(
        &short,
        ".gb-translation:has(#trDraftMeta:not(:empty)) .gb-tr-review,\n  .gb-approvals:has(#apprDetail .gb-appr-badge) > .gb-appr-layout > .gb-appr-detail {",
    );
    let short_approvals = block(
        &short,
        ".gb-approvals:has(#apprDetail .gb-appr-badge) > .gb-appr-header {",
    );
    let short_review_gap = block(
        &short,
        ".gb-translation:has(#trDraftMeta:not(:empty)) > .gb-tr-layout {",
    );
    let short_box = block(
        &short,
        ":is(.gb-window-narrow, .gb-translation) .gb-tr-review-head,\n  :is(.gb-window-narrow, .gb-translation) .gb-tr-footer {",
    );
    let short_head = block(
        &short,
        ":is(.gb-window-narrow, .gb-translation) .gb-tr-review-head {",
    );
    let short_bar_labels = block(&short, ".gb-tr-review-head > h2,\n  .gb-tr-footer > label {");
    let short_chips = block(&short, ".gb-tr-review-head .gb-tr-chip {");
    let short_rows = block(
        &short,
        ".gb-tr-review-head .gb-tr-actions,\n  .gb-tr-review .gb-tr-footer .gb-tr-row {",
    );
    let short_buttons = block(
        &short,
        ".gb-tr-review-head .gb-tr-actions .gb-tr-btn,\n  .gb-tr-footer .gb-tr-row .gb-tr-btn {",
    );
    let short_footer_dissolve = block(&short, ".gb-tr-review .gb-tr-footer {");
    let short_foot = block_nth(&short, ".gb-tr-review .gb-tr-footer .gb-tr-row {", 2);

    assert_re(&short_app, r"padding:\s*var\(--id-space-2\)", "short app compact padding");
    assert_re(&short_app, r"gap:\s*var\(--id-space-1\)", "short app gap");
    assert_re(
        &short_header,
        r"padding-bottom:\s*var\(--id-space-1\)",
        "short header compact bottom padding",
    );
    assert_re(&short_subtitle, r"display:\s*none", "short subtitle hidden");
    assert_re(&short_title, r"font-size:\s*var\(--id-text-md\)", "short compact title");
    assert_re(&short_status, r"min-height:\s*0", "empty status reserves no height");
    assert_re(&short_active, r"display:\s*none", "active review hides app header");
    assert!(!short_active.contains("gb-tr-status"), "active review keeps status region");
    assert_re(
        &short_status_strip,
        r"max-height:\s*var\(--id-space-5\)",
        "live status stays one bounded line",
    );
    assert_re(&short_status_strip, r"white-space:\s*nowrap", "status never grows header");
    assert_re(&short_approvals, r"display:\s*none", "selected approval hides approvals header");
    assert_re(&short_order, r"order:\s*-1", "active review lays out first");
    assert_re(
        &short_review_gap,
        r"scroll-padding-block-start:\s*var\(--gb-compact-review-head-size\)",
        "scroll keeps content clear of sticky head",
    );
    assert_re(
        &short_review_gap,
        r"scroll-padding-block-end:\s*calc\(\s*var\(--gb-compact-review-foot-size\)",
        "scroll keeps content clear of sticky footer",
    );

    let box_and_foot = format!("{short_box}{short_foot}");
    assert_re(&box_and_foot, r"box-sizing:\s*border-box", "bounded bars count padding");
    let head_and_foot = format!("{short_head}{short_foot}");
    assert!(
        !matches(&head_and_foot, r"position:\s*(static|relative)"),
        "short overrides never unpin sticky bars"
    );
    assert_re(
        &short_head,
        r"padding:\s*var\(--id-space-1\) var\(--id-space-3\)",
        "review head even padding",
    );
    assert_re(
        &short_head,
        r"max-height:\s*var\(--gb-compact-review-head-size\)",
        "review head bounded",
    );
    assert_re(&short_bar_labels, r"clip-path:\s*inset\(50%\)", "labels stay for screen readers");
    assert_re(&short_chips, r"display:\s*none", "chips leave action row");
    assert_re(&short_rows, r"flex-wrap:\s*nowrap", "actions share one row");
    assert_re(&short_buttons, r"flex:\s*1 1 0", "buttons divide row");
    assert_re(&short_footer_dissolve, r"display:\s*contents", "approve note scrolls with record");
    assert_re(&short_foot, r"position:\s*sticky", "approve row sticky");
    assert_re(&short_foot, r"bottom:\s*0", "approve row sticks bottom");
    assert_re(
        &short_foot,
        r"max-height:\s*calc\(\s*var\(--gb-compact-review-foot-size\) \+ env\(safe-area-inset-bottom, 0px\)\s*\)",
        "approve row bounded above safe area",
    );
    assert_re(
        &short_foot,
        r"padding:\s*var\(--id-space-1\) var\(--id-space-3\)",
        "approve row 44px padding",
    );
    assert_re(
        &short_foot,
        r"border-top:\s*var\(--id-stroke\) solid var\(--id-line\)",
        "sticky row keeps footer divider",
    );
    assert_re(
        &short_foot,
        r"background:\s*var\(--id-surface-solid\)",
        "sticky row opaque",
    );

    let space1 = token_px(&tokens, "id-space-1");
    let space2 = token_px(&tokens, "id-space-2");
    let status_strip = token_px(&tokens, "id-space-5");
    let compact_action = token_px(&compact, "gb-compact-action-min");
    let head_size = token_px(&compact, "gb-compact-review-head-size");
    let foot_size = token_px(&compact, "gb-compact-review-foot-size");
    assert_eq!(space1, 4.0, "short gap is 4px identity space");
    assert_eq!(space2, 8.0, "short padding is 8px identity space");
    assert_eq!(status_strip, 20.0, "non-empty status one 20px line");
    assert_eq!(
        head_size,
        space1 + compact_action + space1 + 1.0,
        "review head is 44px row plus padding and border"
    );
    assert_eq!(
        foot_size,
        space1 + compact_action + space1 + 1.0,
        "approve bar is 44px action row plus padding and border"
    );

    let short_review = |body_height: f64| -> ReviewGeometry {
        let layout_height = body_height - space2 * 2.0 - status_strip - space1;
        let head_action_top = space1;
        let head_action_bottom = head_action_top + compact_action;
        let head_block_bottom = head_size;
        let foot_top = layout_height - foot_size;
        let foot_action_top = foot_top + space1;
        let foot_action_bottom = foot_action_top + compact_action;
        ReviewGeometry {
            body_height,
            layout_height,
            head_action_top,
            head_action_bottom,
            head_block_bottom,
            foot_top,
            foot_action_top,
            foot_action_bottom,
            band: foot_top - head_block_bottom,
        }
    };
    for geometry in [short_review(204.0), short_review(260.0)] {
        let label = format!("body 342x{}", geometry.body_height);
        assert!(geometry.layout_height > 0.0, "{label} non-zero layout height");
        assert!(
            geometry.layout_height <= geometry.body_height,
            "{label} layout never grows past body"
        );
        assert!(
            geometry.layout_height > geometry.head_block_bottom,
            "{label} head leaves room below"
        );
        assert!(
            geometry.foot_top >= geometry.head_block_bottom,
            "{label} approve bar does not overlap head"
        );
        assert!(geometry.band > 0.0, "{label} segment list keeps scrollport");
        assert!(
            geometry.head_action_top >= 0.0
                && geometry.head_action_bottom <= geometry.head_block_bottom,
            "{label} Translate/Cancel inside bounded head"
        );
        assert_eq!(
            geometry.head_action_bottom - geometry.head_action_top,
            compact_action,
            "{label} Translate/Cancel 44px targets"
        );
        assert!(
            geometry.foot_action_bottom <= geometry.layout_height,
            "{label} Approve and exports stay inside layout"
        );
        assert!(
            geometry.foot_action_top >= geometry.head_block_bottom,
            "{label} Approve not covered by review head"
        );
        assert_eq!(
            geometry.foot_action_bottom - geometry.foot_action_top,
            compact_action,
            "{label} Approve and exports 44px targets"
        );
    }

    let compose_chrome = space2 * 2.0 + head_size + status_strip + space1 * 2.0;
    for body_height in [204.0_f64, 260.0] {
        let layout_height = body_height - compose_chrome;
        assert!(
            layout_height > 0.0,
            "body 342x{body_height}: compose mode keeps positive layout height"
        );
    }
}
