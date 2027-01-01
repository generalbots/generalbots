<p align="center"><img src="logo.svg" alt="General Bots" width="200"></p>

# General Bots

**The open-source, self-hosted replacement for Microsoft 365 and Google Workspace — AI-native, multi-agent and built in Rust.**

General Bots gives you 80 sovereign applications — Chat, CRM, Mail, Docs, Sheets, Slides, Drive, Calendar, Meetings, Vibe and Advanced RAG — running as one platform on your own infrastructure, with local or hosted LLMs. Your cloud, your data, your rules.

[Website Lite](https://generalbots.org)  · [Website Standard](https://standard.generalbots.org/) · [Documentation](https://docs.generalbots.org) · [Features](https://features.generalbots.org/) · [Blog](https://generalbots.org/blog/)

[![License](https://img.shields.io/badge/license-MIT-blue.svg)](./LICENSE)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-orange.svg?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Version](https://img.shields.io/badge/version-7.2.3-informational.svg)](https://github.com/generalbots/generalbots/releases)
[![Contributors](https://img.shields.io/github/contributors/generalbots/generalbots?style=flat)](https://github.com/generalbots/generalbots/graphs/contributors)
[![Stars](https://img.shields.io/github/stars/generalbots/generalbots?style=flat)](https://github.com/generalbots/generalbots/stargazers)
[![Forks](https://img.shields.io/github/forks/generalbots/generalbots?style=flat)](https://github.com/generalbots/generalbots/network/members)
[![Issues](https://img.shields.io/github/issues/generalbots/generalbots)](https://github.com/generalbots/generalbots/issues)
[![Last commit](https://img.shields.io/github/last-commit/generalbots/generalbots)](https://github.com/generalbots/generalbots/commits/main)
[![PRs welcome](https://img.shields.io/badge/PRs-welcome-brightgreen.svg)](https://github.com/generalbots/generalbots/pulls)
[![Self-hosted](https://img.shields.io/badge/self--hosted-yes-success.svg)](#getting-started)
[![Runs offline](https://img.shields.io/badge/runs-100%25%20offline-success.svg)](#why-general-bots)
[![Multi-agent AI](https://img.shields.io/badge/multi--agent%20AI-7c3aed.svg)](#why-general-bots)
[![Data sovereign](https://img.shields.io/badge/data-sovereign-7c3aed.svg)](#why-general-bots)
[![Open source since 2017](https://img.shields.io/badge/open%20source-since%202017-blue.svg)](#license)

<a href="https://github.com/generalbots/generalbots/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=generalbots/generalbots" alt="Contributors to General Bots" />
</a>



## Why replace Microsoft 365 and Google Workspace

General Bots is not an add-on to Big Tech's suite — it is the replacement. Same daily work (chat, files, docs, sheets, slides, mail, calendar, meetings, CRM, billing), without per-seat licences, without mandatory vendor cloud, and with AI agents built into every app instead of sold as a separate add-on.

| What matters | Microsoft 365 / Google Workspace | General Bots |
|---|---|---|
| **Price model** | Per-user, per-month licences per tier; AI is a separate paid add-on | MIT licence, free to self-host with **no per-user fee**; managed hosting starts at **$3.99/month per workspace**, with transparent token packages |
| **Ownership** | Rented inside the vendor's cloud | Your cloud, your data center, your laptop or an air-gapped network — code and data stay yours |
| **AI** | Copilot / Gemini tied to the vendor's models and seats | AI-native: multi-agent orchestration, agentic workflows and Advanced RAG in every app; any provider **or a local llama.cpp model**; token counting and cost tracking built in |
| **Leaving Big Tech** | Export is partial and painful | **Workspace migration engine**: inventory, mapping, dry run, cutover, rollback and audit for Microsoft 365 and Google Workspace; Microsoft 365 connector (SharePoint, Drive files, Calendar, Teams chats); Mail signs in to Microsoft 365, Outlook.com and Gmail |
| **Office files** | Vendor formats and limits | Docs, Sheets and Slides edit **DOCX, XLSX and PPTX** (plus ODS/ODP), OMML math, formulas, real-time collaboration and PDF import — in your own workspace |
| **Communication** | Mail, Calendar, Meet, Chat in one rented tenant | Mail (IMAP/SMTP, Stalwart), Calendar (CalDAV), Meet (recording, transcription, auto-generated minutes), Chat and Drive — plus WhatsApp Business, MS Teams, Telegram, SMS and email channels |
| **Security & compliance** | Trust the vendor's controls | Self-hosted by default, AES-256 encryption, OAuth 2.0 / OpenID Connect / JWT SSO, RBAC on every endpoint, multi-tenant isolation, audit trails and LGPD/GDPR/HIPAA tooling |
| **Beyond office** | Not included | XRM/CRM, Billing, POS, Retail, HR, Tax, Banking, Campaigns, Approvals, Tickets and the Vibe AI dev environment in the same platform |
| **Lock-in** | Proprietary licences, renewal priced per seat | MIT-licensed, no CDN assets, no vendor licence, no permission needed to run or change it |

### The cost goal: about 10% of Big Tech

Self-hosting General Bots is **free forever** under the MIT licence — you pay only for your own hardware and, if you choose, model tokens. When we host it for you, plans start at **$3.99/month per workspace** (5 bots, 50 GB storage, 14-day trial) with token packages metered in the open, and the built-in calculator compares your sovereign-cloud bill against a typical SaaS bill.

**Our goal is simple: be the de facto alternative at around 10% of what Big Tech charges per seat** — free if you run it yourself, hosted for a fraction if you prefer. You pay for infrastructure and intelligence, not for permission to work.

## Freedom of innovation

Big Tech concentrates the AI stack, the data, the cloud and the customer relationship inside a few foreign platforms, then rents it back per user, per month, per seat. We think that model is the problem, not the default.

General Bots exists so that innovation is free: anyone — a student, a clinic, a law firm, a local government — should be able to own their AI company, their cloud, their stack, their brand and their customer relationship, without asking permission or paying rent to a Big Tech player. That means open source under MIT, open formats, local models, your own data center if you want one, and the same chance we give our contributors: build it, own it, sell it, give your customers the same independence.

This is a break with Big Tech's model, not just another product.
## Magazine & Blog

We publish **General Bots Magazine**, an independent, ad-free publication about sovereign AI, self-hosting and building your own AI company — free to read online. Long-form articles and release notes live on the [General Bots blog](https://generalbots.org/blog/); every magazine edition is at [generalbots.org/magazine](https://generalbots.org/magazine/).

<table>
  <tr>
    <td align="center" width="33%">
      <a href="https://generalbots.org/magazine/viewer.html?issue=2026-10"><img src="https://generalbots.org/magazine/cover-2026-10.jpg" alt="General Bots Magazine Nº 01, October 2026 — Preto &amp; Branco Véio" width="230"></a><br>
      <sub><b>Nº 01 · Oct 2026</b><br><a href="https://generalbots.org/magazine/viewer.html?issue=2026-10">Preto &amp; Branco Véio</a> · <a href="https://generalbots.org/magazine/general-bots-magazine-2026-10-black-white-issue-1-en.pdf">PDF</a></sub>
    </td>
    <td align="center" width="33%">
      <a href="https://generalbots.org/magazine/viewer.html?issue=2026-11"><img src="https://generalbots.org/magazine/cover-2026-11.jpg" alt="General Bots Magazine Nº 02, November 2026 — O Cavalo de General Bots" width="230"></a><br>
      <sub><b>Nº 02 · Nov 2026</b><br><a href="https://generalbots.org/magazine/viewer.html?issue=2026-11">O Cavalo de General Bots</a> · <a href="https://generalbots.org/magazine/general-bots-magazine-2026-11-horse-issue-2-en.pdf">PDF</a></sub>
    </td>
    <td align="center" width="33%">
      <a href="https://generalbots.org/magazine/viewer.html?issue=2026-12"><img src="https://generalbots.org/magazine/cover-2026-12.jpg" alt="General Bots Magazine Nº 03, December 2026 — GB Lite" width="230"></a><br>
      <sub><b>Nº 03 · Dec 2026</b><br><a href="https://generalbots.org/magazine/viewer.html?issue=2026-12">GB Lite</a> · <a href="https://generalbots.org/en/magazine/viewer.html?issue=2026-12">English edition</a></sub>
    </td>
  </tr>
</table>


## What it looks like

Two surfaces on one platform: the desktop suite where people work, and the cloud console where an organisation is run.

### Desktop suite — `:3000`

<a href="generalbots-desktop.png"><img src="generalbots-desktop.png" alt="The General Bots desktop suite in its light theme, filling a browser window" width="100%"></a>

Every application opens as a window **inside one desktop shell**, so Chat, CRM, Drive, Mail, Calendar and Meetings sit side by side instead of in separate browser tabs. A theme manager switches the whole workspace between light, dark and wallpapered variants; the capture above is the light one. The suite is a plain web client served by `botui`, and the same client runs unchanged inside the Tauri wrapper (`botapp`) on desktop and mobile.

### Cloud console — `:4000`

<a href="generalbots-cloud.png"><img src="generalbots-cloud.png" alt="The General Bots cloud console in its dark theme, filling a browser window" width="100%"></a>

The control plane for running General Bots as a service: the **store**, **plans** and **offers**, organisation and workspace management, and the usage dashboard. It shares the brand's dark-first visual system, and the capture above is that theme. The console itself never handles credentials — login and signup live on their own surface at `:5000`.

---

## Why General Bots

Most "AI agent" tooling stops at a chat window. General Bots is the platform underneath it: an orchestration layer that connects frontier or local LLMs to real business systems, real documents and real workflows.

- **Multi-agent, not multi-chat.** Orchestrate several bots with distinct personalities, tools and knowledge bases from one dashboard.
- **Agentic AI workflows.** Autonomous task execution that plans, calls tools and reports back — in chat or over WhatsApp.
- **Sovereign by default.** Runs entirely offline or air-gapped. No data leaves your network unless you route it out.
- **Model-agnostic.** DeepSeek, Qwen, GLM, Kimi, MiniMax, Yi, Step, Doubao, OpenAI, Anthropic — or any OpenAI-compatible endpoint, including a local llama.cpp server.
- **Advanced RAG.** Agentic RAG, Graph RAG, persistent memory and multi-modal retrieval over PDFs, Word, Excel and web pages.
- **Low-code by design.** Bot behaviour is defined in BASIC dialogs and documents, so domain experts can contribute without a computer science degree.

You write this, and the bot is live:

```basic
' start.bas
USE KB "product-manual"
USE TOOL "create_ticket"

ADD_SUGGESTION "Check my order"
ADD_SUGGESTION "Open a support ticket"

TALK "Hi! I can check orders or open a ticket for you."
```

---

## Applications

Every application is a self-contained module that can be deployed alone or as part of the whole platform. This repository ships **80 suite applications** and **137 backend crates**; the catalogue below is the platform map, and every entry has its own icon in [`.github/svg/`](./.github/svg).

| | Application | What it does |
|---|-------------|--------------|
| <img src=".github/svg/server.svg" width="32"> | **Server**<br><sub>Core Platform</sub> | Web server, WebSocket messaging, REST API and request routing. Serves both the API and the web interface. |
| <img src=".github/svg/auth.svg" width="32"> | **Auth / Identity**<br><sub>Core Platform</sub> | OAuth 2.0, OpenID Connect, JWT validation and session management, with role-based access control on every endpoint. SSO-ready. |
| <img src=".github/svg/database.svg" width="32"> | **Shared / Database**<br><sub>Core Platform</sub> | PostgreSQL with managed schema definitions, shared models and common utilities used across every application. |
| <img src=".github/svg/ai-engine.svg" width="32"> | **AI Engine**<br><sub>Core Platform</sub> | LLM provider orchestration across DeepSeek, Qwen, GLM, Kimi, MiniMax, Yi or any OpenAI-compatible API. Automatic failover, token counting, streaming and cost tracking. |
| <img src=".github/svg/drive.svg" width="32"> | **Drive / Storage**<br><sub>Core Platform</sub> | S3-compatible object storage with upload, download, versioning and automatic indexing for search and RAG. Works with OtterIO, AWS S3 and Wasabi. |
| <img src=".github/svg/dashboards.svg" width="32"> | **Dashboards / Analytics**<br><sub>Core Platform</sub> | Real-time dashboards covering system health, business KPIs and custom visualisations. Exportable and embeddable. |
| <img src=".github/svg/ai-search.svg" width="32"> | **AI Search**<br><sub>Capabilities</sub> | Retrieval-augmented generation over PDFs, Word and Excel with sub-second semantic retrieval and cited answers. |
| <img src=".github/svg/bot-factory.svg" width="32"> | **Bot Factory**<br><sub>Capabilities</sub> | Rapid prototyping and multi-bot orchestration. Run many bots with distinct personalities from one dashboard. |
| <img src=".github/svg/broadcast.svg" width="32"> | **Broadcast**<br><sub>Capabilities</sub> | Omnichannel outbound messaging with AI-driven personalisation across WhatsApp, Telegram and SMS. |
| <img src=".github/svg/content-gen.svg" width="32"> | **Content Generation**<br><sub>Capabilities</sub> | Generate on-brand, SEO-optimised content in a consistent brand voice. |
| <img src=".github/svg/apis-in-basic.svg" width="32"> | **APIs in BASIC**<br><sub>Capabilities</sub> | Build REST endpoints using simplified BASIC syntax, for legacy integration and rapid delivery. |
| <img src=".github/svg/llm-tools.svg" width="32"> | **LLM Tools**<br><sub>Capabilities</sub> | Give the model real capabilities: web search, calculation and custom API calls. |
| <img src=".github/svg/talk-to-data.svg" width="32"> | **Talk to Data**<br><sub>Capabilities</sub> | Query SQL databases, Excel files and CSVs in plain language. |
| <img src=".github/svg/training.svg" width="32"> | **Training**<br><sub>Capabilities</sub> | Ingest institutional knowledge from Word, Excel and PDF documents with no coding. |
| <img src=".github/svg/advanced-rag.svg" width="32"> | **Advanced RAG**<br><sub>Capabilities</sub> | Agentic RAG, Graph RAG, persistent memory and multi-modal retrieval over the knowledge base. |
| <img src=".github/svg/calendar.svg" width="32"> | **Calendar**<br><sub>Business & Productivity</sub> | CalDAV integration with event creation, conflict detection and automated reminder workflows. Syncs with Google, Outlook and Apple Calendar. |
| <img src=".github/svg/email.svg" width="32"> | **Email**<br><sub>Business & Productivity</sub> | IMAP/SMTP integration with automatic templating, attachment handling and trigger-based workflows across inbox, starred, sent and scheduled folders. |
| <img src=".github/svg/meet.svg" width="32"> | **Meet / Video**<br><sub>Business & Productivity</sub> | Video conferencing with screen sharing, recording, transcription and auto-generated meeting notes. |
| <img src=".github/svg/documents.svg" width="32"> | **Documents, Sheets & Slides**<br><sub>Business & Productivity</sub> | Docs, Sheets and Slides editors with office-file import/export, formula evaluation and AI assistance. |
| <img src=".github/svg/channels.svg" width="32"> | **WhatsApp & Teams**<br><sub>Business & Productivity</sub> | WhatsApp Business API and the MS Teams bot framework, with template messages, proactive notifications and rich media. |
| <img src=".github/svg/crm.svg" width="32"> | **People / CRM**<br><sub>Business & Productivity</sub> | Contact management with CRM-style relationship tracking, tagging, deal pipelines and automated follow-up reminders. |
| <img src=".github/svg/knowledge-base.svg" width="32"> | **Knowledge Base**<br><sub>AI & Intelligence</sub> | Automatic document ingestion with chunking, embedding and semantic search. PDFs, Word files and web pages all become queryable. |
| <img src=".github/svg/web-automation.svg" width="32"> | **Web Automation**<br><sub>AI & Intelligence</sub> | Headless browser automation. Scrape sites, fill forms, capture screenshots and trigger workflows when a page changes. |
| <img src=".github/svg/search.svg" width="32"> | **Search**<br><sub>AI & Intelligence</sub> | Full-text and semantic search across everything indexed, combining keyword and vector matching with faceted filtering. |
| <img src=".github/svg/security.svg" width="32"> | **Security**<br><sub>Operations</sub> | Encryption, threat detection, audit logging and compliance reporting, built to LGPD, GDPR and HIPAA expectations. |
| <img src=".github/svg/monitoring.svg" width="32"> | **Monitoring**<br><sub>Operations</sub> | System health monitoring for CPU, memory, disk and network, with alert thresholds, escalation and uptime tracking. |
| <img src=".github/svg/analytics.svg" width="32"> | **Analytics**<br><sub>Operations</sub> | Event tracking, funnel analysis and conversion metrics across every channel. |
| <img src=".github/svg/rbac.svg" width="32"> | **RBAC & Multi-Tenancy**<br><sub>Enterprise</sub> | Fine-grained role-based access control and multi-tenant workspaces with complete data isolation between organisations. |
| <img src=".github/svg/on-premise.svg" width="32"> | **On-Premise Deployment**<br><sub>Enterprise</sub> | Runs entirely inside your own infrastructure with no cloud dependency and no data leaving the network. Air-gapped deployments supported. |
| <img src=".github/svg/compliance.svg" width="32"> | **Compliance (LGPD, GDPR)**<br><sub>Enterprise</sub> | Data subject requests, right to erasure, audit trails, retention policies and anonymisation tooling. |

Beyond the in-browser suite, the same agent layer drives **WhatsApp Business**, **MS Teams**, **Telegram** and **email**.


---

## Architecture

One Rust workspace, **ten role binaries**, and **cells** — independent write/failure domains that scale from a laptop to a multi-cell provider.

<a href=".github/svg/diagram-platform.svg"><img src=".github/svg/diagram-platform.svg" alt="Platform architecture: clients and channels reach botgateway and botrealtime, the ten role binaries run inside a cell with cell-local data services, and the directory tier maps each tenant, workspace or project to one cell" width="1500"></a>

### Ten role binaries

Instead of one monolith, the runtime is split into ten role binaries defined by `botcontracts::roles::ExecutionRole`. Each role declares its own capabilities, worker limits and whether it serves public HTTP:

| Role binary | Capabilities | What it does |
|---|---|---|
| `botgateway` | HTTP · Auth · Dispatch | Public HTTP API, OAuth/OIDC auth, HTMX and WebSocket routing; runs migrations and supervises the eight workers. Serves `8080` (rootless `3080`, installed `5858`). |
| `botrealtime` | Realtime · Dispatch | Realtime WebSocket fan-out and the suite `3000`, cloud `4000` and login `5000` UI surfaces (installed `BOTUI_PORT` `5859`). |
| `botoffice` | Office | Office document workers: DOCX, XLSX and PPTX conversions, rendering and comparison jobs. |
| `botagents` | Basic · Automation | BASIC (Rhai) dialogs, agents and automation background loops. |
| `botinference` | Inference · Embeddings | LLM routing, embeddings and local llama.cpp inference. |
| `botvibe-control` | VibeControl | Vibe AI dev environment: projects, metering and deploy control. |
| `botvibe-host` | VibeHost | VM/Incus host for project and agent environments; never serves general HTTP. |
| `botmail` | Mail | Mail delivery, ingest and mailbox sync. |
| `botscheduler` | Scheduler | Owns database migrations, cron and scheduler leases. |
| `botintegrationworker` | Integrations | OAuth providers, sync/retry, webhooks and external integrations. |

`botgateway` supervises the eight workers (`botoffice`, `botagents`, `botinference`, `botvibe-control`, `botvibe-host`, `botmail`, `botscheduler`, `botintegrationworker`) as a start/stop group: a missing executable fails startup and a failed worker takes down the group so systemd restarts a complete set. `GB_SERVER_ROLE=all` selects the compatibility `local` cell; `botserver-tools` ships as the operator utility. The 137 domain crates (`botcrm`, `botcalendar`, `botdrive`, `botlearn`, `botcloud`, …) remain the platform's business logic, shared by the roles.

### Cell architecture

A **cell** is an independent write and failure domain (`botcontracts::cell`). Each cell owns its own:

- **PostgreSQL authority**, **Valkey namespace** and **object-storage prefix**
- **Event partitions** (power of two, up to 4,096) and **Vibe placement shards** (up to 1,024)
- **Scheduler leases**, connection-node budgets and reserved headroom

The **directory tier is the only global metadata lookup**: it resolves a tenant, workspace or project to exactly one cell. Live frames, job claims, sessions and VM placement never cross a global authority. Cluster enrollment, machine roles and draining live in `botcontracts::cluster`; workload placement and host fencing in `botcontracts::placement`; dispatch in `botcontracts::dispatch`.

A single machine running `--role all` is the implicit `local` cell. The same contracts scale out to multi-machine and multi-cell deployments without changing application code.

A message flows as: WebSocket → session → `start.bas` (once per session) → knowledge-base injection → LLM or direct tool execution → streamed response, over the BASIC engine, the drive compiler and the app registry that gives the model a UI automation surface. Message type `6` skips the model entirely and runs the compiled `.ast` through Rhai. The drive tenancy model (`{org}.gborg → {workspace}.gbai → {bot}`) is discovered from object storage at runtime.

The long-form version — every module, the security crates, the RAG modes — is in **[BotBook → Architecture](https://github.com/generalbots/botbook/blob/main/src/02-architecture-packages/architecture.md)**.

### Ports

| Port | Service | What it serves |
|------|---------|----------------|
| 3000 | botrealtime / botui (suite) | Desktop suite and the 80 applications |
| 4000 | botrealtime / botui (cloud) | Store, plans, dashboard, organizations |
| 5000 | botrealtime / botui (login) | Login and signup — the only auth surface |
| 8080 | botgateway | REST API and WebSocket (rootless `3080`, installed `5858`) |

---

## Getting Started

### Download the desktop app (Linux x86_64)

Product releases use `vMAJOR.MINOR.PATCH` tags and carry the desktop assets. General Bots Lite is published separately under `gblite-v*` tags and takes GitHub's `/releases/latest` alias, so pin the newest `v*` product tag from the [Releases page](https://github.com/generalbots/generalbots/releases) (replace `v7.0.36` in the commands below when a newer product tag is available):

```bash
curl -fL -O https://github.com/generalbots/generalbots/releases/download/v7.0.36/generalbots-linux-x86_64.tar.gz
curl -fL -O https://github.com/generalbots/generalbots/releases/download/v7.0.36/SHA256SUMS-linux
sha256sum -c <(grep ' generalbots-linux-x86_64.tar.gz' SHA256SUMS-linux)
tar -xzf generalbots-linux-x86_64.tar.gz
cd generalbots-*-linux-x86_64
./install.sh        # per-user install, no root required
general-bots        # first run opens the setup wizard
```

Component (`alm-*`, `pythonbox-*`, `drive-bin-*`) and mobile builds are pre-releases. See [`desktop/linux/README.txt`](./desktop/linux/README.txt) for the full platform matrix.

### Requirements

- **Rust** — a recent stable toolchain from [rustup.rs](https://rustup.rs) (edition 2021)
- **Git**
- **mold** (optional, faster linking) — `sudo apt-get install mold`

### Run it

For a rootless Linux development session with the web services, run
`./restart.sh --user` from the checkout. It runs `./DEV-DEPENDENCIES.sh --user`,
builds BotServer and BotUI, and keeps both processes attached to the terminal.
The setup uses the host C toolchain and prepares a local PostgreSQL client
library. BotUI listens on port 3000 and BotServer on port 3080 by default.
Set `PORT` and `BOTUI_PORT` to choose other ports.
The default web development profile skips bundled Zitadel. Configure an identity
provider if you need to test sign-in.

```bash
git clone https://github.com/generalbots/generalbots
cd generalbots
./restart.sh
```

`restart.sh` stops anything already running, builds botserver and botui in order, and starts both. BotServer then provisions its own stack — PostgreSQL, Vault, OtterIO, Valkey, Zitadel, Qdrant and a local llama.cpp server — and reads every credential from Vault. No global database or Redis install is needed or wanted.

Once it is up:

- **Suite** → http://localhost:3000
- **Cloud** → http://localhost:4000
- **Login** → http://localhost:5000/login
- **API** → http://localhost:8080/health (use `http://localhost:$PORT/health`, default `3080`, for the rootless `./restart.sh --user` profile)

First boot downloads the stack and models, so give it a few minutes. Logs go to `botserver.log` and `botui.log`:

```bash
tail -f botserver.log botui.log
```

### Run just the API

```bash
cd botserver
cargo run -- --noconsole
```

---

## Building Bots

Bots are directories, not code. A bot lives in Drive as `{bot}.gbai/` and is picked up automatically:

```
mybot.gbai/
├── mybot.gbdialog/     # BASIC scripts: start.bas, tables.bas, {tool}.bas
├── mybot.gbkb/         # documents to index for retrieval
├── mybot.gbot/         # bot configuration
└── mybot.gbdrive/      # generated files and reports
```

Four keywords cover most of it:

```basic
USE KB "manual"          ' index documents and retrieve from them
USE TOOL "create_ticket" ' expose a tool to the LLM
TALK "How can I help?"   ' reply to the user
CALL "other_script"      ' run another dialog
```

Browse the [BASIC keyword reference](https://github.com/generalbots/botbook/blob/main/src/04-basic-scripting/generated/index.md) for signatures and worked examples.

---

## Repository Layout

| Directory | What it is |
|-----------|------------|
| `botserver/` | Platform core — API, agents, BASIC engine, 137 crates |
| `botui/` | Web front end — suite, cloud and login servers |
| `botapp/` | Tauri desktop wrapper |
| `botlib/` | Shared types and utilities |
| `bottemplates/` | Ready-made bot templates |
| `bottest/` | Cross-crate integration tests |
| `botdevice/` | Device and IoT integrations |
| `botplugin/` | Browser extension |
| `botmodels/` | Multimodal AI inference service (Python) |

This is a single repository — there are no git submodules. Push to `origin` for the public mirror; pushing to `alm` triggers the CI/CD pipeline that builds and deploys, so confirm first.

---

## Contributing

Read **[AGENTS.md](./AGENTS.md)** before opening a pull request. It carries the coding rules, security directives and testing workflow the project holds to: no `unwrap()`/`expect()` in production paths, no `#[allow()]` suppressions, no CDN assets, and files kept under 450 lines.

Before adding a `.md` file, search [BotBook](https://github.com/generalbots/botbook) for existing documentation.


---

## License

MIT License — see [LICENSE](./LICENSE). Each subproject carries its own copy (`botserver/LICENSE`, `botui/LICENSE`, `botlib/LICENSE.txt`, …).

General Bots has been developed as open source since 2017.

<p align="center"><sub>Built in Rust · 2.5M+ lines of Rust code · <a href="https://generalbots.org">generalbots.org</a></sub></p>
