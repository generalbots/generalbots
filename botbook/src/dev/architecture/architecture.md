# Architecture Overview 🟡 BETA

botserver is a single Rust binary wired to feature libraries, an Axum HTTP surface, a Rhai-based BASIC interpreter and a set of external services.

<img src="../../assets/platform-master.svg" alt="Overview of the running platform: clients and channels, the front ends, botserver transport and pipeline, engines, data services and operations.">

## Layers

| Layer | Where in the repository | Owns |
|---|---|---|
| Entry point | `botserver/src/main.rs` | Feature-gated module declarations. |
| Server wiring | `botserver/src/main_module/` | Routes, drive monitors and boot work. |
| Bot pipeline | `botserver/src/core/bot/` | Message handling, context, tools and runs. |
| BASIC | `botserver/src/basic/keywords/` and `botserver/crates/botbasic_*/src/keywords/` | Keyword registrations. |
| App catalog | `botserver/src/apps/registry/` | `all_apps()` entries, categories and ownership. |
| Feature crates | `botserver/crates/*/` | Independently compiled capabilities. |
| Schema | `botschema/src/` and `botserver/migrations/` | Diesel declarations and SQL migrations. |

The diagrams below are the existing architecture drawings. They are navigation aids; the table above and the crate manifests are the authorities.

<img src="../../assets/02-architecture-packages/chapter-07/system-architecture.svg" alt="System architecture diagram of botserver.">

<img src="../../assets/02-architecture-packages/chapter-07/data-flow.svg" alt="Data flow diagram of botserver.">

<img src="../../assets/02-architecture-packages/chapter-07/module-dependency.svg" alt="Module dependency diagram of botserver.">

## Request flow

```
channel → channel adapter → session → BASIC/context → optional LLM → response → channel
```

The WebSocket path is the primary chat surface. A message of type 6 (`TOOL_EXEC`) runs a tool script directly through Rhai without an LLM call; other messages may receive knowledge-base context before generation. The message-type contract is recorded in the root `AGENTS.md`.

## Storage

| Concern | Service | Authority |
|---|---|---|
| Relational data | PostgreSQL, accessed through Diesel | root `AGENTS.md`; schema in `botschema` |
| Files and bot content | OtterIO (Drive), S3-compatible | root `AGENTS.md`; `botserver/3rdparty.toml` |
| Cache and session data | Valkey (Redis-compatible) | root `AGENTS.md`; `botserver/3rdparty.toml` |
| Vectors | Qdrant | root `AGENTS.md`; `botserver/3rdparty.toml` |

## Bot content packages

A General Bots application is a `.gbai` directory whose sibling prefixes hold configuration, dialog scripts, knowledge and files. This section is the package map from the retired "Package Documentation Overview" page, merged here so one page owns the runtime shape.

| Prefix | Holds | Page |
|---|---|---|
| `.gbai` | The application root and its sibling package directories | [gbai.md](./gbai.md) |
| `.gbdialog` | BASIC `.bas` scripts, including `start.bas` and `tables.bas` | [gbdialog.md](./gbdialog.md) |
| `.gbdrive` | User files and media | [gbdrive.md](./gbdrive.md) |
| `.gbkb` | Knowledge-base documents | [gbkb.md](./gbkb.md) |
| `.gbot` | Channel prompts and bot configuration | [gbot.md](./gbot.md) |
| `.gbtheme` | UI theming assets | [gbtheme.md](./gbtheme.md) |

### Runtime source

The runtime materializes these prefixes through Drive (OtterIO buckets). For git-owned bots the `.gbdialog/` scripts and `.gbot/` prompts come from the bot's ALM repository — the repository is the source of truth, and the Drive copy is a materialized artifact. `.gbkb/` and `.gbdrive/` remain Drive-owned. This split is specified in the root `AGENTS.md`.

| Prefix | Source of truth |
|---|---|
| `.gbdialog`, `.gbot` | Bot ALM repository (git-owned bots) |
| `.gbkb`, `.gbdrive` | Drive (OtterIO) |
| `.gbtheme` | Repository assets |

## Security boundary

Authentication, authorization and session management are implemented in the `botsecurity-auth` crate; shared guards and sanitizers are in `botsecurity-core`. Secrets are read from Vault (or the bundled OpenBao in the desktop edition) — never from a documentation file. State-changing HTTP endpoints require CSRF protection unless they use Bearer-token auth; this rule is in the root `AGENTS.md`.

## Deployment shape

Production runs on Incus containers, with Caddy as the reverse proxy. The container inventory and the ports are in the root `AGENTS.md`; the component downloads and checksums are in `botserver/3rdparty.toml`. The operator-facing procedures are runbooks: [Container Deployment](./containers.md), [Infrastructure](./infrastructure.md), [Scaling](./scaling.md) and [Observability](./observability.md).

## Limits

| Claim | Status |
|---|---|
| Framework | Axum and Diesel. Older prose naming Actix-Web or SQLx is wrong. |
| Model names, chunk sizes, top-k and thresholds | Not asserted here; none are stable enough to document from prose. |
| Future architecture plans | Roadmaps live in GitHub issues, not in this book. |
| Database encryption at rest | Not claimed; read the storage authority before asserting it. |
| A per-bot `.gbai` bucket | Not the layout described in the root `AGENTS.md`; an org workspace can hold several bots under one `.gbai` prefix. |
| Exact file counts or quotas per prefix | Not asserted here; read the runtime authority before quoting a number. |

## Related

- [Module Structure](./crates.md) — crate responsibilities from the manifests.
- [Building from Source](./building.md) — toolchain and build commands.
- [.gbai Architecture](./gbai.md) — the application root and discovery.
- [Bot Templates](./templates.md) — shipped `.gbai` starting points.
- [Installation](../../desktop/getting-started/installation.md) — local setup (Standard guide).
- [Configuration and Deployment](../../admin/deploy/README.md) — operator runbooks (Admin guide).
- [Dev guide](../index.md) — the curated developer reading path.
