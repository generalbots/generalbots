# Banking 🟡 PREVIEW - Financial Reconciliation

> **Transaction matching & reconciliation**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/banking-screen.svg" alt="Banking Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Banking is a financial reconciliation system within General Bots Suite. The app is organised into eight tabs: **Transactions**, **Accounts**, **Platforms**, **Reconciliation**, **PIX & Transfers**, **Statements**, **Reports** and **Settings** (`botui/ui/suite/banking/banking.html`). Request failures map 401/403 responses to the localized permission message, and the UI includes the double-submit CSRF token when available (`modules/01_core.js`).

---

## Transactions and cash-flow import

The **Transactions** tab shows stat cards (total in, total out, net, pending reconcile, match rate), a search box, an account filter, a date range (7/30/90 days, month to date, year to date or custom), a summary card row and a table of the latest 500 branch transactions. Selecting **View** opens the transaction detail panel. Empty tables read **No transactions found**, or **No matches** when filters are active.

The **Import cash-flow CSV** control accepts a chosen CSV file and posts its rows to `POST /api/banking/imports/cashflow`; the file is never uploaded as multipart. The browser parser:

- detects comma, semicolon or tab delimiters and strips a UTF-8 BOM;
- requires a date column (`date`, `data` or `vencimento`) and an amount column (`amount` or `valor`);
- optionally reads description (`description`, `descricao`, `historico`, `lancamento`), type (`type`, `tipo`) and category (`category`, `categoria`);
- skips records with an empty date or amount before sending, and refuses a file without the required columns (**The CSV needs date and amount columns.**) or without usable rows (**The CSV has no valid data rows.**).

While importing it shows **Reading CSV file…** and **Importing cash-flow rows…**. Success reads **Imported {imported} rows for {period}.**; invalid rows returned by the server add **{count} invalid rows were skipped.** Errors use **Import failed: {reason}**.

