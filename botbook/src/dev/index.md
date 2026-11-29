---
title: Dev guide
---
# Dev guide

Build on General Bots from the same sources the guards read: crates, BASIC
keywords, routes, the app registry and the generated references. This guide has
one reader — someone changing the product.

<img src="../assets/guides/guide-map.svg" alt="The four BotBook guides: GB Lite for beginners, Desktop for all apps, Admin for operators and Dev for builders.">

## The build path

<img src="../assets/guides/dev-map.svg" alt="The developer build path: architecture, BASIC, API and agents feeding quality checks and generated reference.">

## Read in order

| Page | One job |
|---|---|
| [Architecture](architecture.md) | Find the layer, the crate and the owner of the schema. |
| [BASIC](basic.md) | Use only keywords that are actually registered. |
| [API](api.md) | Locate a route without copying the generated table. |
| [Agents](agents.md) | Understand the VM-backed agent workspace and its BASIC surface. |
| [AI OS](ai-os.md) | See which capabilities are feature-gated and where they live. |
| [Extend](extend.md) | Add a keyword, app, route or table in the right place. |
| [Quality](quality.md) | Run the guards before calling a change done. |
| [Reference](reference.md) | Pick the generated table that answers your question. |
| [Contribute](contribute.md) | Follow the traceability and evidence rules. |

## Sources, not prose

Every claim in this guide is traceable to a file in the repository. The long
tables — keywords, routes, database tables, apps — are generated from code and
are linked, never copied here. Do not edit a generated page by hand; change the
source and regenerate it.

## Need more?

- [GB Lite](../index.md) — the assistant for someone who just wants to use it.
- [Desktop](../desktop/index.md) — every app in the suite.
- [Admin](../admin/index.md) — install, secure and operate the server.

## Related

- [Architecture](architecture.md)
- [Reference](reference.md)
