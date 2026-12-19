# Banking 🟡 PREVIEW - Financial Reconciliation

> **Transaction matching & reconciliation**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/banking-screen.svg" alt="Banking Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Banking is a financial reconciliation system within General Bots Suite. Connect to banking platforms, import transactions, match them with internal records, and generate reconciliation reports. Banking automates the matching process while providing manual override for complex cases.

---

## Features

### Transactions

| Action | Description |
|--------|-------------|
| **List** | View all transactions |
| **Filter** | By date, amount, status, or type |
| **Search** | Full-text search across fields |
| **Sort** | Order by any column |
| **Details** | View transaction details |

### Platforms

| Action | Description |
|--------|-------------|
| **Connect** | Link banking accounts |
| **Configure** | Set import rules |
| **Sync** | Manual data synchronization |
| **Status** | Monitor connection health |
| **Disconnect** | Remove platform connection |

### Reconciliation

| Feature | Description |
|---------|-------------|
| **Auto-Match** | AI-powered transaction matching |
| **Manual Match** | Override or confirm matches |
| **Rules** | Define matching rules |
| **Exceptions** | Handle unmatched transactions |
| **History** | View reconciliation history |

### Reports

| Report | Description |
|--------|-------------|
| **Summary** | Reconciliation overview |
| **Detailed** | Transaction-level breakdown |
| **Discrepancies** | Unmatched transactions |
| **Export** | Download as PDF or Excel |
| **Schedule** | Automated report generation |

### Matching Rules

| Rule Type | Description |
|-----------|-------------|
| **Exact Match** | Amount and reference match |
| **Fuzzy Match** | Similar amount with tolerance |
| **Date Range** | Match within time window |
| **Reference** | Match by invoice or reference |
| **Manual** | User-assigned matches |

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

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `G` then `T` | Go to Transactions |
| `G` then `R` | Go to Reconciliation |
| `G` then `P` | Go to Platforms |
| `A` | Auto-match all |
| `M` | Manual match selected |
| `/` | Focus search |
| `Ctrl+F` | Advanced filter |
| `Esc` | Close details |

---

## Banking via Chat

### Viewing Transactions

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Show unmatched transactions</p>
      <div class="wa-time">15:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>💳 Unmatched Transactions (12):</p>
      <p>📊 Total: R$ 45,230.00</p>
      <p>1. Invoice #1001 - R$ 1,250.00</p>
      <p>2. Invoice #1002 - R$ 3,400.00</p>
      <p>3. Transfer Ref: TXF-456 - R$ 8,900.00</p>
      <p>... and 9 more</p>
      <div class="wa-time">15:00</div>
    </div>
  </div>
</div>

### Running Reconciliation

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Run reconciliation</p>
      <div class="wa-time">15:05</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>🔄 Reconciliation Started</p>
      <p>📊 Processing 156 transactions</p>
      <p>🤖 Auto-matching in progress...</p>
      <p>✅ 142 matched (91%)</p>
      <p>⚠️ 14 exceptions flagged</p>
      <p>📋 Report generated</p>
      <div class="wa-time">15:05</div>
    </div>
  </div>
</div>

---

## API Reference

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/banking/transactions` | GET, POST | List or create transactions |
| `/api/banking/platforms` | GET | List connected platforms |
| `/api/banking/platforms/:id/sync` | PUT | Sync platform data |
| `/api/banking/reconcile` | POST | Run reconciliation |
| `/api/banking/reconcile/pairs` | GET | List reconciliation candidates |
| `/api/banking/reconcile/match` | POST | Persist a manual match |
| `/api/banking/reconcile/matches` | GET | List persisted manual matches |
| `/api/banking/reports` | GET | List reports |

---

## Related Pages

- [Billing](billing.md) — Subscription and payments
- [Analytics](analytics.md) — Financial analytics
- [Dashboards](dashboards.md) — Real-time monitoring
- [Paper](paper.md) — Document management