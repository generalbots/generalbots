//! Port of `issue_3967_automations_cron_preview_offline.js`.

use super::common::{read_text, Checks};
use super::cron_preview_model::CronPreviewModel;
use regex::Regex;
use serde_json::Value;
use std::path::Path;

fn matches_regex(pattern: &str, text: &str) -> bool {
    match Regex::new(pattern) {
        Ok(re) => re.is_match(text),
        Err(_) => false,
    }
}

pub fn run(root: &Path, checks: &mut Checks) {
    let source = read_text(root, "botui/ui/suite/automations/automations-state.js");
    for (needle, label) in [
        (
            "function invalidateCronPreview()",
            "preview invalidation is centralized",
        ),
        (
            "autoPreviewSeq += 1;",
            "each preview edit advances the request sequence",
        ),
        (
            "if (seq !== autoPreviewSeq || (AutoState.editingId || \"new\") !== draftKey) return;",
            "late responses are guarded by sequence and draft key",
        ),
        (
            "if (autoBuildCron() !== cron) return;",
            "a timer never dispatches for a changed expression",
        ),
        (
            "body: JSON.stringify({ cron_expr: cron, count: 3 }),",
            "every preview request carries the cron snapshot and count",
        ),
        (
            "\"/api/automations/preview\"",
            "previewing calls only the preview route",
        ),
        (
            "if (autoPreviewTimer !== null) clearTimeout(autoPreviewTimer);",
            "pending timers are cancelled on invalidation",
        ),
        (
            "if (next) next.innerHTML = \"\";",
            "invalid input clears the previous next runs",
        ),
    ] {
        checks.contains_in(&source, needle, label);
    }

    let mut ctx = CronPreviewModel::new();

    ctx.set_cron("0 9 * * *");
    ctx.run_timers();
    checks.check(
        ctx.requests.len() == 1,
        "valid custom cron schedules one preview request",
    );
    ctx.resolve_request(0, &["2026-12-14T09:00:00Z", "2026-12-15T09:00:00Z"]);
    let runs = ctx.next_runs().to_vec();
    checks.check(
        runs.len() == 2 && matches_regex(r"UTC@2026-12-14T09:00:00\.000Z", &runs[0]),
        "the valid preview shows UTC dates",
    );
    checks.check(
        ctx.next_runs_tz() == "Timezone: UTC",
        "the preview names the displayed timezone",
    );

    ctx.set_cron("x");
    checks.check(
        !ctx.error_text().is_empty(),
        "the invalid cron explains the failure inline",
    );
    checks.check(
        ctx.next_runs().is_empty(),
        "invalid input clears the previous next runs",
    );
    checks.check(
        ctx.next_runs_tz().is_empty(),
        "invalid input clears the timezone label",
    );
    ctx.run_timers();
    checks.check(
        ctx.requests.len() == 1,
        "an invalid draft never dispatches a preview",
    );

    ctx.set_cron("0 9 * * *");
    ctx.run_timers();
    ctx.set_cron("x");
    ctx.resolve_request(1, &["2026-12-14T09:00:00Z"]);
    checks.check(
        ctx.next_runs().is_empty(),
        "a late answer after an invalid edit cannot repaint dates",
    );
    checks.check(
        !ctx.error_text().is_empty(),
        "the invalid message remains after the late answer",
    );

    ctx.set_cron("0 9 * * *");
    ctx.run_timers();
    ctx.set_cron("0 10 * * *");
    ctx.run_timers();
    ctx.resolve_request(3, &["2026-12-15T10:00:00Z"]);
    let runs = ctx.next_runs().to_vec();
    checks.check(
        runs.len() == 1 && matches_regex(r"UTC@2026-12-15T10:00:00\.000Z", &runs[0]),
        "only the latest expression response paints dates",
    );
    ctx.resolve_request(
        2,
        &["2026-12-14T09:00:00Z", "2026-12-15T09:00:00Z"],
    );
    let runs = ctx.next_runs().to_vec();
    checks.check(
        runs.len() == 1 && matches_regex(r"UTC@2026-12-15T10:00:00\.000Z", &runs[0]),
        "a stale expression answer cannot overwrite the latest preview",
    );

    ctx.set_cron("0 9 * * *");
    ctx.set_timezone("UTC");
    ctx.update_cron_preview();
    ctx.run_timers();
    ctx.set_timezone("America/Sao_Paulo");
    ctx.update_cron_preview();
    ctx.run_timers();
    ctx.resolve_request(5, &["2026-12-15T09:00:00Z"]);
    checks.check(
        ctx.next_runs_tz() == "Timezone: America/Sao_Paulo",
        "the timezone beside Next runs follows the latest selection",
    );
    let runs = ctx.next_runs().to_vec();
    checks.check(
        runs.len() == 1
            && matches_regex(r"America/Sao_Paulo@2026-12-15T09:00:00\.000Z", &runs[0]),
        "the latest timezone formats the latest response",
    );
    ctx.resolve_request(4, &["2026-12-14T09:00:00Z"]);
    let runs = ctx.next_runs().to_vec();
    checks.check(
        runs.len() == 1 && matches_regex(r"America/Sao_Paulo@", &runs[0]),
        "the older timezone response cannot overwrite the newer preview",
    );

    ctx.open_schedule_modal("draft-a");
    ctx.run_timers();
    let draft_a_index = ctx.requests.len().saturating_sub(1);
    checks.check(
        ctx.requests
            .get(draft_a_index)
            .map(|request| request.url == "/api/automations/preview")
            == Some(true),
        "opening a draft asks only for a preview",
    );
    ctx.close_schedule_modal();
    ctx.open_schedule_modal("draft-b");
    ctx.run_timers();
    let draft_b_index = ctx.requests.len().saturating_sub(1);
    ctx.resolve_request(draft_a_index, &["2026-12-14T09:00:00Z"]);
    checks.check(
        ctx.next_runs().is_empty(),
        "the closed draft response cannot paint the new draft",
    );
    ctx.resolve_request(draft_b_index, &["2026-12-16T09:00:00Z"]);
    let runs = ctx.next_runs().to_vec();
    checks.check(
        runs.len() == 1
            && runs
                .first()
                .map(|value| value.contains("2026-12-16"))
                == Some(true),
        "the current draft paints its own preview after an older response",
    );

    checks.check(
        ctx.requests
            .iter()
            .all(|request| request.url == "/api/automations/preview"),
        "previewing never executes or creates a schedule",
    );
    checks.check(
        ctx.requests.iter().all(|request| {
            request
                .body
                .get("cron_expr")
                .and_then(Value::as_str)
                .is_some()
                && request.body.get("count").and_then(Value::as_i64) == Some(3)
        }),
        "every preview request carries a cron snapshot and count",
    );
    checks.check(
        !ctx.save_disabled(),
        "the save action stays tied to the valid draft",
    );
}
