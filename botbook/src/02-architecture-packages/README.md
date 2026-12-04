# Chapter 2: Architecture & Packages 🟡 BETA

Architecture and deployment reference for developers.

## Overview

botserver is built in Rust with a modular architecture. Extend it by creating custom keywords, services, or entire applications.

## Architecture

```
┌─────────────────────────────────────────┐
│              Web Server (Axum)          │
├─────────────────────────────────────────┤
│         BASIC Runtime (Rhai)            │
├──────────┬──────────┬──────────┬────────┤
│   LLM    │ Storage  │  Vector  │ Cache  │
│ Service  │ (OtterIO)  │ (Qdrant) │(Valkey)│
├──────────┴──────────┴──────────┴────────┤
│            PostgreSQL                   │
└─────────────────────────────────────────┘
```

## Deployment Options

| Method | Use Case | Guide |
|--------|----------|-------|
| **Local** | Development | [Installation](../01-getting-started/installation.md) |
| **Docker** | Production | [Docker Deployment](./docker-deployment.md) |
| **Incus** | Isolated components | [Container Deployment](./containers.md) |

## Module Structure

| Module | Purpose |
|--------|---------|
| `web_server` | HTTP/WebSocket handling |
| `basic` | BASIC language runtime |
| `llm` | LLM provider integration |
| `drive` | Object storage |
| `shared` | Database models |

## Creating Custom Keywords

```rust
// In src/basic/keywords/my_keyword.rs
pub fn my_keyword(context: &mut EvalContext) -> Result<Dynamic, Box<EvalError>> {
    // Your keyword logic
    Ok(Dynamic::from("result"))
}
```

Register in `keywords/mod.rs` and rebuild.

## Autonomous Task AI

General Bots enables **autonomous task execution** where the machine does the work:

```
Human describes intent → AI plans → AI generates → AI deploys → AI monitors
```

Key concepts:
- **Intent Compilation** - LLM translates natural language to execution plans
- **CREATE SITE** - Generates HTMX apps bound to botserver API
- **.gbdrive** - Cloud-synced workspace for all task files
- **Autonomous Execution** - System runs plans with approval gates

See [Autonomous Task AI](./autonomous-tasks.md) for complete documentation.

## Chapter Contents

- [Architecture Overview](./architecture.md) - System design
- [Building from Source](./building.md) - Compilation guide
- [Container Deployment (Incus)](./containers.md) - Linux containers
- [Docker Deployment](./docker-deployment.md) - Docker setup
- [Scaling](./scaling.md) - Load balancing
- [Infrastructure](./infrastructure.md) - Hardware planning
- [Observability](./observability.md) - Monitoring
- [Autonomous Task AI](./autonomous-tasks.md) - Machine does the work
- [Custom Keywords](./custom-keywords.md) - Extending BASIC
- [Services](./services.md) - Service layer

## Package formats

Each package type has its own page. All of them live inside a `.gbai` folder:

| Package | Page | Holds |
|---|---|---|
| `.gbai` | [.gbai Package Format](./gbai.md) | the bot folder itself: name, config, subfolders |
| `.gbdialog` | [.gbdialog Dialogs](./gbdialog.md) | BASIC scripts and tools |
| `.gbdrive` | [.gbdrive File Storage](./gbdrive.md) | user files and media |
| `.gbkb` | [.gbkb Knowledge Base](./gbkb.md) | documents used for retrieval |
| `.gbot` | [.gbot Bot Configuration](./gbot.md) | channel prompts and config CSV |
| `.gbtheme` | [.gbtheme UI Theming](./gbtheme.md) | CSS overrides |

## See Also

- [Installation](../01-getting-started/installation.md) - Getting started
- [BASIC Reference](../04-basic-scripting/README.md) - Scripting language