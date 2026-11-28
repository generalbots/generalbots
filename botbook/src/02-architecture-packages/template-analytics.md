# Platform Analytics Template (analytics.gbai) 🟡 BETA

`analytics.gbai` is a starter bot for platform metrics and conversational report generation.

## What it ships

| Concern | Source |
|---|---|
| Feature list | `bottemplates/bots/core/analytics.gbai/README.md` |
| Dialog scripts | `analytics.gbdialog/platform-overview.bas`, `custom-report.bas`, `start.bas` |
| Settings | `analytics.gbot/config.csv` |

The template's README lists platform overview, message and user analytics, performance and LLM usage metrics, storage analytics, error analysis and a custom report generator. Those are template capabilities, not a promise about a hosted dashboard.

## Flow

```
ask for an overview → start.bas → platform-overview.bas / custom-report.bas → answer in chat
```

## Limits

| Claim | Status |
|---|---|
| Metric values, thresholds or schedules | Not asserted; read the scripts and `config.csv`. |
| A deployed analytics service | The template is source under `bottemplates/`; it must be deployed to run. |

## Related

- [BASIC Reference](../04-basic-scripting/README.md) — the scripting surface.
- [Business Intelligence Template](./template-bi.md) — scheduled reporting variant.
- [Sales CRM Template](./template-crm.md) — business-domain example.
- [Template Samples](./template-samples.md) — example conversations.
- [Bot Templates](./templates.md) — full inventory.
