# Server components and package formats 🟡 BETA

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

The module inventory, the dependency graph and each crate's responsibility are
owned by [Module Structure](./crates.md) and
[Architecture Overview](./architecture.md#module-dependency-graph).

## Extending the server

A custom keyword, its registration and the rebuild step are documented once, in
[Creating Custom Keywords](./custom-keywords.md); a new service goes through
[Service Layer](./services.md).

## Autonomous Task AI

Intent compilation, generated HTMX apps and the approval gates are documented in
[Autonomous Task AI](./autonomous-tasks.md).

## Architecture resources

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
- [BASIC Reference](../04-basic-scripting/) - Scripting language

## Server components

- [Kubernetes Deployment](./kubernetes-deployment.md)
- [The gbapp Philosophy: Let Machines Do Machine Work](./philosophy.md)
- [Dynamic Plugin Manifest Engine](./dynamic-plugin-manifest.md)
- [Web Crawler Template (crawler.gbai)](./template-crawler.md)
- [Adding Dependencies](./dependencies.md)
- [Example: Creating a New gbapp Virtual Crate](./example-gbapp.md)
- [Attendance CRM Template (attendance-crm.gbai)](./template-attendance-crm.md)
- [Template for Creating Templates (template.gbai)](./template-template.md)
- [Rust test commands](./test-commands.md)
- [Template: Embedded Devices](./template-embedded.md)
## Related

- [Quick start](../01-getting-started/quick-start.md) — the shortest path to a running bot
- [Configuration and deployment](../10-configuration-deployment/configuration-sources.md) — operating the stack
- [REST API](../08-rest-api-tools/) — the HTTP surface these modules expose
