# Compliance API Reference 🟡 PREVIEW

> **REST reference.** This is an API reference, not an app window.
<!-- botbook:not-an-app reason="REST API reference — belongs with the API chapter, not the app catalogue" -->

## What it is

The compliance API exposes the checks, issues, risks, evidence, audit log and reports that the [Compliance](./compliance.md) app reads.

![Desktop app categories](../../../assets/guides/desktop-map.svg)

## Open it

| Task | Where | Label you will see |
|---|---|---|
| Call the API | Botserver REST interface | `/api/compliance/*` |
| Use the graphical surface instead | Desktop launcher | **Compliance** |

1. Open **Compliance** in the desktop for the graphical view.
2. Use the routes below only when calling the API directly.

## Do this

| Task | Method and route |
|---|---|
| List checks | `GET /api/compliance/checks` |
| Read one check | `GET /api/compliance/checks/:check_id` |
| Run a check | `POST /api/compliance/checks/:check_id/run` |
| List issues | `GET /api/compliance/issues` |
| Update an issue | `PUT /api/compliance/issues/:issue_id` |
| List risks | `GET /api/compliance/risks` |
| Read the audit log | `GET /api/compliance/audit`, `GET /api/compliance/audit-log` |
| Read training records | `GET /api/compliance/training` |
| Attach evidence | `POST /api/compliance/evidence` |
| Run a scan | `POST /api/compliance/scan` |
| Read a report or export | `GET /api/compliance/report`, `GET /api/compliance/export` |
| Read dashboard data | `GET /api/compliance/dashboard/overview`, `/tsc`, `/evidence`, `/failing-controls`, `/audit-log` |

Routes are taken from `botserver/src/core/bot/endpoint_inventory.rs`; they are registered in `botcompliance`.

## Limits

- Only the routes above are verified here. Do not infer a data-subject-request, consent, webhook or deletion route from this page.
- No rate-limit numbers or payload schemas are documented on this page.

## Related

- [Suite apps](./README.md)
- [Compliance](./compliance.md)
