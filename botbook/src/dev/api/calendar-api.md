# Calendar API 🟡 BETA

The calendar family holds the routes mounted for calendars and events.

![Developer guide map](../../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-calendar reference](./generated/api-calendar.md); the generated page is the full table.

| Method | Path |
|---|---|
| GET | `/api/calendar/calendars` |
| GET | `/api/calendar/calendars/:param` |
| GET | `/api/calendar/calendars/:param/export` |
| POST | `/api/calendar/calendars/:param/import` |
| POST | `/api/calendar/calendars/:param/share` |
| POST | `/api/calendar/conflicts` |
| POST | `/api/calendar/event/save` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
GET /api/calendar/calendars HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Calendar calendars | `GET /api/calendar/calendars` | `botserver/crates/botcalendar/src/ui_list.rs` |
| Calendar calendars | `GET /api/calendar/calendars/:param` | `botserver/crates/botcalendar/src/ui_list.rs` |
| Export calendars | `GET /api/calendar/calendars/:param/export` | `botserver/crates/botcalendar/src/ui_list.rs` |
| Import calendars | `POST /api/calendar/calendars/:param/import` | `botserver/crates/botcalendar/src/ui_list.rs` |
| Calendars share | `POST /api/calendar/calendars/:param/share` | `botserver/crates/botcalendar/src/ui_list.rs` |
| Calendar conflicts | `POST /api/calendar/conflicts` | `botserver/crates/botcalendar/src/ui_list.rs` |
| Save event | `POST /api/calendar/event/save` | `botserver/src/main_module/routes/misc_handlers/handle_dns_remove.rs` |

## Limits

- The [Generated api-calendar reference](./generated/api-calendar.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-calendar reference](./generated/api-calendar.md) - Full verified route table.
- [Tasks API](./tasks-api.md)
- [Notifications API](./notifications-api.md)
- [User API](./user-security.md)
