# Reminder Template (reminder.gbai) 🟡 BETA

`reminder.gbai` is a starter bot for creating, listing and snoozing reminders through conversation.

## What it ships

| Concern | Source |
|---|---|
| Feature list | `bottemplates/bots/communications/reminder.gbai/README.md` |
| Data | `reminder.gbdata/reminders.csv` |
| Scripts | `reminder.gbdialog/start.bas`, `add-reminder.bas`, `reminder.bas` |

The README names natural-language scheduling, multi-channel notification, reminder management, a background job that sends due reminders, date parsing and CSV-backed persistence.

## Flow

```
"remind me …" → add-reminder.bas → reminders.csv → background job → notification
```

Reminders are stored in the template's CSV data file. A `config.csv` change reloads through DriveMonitor without restarting botserver; an LLM setting change does require a restart.

## Limits

| Claim | Status |
|---|---|
| Notification provider or delivery time | Not asserted; configured outside the template. |
| Date parsing examples | Not asserted as a guarantee; the scripts define the behaviour. |

## Related

- [BASIC Reference](../04-basic-scripting/README.md) — scheduling keywords.
- [CRM Contacts Template](./template-crm-contacts.md) — contact source.
- [Sales CRM Template](./template-crm.md) — follow-up variant.
- [Marketing Automation Template](./template-marketing.md) — broadcast variant.
- [Office Automation Template](./template-office.md) — role-aware variant.
- [Template Samples](./template-samples.md) — example conversations.
- [Bot Templates](./templates.md) — full inventory.
