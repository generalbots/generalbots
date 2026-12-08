# Goal Runs

Long-horizon objective tracking executes as **goal runs**: a bounded background
runner advances an objective's key result one checkpoint per interval until the
target is reached or the checkpoint budget is spent.

## Checkpoints

- Each run stores `interval_seconds`, `step_value`, `checkpoints`,
  `last_value` and `target_value`. Runs created for a key result stop when the
  target is reached.
- When an `instruction` is supplied and an LLM is configured, the model chooses
  each checkpoint's increment instead of the fixed `step_value`
  (`core/bot/runs/goal_agent.rs`). The instruction is persisted on the run row
  (migration `6.8.10-goal-run-instruction`) so a resumed run keeps its agent
  steps.
- The runner is bounded by `MAX_CHECKPOINTS`, so no background task outlives
  its budget.

## Pause and resume

`POST /api/goals/runs/:id/pause` flips the run to `paused`; the runner exits at
its next checkpoint because `advance` refuses a non-running run. The checkpoint
count is frozen while paused.

`POST /api/goals/runs/:id/resume` flips a paused run back to `running`, resets
`next_checkpoint_at`, and restarts the runner with the same instruction and the
remaining checkpoint budget. The count continues from the paused value.

## Surfaces

- **Goals app → Runs** lists every run for the period's objectives with status,
  progress, checkpoints, interval and the last checkpoint value, and offers
  Pause / Resume / Stop actions. The list polls every 10 s while visible.
- **API** (`/api/goals/runs`) remains the source of truth used by agents and by
  the Goals app.

## Launch pack: clothing retailer

The launch vertical ships as bot material, not as a second engine: the goal tree
is seeded from `botserver/crates/botsampledata/src/db/goals_pack/` and the
programs a run executes are committed in
`bottemplates/clothing-retailer/clothing-retailer.gbai/clothing-retailer.gbdialog/`.

| Goal | Program (`goal_runs.program_ref`) | Run schedule | Key result the checkpoint writes |
|---|---|---|---|
| Sell through the summer collection | `tool:sell-through-weekly` | `0 8 * * 1` | Summer collection sell-through |
| Zero stock-outs on the top-20 SKUs | `tool:low-stock-monitor` | `30 7 * * *` | Low-stock alerts resolved same day |
| Reach 25,000 shoppers with the summer campaign | `tool:social-queue-draft` | `0 16 * * 5` | Approved campaign posts |

The binding lives in `goals_pack/programs.rs` and is checked by `validate_programs`
before the seed writes a row: one program per launch focus, the key result named
by the binding exists in that objective, and the cron is the one the key result's
cadence announces (`daily at 07:30`, `weekly, Monday 08:00`, `weekly, Friday
16:00`). Time zone is `America/Sao_Paulo` for all three.

Two properties follow from #3224 and #3225:

- **The program is a repo tool.** `program_ref` resolves to
  `{bot}.gbdialog/{name}.bas` (`botautotask/src/program/mod.rs`), so an edit is a
  repository commit that `git_bot_monitor` materializes, and a program deleted
  from the repository pauses the run with `program_missing` instead of skipping a
  checkpoint silently.
- **The schedule is on the run.** No pack program declares `SET SCHEDULE`: the
  run owns the cron, so the program stays a plain script and cannot register a
  second trigger for the same code.

The rest of the pack is deliberately human: full-price units, stock cover days,
stock-out hours, campaign reach and the WhatsApp response rate carry no AutoTask
and are filed with the **Check in** button. The pack also ships
`start.bas` (the tool chips and the `USE TOOL` associations the tool gate
requires), `seed-demo.bas` (idempotent season and ten SKUs) and the
`.gbot/PROMPT-WEB.md` / `.gbot/PROMPT-WHATSAPP.md` prompts.

The offline check is `goals_pack::programs_tests`
(`cargo test -p botsampledata --lib goals_pack`): it parses every pack program
through the `botbasic_compiler` front end and the tool-header parser, and asserts
each focus has a bound program that ships. It does not execute a checkpoint: that
needs a running server with the goal seeded and a run approved.

## Verification

The 2-hour wall test (60 s interval, 120 checkpoints) completes with progress
100% and status `completed`. Pause/resume is verified at runtime: while paused
the checkpoint count is unchanged across interval periods; after resume it
continues from the same value.
