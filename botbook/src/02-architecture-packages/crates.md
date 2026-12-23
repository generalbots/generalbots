# Module Structure 🟡 BETA

The root `Cargo.toml` declares **142 members** for General Bots **7.2.2**.
The [unit test inventory](../12-ecosystem-reference/unit-coverage.md) lists
each package's targets and test modules.

## Workspace layout

| Location | Members | Contents |
|---|---:|---|
| Repository root | 6 | `botserver`, `botui`, `botlib`, `botschema`, `bottest`, `botapp` |
| `botserver/crates/` | 136 | Services, role binaries, feature crates and libraries |

The workspace excludes `botdevice` and three vendored packages under
`3rdparty/` (`docx-rs`, `umya-spreadsheet` and `pdf-extract`).
At the workspace root, `cargo build` selects the 14 packages in
`default-members`. Use `-p` to select a package explicitly.

## Server targets

| Target | Source | Purpose |
|---|---|---|
| `botserver` | `botserver/src/main.rs` | Default executable. It can launch the local gateway and realtime pair or call `bothttp_runtime::run`. |
| `bothttp_runtime` | `botserver/src/lib.rs` | Library containing the server runtime and feature-gated modules |
| `botserver-tools` | `scripts/botcheck/src/bin/botserver-tools.rs` | VM approval tools, enabled by the `agent-vm` feature |

## Request flow

```
src/lib.rs (bothttp_runtime)
  └── main_module::init            bootstrap: config → Vault → DB pool → cache
        └── main_module::server    Axum router, middleware, auth + rate limits
              ├── main_module/routes/*        hand-written route modules
              ├── botserver/crates/*/routes*  feature routers mounted per crate
              └── core::bot/ws               WebSocket chat pipeline
                    └── basic/               BASIC interpreter (.gbdialog → .ast)
                          └── crates/botbasic_*  keyword families
```

- **`main_module/`** — process-level wiring: `init.rs`, `server/`, `routes/`,
  `drive_monitors/`, `git_bot_monitor/`, `ui_plan/`, `state_builder.rs`,
  `background.rs`, `shutdown.rs`.
- **`core/`** — runtime state and the chat engine: `state.rs`, `config.rs`,
  `secrets/`, `session/`, `bot/` (with `ws/`, `api_catalog/`,
  `endpoint_inventory*.rs`, `pipeline/`), `directory/`, `oauth/`.
- **`basic/`** — the BASIC host: parser wiring and `keywords/` registration.
- **`apps/`** — the suite app registry (`registry/`) and per-app command
  surfaces (`commands/`).
- **`security/`** — `SafeCommand`, `log_and_sanitize`, SQL guards, rate limits.
- Domain directories — `crm/`, `billing/`, `people/`, `drive/`, `learn/`,
  `vibe/`, `meet/`, `whatsapp/`, … each a thin host over a feature crate.

## Feature crates

`botserver/Cargo.toml` defines these feature bundles.

| Bundle | Expands to |
|---|---|
| `minimal` | `chat` |
| `minimal-chat` | `chat`, `automation`, `cache` (no security) |
| `lightweight` | `chat`, `tasks`, `people` |
| `full` | `chat`, `people`, `mail`, `tasks`, `calendar`, `drive`, `docs`, `llm`, `cache`, `compliance`, `tax` |
| `chat-drive` | `chat`, `drive`, `agent-vm` and the office workbench |
| `desktop-local` | `all-apps`, `embed-ui`, `mail`, `botcore/default`, `botcore/desktop-local`, `botdrive/desktop-local` |
| `default` | `all-apps` + `botcore/default` |

Bundles `core`, `standard` and `enterprise` do **not** exist — see
`03-knowledge-ai/editions.md`.

## Crate map

The table lists packages under `botserver/crates/` from the workspace
manifest. A dash means the package omits `description` in its `Cargo.toml`.

