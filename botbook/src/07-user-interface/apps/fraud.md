# Fraud 🟡 PREVIEW - Anti-Fraud Engine

> **Transaction fraud detection**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/fraud-screen.svg" alt="Fraud Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Fraud is the anti-fraud detection engine in General Bots Suite. The page has
four tabs — **Transactions**, **Rules**, **Blocklist** and **Reports** — and a
review queue above the transactions table. It scores new or existing events
against active branch rules, active blocklist entries and velocity counters,
persists each assessment as a fraud event, and lets a reviewer record an
approve, block or dismiss decision against an event (`botui/ui/suite/fraud/`,
`botserver/crates/botfraud/src/`).

The server surface resolves an authenticated caller and scopes every query to
the caller's branch. Missing or unverifiable credentials answer `401
unauthorized`. Callers whose roles are only `viewer`, `read_only`, `readonly` or
`guest` may read data but receive `403 permission_denied` (localized **You do
not have permission to change fraud data.**) on writes. Error bodies use
`{success: false, error: code, message}` and the UI maps them to the copy in
`botlib/locales/en/fraud-app.ftl`.

---

## Transaction analysis and scoring

### Analyzing a transaction

**Analyze transaction** opens a modal with amount, currency (BRL, USD or EUR),
and optional email, IP address and two-letter country code. Amount must be a
positive number; the UI shows **Enter a positive amount.** otherwise. **Analyze**
posts JSON to `POST /api/fraud/transactions`; success displays **Risk score
{score} — action: {action}** with the localized action label (Allow, Flag,
Review or Block), toasts **Transaction analyzed**, and reloads all tables.

On the server `POST /api/fraud/transactions`:

- accepts `amount` as a number or numeric string, or `details.amount`, in the
  range greater than 0 and up to 1,000,000,000; `currency` defaults to `BRL`
  and must be a three-letter code;
- merges `amount`, `currency` and non-empty string fields `ip`, `email`,
  `phone`, `cpf`, `cnpj`, `card_bin`, `device` and `country` into the event
  details (other keys are ignored); `event_type` and `entity_type` default to
  `transaction`, and an optional `user_id` must be a UUID;
- runs the fraud engine against the caller's branch, maps the resulting action
  to a transaction status (`allow` → `approved`, `block` → `blocked`, any other
  action → `review`) and inserts the transaction with score, risk level,
  action, triggered rules and currency.

`POST /api/fraud/assess` runs the same engine for an arbitrary
`{event_type, entity_type, entity_id, details}` payload and returns the
assessment; `branch_id` in the payload is not used for scoping.

### How the score is produced

The engine (`engine.rs`, `scoring.rs`, `rules.rs`) performs these steps:

1. Loads active rules for the branch and evaluates each condition object
   `{field, op, value}`. Supported operators are `>`, `<`, `==`, `!=`, `in`
   and `contains`; a missing field or malformed condition never matches.
2. Adds each matched rule's severity weight: `critical` 40, `high` 25,
   `medium` 15, `low` 5, unknown 10.
3. Checks the active blocklist (unexpired or no expiry) for trimmed,
   case-insensitive matches in `ip`, `email`, `phone`, `cpf`, `cnpj`,
   `card_bin` or `device`. A hit records `blocklist_match` and makes the score
   100.
4. Counts earlier events in the last hour for the same branch, `event_type` and
   trimmed `ip` or `email` identifier; more than 10 records
   `velocity_threshold` and adds 30.
5. Clamps the total to 0–100 and classifies it:

| Score / condition | Risk level | Action |
|---|---|---|
| Below 30 | `low` | `allow` |
| 30–59 | `medium` | `flag` |
| 60–79 | `high` | `review` |
| 80 or more, or a blocklist/block-rule hit | `critical` | `block` |

6. Applies explicit matched rule actions without downgrading the classification:
   `block` forces `critical`/`block`; `review` raises an allow/flag to `review`
   and raises low/medium risk to high; `flag` raises allow to `flag` and raises
   low to medium.

Each assessment persists a `fraud_events` row with the score, level, triggered
rule names, action and details, and inserts velocity rows for non-empty `ip`
and `email` details. A storage failure returns an error instead of degrading to
an invented allow decision.

The **Transactions** table lists the branch's latest 500 transactions with ID,
value and currency, risk bar/score, status (**Approved**, **Review** or
**Blocked**, with `allow` grouped as approved and `block` as blocked) and date.
The status filter applies the same grouping. The stat cards are labelled
Blocked Today, Review Queue, False Positive Rate and Transactions Analyzed; the
browser computes them from the loaded rows (blocked/review counts, false
positive transactions divided by total transactions, and total transactions).

---

## Reviewing flagged events

The review queue reads `GET /api/fraud/events` (latest 100 branch events, newest
first). An event stays in the queue when its `review_decision` is not `approve`
or `dismiss`; a `block` decision remains for audit. Before any decision, flag,
review and block events are queueable. The queue count reads **{count} awaiting
review** or **Nothing awaiting review**, and an empty queue reads **No flagged
transactions.**

Selecting an item shows the evidence pane with rule triggered, rule version
(shown as Unavailable when the server response carries none), flagged time,
risk score, action taken, the last decision reason and a decision-history entry
from the browser conflict cache. The pane explicitly states: **Only the documented
rule and decision context are shown here. Personal and financial details stay
in the transaction record.**

A reviewer with write access records a required reason and chooses one of three
decisions; the consequence hint is shown before confirming:

| Decision | Consequence | Persisted result |
|---|---|---|
| **Approve** | Releases the transaction; it leaves the review queue. | Event decision `approve`; linked transaction status `approved`, `action_taken = allow`, `false_positive = false` |
| **Block** | Blocks the transaction and keeps it in the queue for audit. | Event decision `block`; linked transaction status `blocked`, `action_taken = block`, `false_positive = false` |
| **Dismiss** | Closes the review as a false positive and records the reason. | Event decision `dismiss`; linked transaction status `approved`, `action_taken = allow`, `false_positive = true` |

The browser posts `{decision, reason, base_revision}` to
`POST /api/fraud/events/:id/review`. Decisions are `approve`, `block` or
`dismiss`; the reason is required and limited to 2000 characters. The server
checks `base_revision` against the stored revision, increments
`review_revision`, updates the event and its linked transaction, and returns
the new revision and transaction status. A stale revision or concurrent update
answers `409 review_conflict` (**Another reviewer changed this decision.
Reload before acting again.**). A missing event answers `404`. Read-only roles
see **This review is read-only for your role.** and no decision controls.

Loading and empty states use the shared suite state renderer: requests in
flight show skeletons; an empty collection names what is missing; the status
filter with no matches shows **No matching results** and **Clear filters**; a
denied request shows **You do not have permission to view this fraud data.**
with **Try again**. Retrying repeats only the failed feed's own loader. A
failed review-queue load keeps any already loaded rows under a **Signals
unavailable** banner with **Try again**.

The embedded assistant in the transactions panel is attached to the review
stage with a generic review-procedure prompt; no scripted chat commands are
implemented.

---

## Fraud rules

The **Rules** table lists branch rules with name, condition, action, priority
and an active toggle. Toggling calls `PUT /api/fraud/rules/:id`, which flips
`is_active` and returns `404` if the rule is not in the branch. There is no
edit, delete or rule-testing endpoint, and no historical-data test action.

**+ New Rule** opens a builder with rule name, field, operator (`>` greater
than, `<` less than, `==` equals, `!=` not equal, `in` in list, `contains`),
value, action (Flag, Block or Review) and priority (Low, Medium or High). The
browser validates the value for the operator (`in` splits a comma list; `>` and
`<` require a number), then posts to `POST /api/fraud/rules` with
`rule_type = threshold` for `>`/`<` and `custom` otherwise, condition
`{field, op, value}`, and priority as `severity`.

Server validation (`validation.rs`) accepts rule types `threshold`, `velocity`,
`geography`, `device`, `composite` or `custom` (default `custom`), actions
`flag`, `review` or `block`, and severities `low`, `medium`, `high` or
`critical` (default `medium`). Rule names are required and at most 200
characters. Conditions accept either the structured object or one legacy
single-expression string such as `amount > 10000`; compound expressions such as
`amount > 10000 AND country != 'BR'` are refused. Invalid fields return `400`
codes mapped to **Check the rule name, condition, action and priority.** or
**Check the rule condition fields.** Lists are ordered by severity descending
then name. The sample fixture's third rule uses the API severity `critical`,
which the current builder does not offer as an option.

---

## Blocklist

The **Blocklist** table lists type, value, reason, created time and a remove
button. **+ Add** opens a modal with type (Email, Phone or IP), value and
reason. Adding posts `{block_type, block_value, reason}` to
`POST /api/fraud/blocklist`; removing calls `DELETE /api/fraud/blocklist/:id`
and `404` answers **This record is no longer available.**

The server accepts block types `email`, `phone`, `ip`, `cpf`, `cnpj`,
`card_bin` and `device`; the value is required and at most 255 characters;
`expires_in_hours`, when supplied through the API, must be between 1 and 8,760
(one year). Adding a value that is already active on the branch for the same
type (case-insensitive) returns `409 duplicate_blocklist` (**This value is
already on the blocklist.**). Invalid type/value returns **Check the blocklist
type and value.** The current dialog does not expose expiry, and there is no
bulk CSV import endpoint or control.

---

## Fraud reports and false positives

The current server does not store or generate reports. `GET /api/fraud/reports`
answers `{items: [], available: false, reason: "report_storage_unavailable",
branch_id}` and `POST /api/fraud/reports` answers `501` with
`error: "report_generation_unavailable"`. The page renders the Generate Report
button disabled with the title **Report generation is unavailable in this
build** and the report container shows that same unavailable message. The
renderer and CSV download code still support a server that reports
`available: true`: rows would show period, transactions, blocked, review and
false-positive rate; a failed refresh would label the previous list stale; and
Download would re-read the report catalogue before building the CSV, reporting
**No report data available** if the row disappeared or **Error downloading
report** if the catalogue cannot be read. No report list, trend or
false-positive report endpoints are mounted.

False-positive recording happens through the **Dismiss** review decision
(`false_positive = true`). `GET /api/fraud/stats` returns counters for total
events, blocked events, flagged events, reviewed events, high/critical risk
events, active rules, false-positive transactions and pending-review events.
Rule tuning, trend analysis and a feedback loop based on false positives are
not implemented.

---

## Keyboard and dialogs

Only `Escape` has a keyboard behaviour: it closes an open fraud dialog (as do
the close button and a backdrop click). No other keyboard shortcuts are
implemented.

---

## Sample fixture

The transaction, rule, event, blocklist, stats, assessment and review
handlers call `prepare_branch`, which ensures the Fraud schema and, only when
the branch is the dedicated sample branch
(`70000000-0000-0000-0000-000000000003`), seeds a deterministic fixture once
(`fixtures.rs`). A marker on the dismissed false-positive event makes reruns
return without inserting duplicates; real tenants are never seeded. The fixture
uses reserved `.invalid` mail domains and the documentation IP `198.51.100.23`:

- **3 rules:** High-value transaction (`threshold`, `amount > 5000`, action
  `review`, severity `high`); Suspicious country (`geography`, `country in
  ["XX","YU"]`, action `flag`, severity `medium`); Blocked email domain
  (`custom`, `email contains "@fraud.invalid"`, action `block`, severity
  `critical`).
- **2 blocklist entries:** email `blocked@fraud.invalid` (no expiry) and IP
  `198.51.100.23` (expires 30 days after seeding).
- **4 transactions:** 42.50 BRL approved/low score 5 (allow); 350 BRL
  review/medium score 45 (flag, Suspicious country); 8,500 BRL blocked/critical
  score 90 (block, High-value transaction + Blocked email domain); 120 BRL
  approved/medium score 35, false positive (allow, Suspicious country).
- **3 events:** the medium and high pending events, plus a dismissed
  false-positive event with reason **Verified with the customer** and revision
  1.

---

## API Reference

Routes mounted by `botserver/crates/botfraud/src/handlers/routes.rs`:

| Endpoint | Method | Description |
|---|---|---|
| `/api/fraud/assess` | POST | Validate and score an event, persisting the event and velocity rows |
| `/api/fraud/transactions` | GET, POST | List the latest 500 branch transactions or analyze and persist a transaction |
| `/api/fraud/rules` | GET, POST | List branch rules or create a validated rule |
| `/api/fraud/rules/:id` | PUT | Toggle a rule's active flag |
| `/api/fraud/events` | GET | List the latest 100 branch fraud events |
| `/api/fraud/events/:id/review` | POST | Persist a review decision with an optimistic revision check |
| `/api/fraud/blocklist` | GET, POST | List or add blocklist entries |
| `/api/fraud/blocklist/:id` | DELETE | Remove a blocklist entry |
| `/api/fraud/stats` | GET | Fraud statistics counters |
| `/api/fraud/reports` | GET, POST | Report catalogue (`available: false`) or typed `501` generation refusal |

There are no per-id transaction routes, approve/block transaction routes, rule
test routes, blocklist import route, or report stats/trends/false-positives
routes.

---

## Related Pages

- [Admin](./admin.md) — Regulatory compliance and data governance
- [Billing](./billing.md) — Payment data feeds fraud detection
- [Analytics](./analytics.md) — Fraud dashboards and visualizations
- [Database](../../12-ecosystem-reference/dev-tools/database.md) — Direct access to transaction data
