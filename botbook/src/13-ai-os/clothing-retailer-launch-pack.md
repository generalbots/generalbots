# Clothing Retailer Launch Pack

The clothing retailer is the launch vertical for **Goals × AutoTask** (#3229):
one summer objective, the key results behind it, and three AutoTasks that do
the weekly work on the retailer's own stack. The pack exercises Retail, POS,
ERP, Social, Tax and WhatsApp without a second engine: every AutoTask is an
ordinary BASIC program in the bot's `.gbdialog`.

## What the pack contains

```
bottemplates/clothing-retailer/clothing-retailer.gbai/
├── clothing-retailer.gbdialog/
│   ├── tables.bas               # retail_season, retail_sku, retail_post, retail_alert
│   ├── seed-demo.bas            # idempotent season + ten SKU rows
│   ├── sell-through-weekly.bas  # AutoTask — Monday 08:00
│   ├── low-stock-monitor.bas    # AutoTask — daily 07:30, restock Task + WhatsApp
│   ├── social-queue-draft.bas   # AutoTask — Friday 16:00, drafts only
│   ├── social-queue.bas         # chat tool: drafts waiting for approval
│   ├── approve-post.bas         # chat tool: the human publish gate
│   └── start.bas                # USE TOOL associations + localized chips
└── clothing-retailer.gbot/
    ├── PROMPT-WEB.md
    └── PROMPT-WHATSAPP.md
```

The goal tree itself (objectives, key results, unit tree, season period and
template) is defined in
`botserver/crates/botsampledata/src/db/goals_pack/`; the bot folder carries the
programs and the store data they read.

## The AutoTasks

| Objective | Key result the checkpoint writes | Program | Cadence |
|---|---|---|---|
| Sell through 80% of the summer collection | Summer collection sell-through | `tool:sell-through-weekly` | `0 8 * * 1` |
| Zero stock-outs on the top-20 SKUs | Low-stock alerts resolved same day | `tool:low-stock-monitor` | `30 7 * * *` |
| Reach 25,000 shoppers with the campaign | Approved campaign posts | `tool:social-queue-draft` | `0 16 * * 5` |

Full-price units, stock cover days, stock-out hours, campaign reach and the
WhatsApp response rate carry no AutoTask: they are the **✋ manual** half of the
demo. The split is intentional — a person files the creative-review check-in
while the three programs write `source=auto` check-ins.

## Install on a bot

1. Commit the pack's `.gbdialog` programs and `.gbot` prompts into the bot's
   repository (the ALM repository is the source of truth for a git-owned bot).
   `git_bot_monitor` materializes `.gbdialog` into the work layout and compiles
   `tables.bas`, which creates the four `retail_*` tables in the bot database.
2. Run `seed-demo` once (a chat tool chip or any run bound to it). It upserts
   the season and ten SKUs, so re-running it resets the demo instead of
   duplicating rows.
3. Create the goal tree (the sample seed creates it in the sample tenant) and
   bind each key result to its program with a run, either through the Runs API
   or the conversational approval card.
4. Open Goals → Runs and the Chat chips. The run cards show the ⚡ badge after
   the first checkpoint, and the AutoTask's value appears in the key result's
   check-in history with `source=auto`.

## Demo script (5 minutes)

1. Chat: **Seed the demo season** — 1,202 units bought, 505 sold (42.0 %), 697
   on hand, three sizes at or below the reorder point.
2. Goals → Dashboard: the summer objective and its key results; every AutoTask
   starts as ✋ manual.
3. Approve the sell-through AutoTask (chat consent card or Runs wizard) and
   trigger it once. The run writes a `source=auto` check-in at 42 % and keeps
   the production `0 8 * * 1` cadence.
4. Run the low-stock monitor: it opens a restock Task per low size and sends
   the store owner a WhatsApp message when the season row has a phone number.
5. Run the social draft: three posts are written as `pending_approval`;
   `approve-post` moves one into the season's approved count and the next
   checkpoint reports it.
6. File the WhatsApp response rate by hand to show the ✋/⚡ mix.
7. Failure path: point a run at a program that throws. The first failure stays
   `running`; the second reaches `max_failures` and the run pauses with
   `reason=failure_limit`. The key result is untouched.

## Operational notes

- **The schedule lives on the run**, never in the program. A `SET SCHEDULE`
  inside a pack program would add a second scheduler.
- **The executor compares the run's fingerprint** with the materialized
  `.bas`; editing a program marks the run `program_stale` until it is approved
  again.
- **The monitor is bound to a forward-scored key result.** A goal run completes
  when `value >= target`; an inverse result (hours at zero, target 0) would
  close on its first success, so the monitor reports the same-day resolution
  rate and leaves hours-at-zero as a human/BI reading.
- **WhatsApp is optional at the demo stage.** The program skips the broadcast
  when the season row has no owner phone, and the restock Task still lands.
- **The tables are bot-owned.** `tables.bas` is compiled by the repository
  path, so the schema travels with the sources; the seed does not touch the
  platform database.

## Verification

Repository contract: `cargo test --locked -p botsampledata --lib goals_pack`
validates the pack, the template skeleton, every bound `.bas` and the demo
numbers re-derived from `seed-demo.bas`.

Live UAT (prod `pragmatismo.generalbots.org`, `dev2`): the four programs were
run through `POST /api/goals/runs` against the bot database. The sell-through
checkpoint wrote 42.0 % with `source=auto`; the low-stock monitor opened the
restock tasks; the social draft wrote three `pending_approval` rows; the manual
WhatsApp rate check-in was filed with `source=manual`. Evidence:
`~/.cache/vibe/uatgoals/3229_live_runs.json` and the Goals/Runs screenshots
recorded in the issue.

## Related Pages

- [Goal Runs](./goal-runs.md) — execution model, fingerprint and failure policy
- [Goals — OKR Management](../07-user-interface/apps/goals.md)
- [Tasks App](../07-user-interface/apps/tasks.md)
