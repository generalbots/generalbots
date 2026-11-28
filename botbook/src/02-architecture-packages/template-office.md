# Office Automation Template (office.gbai) 🟡 BETA

`office.gbai` is a role-aware office assistant template whose knowledge and suggestions follow the signed-in user's role.

## What it ships

| Concern | Source |
|---|---|
| Feature list | `bottemplates/bots/communications/office.gbai/README.md` |
| Scripts | `office.gbdialog/start.bas`, `document-processor.bas`, `data-sync.bas`, `api-integration.bas` |
| Settings | `office.gbot/config.csv` |

The README names role-based access, dynamic knowledge bases, context-aware answers, role-specific suggestions, tool integration and persistent role memory.

## Flow

```
role from session → start.bas selects KB/tools → document-processor.bas → answer
```

## Limits

| Claim | Status |
|---|---|
| A fixed list of roles | Not asserted; read `config.csv` and the scripts. |
| Calendar or task providers | Not asserted; integrations are configured outside the template. |

## Related

- [BASIC Reference](../04-basic-scripting/README.md) — scripting surface.
- [Platform Analytics Template](./template-analytics.md) — reporting variant.
- [CRM Contacts Template](./template-crm-contacts.md) — contact variant.
- [Sales CRM Template](./template-crm.md) — sales variant.
- [Reminder Template](./template-reminder.md) — scheduling variant.
- [Template Samples](./template-samples.md) — example conversations.
- [Bot Templates](./templates.md) — full inventory.