On the server the importer accepts either explicit `rows` or a Drive `file_key` (resolved through the bot's Drive location), parses Brazilian or ISO dates and amounts, treats negative amounts or types containing `despesa`, `saida` or `debito` as expenses, and stores rows in `bank_transactions` with `reconciled = false` and provenance `cashflow_sheet`. Import is idempotent per period: the cleanup deletes only rows with that provenance and the `cashflow-import:{period}` marker for the resolved bot/branch before inserting the new rows. The import resolves the bot within the caller's branch when one is present.

The **Imported cash flow** panel below the table reads `GET /api/banking/diagnosis` and lists the branch/default-bot cash-flow detail (date, description, amount, category, reconciled) with a summary **{count} entries · net {net}**. The empty state is **No cash-flow rows imported yet.**; a failed load reads **Failed to load imported cash flow**.

The deterministic browser fixture `botui/ui/suite/banking/fixtures/sample-cashflow.csv` has the PT-BR header `data,historico,valor,tipo` and six rows (two `receita`, four `despesa`).

---

## Accounts, platforms and sync

**Accounts** lists bank accounts with balance, last verified sync, imported rows, sync state and status. **+ Add account** opens a dialog for bank (required), agency, account number, type (checking, savings or payment), balance and currency (default `BRL`). The server accepts an optional IANA reporting timezone on `POST /api/banking/accounts`; a blank value defaults to `UTC` and an unknown name is rejected with `invalid_reporting_timezone`. The dialog itself does not send a timezone field, so accounts added there use the default. **Sync all** calls `POST /api/banking/accounts/sync`; a row's **Sync** button calls `PUT /api/banking/accounts/:id/sync`. Sync outcomes are displayed as never synced, in progress, succeeded, failed, disconnected or unsupported, with a localized reason for known failure codes.

**Platforms** shows platform cards with status, last verified sync, last attempt, sync state, imported rows, order count, revenue and pending orders. **Sync now** calls `PUT /api/banking/platforms/:id/sync`; **View platform orders** opens the scoped order panel or explains that no scoped order view is exposed. The empty state is **No platforms configured**. Provider connection dialogs are not part of this app.

---

## Reconciliation

**Auto-Match** posts to `/api/banking/reconcile`. While running, the status line reads **Running reconciliation…**; on completion it shows **Reconciliation finished: {matched} matched, {unmatched} unmatched.**, updates the **Last run** value with the period and counts, and reloads candidates, stats and reports. Failures show **Auto-match failed: {reason}**.

**Manual Match** compares one selected bank item with one platform item in the side-by-side panel. The panel shows statement line, matching record, amounts, dates, currency, difference, source reference, review reason and reconciliation status. Confirmation is blocked when currencies differ, both sides are the same record, the candidate list is stale (older than five minutes) or the caller's roles do not include a decision role (`admin`, `owner`, `superadmin`, `super_admin`, `finance`, `accountant` or `controller`). Confirming posts `{bank_id, platform_id}` to `/api/banking/reconcile/match`; success clears the selection and reloads, and the persisted match remains after reload. `400` reports that two different records must be chosen, `401`/`403` reports no permission, `404` says a record disappeared, and `409` says the pair was already matched or one record is in use. **Reject match** clears the selection and states **Match rejected. No balance changed.**

Candidates come from `GET /api/banking/reconcile/pairs`. Review reasons displayed by the UI include **Exact reference match**, **Equal amount — review required**, **Multiple candidates — review required** and **Confirmed**. Persisted confirmed matches are available from `GET /api/banking/reconcile/matches`.

### Reporting timezone

Reconciliation windows convert the period start and end to local midnight in the account's reporting timezone; the window is start-inclusive and end-exclusive. A legacy or malformed stored timezone falls back to `UTC` instead of blocking every run for the branch. Account creation rejects an unknown IANA name, and the UI maps that `invalid_reporting_timezone` reason to **The account reporting timezone is invalid. Choose a valid IANA timezone.**

### Reconciliation rules

The **Settings** tab edits the branch's reconciliation settings with **Save settings** and **Reset**: auto-match tolerance in cents (0–100, default 1), date window in days (0–30, default 3), auto-approve amount under R$, notify on unmatched, and a webhook URL for sync events. Success toasts read **Settings saved** and **Settings reset to defaults**.

---

## PIX, statements and reports

**PIX & Transfers** lists PIX rows (date, direction, counterparty, key type, amount, status, end-to-end ID), validates that a recipient key is present and the amount is positive, and posts to `/api/banking/pix/transfer` or `/api/banking/pix/receive`. **Export history** downloads a CSV in the browser.

**Statements** lists generated account statements and offers **+ New statement** for an account, month period and text (UTF-8) format.

**Reports** lists report cards from `GET /api/banking/reports`. The endpoint combines legacy `banking_reports` metadata with up to 100 verified, completed reconciliation runs named **Reconciliation report {period}** (`kind = reconciliation`), and sorts the combined list newest first. Reconciliation cards show kind, generated time, matched and unmatched counts, and confirmed, suggested and unmatched amounts, plus a **Download** link. `GET /api/banking/reports/:id` returns a verified reconciliation run as a plain-text attachment named `reconciliation-report-{id}.txt`. A legacy metadata row with no artifact answers `410`; a missing or foreign-branch id answers `404`.

Report generation is not available in this build. The **Cash flow**, **P&L summary** and **Tax obligations** buttons are disabled with the note **Report generation is unavailable in this build**, and `POST /api/banking/reports/generate` answers `503` without creating a metadata row.

---

### Pluggy Open Finance Pilot (Brazilian Business Accounts)

Integrations → Explore → Banking includes a single **Pluggy** entry for
Brazilian business accounts. The setup flow discovers eligible institutions
(Banco do Brasil, Itaú, Bradesco, Santander and Nubank) and returns only
selected BRL business checking accounts; unsupported account types and
currencies stay disabled with an explicit limitation. Item, connector, consent
and account identifiers stay distinct, and the read-only scopes cover accounts,
balances and transactions only. The importer maps posted and pending BRL
entries, bank references, booking times, fees and Pix receipt identifiers into
the shared bank-feed ledger; importing never posts a Billing payment.

Only workspaces listed in `GB_PLUGGY_PILOT_WORKSPACES` (or
`PLUGGY_PILOT_WORKSPACES`) can use the pilot; an empty list denies every
workspace. **Production permissions are pending provider confirmation**: every
production matrix entry stays disabled with `production_permissions_pending`,
activation and sync reject production, and the UI labels sandbox and production
explicitly. **A sandbox fixture does not establish bank coverage.**

The partial-payment journey is covered offline by
`scripts/botcheck/tests/issue_4388_billing_review.rs` using the sanitized
fixture `scripts/botcheck/tests/fixtures/issue_4388/pluggy_partial_payment_journey.json`:
importing a duplicated BRL 600 credit and a distinct BRL 400 credit yields two
posted credits, and the Billing credit review child (#4389) previews and
confirms the BRL 600 credit as a partial payment (R$ 600 paid, R$ 400 due,
status `partial`) before the BRL 400 credit settles the remainder. Replaying a
confirmation is idempotent and no payment is posted during import.

---

## Sample fixture

When the dedicated sample branch (`70000000-0000-0000-0000-000000000003`) exists, the schema sync that runs on banking requests seeds a deterministic, idempotent sample fixture using `ON CONFLICT (id) DO NOTHING` (`botserver/crates/botbanking/src/sample.rs`): one checking account in `America/Sao_Paulo` with balance 1,374.68 BRL, one sample marketplace platform, default reconciliation settings, five posted/pending BRL transactions (including a matched pair), one statement, one confirmed manual match and one verified completed reconciliation run. Reruns do not duplicate rows and the fixture touches only the sample branch.

---

## API Reference

Routes mounted by `botserver/crates/botbanking/src/routes.rs`:

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/banking/transactions` | GET, POST | List the latest 500 branch transactions or create a pending one |
| `/api/banking/platforms` | GET | List platforms for the branch |
| `/api/banking/platforms/:id/sync` | PUT | Sync a platform |
| `/api/banking/reconcile` | POST | Run reconciliation |
| `/api/banking/reconcile/pairs` | GET | List reconciliation candidates |
| `/api/banking/reconcile/match` | POST | Persist a manual match |
| `/api/banking/reconcile/matches` | GET | List persisted confirmed matches |
| `/api/banking/reports` | GET | List legacy report metadata and verified reconciliation runs |
| `/api/banking/reports/:id` | GET | Download a verified reconciliation report; legacy metadata returns 410 |
| `/api/banking/reports/generate` | POST | Always returns 503: report generation is unavailable |
| `/api/banking/imports/cashflow` | POST | Import cash-flow rows or a Drive file key |
| `/api/banking/diagnosis` | GET | Branch cash-flow summary, detail and tax rates |
| `/api/banking/accounts` | GET, POST | List accounts or create one |
| `/api/banking/accounts/sync` | POST | Sync all accounts |
| `/api/banking/accounts/:id/sync` | PUT | Sync one account |
| `/api/banking/pix` | GET | List PIX transactions |
| `/api/banking/pix/transfer` | POST | Send a PIX transfer |
| `/api/banking/pix/receive` | POST | Receive via PIX |
| `/api/banking/pix/export` | GET | Export PIX history |
| `/api/banking/statements` | GET, POST | List or create account statements |
| `/api/banking/statements/:id/download` | GET | Download a statement |
| `/api/banking/settings` | GET, PUT | Read or save reconciliation settings |
| `/api/banking/settings/reset` | POST | Reset settings to defaults |
| `/api/banking/stats` | GET | Banking statistics |

---

## Related Pages

- [Billing](billing.md) — Subscription and payments
- [Analytics](analytics.md) — Financial analytics
- [Dashboards](dashboards.md) — Real-time monitoring
- [Paper](paper.md) — Document management
