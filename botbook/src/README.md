<div align="center">
  <img src="assets/gb-logo.svg" alt="General Bots" width="140">
</div>

# General Bots Documentation

Welcome to the General Bots documentation. This guide explains how to install,
configure, extend and deploy General Bots: the Rust multi-agent AI platform
with a desktop suite, cloud console, BASIC scripting, knowledge bases and
office applications.

## About This Documentation

This documentation describes the current General Bots release. The product
version is defined by the root `Cargo.toml`. The published site is
[docs.generalbots.org](https://docs.generalbots.org); the source lives in
`botbook/src/` with multilingual editions under `botbook/editions/`.

The published reference pages under `src/08-rest-api-tools/generated/` and
`src/12-ecosystem-reference/schema/` are generated from the code. Use the
source paths in [AGENTS.md](../AGENTS.md) and [Maintaining BotBook](../AGENTS.md)
as the authority when updating a page.

## What Is General Bots?

General Bots is an open-source, self-hosted AI automation platform written in
Rust. Its main pieces are:

- **BotServer** (`botserver/`) — API, WebSocket, BASIC/Rhai runtime, agents,
  knowledge-base retrieval, integrations and the app registry.
- **BotUI** (`botui/`) — one Axum binary serving the desktop suite (`:3000`),
  cloud console (`:4000`) and login surface (`:5000`).
- **BotApp** (`botapp/`) — Tauri desktop and mobile wrapper around BotUI.
- **BotLib** (`botlib/`) — shared types, branding, i18n catalogues and utilities.
- **BotBook** (`botbook/`) — this documentation, the four editions and the
  Astro docs site.
- **BotModels** (`botmodels/`) — optional Python companion service for
  multimodal inference (image, video, speech, vision and music).

Bots are folders in Drive (`*.gbai`) made of BASIC dialogs (`.gbdialog`),
knowledge-base documents (`.gbkb`), bot configuration (`.gbot`), UI themes and
other packages. Templates under `bottemplates/` provide working starting points.

## Getting Started

1. Follow [Getting Started](./01-getting-started/README.md) to install and run
   the platform.
2. Read [Architecture & Packages](./02-architecture-packages/README.md) to
   understand the workspace and `.gbai` package layout.
3. Learn the BASIC language in
   [BASIC Scripting](./04-basic-scripting/README.md).
4. Explore the suite apps in
   [User Interface](./07-user-interface/README.md), including
   [Docs, Sheets and Slides](./14-office/README.md).
5. Use the [REST API & Tools](./08-rest-api-tools/README.md) reference for
   automation and integrations.

## Documentation Map

| Chapter | Contents |
|---------|----------|
| [01 Getting Started](./01-getting-started/README.md) | Install, local domains, first bot, sessions |
| [02 Architecture & Packages](./02-architecture-packages/README.md) | Workspace crates, `.gbai` packages, templates, deployment |
| [03 Knowledge & AI](./03-knowledge-ai/README.md) | Knowledge bases, RAG, AI features |
| [04 BASIC Scripting](./04-basic-scripting/README.md) | Keywords, dialogs, templates and scripting |
| [05 Multi-Agent](./05-multi-agent/README.md) | Multiple bots, routing and orchestration |
| [06 Channels](./06-channels/README.md) | Web, WhatsApp, Teams, email and other channels |
| [07 User Interface](./07-user-interface/README.md) | Suite apps, desktop shell, i18n and how-to guides |
| [08 REST API & Tools](./08-rest-api-tools/README.md) | API reference, tooling and integration |
| [09 Security](./09-security/README.md) | Security model, compliance and active-content rules |
| [10 Configuration & Deployment](./10-configuration-deployment/README.md) | Settings, services, operations and runbooks |
| [11 Hardware & Scaling](./11-hardware-scaling/README.md) | Sizing, scaling and mobile |
| [12 Ecosystem Reference](./12-ecosystem-reference/README.md) | Generated schema/catalog reference and glossary |
| [13 AI OS](./13-ai-os/README.md) | OS-level capabilities and skills |
| [14 Office](./14-office/README.md) | Docs, Sheets, Slides, fidelity and limitations |

## Technology Stack

Rust 2021 · Axum + Tower + Tokio · Diesel + PostgreSQL · Valkey-compatible
cache · S3-compatible Drive storage (OtterIO) · Qdrant vector search · Rhai
BASIC engine · Vault secrets · Tauri desktop shell.

## Project Information

MIT license. Source repository:
<https://github.com/generalbots/generalbots>. Maintained by open-source
contributors from GeneralBots.org and the community.

## Documentation Status

Documentation is a living document. When a sentence disagrees with the code,
the source is the authority: check the relevant file under `botserver/`,
`botui/`, `botapp/`, `botlib/`, `botschema/` or `bottemplates/`. Report gaps
and submit improvements through the GitHub issue tracker and pull requests.

## Next Steps

Start with [Getting Started](./01-getting-started/README.md) for installation,
or read [Architecture & Packages](./02-architecture-packages/README.md) for the
platform overview.
