# General Bots Documentation (BotBook)

<p align="center"><img src="../logo.svg" alt="General Bots" width="200"></p>

**Version:** 7.2.2
**Purpose:** Comprehensive documentation for General Bots (mdBook format)

---

## Overview

BotBook is the official documentation set for General Bots, written in [mdBook](https://rust-lang.github.io/mdBook/). It covers the guides, API references, tutorials and architecture notes for the whole platform.

The published version is at **[docs.generalbots.org](https://docs.generalbots.org)**.

---

## Architecture

<img src="src/assets/platform-architecture.svg" alt="General Bots Platform Architecture" style="max-width: 100%; height: auto;">

---

## Repository Layout

General Bots is one Rust workspace. BotBook lives beside the code it documents:

| Directory | Description |
|-----------|-------------|
| `botserver/` | Core API server, domain crates, BASIC engine, provisioning and integrations |
| `botui/` | Web UI — desktop suite, cloud console and login surfaces |
| `botapp/` | Tauri desktop/mobile wrapper |
| `botlib/` | Shared Rust library — common types, HTTP client, utilities |
| `bottemplates/` | Bot, app, prompt and site templates |
| `botbook/` | Documentation — mdBook source, editions and the Astro docs site |
| `botmodels/` | Multimodal AI inference service (Python companion) |
| `bottest/`, `botsampledocs/`, `scripts/` | Tests, fidelity corpus and Rust tooling |

---

## Quick Start

### Prerequisites

- **Rust** (latest stable) — [Install from rustup.rs](https://rustup.rs/)
- **Git** — [Download from git-scm.com](https://git-scm.com/downloads)
- **mdBook** (optional, for the mdBook build) — `cargo install mdbook`

### Run the Server

```bash
# Clone the single repository and use the supported rootless dev path
git clone https://github.com/generalbots/generalbots
cd generalbots
./restart.sh --user
```

On first boot, BotServer provisions its local service stack (PostgreSQL,
Vault, OtterIO, Valkey, Qdrant and the other configured services), applies
migrations and starts BotUI on port `3000` and BotServer on port `3080` by
default. To run just the server:

```bash
cd botserver
cargo run -- --noconsole
```

The API listens on `http://127.0.0.1:8080` in the container/product profile.

### Run the Desktop App

```bash
# From the repository root
cd botapp
cargo tauri dev --features desktop-local
```

The desktop window loads the suite from the Rust dev static server in
`scripts/botcheck/static-server` and expects BotServer on port `8080`.

### Build Documentation

```bash
cd botbook

# Build documentation (mdBook)
mdbook build
mdbook serve --open
```

The published Astro site lives in `botbook/site/`; see its README for the
content-generation and build commands.

---

## Key Features

### Multi-Vendor LLM API
Unified interface for OpenAI, Groq, Claude, Anthropic, and local models.

### MCP + LLM Tools Generation
Instant tool creation from code and functions - no complex configurations.

### Semantic Caching
Intelligent response caching achieving **70% cost reduction** on LLM calls.

### Web Automation Engine
Browser automation combined with AI intelligence for complex workflows.

### Enterprise Data Connectors
Native integrations with CRM, ERP, databases, and external services.

### Git-like Version Control
Full history with rollback capabilities for all configurations and data.

---

## 4 Essential Keywords

General Bots provides a minimal, focused system:

```basic
USE KB "knowledge-base"    ' Load knowledge base into vector database
CLEAR KB "knowledge-base"  ' Remove KB from session
USE TOOL "tool-name"       ' Make tool available to LLM
CLEAR TOOLS                ' Remove all tools from session
```

---

## Documentation Structure

```
botbook/
├── book.toml          # mdBook configuration
├── src/
│   ├── SUMMARY.md     # Table of contents
│   ├── README.md      # Introduction
│   ├── 01-getting-started/       # Install and first run
│   ├── 02-architecture-packages/ # Workspace, packages, templates
│   ├── 03-knowledge-ai/          # Knowledge bases and AI
│   ├── 04-basic-scripting/       # BASIC language reference
│   ├── 05-multi-agent/           # Multi-bot orchestration
│   ├── 06-channels/              # WhatsApp, Teams, email, web
│   ├── 07-user-interface/        # Suite apps and guides
│   ├── 08-rest-api-tools/        # REST/WebSocket reference and tools
│   ├── 09-security/              # Security and compliance
│   ├── 10-configuration-deployment/
│   ├── 11-hardware-scaling/
│   ├── 12-ecosystem-reference/   # Schema, catalogs, reference
│   ├── 13-ai-os/
│   ├── 14-office/                # Docs, Sheets, Slides
│   └── assets/                   # Images and diagrams
├── editions/          # Lite, Standard, Ops and Dev books (toc.json + content)
├── site/              # Astro docs site (see site/README.md)
└── redirects.json     # Legacy URL redirect map
```

Generated output (`book/`, `site/dist/`) is not committed.

---

## Documentation Writing Guidelines

### Keyword Naming Rules - MANDATORY

**Keywords NEVER use underscores. Always use spaces.**

| Write This | NOT This |
|------------|----------|
| `SEND MAIL` | `SEND_MAIL` |
| `GENERATE PDF` | `GENERATE_PDF` |
| `MERGE PDF` | `MERGE_PDF` |
| `DELETE` | `DELETE_HTTP` |
| `SET HEADER` | `SET_HEADER` |
| `FOR EACH` | `FOR_EACH` |

#### Correct Syntax Examples
```basic
SEND MAIL to, subject, body, attachments
GENERATE PDF template, data, output
MERGE PDF files, output
DELETE "url"
ON ERROR RESUME NEXT
SET BOT MEMORY key, value
KB STATISTICS
```

#### NEVER Use Underscores
```basic
SEND_MAIL          ' WRONG!
GENERATE_PDF       ' WRONG!
DELETE_HTTP        ' WRONG!
```

---

### Official Icons - MANDATORY

**NEVER generate icons with LLM. Use official SVG icons from `botui/ui/suite/assets/icons/`**

#### Usage in Documentation
```markdown
<!-- Reference icons in docs -->
![Chat](../botui/ui/suite/assets/icons/gb-chat.svg)

<!-- With HTML for sizing -->
<img src="../botui/ui/suite/assets/icons/gb-analytics.svg" alt="Analytics" width="24">
```

#### Required Icons
```
botui/ui/suite/assets/icons/
├── gb-logo.svg        # Main GB logo
├── gb-bot.svg         # Bot/assistant
├── gb-analytics.svg   # Analytics
├── gb-calendar.svg    # Calendar
├── gb-chat.svg        # Chat
├── gb-drive.svg       # File storage
├── gb-mail.svg        # Email
├── gb-meet.svg        # Video meetings
├── gb-tasks.svg       # Task management
└── ...
```

All icons use `stroke="currentColor"` for CSS theming.

---

### NO ASCII Diagrams - MANDATORY

**NEVER use ASCII art diagrams. ALL diagrams must be SVG.**

#### Prohibited ASCII Patterns
```
┌─────────┐    ╔═══════╗    +-------+
│  Box    │    ║ Box   ║    | Box   |
└─────────┘    ╚═══════╝    +-------+
```

#### What to Use Instead

| Instead of... | Use... |
|---------------|--------|
| ASCII box diagrams | SVG diagrams in `assets/` |
| ASCII flow charts | SVG with arrows and boxes |
| ASCII directory trees | Markdown tables |

---

### SVG Diagram Guidelines

All SVGs must support light/dark modes:

```xml
<style>
  .title-text { fill: #1E1B4B; }
  .main-text { fill: #334155; }
  
  @media (prefers-color-scheme: dark) {
    .title-text { fill: #F1F5F9; }
    .main-text { fill: #E2E8F0; }
  }
</style>
```

---

### Conversation Examples

Use WhatsApp-style HTML format for bot interactions:

```html
<div class="wa-chat">
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Hello! How can I help?</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>I want to enroll</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
</div>
```

---

### Source Code References

| Topic | Source Location |
|-------|-----------------|
| BASIC Keywords | `botserver/crates/botbasic_*/src/keywords/` and local `botserver/src/basic/keywords/` |
| Database Models | `botschema/src/` |
| API Routes | `botserver/src/main_module/routes/` |
| Configuration | `botserver/src/core/` and `botserver/crates/botcore/src/` |
| Templates | `bottemplates/` |

---

### Documentation Accuracy Rules

```
- All documentation MUST match actual source code
- Extract real keywords from `botserver/crates/botbasic_*/src/keywords/`
- Use actual examples from `bottemplates/`
- Use the product version from `[workspace.package]` in the root `Cargo.toml`
- No placeholder content - only verified features
```

---

## Architecture Details

### botserver (Core)
The main API server handling:
- LLM orchestration and prompt management
- Multi-channel communication (WhatsApp, Teams, Email, Web)
- File storage and drive management
- Task scheduling and automation
- Authentication and authorization

### botui (Web Interface)
Pure web UI with zero native dependencies:
- **Suite**: Full-featured multi-app interface
- **Minimal**: Lightweight single-page chat
- HTMX-powered for minimal JavaScript
- Works in any browser

### botapp (Desktop)
Tauri wrapper adding native capabilities:
- Local file system access
- System tray integration
- Native dialogs and notifications
- Desktop-specific features

### botlib (Shared Library)
Common Rust code shared across projects:
- HTTP client for botserver communication
- Shared types and models
- Branding and configuration utilities
- Error handling

---

## Security

- **MIT License** - Permissive open source
- **Self-hosted** - Your data stays on your infrastructure
- **Enterprise-grade** - 5+ years of stability
- **No vendor lock-in** - Open protocols and standards

Report security issues to: **security@generalbots.org**

---

## Why General Bots?

| vs. Alternative | General Bots Advantage |
|-----------------|----------------------|
| **ChatGPT/Claude** | Automates entire business processes, not just chat |
| **n8n/Make** | Simpler approach with minimal programming |
| **Microsoft 365** | User control, not locked ecosystems |
| **Salesforce** | Open-source AI orchestration connecting all systems |

---

## Links

- **Website:** [generalbots.org](https://generalbots.org)
- **Documentation:** [docs.generalbots.org](https://docs.generalbots.org)
- **BotBook source:** `botbook/` in this repository
- **Getting started:** [BotBook → Getting Started](./src/01-getting-started/README.md)
- **API Reference:** [BotBook → REST API and tools](./src/08-rest-api-tools/README.md)
- **Architecture:** [BotBook → Architecture](./src/02-architecture-packages/architecture.md)
- **Contributing:** [AGENTS.md](../AGENTS.md)
- **Stack Overflow:** Tag questions with `generalbots`
- **Video Tutorial:** [7 AI General Bots LLM Templates](https://www.youtube.com/watch?v=KJgvUPXi3Fw)

---

## Contributing

We welcome contributions! Read [AGENTS.md](../AGENTS.md) and
[Maintaining BotBook](./AGENTS.md) before opening a pull request.

### Contributors

<a href="https://github.com/generalbots/generalbots/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=generalbots/generalbots" />
</a>

---

## Remember

- **Accuracy** - Must match botserver source code
- **Completeness** - No placeholder sections
- **Clarity** - Accessible to BASIC enthusiasts
- **Keywords** - NEVER use underscores - always spaces
- **NO ASCII art** - Use SVG diagrams only
- **Official icons** - Use icons from botui/ui/suite/assets/icons/
- **Version** - Match the root Cargo manifest
- **GIT WORKFLOW** - Commit to the single repository and push to `origin`

---

## License

General Bots is licensed under the **MIT License**.

This program is free software, released under the MIT License. You may use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, subject to the conditions in the LICENSE file. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND.

Copyright (c) GeneralBots.org. All rights reserved.

---

> **Code Name:** [Guaribas](https://en.wikipedia.org/wiki/Guaribas) (a city in Brazil, state of Piauí)
>
> *"No one should have to do work that can be done by a machine."* - Roberto Mangabeira Unger