| Crate | Description from the manifest |
|---|---|
| `botagent` | — |
| `botagents` | General Bots agents/automation worker executable |
| `botanalytics` | General Bots analytics, insights, OKR goals tracking, and reporting |
| `botapi` | — |
| `botattendance` | General Bots attendance module - queue, SLA, webhooks, LLM assist, keyword services |
| `botattendant` | General Bots contact center attendant queue, session, and agent management |
| `botautomation` | NL scheduled adaptive agents, planner-executor-verifier engine and progress dashboard API (#1170, #1171). |
| `botautotask` | — |
| `botbanking` | Banking reconciliation and delivery-platform integration. |
| `botbasic_ai` | BASIC AI/intelligence keywords - LLM, AI tools, MCP, sandbox, orchestration, web scraping |
| `botbasic_comms` | BASIC communication keywords - messaging, email, SMS, social, chat, webhooks, calendar |
| `botbasic_compiler` | BASIC compiler - syntax transforms, goto logic, save conversion, tool parsing |
| `botbasic_core` | BASIC language core keywords - arrays, math, validation, datetime, strings, control flow, hearing, procedures, errors |
| `botbasic_data` | BASIC data keywords - database operations, tables, memory, KB, XRM, products |
| `botbasic_system` | BASIC system keywords - bot management, file ops, scheduling, security, app server, face API |
| `botbasic_types` | Shared types and runtime trait for BASIC keyword crates |
| `botbilling` | General Bots billing, invoicing, quotas, and subscription management |
| `botbiometry` | Biometric identity verification, KYC, and digital signature — Zitadel integration. |
| `botbrazil` | Brazilian tax compliance crate (NFe, NFSe, CTe, MDFe, SPED, EFD, ICMS modules) |
| `botbrowser` | General Bots browser automation |
| `botbrowserpolicy` | Hardened agentic browsing control plane: domain policy, budgets, browsing memory and task orchestration API (#1175 backend). |
| `botcalendar` | — |
| `botcanvas` | — |
| `botchannelbindings` | General Bots channel bindings - per-bot default phone, WhatsApp and Telegram identities plus call logs |
| `botchannels` | General Bots social media channel integrations |
| `botchannels-core` | General Bots channels core: OAuth and media upload |
| `botclock` | Electronic time clock (Registro de Ponto Eletrônico) with Brazilian CLT rules in botbrazil. |
| `botcloud` | General Bots SaaS - public checkout & subscriber dashboard using botbilling |
| `botcompliance` | — |
| `botconnectors` | Enterprise knowledge connectors - permissioned indexing, redaction and search backend over external chat, mail and drive sources. |
| `botconsent` | General Bots per-app agent consent system - grants, pending prompts and audit for application action classes |
| `botcontracts` | Stable contracts shared by General Bots execution roles and applications |
| `botcontracts-ai` | — |
| `botcontracts-auth` | — |
| `botcontracts-events` | — |
| `botcontracts-storage` | — |
| `botcore` | — |
| `botcorebot` | — |
| `botcoredirectory` | — |
| `botcoreoauth` | — |
| `botcorepkg` | — |
| `botcoresecrets` | — |
| `botcoresession` | — |
| `botdashboards` | — |
| `botdatabase` | — |
| `botdeployment` | General Bots deployment infrastructure for VibeCode platform |
| `botdesigner` | — |
| `botdesktop` | Desktop session proxy — WebSocket-to-TCP relay for remote desktop connections |
| `botdocs` | General Bots document processing, collaboration, and conversion |
| `botdomains` | Domain registrar adapters and DNS provisioning for General Bots |
| `botdrive` | — |
| `boteditor` | — |
| `botemail` | — |
| `boterp` | — |
| `boteval` | LLM response evaluation framework (datasets, contracts, runner, CI gate) |
| `botevents` | General Bots run event contract: envelope, sequencer, validation and redaction |
| `botfraud` | — |
| `botgateway` | General Bots gateway role executable |
| `botgit` | — |
| `botgl` | — |
| `bothandoff` | — |
| `bothr` | — |
| `botinference` | General Bots inference worker executable |
| `botinstagram` | — |
| `botintegrations` | — |
| `botintegrationworker` | General Bots integrations worker executable |
| `botinventory` | — |
| `botitsm` | — |
| `botkyc` | — |
| `botlearn` | Learning Management System (LMS) module for General Bots |
| `botlegal` | — |
| `botllm` | General Bots LLM provider implementations and core types |
| `botlog` | Redacting log facade for sensitive identifiers |
| `botm365` | Microsoft 365 integration: SharePoint connector, OAuth2 with Zitadel, Graph client. |
| `botmail` | General Bots mail worker executable |
| `botmaintenance` | General Bots system maintenance and cleanup |
| `botmarketing` | General Bots marketing campaigns, email, WhatsApp, IP routing, warmup, and advisor |
| `botmarketplace` | General Bots Skills Marketplace - public catalog, publish/install into bot Drive buckets, starter skills |
| `botmeet` | — |
| `botmemory` | General Bots durable per-user and per-branch memory store - extraction hook, recall injection and import/export (issue #1178) |
| `botminutes` | — |
| `botmodelsbridge` | — |
| `botmonitoring` | General Bots monitoring, metrics collection, alerting, and distributed tracing |
| `botmsteams` | — |
| `botmultimodal` | General Bots multimodal AI client (image, video, audio, speech) |
| `botnvidia` | General Bots NVIDIA GPU monitoring module |
| `botoffice` | General Bots Office worker executable |
| `botpaper` | — |
| `botpeople` | — |
| `botplan` | General Bots project planner (Gantt + Kanban) with real-time collaboration |
| `botplayer` | General Bots media player |
| `botpos` | — |
| `botproducts` | General Bots products, services, inventory, and pricing management |
| `botproject` | General Bots project management |
| `botproviders` | — |
| `botpublic` | P2P payloads and public profile for General Bots — #1866 #1867 (in progress) |
| `botqdrant` | General Bots Qdrant vector database client |
| `botrealtime-role` | General Bots realtime role executable |
| `botresearch` | Research module for General Bots - web search, knowledge base exploration, and deep research |
| `botretail` | Retail management (Bling-style): products, stock, variations, price lists, POS, NFCe via botbrazil. |
| `botroleengines` | Concrete application-engine adapters assembled by distributed role executables |
| `botsales` | — |
| `botsampledata` | Idempotent demo data seeding for a production-ready General Bots instance. |
| `botscale` | Local and distributed coordination adapters for General Bots scale roles |
| `botscale-pg` | PostgreSQL durable adapters for General Bots scale coordination |
| `botscheduler` | General Bots scheduler/leases executable |
| `botsearch` | General Bots full-text search service |
| `botsecurity` | General Bots security infrastructure (facade crate) |
| `botsecurity-auth` | General Bots auth: authentication, authorization, session management |
| `botsecurity-core` | General Bots security core: guards, sanitizers, validators |
| `botsecurity-crypto` | General Bots crypto: TLS, CA, encryption, certificates |
| `botsecurity-protection` | General Bots protection: firewall, IDS, hardening automation |
| `botsettings` | — |
| `botsheet` | — |
| `botsheet-core` | General Bots sheet core: types, formulas, state |
| `botslides` | — |
| `botsocial` | — |
| `botsources` | — |
| `bottasks` | — |
| `bottax` | — |
| `bottelegram` | — |
| `bottemplates` | — |
| `bottickets` | — |
| `bottimeclock` | — |
| `bottimeseries` | General Bots time-series metrics service (InfluxDB-compatible) |
| `botuifragments` | HTMX UI fragment routes for bot apps. |
| `botvibe` | — |
| `botvibe-control` | General Bots Vibe control-plane executable |
| `botvibe-host` | General Bots Vibe host agent executable |
| `botvideo` | — |
| `botvision` | — |
| `botweba` | General Bots web application builder |
| `botwhatsapp` | — |
| `botworkspaces` | — |
| `botxrm` | — |
| `botzip` | — |

## Build and test commands that work

```bash
cargo build -p botserver --bin botserver
cargo check -p botserver --lib
cargo test -p botserver --lib
cargo test -p botserver --bin botserver
cargo test -p botcore --lib
```
