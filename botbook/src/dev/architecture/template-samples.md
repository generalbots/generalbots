# Template Samples & Conversations 🟡 BETA

Sample conversations are illustrative prompts for a shipped template; the template's own scripts decide what actually happens.

## Sample map

| Template | Example prompt | Script that answers |
|---|---|---|
| `crm.gbai` | "Show my open opportunities" | `crm.gbdialog/opportunity-management.bas` |
| `contacts.gbai` | "Find the contact for Ana" | `contacts.gbdialog/search-contact.bas` |
| `analytics.gbai` | "Give me the platform overview" | `analytics.gbdialog/platform-overview.bas` |
| `reminder.gbai` | "Remind me tomorrow at nine" | `reminder.gbdialog/add-reminder.bas` |
| `law.gbai` | "Summarize case 4500" | `law.gbdialog/case.bas` |

Prompts are examples, not registered keywords. Before adding a sample, confirm the script exists in `bottemplates/bots/**` and that any keyword it uses is registered in source.

## Flow

```
sample prompt → bot channel → start.bas / tool script → answer
```

A bot without `PROMPT-{CHANNEL}.md` in its `.gbot/` uses the generic fallback prompt and will not call tools reliably. See the root `AGENTS.md`.

## Limits

| Claim | Status |
|---|---|
| Exact bot replies | Not asserted; generation depends on configuration and data. |
| Model names or token counts | Not asserted; those are Vault-backed settings. |

## Related

- [Apps sources](../../desktop/interface/apps/sources.md) — where UI app source lives.
- [Create your first bot](../../desktop/interface/how-to/create-first-bot.md) — deployment steps.
- [Write your first dialog](../../desktop/interface/how-to/write-first-dialog.md) — script walkthrough.
- [Bot Templates](./templates.md) — full inventory.
