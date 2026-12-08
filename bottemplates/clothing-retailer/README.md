# Clothing retailer — launch vertical (#3229)

The reference bot for the clothing-retailer launch vertical: one season
objective, the key results behind it, and three AutoTasks that do the weekly
work — a sell-through check-in, a low-stock monitor that opens restock tasks and
messages the store owner, and a Social queue draft that can never publish on its
own.

The goal pack itself (objectives, key results, season template, period) is seeded
by `botsampledata` (`botserver/crates/botsampledata/src/db/goals_pack/`). This
folder carries the bot side: the programs those runs execute and the store data
they read.

## Package tier

This pack is the centrepiece of the **enterprise package** (USD 6k one-off
setup). The **care retainer** (USD 200/month) is the run babysitting: watching
the failure badges, re-approving a program after an edit, and the monthly review
of the check-in history.

## Modules exercised

| Module | What the vertical shows |
|---|---|
| **Retail** | Season, sizes and reorder points are retail data; every miss becomes a Task the store floor works from |
| **POS** | Sell-through is a POS number: the demo computes it from the season/SKU rows, and the pack's production route reads the same figure from SQL over the POS sales feed (#3216) as a metric source when no side effects are wanted |
| **ERP** | Replenishment as a Task with an assignee and a due date — the handoff from automation to the store floor |
| **Social** | Drafts queued as `pending_approval`, ids listed in chat; nothing is published by the automation |
| **Tax** | Season prices are the shelf prices the POS charges; the pack reports sell-through (units), never revenue, so tax rules never enter the check-in |
| **WhatsApp** | The store owner gets the low-stock alert on WhatsApp with per-recipient delivery status |

## Files

```
clothing-retailer.gbai/
├── clothing-retailer.gbdialog/
│   ├── tables.bas               # 4 bot-owned tables (season, sku, post, alert)
│   ├── seed-demo.bas            # one command: season + 10 SKUs, idempotent
│   ├── sell-through-weekly.bas  # AutoTask — Monday 08:00
│   ├── low-stock-monitor.bas    # AutoTask — daily 07:30, Tasks + WhatsApp
│   ├── social-queue-draft.bas   # AutoTask — Friday 16:00, drafts only
│   ├── social-queue.bas         # chat tool: list drafts waiting for approval
│   ├── approve-post.bas         # chat tool: the human approval gate
│   └── start.bas                # tool associations + the demo buttons
└── clothing-retailer.gbot/
    ├── config.csv
    ├── PROMPT-WEB.md            # without a PROMPT file the bot silently falls
    └── PROMPT-WHATSAPP.md       # back to the generic prompt
```

## The AutoTasks

| Key result | Program | Schedule (held by the run) | Value a checkpoint writes |
|---|---|---|---|
| Summer collection sell-through | `tool:sell-through-weekly` | `0 8 * * 1` | sell-through % of the season buy |
| Low-stock alerts resolved same day | `tool:low-stock-monitor` | `30 7 * * *` | share of closed alerts closed the day they opened |
| Approved campaign posts | `tool:social-queue-draft` | `0 16 * * 5` | approved posts for the season (moved by a human approval) |

The other key results of the pack — full-price units, stock cover days, campaign
reach, WhatsApp response rate — carry **no** AutoTask on purpose: they are the
`✋ Manual` half of the demo, filed with the **Check in** button on the key
result.

## Acceptance boundary

The repository-level contract is intentionally narrower than the live-org
demo. It is checked with:

```bash
cargo test --locked -p botsampledata --lib goals_pack
```

That check proves the pack is structurally valid, idempotent, that the stored
template shape can be decoded/applied, that each bound `.bas` program is
present, associated in `start.bas`, and accepted by the BASIC front end, and
that the pack's displayed numbers are re-derived from the rows `seed-demo.bas`
writes. It does **not** claim that a fresh organization has completed the full
week:

| Acceptance item | Repository proof | Live UAT required |
|---|---|---|
| Seeded objectives, units and template | `validate_pack` plus seed tests | Fresh-org Goals screen |
| AutoTask bindings and schedules | `validate_programs` and compiler-front-end tests | Approved runs and cron/time-travel trigger |
| All four metric paths update | Data/program source contracts | One full simulated week |
| Failure and recovery path | Program source is present | Two failures, auto-pause, alert and human task |
| Correct Goals icons/links and i18n | Not covered by this crate | Browser UAT with Retail/POS entities |

