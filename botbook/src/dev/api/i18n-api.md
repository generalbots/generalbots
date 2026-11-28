# Internationalization API 🟡 BETA

These routes are mounted outside a single named family and are listed in the grouped generated table.

![Developer guide map](../../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-misc-2 reference](./generated/api-misc-2.md); the generated page is the full table.

| Method | Path |
|---|---|
| POST | `/api/governance/sessions/kill` |
| GET | `/api/i18n/:param` |
| GET | `/api/i18n/locales` |
| GET | `/api/integrations/connectors` |
| POST | `/api/integrations/connectors/:param/connect` |
| POST | `/api/integrations/connectors/:param/disconnect` |
| GET | `/api/integrations/etl` |
| GET | `/api/manifest` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
POST /api/governance/sessions/kill HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Sessions kill | `POST /api/governance/sessions/kill` | `botserver/crates/botmonitoring/src/governance.rs` |
| I18n | `GET /api/i18n/:param` | `botserver/crates/botcore/src/i18n/routes.rs` |
| I18n locales | `GET /api/i18n/locales` | `botserver/crates/botcore/src/i18n/routes.rs` |
| Integrations connectors | `GET /api/integrations/connectors` | `botserver/src/apps/integration_catalog/tests.rs` |
| Connectors connect | `POST /api/integrations/connectors/:param/connect` | `botserver/src/core/bot/endpoint_inventory_editor_email.rs` |
| Connectors disconnect | `POST /api/integrations/connectors/:param/disconnect` | `botserver/src/core/bot/endpoint_inventory_editor_email.rs` |
| Integrations etl | `GET /api/integrations/etl` | `botserver/src/core/bot/endpoint_inventory_editor_email.rs` |
| Manifest | `GET /api/manifest` | `botserver/src/main_module/routes/api_setup.rs` |

## Limits

- The [Generated api-misc-2 reference](./generated/api-misc-2.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-misc-2 reference](./generated/api-misc-2.md) - Full verified route table.
- [Localization (i18n)](../../desktop/interface/i18n/README.md)
- [i18n Server Surface](../../desktop/interface/i18n/server.md)
- [i18n Client Runtime](../../desktop/interface/i18n/client.md)
- [Admin API](./admin-api.md)
- [Organizations API](./organizations-api.md)
