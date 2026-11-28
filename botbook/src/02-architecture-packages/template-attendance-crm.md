# Attendance CRM Template (attendance-crm.gbai) 🟡 BETA

`attendance-crm.gbai` combines attendant-queue monitoring with CRM automations in one bot.

## What it ships

| Concern | Source |
|---|---|
| Scripts | `attendance-crm.gbdialog/attendant-helper.bas`, `crm-automations.bas`, `queue-monitor.bas`, `start.bas` |
| Settings | `attendance-crm.gbot/config.csv` and `attendant.csv` |

`start.bas` initializes the bot; the other scripts cover queue monitoring, attendant assistance and CRM follow-up. Configuration values live in the template's `config.csv` and `attendant.csv`, not in this page.

## Flow

```
queue event → queue-monitor.bas → attendant-helper.bas → CRM automation → handoff or reply
```

## Limits

| Claim | Status |
|---|---|
| Queue thresholds or SLA times | Not asserted; read `config.csv`. |
| Human transfer behaviour | Described by the handoff page, not by a fixed rule here. |

## Related

- [LLM-Assisted Attendant Features](../03-knowledge-ai/attendant-llm-assist.md) — assist behaviour.
- [Transfer to Human](../03-knowledge-ai/transfer-to-human.md) — handoff path.
- [Attendance Queue](../06-channels/attendance-queue.md) — channel-side queue.
- [Sales CRM Template](./template-crm.md) — the CRM base.
