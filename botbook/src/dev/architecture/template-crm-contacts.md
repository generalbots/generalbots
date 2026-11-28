# CRM Contacts Template 🟡 BETA

`contacts.gbai` is a small sales template for adding and finding contacts through conversation.

## What it ships

| Concern | Source |
|---|---|
| Scripts | `contacts.gbdialog/start.bas`, `add-contact.bas`, `search-contact.bas` |
| Settings | `contacts.gbot/config.csv` |

The three scripts form the minimal CRUD surface: start the session, add a record and search records. It is the smallest starting point in the sales category.

## Flow

```
start.bas → add-contact.bas / search-contact.bas → bot answer
```

## Limits

| Claim | Status |
|---|---|
| A dedicated `crm-contacts.gbai` folder | Not shipped; the folder is `sales/contacts.gbai`. |
| Field schema or record counts | Not asserted; read `tables.bas` in the template if present. |

## Related

- [Template Samples](./template-samples.md) — example conversations.
- [Bot Templates](./templates.md) — full inventory.
