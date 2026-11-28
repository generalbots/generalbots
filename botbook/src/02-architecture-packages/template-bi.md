# Business Intelligence Template (bi.gbai) 🟡 BETA

`bi.gbai` is a starter bot for scheduled reports with charts and per-customer delivery.

## What it ships

| Concern | Source |
|---|---|
| Feature list | `bottemplates/bots/core/bi.gbai/README.md` |
| Role scripts | `bi.gbdialog/bi-admin.bas`, `bi.gbdialog/bi-user.bas` |

The README names scheduled reporting, monthly time-series charts, category breakdowns, per-customer reports and multi-channel delivery. The two scripts separate the administrator and user views.

## Flow

```
schedule → bi-admin.bas generates report → bi-user.bas presents it → chat / email delivery
```

## Limits

| Claim | Status |
|---|---|
| Report schedules, chart libraries or delivery addresses | Not asserted; they are template configuration. |
| Live data source | Not asserted; connect your own data before use. |

## Related

- [BASIC Reference](../04-basic-scripting/README.md) — scheduling keywords.
- [Platform Analytics Template](./template-analytics.md) — conversational metrics.
- [Sales CRM Template](./template-crm.md) — business-domain example.
- [Template Samples](./template-samples.md) — example conversations.
- [Bot Templates](./templates.md) — full inventory.
