# Network contract

## Ports

These are local development defaults. Check the deployed service bindings and
reverse proxy before choosing a public URL.

| Surface | Port | Authority |
|---|---:|---|
| Suite | 3000 | `SurfaceSelection::DEFAULT_SUITE_PORT` |
| Cloud | 4000 | `SurfaceSelection::DEFAULT_CLOUD_PORT` |
| Login and signup | 5000 | `SurfaceSelection::DEFAULT_LOGIN_PORT` |
| API and WebSocket | 8080 | `DEFAULT_BOTSERVER_URL` in `botlib/src/http_client.rs` |

The surface constants live in `botserver/crates/botcontracts/src/roles.rs`.
`botui/src/runtime.rs` selects the router for each binding. In a rootless
development stack, `restart.sh` defaults `PORT` to 3080 when unset.

The deployment gateway uses a separate loopback listener on port 5860 by
default. Its binding policy lives in
`botserver/src/main_module/server/run_axum_server_gateway_bind.rs`.

## Base URLs

| Use | Default local URL |
|---|---|
| REST API | `http://localhost:8080/api` |
| Readiness | `http://localhost:8080/api/ready` |
| Chat socket | `ws://localhost:8080/ws` |
| Suite | `http://localhost:3000` |
| Cloud | `http://localhost:4000` |
| Login | `http://localhost:5000` |

## Prefix rules

The [route tables](/08-rest-api-tools/generated/index.html) include the
prefix. Append an absolute path such as `/api/chat/models` to the server
origin once. The sandbox route `POST /api/v1/sandbox/exec` in
`botserver/crates/botagent/src/lib.rs` has its own versioned path.

| Path | Transport | Defined in |
|---|---|---|
| `GET /health` | HTTP liveness check | `botserver/src/main_module/routes/api_setup.rs` |
| `GET /ready`, `GET /api/ready` | HTTP readiness check | `api_setup.rs` |
| `/ws`, `/ws/:bot_name` | [Chat WebSocket](../07-user-interface/ws-protocol.md) | `api_setup.rs` and `ApiUrls::WS` |
| `/ws/task-progress`, `/ws/task-progress/:task_id` | WebSocket | `api_setup.rs` |
| `/ws/events` | WebSocket | `feature_merge_platform/events_stream.rs` |
| `/ws/events/stream` | HTTP server-sent events | `feature_merge_platform/events_stream.rs` |

## Who serves what

The suite, cloud and login surfaces each use their own router. For API
requests check the [chat](../08-rest-api-tools/generated/api-chat.md)
and [file](../08-rest-api-tools/generated/api-files.md) route tables.
The [WebSocket route list](../08-rest-api-tools/generated/api-ws.md)
groups literal paths by prefix. Constants and nested mounts can require a
second lookup in the router.

## Related pages

- [Installation](../01-getting-started/installation.md)
- [Multi-machine roles](../11-hardware-scaling/multi-machine.md)
- [Environment variables](../10-configuration-deployment/environment-variables.md)
