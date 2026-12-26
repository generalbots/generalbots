# REST conventions and response formats 🟡 BETA

HTTP API for integrating with botserver. The canonical port and prefix table
lives in [Network Contract](../02-architecture-packages/network-contract.md);
this page covers the endpoint families and their response shapes.

## Table of Contents

- [Base URL](#base-url)
- [Authentication](#authentication)
- [Endpoint families](#endpoint-families)
- [Response shapes are per family](#response-shapes-are-per-family)
- [Status codes](#status-codes)
- [Office event stream](#office-event-stream)
  - [JSON endpoints (bearer token required)](#json-endpoints-bearer-token-required)
  - [Push streams (token in query parameter or cookie)](#push-streams-token-in-query-parameter-or-cookie)
- [Approvals and e-signatures](#approvals-and-e-signatures)
- [Quick example](#quick-example)
- [API resources](#api-resources)
- [See also](#see-also)

## Base URL

```
http://localhost:8080/api
```

Every local REST route lives under `/api`; WebSocket (`/ws`), health
(`/health`), auth (`/auth`), rendering and form surfaces are mounted outside it.
The only route under `/api/v1` is the legacy sandbox endpoint `POST
/api/v1/sandbox/exec` (`botserver/crates/botagent/src/lib.rs`); do not treat
`/api/v1` as a versioned base URL.

## Authentication

```bash
Authorization: Bearer <token>
```

The auth layer and the rate-limit classes are applied in
`botserver/src/main_module/server/run_axum_server.rs` and
`botserver/src/main_module/routes/security_setup.rs`. The anonymous allow-list
is `platform_public_routes()` in
`botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs`: exact
`(method, path)` pairs or declared wildcards, never a bare prefix.

## Endpoint families

| Family | Prefix | Example routes |
|---|---|---|
| Users / profile | `/api/user/*`, `/api/users/*` | `GET /api/user/profile` |
| Admin | `/api/admin/*` | `GET /api/admin/dashboard/stats` |
| Drive files | `/api/files/*` | `GET /api/files/list`, `POST /api/files/write` |
| Apps / catalog | `/api/apps/*` | `GET /api/apps/catalog` |
| XRM / people | `/api/xrm/*`, `/api/contacts/*` | see generated reference; `/api/crm/*` answers `410 Gone` |
| Products / billing | `/api/products/*`, `/api/billing/*` | see generated reference |
| Analytics | `/api/analytics/*` | `GET /api/analytics/messages/count` |
| Office events | `/api/events/*`, `/ws/events*` | `POST /api/events/publish`, `GET /ws/events/stream` |
| Approvals (issue #2501) | `/api/approvals/*` | `POST /api/approvals`, `POST /api/approvals/:id/decide` — see section below |

`/chat/*` is **not** a REST prefix: chat runs over the WebSocket pipeline at
`/ws` (see [WebSocket protocol](../07-user-interface/ws-protocol.md)). The only
`/api/chat*` routes are the history/session helpers in
`botserver/src/main_module/routes/chat_handlers.rs`.

The full, code-derived table is [generated](./generated/).

## Response shapes are per family

There is **no universal envelope**. The claim `{"success", "data", "error"}`
for every endpoint is false. What the code actually returns:

| Family | Shape | Source |
|---|---|---|
| Typed handlers (most crates) | the resource JSON itself, e.g. a product object or an array | `botserver/crates/*/src/**/handlers.rs` |
| Handlers that report an outcome | `{"success": true, …}` plus family-specific keys | `botserver/crates/botanalytics/src/handlers.rs` |
| HTMX fragments (`/api/ui/*`) | HTML, not JSON | `botserver/crates/*/src/*_ui.rs` |
| Errors (all families) | `SafeErrorResponse` | `botserver/crates/botsecurity-core/src/error_sanitizer/mod.rs` |

Error body:

```json
{
  "error": "internal_error",
  "message": "…",
  "code": "…",
  "request_id": "…"
}
```

`code`, `request_id` and `details` are omitted when absent
(`skip_serializing_if`). Handlers must build this body with
`log_and_sanitize` / `log_and_sanitize_json` — never with `e.to_string()`.

## Status codes

| Code | Meaning in this server |
|---|---|
| 200 | success (JSON or HTML fragment) |
| 400 | validation failure |
| 401 | missing/invalid bearer token |
| 403 | RBAC role too low (`resolve_user_role`) |
| 404 | unknown route, or a feature not compiled into this build |
| 429 | rate limit (`governor`; general 100 req/s burst 200, auth 10 req/s burst 10, API profile 100 req/s burst 150, relaxed 500 req/s burst 1000) |
| 500 | sanitized internal error |

## Office event stream

The Office event surface has two transports. Both are mounted in
`botserver/src/main_module/routes/feature_merge_platform/commerce.rs`.

### JSON endpoints (bearer token required)

These three routes are wrapped in `require_auth` middleware
(`commerce.rs:198-225`) and admitted by the default-deny RBAC catalogue
(`botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs`).
A caller without a verified session receives 401. Dead-letter inspection and
replay additionally require an administrator; publish is available to any
authenticated caller because its event is written into that caller's own
tenant pipeline.

| Method | Path | Purpose | Source |
|---|---|---|---|
| GET | `/api/events/dead-letters` | Privacy-safe dead-letter-queue summary for the admin UI | `commerce.rs:54-64` |
| POST | `/api/events/replay` | Exactly-once replay by idempotency key; body `{"idempotency_key": "..."}` | `commerce.rs:66-98` |
| POST | `/api/events/publish` | Emit one metadata-only event. Accepts `event_type`, optional `doc_id`, `workspace_id`, `actor_id` and `webhook_url`; clients never supply content or an event id | `commerce.rs:100-146` |

`POST /api/events/replay` answers 200 with the delivery receipt (including a
`deduped` flag), 404 for an unknown key, 409 when the subscription is gone and
a sanitized 502 when delivery fails. `POST /api/events/publish` answers 400 for
an unknown or invalid event type.

### Push streams (token in query parameter or cookie)

`EventSource` and `WebSocket` upgrades cannot set an `Authorization` header, so
both streams verify the credential inside the handler: the `?access_token=`
query parameter or the `gb-access-token` cookie, resolved by
`token_caller` (`events_stream.rs:86-90`). A missing or invalid token answers
401 `authentication_required`. At the transport layer they are declared as
capabilities in
`botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs:178-179`, so
the request reaches that check; the JSON API above is never anonymous.

| Method | Path | Transport | Source |
|---|---|---|---|
| GET | `/ws/events/stream` | Server-Sent Events (`event: native`), supports `?types=` filtering | `events_stream.rs:151-193` |
| GET | `/ws/events` | WebSocket, same `?types=` filtering and token rules | `events_stream.rs:195-241` |

`?types=` is a comma-separated filter. A filtered subscription starts at the
tail and is available to any authenticated caller (the suite automation uses
this path). An empty or absent filter is the administrative inspector: it
answers `403 admin_required` without an administrator identity and opens with
the most recent 300 native envelopes before continuing live (`ADMIN_BACKLOG`).

The `sheet.exported` wire name is accepted as a singular alias for the
taxonomy's `sheets.exported` event (`events_stream.rs:45-51`).

## Approvals and e-signatures

Use the [approval routes](./generated/api-approvals.md) for the supported methods and paths. The server registers the routes in `botconsent/src/approvals/api.rs`. The authenticated route catalog in `botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs` covers `/api/approvals/**`.

## Quick example

```bash
curl -s http://localhost:8080/api/product \
  -H "Authorization: Bearer $TOKEN"
```

## API resources

- [Generated REST reference](./generated/) — every route, from the code
- [Files API](./files-api.md) — `/api/files/*`
- [Users API](./users-api.md) — user management
- [Groups API](./groups-api.md) — groups and membership
- [SCIM API](./scim-api.md) — SCIM 2.0 provisioning against Zitadel
- [Conversations API](./generated/api-conversations.md) — chat sessions
- [Admin routes](./generated/api-admin.md) — `/api/admin/*` routes, generated from the code
- [AI API](./generated/api-llm.md) — LLM endpoints
- [MCP format](./mcp-format.md) and [tool definitions](./tool-definition.md)

## See also

- [Network Contract](../02-architecture-packages/network-contract.md)
- [Complete Permissions Reference](../09-security/permissions-reference.md)
- [WebSocket protocol](../07-user-interface/ws-protocol.md)

## Endpoint references

- [OAuth API](./oauth-api.md)
- [DNS API](./dns-api.md)
- [Database API](./database-admin-api.md)
- [Meet API](./meet-api.md)
- [Video API](./video-api.md)
- [Workspaces API](./workspaces-api.md)
- [Tickets API](./tickets-api.md)
- [Designer API](./designer-api.md)
- [Creating an LLM REST Server](./llm-rest-server.md)
- [NVIDIA GPU Setup for Incus Containers](./nvidia-gpu-setup.md)
- [Open Source Components in General Bots Installer](./opensource-components.md)
- [Whiteboard API](./generated/api-canvas.md)
- [WhatsApp API](./whatsapp-api.md)
- [Internationalization API](./i18n-api.md)
## Related

- [First conversation](../01-getting-started/first-conversation.md) — what the endpoints drive
- [API endpoints and auth](../09-security/api-endpoints.md) — authentication and session handling
- [Network contract](../02-architecture-packages/network-contract.md) — ports, hosts and routing
