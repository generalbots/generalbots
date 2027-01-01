# Automations

Automations run scheduled or manually triggered agent workflows. A run builds a
step plan, executes the steps, records step spans and finishes with a verdict
and delivery outcome.

## Sample fixture (#4725)

The deterministic sample fixture lives in
`botserver/crates/botsampledata/src/fixtures/automations.rs` and is shared by
the boot seed (`seed_all_apps`) and the branch pack (`automations` module).
Every row id is a branch-scoped UUIDv5 created with
`row_id(branch, "automations", key)` and inserted with
`ON CONFLICT (id) DO NOTHING`, so rerunning either path never duplicates rows.
The branch pack records every row in the sample ledger and removes them with
`botserver sampledata disable`.

The fixture writes 14 rows across `agent_schedules`, `agent_runs` and
`agent_spans`:

- Two schedules are paused (`enabled = FALSE`, `next_run_at = NULL`) and select
  no delivery channel (`email: false`, `sms: false`, `channels: []`).
- One failed manual run has a completed first step and a failed second step,
  with spans, a fail verdict and a skipped delivery outcome. It is the run
  offered for targeted retry preview.
- Two completed runs show a successful weekly digest and an overdue follow-up
  summary, with completed spans and skipped delivery outcomes.
- A third paused schedule (`schedule-local-webhook`) selects only the
  non-email `webhook` channel with target `fixture://inbox/sample-ops`. Its
  completed run (`run-local-webhook`) records a deterministic simulated local
  delivery outcome (`channel: webhook`, `status: sent`, `fixture: true`,
  `simulated: true`) with a deliver step/span, so live UAT can inspect a
  non-email delivery channel without selecting email.

The fixture performs no outbound message, HTTP request, VM start or paid model
call. Skipped and local webhook delivery outcomes are recorded so the run
inspector and delivery preview can render them without contacting a provider.

## Targeted retry

`POST /api/automations/runs/:id/retry` accepts only a failed or timed-out run
owned by the verified caller. The endpoint locks the parent run in a
transaction, returns the existing child run when one already has
`parent_run_id = parent.id`, and otherwise inserts a new queued run with
`trigger_kind = 'retry'` whose plan contains only the failed step(s). The
targeted engine path (`engine::execute_targeted_retry`) executes that filtered
plan and skips planner, verifier and delivery side effects, so completed steps
and notifications are not repeated. Repeating the request returns
`idempotent: true` with the same child run.

In the run inspector, **Retry failed step** is enabled only for failed or
timed-out runs with a failed step. The button is disabled with the localized
`automations-retry-unsupported` explanation for completed, running, preview or
unretryable runs, and permission (`401`/`403`), not-found (`404`) and
no-failed-step (`409`) responses render localized status messages in all ten
locales (`ui-productivity.ftl`).

## UI and API

The Automations page loads schedules and run history, opens the run inspector
with step outcomes and retry preview, and exposes the same states when the
automations API is unavailable. **Run now**, retry, schedule saves and
conversation-job writes carry the CSRF header and recover once when a shared
session's browser nonce is stale (`security-bootstrap/02_interceptors.js`
includes `/api/automations` and `/api/conversation-autotasks` in its bounded
session-write retry, while permission 403s are never retried). The sample
fixture is wired through both the boot seed (`seed_all_apps`) and the branch
pack (`branch/common/automations.rs`), records every row in the sample ledger,
and stays inactive with skipped delivery; offline verification also checks
`issue_4725_automations_retry_offline.js`,
`automations_run_csrf_and_fixture_offline.js`,
`issue_4725_automations_run_review_offline.js`,
`issue_4725_automations_standalone_boot_offline.js` and
`issue_4725_automation_delivery_preview_offline.js`,
`node scripts/tests/issue_4725_automations_delivery_fixture_offline.js` and
`node scripts/tests/issue_4754_meet_ready_media_offline.js`.

Live browser evidence (Lightpanda/Chromium) for the sample fixture and retry
flow remains pending; the fixture contract does not claim live UAT.
