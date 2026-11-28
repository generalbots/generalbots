# Sales CRM Template (crm.gbai) 🟡 BETA

`crm.gbai` is the full sales template covering leads, opportunities, accounts and activities.

## What it ships

| Concern | Source |
|---|---|
| Feature list | `bottemplates/bots/sales/crm.gbai/README.md` |
| Scripts | `crm.gbdialog/lead-management.bas`, `opportunity-management.bas`, `account-management.bas`, `activity-tracking.bas`, `crm-jobs.bas`, `tables.bas` and others |
| Supporting example | `sales/contacts.gbai`, `sales/sales-deals.gbai` |

The README names lead management, opportunity pipeline, account management, activity tracking, quotes, proposals, forecasting and email integration. `tables.bas` declares the schema and is parsed at compile time — never called with `CALL`.

## Flow

```
tables.bas → sync_bot_tables() → BASIC tool → CRM table → chat / scheduled job
```

## Limits

| Claim | Status |
|---|---|
| Table names and fields | Read `crm.gbdialog/tables.bas`; do not copy them from prose. |
| Forecasting models or probabilities | Not asserted; no numeric claim is stable enough to document here. |

## Related

- [BASIC Reference](../04-basic-scripting/README.md) — data keywords.
- [Platform Analytics Template](./template-analytics.md) — reporting variant.
- [CRM Contacts Template](./template-crm-contacts.md) — minimal contacts variant.
- [Marketing Automation Template](./template-marketing.md) — campaign variant.
- [Reminder Template](./template-reminder.md) — follow-up scheduling.
- [Template Samples](./template-samples.md) — example conversations.
- [Bot Templates](./templates.md) — full inventory.
