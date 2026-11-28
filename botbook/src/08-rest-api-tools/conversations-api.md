# Conversations API 🟡 BETA

The conversations family holds the routes mounted for conversation history and related tasks.

![Developer guide map](../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-conversations reference](./generated/api-conversations.md); the generated page is the full table.

| Method | Path |
|---|---|
| POST | `/conversations/:param/calls/join` |
| POST | `/conversations/:param/calls/leave` |
| POST | `/conversations/:param/calls/mute` |
| POST | `/conversations/:param/calls/start` |
| POST | `/conversations/:param/calls/unmute` |
| POST | `/conversations/:param/join` |
| POST | `/conversations/:param/leave` |
| GET | `/conversations/:param/members` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
POST /conversations/:param/calls/join HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Join calls | `POST /conversations/:param/calls/join` | `botserver/crates/botmeet/src/configure.rs` |
| Leave calls | `POST /conversations/:param/calls/leave` | `botserver/crates/botmeet/src/configure.rs` |
| Calls mute | `POST /conversations/:param/calls/mute` | `botserver/crates/botmeet/src/configure.rs` |
| Start calls | `POST /conversations/:param/calls/start` | `botserver/crates/botmeet/src/configure.rs` |
| Calls unmute | `POST /conversations/:param/calls/unmute` | `botserver/crates/botmeet/src/configure.rs` |
| Join conversations | `POST /conversations/:param/join` | `botserver/crates/botmeet/src/configure.rs` |
| Leave conversations | `POST /conversations/:param/leave` | `botserver/crates/botmeet/src/configure.rs` |
| Conversations members | `GET /conversations/:param/members` | `botserver/crates/botmeet/src/configure.rs` |

## Limits

- The [Generated api-conversations reference](./generated/api-conversations.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-conversations reference](./generated/api-conversations.md) - Full verified route table.
- [Sessions and Channels](../01-getting-started/sessions.md)
- [TALK Keyword](../04-basic-scripting/keyword-talk.md)
- [HEAR Keyword](../04-basic-scripting/keyword-hear.md)