Until the live columns are exercised, #3229 should remain open even when the
offline command is green. The first two live columns are also blocked in code
today, not just in the browser: see
[Known live blockers](#known-live-blockers-verified-in-code).

These three rows are also declared in the seed crate
(`botserver/crates/botsampledata/src/db/goals_pack/programs.rs`) so the pack can
be checked without a database: `validate_programs` refuses the seed unless every
launch focus has exactly one program, the key result it writes exists, and the
cron matches the cadence the key result announces. The offline test
`goals_pack::programs_tests` (`cargo test -p botsampledata --lib goals_pack`)
parses every `.bas` here through the `botbasic_compiler` front end and asserts
each bound program ships and is associated in `start.bas`.

Two design notes that are not obvious:

- **The schedule lives on the run, never in the program.** A `SET SCHEDULE` inside
  these files would add a second scheduler competing with the goal run (#3225).
- **The monitor is bound to a forward-scored key result.** A goal run marks
  itself complete when `value >= target`; an *inverse* key result (hours at zero,
  target 0) would therefore close the run at its first successful checkpoint.
  Hours at zero stay a human/BI reading; the automation reports the same-day
  resolution rate, which is forward-scored.

## 5-minute demo script

One browser window with the chat open, a second tab on the Goals app. Everything
below is what you click or type — nothing is implied.

**0 · Preconditions (once, before the audience).** A fresh org with the sample
data seeded (`botsampledata`) and this template staged into the bot's work tree.
Chat opens at `http://localhost:3000/clothing-retailer`.

> **Read [Known live blockers](#known-live-blockers-verified-in-code) first.**
> Steps 4, 6 and 8 create a run through `POST /api/goals/runs`, and that
> endpoint stores `program_ref` *without* the program fingerprint the execute
> gate demands. On a build without that fix the run is refused with
> `program_stale` on every tick, so steps 5–8 show a paused run instead of a
> check-in. The script is the target state; the blockers section is the gap.

Set the two shell variables the API steps use (browser console, then the shell):

```bash
# browser console on the chat page:
#   localStorage.getItem('gb-access-token')
TOKEN='…'
API=http://localhost:8080
AUTH="Authorization: Bearer $TOKEN"
```

**1 · The conversation starts the season (45 s).** In chat, click the
**Seed the demo season** chip. The reply reports the buy, the units sold and the
three sizes at or below their reorder point. This is the only data step:
`seed-demo` is idempotent, so pressing it twice resets instead of duplicating.

The numbers the audience sees are the same ones the goal pack displays, and the
offline test re-derives them from this file: 1,202 bought, 505 sold (42.0 %),
436 at full price, 697 on hand (58 days of cover), three sizes at or below the
reorder point, and zero alerts and zero approved posts before the first run.

**2 · Objective and key results (60 s).** Open `http://localhost:3000/goals` on
the **Dashboard** view:

- the objective *"Sell through 80% of the summer collection before end of
  season"* with its three sell-through key results;
- the aligned *Zero stock-outs on the top-20 SKUs* department objective and
  *Reach 25,000 shoppers with the summer WhatsApp campaign* team objective,
  each with its own three key results;
- every key result carries the **Manual** badge — nothing runs yet. That is the
  "before" picture.

Click **Templates** in the view toggle → the *"Clothing retailer: sell-through
season"* card → **Apply**. The dialog reads *"Apply to period …"*; confirm. A new
objective appears with the same shape, which is how the next season starts.

**3 · File one human check-in (30 s).** Back on the Dashboard, open the
sell-through objective and press **Check in** on *Full-price units sold*. Type
the number the owner read off the POS, pick a confidence, **Save**. The key
result keeps the `✋` **Manual** badge and the check-in is stamped as human —
that difference is the point of the next step.

**4 · Approve one AutoTask (45 s).** The approval is a run bound to a key result.
Resolve the ids, then create the run:

```bash
OBJ=$(curl -s "$API/api/goals/objectives" -H "$AUTH" | python3 -c \
  "import sys,json;print([o['id'] for o in json.load(sys.stdin) if 'Sell through' in o['title']][0])")
KR=$(curl -s "$API/api/goals/objectives/$OBJ/key-results" -H "$AUTH" | python3 -c \
  "import sys,json;print([k['id'] for k in json.load(sys.stdin) if 'sell-through' in k['title'].lower()][0])")

curl -s -X POST "$API/api/goals/runs" -H "$AUTH" -H "Content-Type: application/json" -d "{
  \"objective_id\": \"$OBJ\",
  \"key_result_id\": \"$KR\",
  \"program_ref\": \"tool:sell-through-weekly\",
  \"auto_check_in\": true,
  \"schedule_mode\": \"cron\",
  \"cron\": \"*/2 * * * *\",
  \"cron_tz\": \"America/Sao_Paulo\",
  \"max_failures\": 3
}"
```

Say what it means while it returns: the run executes `sell-through-weekly.bas`
from the bot's git-owned `.gbdialog`, writes its own check-in (`source=auto`) and
keeps a failure budget of 3. `*/2 * * * *` is the on-camera cadence; the
production cadence is `0 8 * * 1` (step 6). Keep the returned run id.

> **Blocked today** — see [known live blockers](#known-live-blockers-verified-in-code).
> The Runs API does not record the program fingerprint, so this run is refused
> with `program_stale` at every tick. On a build without the fix, show that
> refusal as the failure path and skip to step 7: the point of the demo (nothing
> runs unapproved) still lands.

**5 · The Monday run (60 s).** Goals → **Runs**: the new card appears with a
**Running** badge and *checkpoints 0*. Within two minutes the runner ticks on its
own — the card moves to *checkpoints 1*, *value* shows the sell-through
percentage and *Last output* carries the report the program returned. Open the
key result: the check-in is there and marked automatic. Its badge is now
**Running** instead of `✋ Manual`. *(Requires the binding fix above; without it
the card shows `checkpoints 1` and `program_stale` instead.)*

**6 · Lock the cadence to Monday 08:00 (30 s).** A run's schedule cannot be
edited while it runs, and stopping a run ends its background loop, so the
production run is a new run. Click **Stop** on the demo card, then:

```bash
curl -s -X POST "$API/api/goals/runs" -H "$AUTH" -H "Content-Type: application/json" -d "{
  \"objective_id\": \"$OBJ\",
  \"key_result_id\": \"$KR\",
  \"program_ref\": \"tool:sell-through-weekly\",
  \"auto_check_in\": true,
  \"schedule_mode\": \"cron\",
  \"cron\": \"0 8 * * 1\",
  \"cron_tz\": \"America/Sao_Paulo\",
  \"max_failures\": 3
}"
```

The Runs view now lists the stopped demo run beside the running Monday run, and
the check-in history stays attached to the key result.

**7 · Failure week (60 s).** Resolve the restock ids and create a run that points
at a program the repo does not have:

```bash
OBJ_R=$(curl -s "$API/api/goals/objectives" -H "$AUTH" | python3 -c \
  "import sys,json;print([o['id'] for o in json.load(sys.stdin) if 'Zero stock-outs' in o['title']][0])")
KR_R=$(curl -s "$API/api/goals/objectives/$OBJ_R/key-results" -H "$AUTH" | python3 -c \
  "import sys,json;print([k['id'] for k in json.load(sys.stdin) if 'same day' in k['title'].lower()][0])")

curl -s -X POST "$API/api/goals/runs" -H "$AUTH" -H "Content-Type: application/json" -d "{
  \"objective_id\": \"$OBJ_R\",
  \"key_result_id\": \"$KR_R\",
  \"program_ref\": \"tool:low-stock-monitor-next\",
  \"interval_seconds\": 5,
  \"max_failures\": 3
}"
```

`tool:low-stock-monitor-next` is the copy you deploy before the bot has pulled
it — the exact production failure `program_missing`. Every five seconds a
checkpoint fails; the card counts *Failures: 1*, *2*, *3* and then flips to
**Paused** with *"Paused after repeated failures"*. That is the failure policy
(#3225/#3226): the schedule is the backoff, the budget bounds the retries, and a
human gets the decision — nothing retries forever.

**8 · Recovery (30 s).** Create the run again with the real program:

```bash
curl -s -X POST "$API/api/goals/runs" -H "$AUTH" -H "Content-Type: application/json" -d "{
  \"objective_id\": \"$OBJ_R\",
  \"key_result_id\": \"$KR_R\",
  \"program_ref\": \"tool:low-stock-monitor\",
  \"interval_seconds\": 5,
  \"max_failures\": 3
}"
```

(`interval_seconds: 5` is the on-camera cadence; the production run uses
`"schedule_mode": "cron"` with `"cron": "30 7 * * *"`.)

On its first tick the monitor opens one restock Task for each size at or below
its reorder point, reports `0%` same-day resolution (nothing has been resolved
yet), and messages the store owner on WhatsApp when the season row carries a
phone. Restock a size — raise its `on_hand` above the reorder point in `seed-demo.bas`
and run that tool again — then tick once more: the monitor closes the alert and
the same-day ratio moves. The paused card from step 7 stays in the list as the audit trail.

> **Blocked today** — this recovery run hits the same fingerprint gate as step 4.
> Until the Runs API binds the program, the recovery that can be shown is the
> **tool chip**: press **Check low stock now** in chat, which runs
> `low-stock-monitor` through the ordinary tool path (no goal run, no
> fingerprint) and produces the restock tasks, the WhatsApp status and the
> same-day ratio. The check-in then needs the Goals **Check in** button.

That is the whole story: objective → key results → one approved AutoTask →
scheduled work → a failure that pauses instead of spinning → recovery, with the
human check-ins visibly separate from the automatic ones.

## Known live blockers (verified in code)

Two gaps sit outside this folder and both stop the demo stage rather than the
programs. They are stated here so nobody reads a green offline test as a green
demo.

1. **A run created through the Runs API cannot execute any program.** An
   execution is gated on the approved revision's fingerprint:
   `program_content_hash` must match the authored `.bas`
   (`botserver/src/main_module/routes/goal_runs/work.rs:99` and `:104`), and
   `NULL` is fail-closed by design (migration
   `6.9.31-goal-run-program-fingerprint`: *"legacy runs must be rebound before
   they can execute a repository program"*). `POST /api/goals/runs` stores
   `program_ref` and nothing else
   (`goal_runs/handlers.rs:121`), while only the conversational approval writes
   the hash (`goal_runs/automation.rs:194`, `.bind(…binding.content_hash)` at
   `:207`). So a run pointing at `tool:sell-through-weekly` fails every
   checkpoint with `program_stale` until the two paths agree — either the Runs
   API binds the repo program's hash at creation, or an approval exists for a
   program that already ships.
2. **The approval path renames the program.** The approver derives the tool name
   from the key result title (`botautotask/src/program/authoring/mod.rs`,
   `ProgramDraft::name`), so approving this pack's body would commit
   `summer-collection-sell-through.bas`, not bind `sell-through-weekly.bas`.
   The pack's own programs therefore stay the shipped reference until blocker 1
   is resolved; nothing here can be bound through the authoring door as it
   stands.

Neither gap changes the material in this folder: every program is a plain
`.gbdialog` tool and the offline contract below is unaffected.

## What needs a running server

Everything above is runtime behaviour. Three coupling points to know before the
first live run, all outside this folder:

1. **Reads and writes resolve the same database.** `SAVE`/`UPDATE` prefer the
   bot's own database (`bot_database_manager().get_bot_pool`,
   `botbasic_data/src/keywords/data_operations/query_table_field.rs:102`) and
   `FIND` resolves the same pool through its `data_pool` helper
   (`botbasic_data/src/keywords/find.rs:31`), falling back to the server pool
   only when the bot has no tenant database. The regression test is
   `find_tests::find_and_save_resolve_the_same_bot_pool`.
2. **`FIND` caps the rows it returns.** The default is ten
   (`row_limit::DEFAULT_ROW_LIMIT`); a program that needs more appends the cap
   to the filter — `FIND "retail_sku", "season_name=… LIMIT 200"` — validated to
   `1..=1000` (`botbasic_data/src/keywords/row_limit.rs`). Every read here names
   its cap, because the season row count grows (`retail_alert` and `retail_post`
   with every run) and a silent ten-row truncation would miscount the ratio.
3. **This pack is not a `bots/` template, so the deploy endpoint cannot stage
   it.** `templates_source_dir()` resolves `work/templates` and falls back to
   `bottemplates/bots` (`bottemplates/src/storage.rs:9`), and
   `find_template_dir` walks that tree three levels deep (`:24`). The pack is
   committed one level up, at `bottemplates/clothing-retailer/`, so
   `POST /api/templates/deploy/:id` finds no source and no `app_templates` row
   is synced for it. Staging on a fresh org is therefore a copy of
   `clothing-retailer.gbai/` into `{work}/{org}.gborg/{bot}.gbai/`, or a
   botserver change that also walks the pack root; the goal tree itself is
   seeded by `botsampledata` either way.

Also runtime-only: the WhatsApp leg (`BROADCAST … TO`) needs a phone in the
season row **and** WhatsApp configured for the org. Without either, the monitor
reports `skipped (no owner phone in the season row)` and still opens the restock
tasks — a missing provider never costs the store its restock work.

## Keywords used

Every keyword below is registered in this build; these files use only these.

| Keyword | Registered at |
|---|---|
| `FIND "table", "key=value"` (append `LIMIT n` for more than ten rows) | `botbasic_data/src/keywords/find.rs:115` |
| `SAVE "table", #{…}` (upsert when the map carries `id`) | `botbasic_data/src/keywords/data_operations/query_table_field.rs:91` |
| `UPDATE "table", "id=…", #{…}` (bare value; the engine quotes it) | `botbasic_data/src/keywords/data_operations/query_table_field.rs:238` |
| `CREATE_TASK title, assignee, due, project` | `botbasic_system/src/keywords/create_task.rs:15` |
| `BROADCAST text TO [recipient]` | `botbasic_comms/src/keywords/universal_messaging/register_universal_messaging.rs:192` |
| `TALK`, `PRINT` | `botbasic_core/src/keywords/hearing/talk.rs:129`, `botbasic_core/src/keywords/print.rs:10` |
| `ADD SUGGESTION TOOL "x" AS "label"`, `CLEAR SUGGESTIONS` | `botbasic_comms/src/keywords/add_suggestion/registration.rs:89` and `:13` |
| `USE TOOL "x"` | `botbasic_ai/src/keywords/use_tool.rs:43` (function form `:89`) |
| `THROW("…")` | `botbasic_core/src/keywords/errors/mod.rs:29` |
| `COUNT`, `VAL`, `STR`, `CDBL`, `CINT` | `botbasic_core/src/keywords/arrays/mod.rs:46`, `validation/str_val.rs:47`, `:55`, `:76`, `:64` |
| `LEFT`, `INSTR` | `botbasic_core/src/keywords/string_functions.rs:168`, `:8` |
| `ROUND`, `NOW_STR`, `DATEADD`, `DATEDIFF` | `math/round.rs:8`, `datetime/now.rs:117`, `datetime/dateadd.rs:10`, `:27` |
| `FOR EACH … NEXT`, `IF … THEN` | `botbasic_compiler/src/syntax_transforms/convert_multiword_keywords.rs:95`, `convert_if_then_syntax.rs:33` |

Conventions these files follow, because the engine requires them:

- **`CREATE TASK` is not the 4-argument keyword.** The multiword rewriter accepts
  exactly one argument for `CREATE TASK`, so the programs call the registered
  `CREATE_TASK(title, assignee, due, project)` form with `()` as the project.
- **Rhai does not mix integers and floats.** `VAL` returns a float, so a rounded
  result goes back through `CDBL`/`CINT` before it is divided or stored — and a
  value written to an INTEGER column is an `CINT`, or PostgreSQL rejects `'7.0'`.
- **A map literal stays on one line.** The rewriter is line-based, so a `#{…}`
  split across lines is corrupted. Ids are natural keys, which also makes `SAVE`
  an upsert.
- **An `UPDATE` filter passes a bare value.** `execute_update` parses
  `column=value` and wraps the value in SQL quotes itself
  (`execute_filter::parse_filter_clause`), so `id='…'` becomes `id = '''…'''`
  and updates no row — the pack uses `"id=" + STR(id)`.
- **No `BEGIN SYSTEM PROMPT` in `.bas`.** Only `BEGIN TALK`/`BEGIN MAIL` are
  converted; the assistant instructions live in `.gbot/PROMPT-*.md`.

## Labels and i18n

The five chips in `start.bas` carry authored English labels, not `bot-suggest-*`
catalogue keys. `resolve_label` keeps a string the catalogue does not define
exactly as authored (`botbasic_comms/src/keywords/add_suggestion/labels.rs:45`),
so the chips work today but do not follow the session locale. Making them
translatable is a `botlib/locales/<locale>/bot-templates.ftl` change outside this
folder — one `bot-suggest-*` key per chip, then swap the literal in `start.bas`:

| Tool chip | Label today | Catalogue key to add |
|---|---|---|
| `seed-demo` | Seed the demo season | `bot-suggest-clothing-seed-the-demo-season` |
| `sell-through-weekly` | Run the Monday check-in | `bot-suggest-clothing-run-the-monday-check-in` |
| `low-stock-monitor` | Check low stock now | `bot-suggest-clothing-check-low-stock-now` |
| `social-queue-draft` | Draft this week's social queue | `bot-suggest-clothing-draft-the-social-queue` |
| `social-queue` | Show the social queue | `bot-suggest-clothing-show-the-social-queue` |

`TALK` bodies and the two prompts stay in English on purpose: business content is
authored per template. The runtime appends the response-language contract to
whatever prompt it resolved (`botserver/src/core/bot/ws/prompt.rs`), so the
assistant still answers a Portuguese or Japanese owner in their own language
while the template keeps one source language.

## Renaming the season

`season_name = "Summer 2027"` is the single literal to change, and it appears in
six programs (`seed-demo`, `sell-through-weekly`, `low-stock-monitor`,
`social-queue-draft`, `social-queue`, `approve-post`). Rows written under the old
name stay readable — they are keyed by the name that wrote them.
