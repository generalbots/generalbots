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

### Account statements

In **Statements**, choose an account and a closed UTC calendar month. A reconciled statement shows the bank's opening balance and the closing balance after posted activity for that month. Download the same balances and the bank export reference as a UTF-8 text file. Earlier records are marked **Legacy balance snapshot**.

Before generating a reconciled statement, a Banking administrator imports the complete monthly bank export with `POST /api/banking/statement-history`. Submit `account_id`, `period` in `YYYY-MM` format, `currency`, `source_reference`, `opening`, `closing` and `posted_entries`. Each entry has a unique `reference`, an RFC 3339 `booked_at` and a signed `amount`. Send amounts as decimal strings. The month starts at 00:00 UTC on its first day and ends immediately before the next month. Book a reversal at its own posting time with the opposite sign. Use an empty entries list for a bank-confirmed month with no activity.

Banking verifies that the posted activity reconciles the opening and closing balances. The same import can be retried with unchanged evidence. If the selected month lacks a complete import, ask an administrator to supply the bank records and try again.

### Matching Rules

| Rule Type | Description |
|-----------|-------------|
| **Exact Match** | Amount and reference match |
| **Fuzzy Match** | Similar amount with tolerance |
| **Date Range** | Match within time window |
| **Reference** | Match by invoice or reference |
| **Manual** | User-assigned matches |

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
| `/api/banking/statement-history` | POST | Import a complete account month as a Banking administrator |
| `/api/banking/statements` | GET, POST | List account statements or generate one from reconciled history |
| `/api/banking/statements/:id/download` | GET | Download the stored statement as UTF-8 text |

---

## Related Pages

- [Billing](billing.md) — Subscription and payments
- [Analytics](analytics.md) — Financial analytics
- [Dashboards](dashboards.md) — Real-time monitoring
- [Paper](paper.md) — Document management
