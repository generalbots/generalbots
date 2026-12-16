//! Port of `issue_3974_kyc_queue_navigation_offline.js`.

use super::common::{read_text, Checks, LOCALES};
use super::kyc_queue_model::{row, KycModel};
use std::path::Path;

const KEYS: [&str; 8] = [
    "kyc-review-pending-only",
    "kyc-review-return-case",
    "kyc-review-next-pending",
    "kyc-review-position",
    "kyc-review-left-queue",
    "kyc-review-filter-empty",
    "kyc-review-none-pending",
    "kyc-review-back",
];

pub fn run(root: &Path, checks: &mut Checks) {
    for locale in LOCALES {
        let ftl = read_text(
            root,
            &format!("botlib/locales/{locale}/ui-app-workflows.ftl"),
        );
        for key in KEYS {
            checks.matches_in(
                &ftl,
                &format!("(?m)^{key} = .+"),
                format!("{locale} missing {key}"),
            );
        }
    }
    let html = read_text(root, "botui/ui/suite/kyc/kyc.html");
    let nav_pos = html.find("kyc-review-nav.js");
    let review_pos = html.find("kyc-review.js");
    checks.check(
        matches!((nav_pos, review_pos), (Some(a), Some(b)) if a < b),
        "kyc.html loads the queue nav module before the review module",
    );
    checks.contains_in(
        &html,
        "id=\"kyc-review-nav\"",
        "kyc.html has a queue navigation host",
    );
    let css = read_text(root, "botui/ui/suite/kyc/kyc.css");
    checks.contains_in(
        &css,
        ".kyc-review-navigation button{min-block-size:44px}",
        "queue buttons keep 44px touch targets",
    );
    checks.check(
        css.contains("data-kyc-detail-open=\"true\"")
            && css.contains("@media (max-width:720px)"),
        "phone width hides the grid while a case is open",
    );
    checks.check(
        css.contains("var(--id-accent)"),
        "queue styles use identity tokens",
    );
    let js = read_text(root, "botui/ui/suite/kyc/kyc-review.js");
    let kyc_js = read_text(root, "botui/ui/suite/kyc/kyc.js");
    checks.check(
        !js.is_empty() && kyc_js.contains("refresh: true"),
        "refresh passes the refresh/reliable flags to the review renderer",
    );
    checks.check(
        !js.contains("localStorage") && !js.contains("history.pushState"),
        "navigation stores no document or personal data in browser history/storage",
    );
    let nav = read_text(root, "botui/ui/suite/kyc/kyc-review-nav.js");
    checks.contains_in(
        &nav,
        "function nextPendingId(",
        "queue navigation resolves the next pending case",
    );
    checks.contains_in(
        &nav,
        "function onRefresh(",
        "queue navigation handles refresh departures",
    );

    let rows = vec![
        row("c1", "pending", 0),
        row("c2", "pending", 1),
        row("c3", "approved", 2),
        row("c4", "reassigned", 3),
        row("c5", "pending", 4),
    ];
    let mut ctx = KycModel::new(rows);
    let rows = ctx.rows.clone();
    ctx.render(rows, false, true);
    checks.check(ctx.card_ids.len() == 5, "default queue shows every loaded case");
    checks.check(
        ctx.pending_aria_pressed == "false",
        "Pending only starts inactive",
    );

    ctx.click_pending_only();
    checks.check(
        ctx.pending_aria_pressed == "true",
        "Pending only exposes its pressed state",
    );
    checks.check(
        ctx.card_ids == vec!["c1", "c2", "c5"],
        "Pending only keeps pending cases and excludes approved/reassigned ones",
    );
    checks.check(
        ctx.verify_calls == 0 && ctx.reject_calls == 0,
        "filtering records no decision",
    );

    ctx.click_next_pending();
    checks.check(
        ctx.card_ids.contains(&"c1".to_string()) && ctx.card_selected("c1"),
        "Next pending marks the first pending case",
    );
    checks.check(
        ctx.nav_position_text.contains("1 of 3 pending"),
        "position is shown with a reliable pending count",
    );
    checks.check(
        !ctx.detail_hidden && ctx.layout_detail_open == "true",
        "opening a case marks the detail surface active",
    );
    checks.check(
        ctx.verify_calls == 0 && ctx.reject_calls == 0,
        "Next pending never approves or rejects",
    );

    ctx.set_check("c1", "identity", true);
    ctx.select("c1");
    checks.check(
        ctx.detail_html.contains("data-kyc-check=\"identity\""),
        "selected case renders its checklist",
    );
    checks.check(
        ctx.detail_check_checked("identity"),
        "selected case keeps its own checked step",
    );
    ctx.select("c2");
    checks.check(
        !ctx.detail_check_checked("identity"),
        "next case does not inherit the previous checklist state",
    );

    ctx.grid_scroll_top = 140;
    ctx.select("c1");
    checks.check(
        ctx.grid_scroll_top == 140,
        "selecting a case preserves the queue scroll position",
    );
    ctx.click_return_case();
    checks.check(
        ctx.detail_hidden && ctx.layout_detail_open == "false",
        "Return to case closes the detail surface",
    );
    checks.check(
        ctx.active_element_select.as_deref() == Some("c1"),
        "focus returns to the selected row",
    );
    checks.check(
        !ctx.card_ids.contains(&"c3".to_string()),
        "Return to case preserves the active pending filter",
    );
    checks.check(ctx.grid_scroll_top == 140, "Return to case preserves scroll");

    ctx.click_next_pending();
    checks.check(
        ctx.card_selected("c2"),
        "Next pending advances exactly one pending case",
    );
    checks.check(
        ctx.nav_position_text.contains("2 of 3 pending"),
        "position updates after advancing",
    );
    ctx.click_next_pending();
    checks.check(
        ctx.card_selected("c5"),
        "Next pending reaches the last pending case",
    );
    checks.check(
        ctx.next_pending_disabled,
        "Next pending is disabled on the last pending case",
    );
    ctx.click_next_pending();
    checks.check(
        ctx.card_selected("c5"),
        "clicking the disabled last action changes nothing",
    );
    checks.check(
        ctx.verify_calls == 0 && ctx.reject_calls == 0,
        "advancing to the last case records no decision",
    );

    let rows = ctx.rows.clone();
    ctx.render(rows, false, false);
    checks.check(
        ctx.nav_position_text.is_empty(),
        "position is hidden when the count is not reliable",
    );
    let rows = ctx.rows.clone();
    ctx.render(rows, false, true);
    checks.check(
        ctx.nav_position_text.contains("3 of 3 pending"),
        "position returns when a reliable count is available",
    );

    ctx.select("c2");
    ctx.click_pending_only();
    ctx.click_pending_only();
    ctx.select("c2");
    let refreshed = ctx
        .rows
        .iter()
        .map(|item| {
            if item.id() == "c2" {
                row("c2", "approved", item.created_order())
            } else {
                item.clone()
            }
        })
        .collect::<Vec<_>>();
    ctx.set_rows(refreshed.clone());
    ctx.render(refreshed, true, true);
    checks.check(
        !ctx.nav_notice_hidden && ctx.nav_notice_text.contains("no longer in the pending queue"),
        "refresh explains that the selected case left the pending queue",
    );
    checks.check(
        !ctx.card_ids.contains(&"c2".to_string()),
        "refresh removes the now-complete case from pending only",
    );
    checks.check(
        !ctx.next_pending_disabled,
        "refresh offers the next pending item",
    );
    ctx.click_next_pending();
    checks.check(
        ctx.card_selected("c1"),
        "Next pending after refresh selects the next remaining case",
    );
    checks.check(
        ctx.verify_calls == 0 && ctx.reject_calls == 0,
        "refresh and recovery navigation never decide",
    );

    ctx.set_rows(vec![row("x1", "approved", 0), row("x2", "reassigned", 1)]);
    let rows = ctx.rows.clone();
    ctx.render(rows, true, true);
    checks.check(
        ctx.grid_html.contains("No pending cases"),
        "pending filter shows a concise empty state",
    );
    checks.check(
        ctx.next_pending_disabled,
        "no pending items disables Next pending",
    );
    checks.check(
        ctx.return_case_disabled,
        "no pending selection disables Return to case",
    );
    checks.check(
        ctx.storage_calls == 0 && ctx.history_calls == 0,
        "navigation never writes document content or personal data to browser storage/history",
    );
}
