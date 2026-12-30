<p align="center"><img src="logo.svg" alt="General Bots" width="200"></p>

# General Bots

**The open-source, self-hosted replacement for Microsoft 365 and Google Workspace — AI-native, multi-agent and built in Rust.**

General Bots gives you 80 sovereign applications — Chat, CRM, Mail, Docs, Sheets, Slides, Drive, Calendar, Meetings, Vibe and Advanced RAG — running as one platform on your own infrastructure, with local or hosted LLMs. Your cloud, your data, your rules.

[Website Lite](https://generalbots.org)  · [Website Standard](https://standard.generalbots.org/) · [Documentation](https://docs.generalbots.org) · [Features](https://features.generalbots.org/) · [Blog](https://generalbots.org/blog/)

[![License](https://img.shields.io/badge/license-MIT-blue.svg)](./LICENSE)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-orange.svg?logo=rust&logoColor=white)](https://www.rust-lang.org/)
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
      <sub><b>Nº 01 · Oct 2026</b><br><a href="https://generalbots.org/magazine/viewer.html?issue=2026-10">Preto &amp; Branco Véio</a> · <a href="https://generalbots.org/magazine/general-bots-magazine-2026-10-black-white-issue-1-pt.pdf">PDF</a></sub>
    </td>
    <td align="center" width="33%">
      <a href="https://generalbots.org/magazine/viewer.html?issue=2026-11"><img src="https://generalbots.org/magazine/cover-2026-11.jpg" alt="General Bots Magazine Nº 02, November 2026 — O Cavalo de General Bots" width="230"></a><br>
      <sub><b>Nº 02 · Nov 2026</b><br><a href="https://generalbots.org/magazine/viewer.html?issue=2026-11">O Cavalo de General Bots</a> · <a href="https://generalbots.org/magazine/general-bots-magazine-2026-11-horse-issue-2-pt.pdf">PDF</a></sub>
    </td>
    <td align="center" width="33%">
      <a href="https://generalbots.org/magazine/viewer.html?issue=2026-12"><img src="https://generalbots.org/magazine/cover-2026-12.jpg" alt="General Bots Magazine Nº 03, December 2026 — GB Lite" width="230"></a><br>
      <sub><b>Nº 03 · Dec 2026</b><br><a href="https://generalbots.org/magazine/viewer.html?issue=2026-12">GB Lite</a> · <a href="https://generalbots.org/magazine/general-bots-magazine-2026-12-gb-lite-issue-3-pt.pdf">PDF</a></sub>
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

Two Rust services, one workspace, thirteen platform services behind them.

<a href=".github/svg/diagram-platform.svg"><img src=".github/svg/diagram-platform.svg" alt="Platform architecture: clients and channels reach Caddy, which routes to botui on three ports and to botserver, whose message pipeline runs channel_entry to consent gate to start.bas to knowledge base retrieval to the API catalog to tool execution and out to the client, over the BASIC engine, drive compiler and app registry, with the AI layer, data services and drive tenancy model below" width="1500"></a>

The full picture, top to bottom. **Clients and channels** reach **Caddy**, which routes to **botui** (three ports, one binary) and **botserver** (`8080`, HTTP and WebSocket). Inside botserver a message runs `channel_entry → consent_gate → start.bas → kb/RAG → api_catalog → tool_exec → sink`, over the BASIC (Rhai) engine, the drive compiler and the app registry that gives the model a UI automation surface. Below that sit the **AI layer** — `botllm` routing across Claude, Bedrock, Vertex, GLM, Kimi, Kiro or a local llama.cpp — the **data services** (PostgreSQL, Vault, Valkey, OtterIO, Zitadel, Qdrant, Stalwart, LiveKit) and the **drive tenancy model** (`{org}.gborg → {workspace}.gbai → {bot}`) that `drive_monitors` discovers from object storage at runtime.

**botserver** is the platform core: 137 domain and support crates (`botcrm`, `botcalendar`, `botdrive`, `botlearn`, `botcloud`, …). Business logic belongs there, not in the API surface.

**botui** serves the front end on three ports from a single binary: the desktop suite on `3000`, the cloud/SaaS pages on `4000`, and login/signup on `5000`.

A message flows as: WebSocket → session → `start.bas` (once per session) → knowledge-base injection → LLM or direct tool execution → streamed response. Message type `6` skips the model entirely and runs the compiled `.ast` through Rhai.

The long-form version — every module, the two security crates, the RAG modes — is in **[BotBook → Architecture](https://github.com/generalbots/botbook/blob/main/src/02-architecture-packages/architecture.md)**.

### Ports

| Port | Service | What it serves |
|------|---------|----------------|
| 3000 | botui (suite) | Desktop suite and the 80 applications |
| 4000 | botui (cloud) | Store, plans, dashboard, organizations |
| 5000 | botui (login) | Login and signup — the only auth surface |
| 8080 | botserver | REST API and WebSocket |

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

## Winter of Code 6.0

E-mail **contact@generalbots.org** to be added as a collaborator. Pick one focus area, open or claim a small issue, and ship a sliced MVP inside the platform as it exists today.

| # | Focus area | GitHub label |
|---|------------|--------------|
| 1 | **Chat/Drive** — Chat, Drive, files, uploads, search, sharing, RAG, agents, WebSocket, offline | `Chat/Drive` |
| 2 | **Office Apps** — Docs, Sheets, Slides, Email/Mail: editing fidelity, import/export, collaboration | `Office Apps` |
| 3 | **Business Apps** — XRM, Billing, POS, Retail, HR, Tax, Banking, Campaigns, Approvals, Tickets | `Business Apps` |
| 4 | **Utility Apps** — Calendar, Tasks, Meet, Notes, People, Database, Research, Translation, Weather, Photos, Player, Browser, Terminal, Settings | `Utility Apps` |
| 5 | **Vibe** — AI Dev Environment: projects, code generation, databases, deploy/publish, Incus VMs, metering | `Vibe` |
| 6 | **Channels & Integrations** — Email, WhatsApp, Telegram, Teams, Slack, SMS, voice, OAuth2, webhooks, sync/retry, redaction | `Channels & Integrations` |
| 7 | **Architecture** — Rust crates, multi-tenancy, RBAC, security, storage, mail, RAG, observability, migrations, backups | `Architecture` |
| 8 | **Cloud/SaaS & Entrepreneurship** — provisioning, sovereign cloud, domains/white-label, billing/metering, onboarding, go-to-market | `Cloud/SaaS` |

<details>
<summary>Suggested prompt for your LLM</summary>

```text
You are my coding partner for General Bots (Winter of Code 6.0). Do the technical work for me.

1. Clone the repo and start from main:
   git clone https://github.com/generalbots/generalbots.git
   cd generalbots
   git pull --rebase origin main

2. Read AGENTS.md and follow it.
   No unwrap()/expect() in production paths, no #[allow()], no CDN assets,
   files under 450 lines, no secrets/PII, no scattered Markdown docs.

3. Help me choose one small slice, then open my own GitHub issue describing it.
   Let the issue guide the work.

4. Commit directly to main if I feel secure and the change is small.
   Otherwise use a short-lived branch named issue-<number>-<short-name> or a
   fork and open a PR to main.

5. Before pushing, rebase on origin/main.
   Keep commits small, stage explicit paths only, never git add -A,
   and do not touch unrelated files.
   Put unfinished work behind feature flags.

6. Push to main or open the PR.

Never force-push shared history, never commit secrets.
If main breaks, fix it or revert immediately.
```

</details>

---

## Contributing

Read **[AGENTS.md](./AGENTS.md)** before opening a pull request. It carries the coding rules, security directives and testing workflow the project holds to: no `unwrap()`/`expect()` in production paths, no `#[allow()]` suppressions, no CDN assets, and files kept under 450 lines.

**Winter of Code 6.0 students:** email **me@rodrigorodriguez.com** from the email linked to your GitHub account with your GitHub username and chosen path to receive direct collaborator access to `generalbots/generalbots` (no fork needed). Start at the pinned **[WoC 6.0 — START HERE (#4855)](https://github.com/generalbots/generalbots/issues/4855)**, pick an area/path, claim an issue and commit directly on `main` (no PR required; use an `issue-<number>-…` / `epic-<number>-…` branch only when needed). Post the weekly update on your issue.

Before adding a `.md` file, search [BotBook](https://github.com/generalbots/botbook) for existing documentation.


---

## License

MIT License — see [LICENSE](./LICENSE). Each subproject carries its own copy (`botserver/LICENSE`, `botui/LICENSE`, `botlib/LICENSE.txt`, …).

General Bots has been developed as open source since 2017.

<p align="center"><sub>Built in Rust · 536,000+ lines · <a href="https://generalbots.org">generalbots.org</a></sub></p>
