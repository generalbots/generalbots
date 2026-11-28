# What's New 🟡 BETA

This page points to the authoritative records of what shipped; it does not invent dated release notes.

![Developer guide map](../../assets/guides/dev-map.svg)

## Where changes are recorded

| Source | What it tells you |
|---|---|
| [What shipped](../../desktop/what-shipped.md) | Released version tags and shipped work |
| [Generated app registry](../../desktop/interface/apps/generated/registry.md) | Apps and categories from the source registry |
| [Suite Apps Status](../../desktop/interface/apps/suite-apps-status.md) | Per-application state |
| [Changelog in the repository](../../desktop/getting-started/README.md) | First steps for a current build |

## Reading a change claim

A change is documented only when a source file can be named: a registry entry for an app, a crate for a mechanism, or a generated reference for an endpoint. A dated bullet without such a source is not evidence.

## Limits

- No date, version number or badge is asserted in this page.
- Planned work lives in GitHub issues and is not listed here.
- Product version claims are checked against the root `Cargo.toml` by the guards.

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## See Also

- [What shipped](../../desktop/what-shipped.md) - Released version tags
- [Multi-Agent Orchestration](./multi-agent-orchestration.md) - Agents, protocols and routing
- [Retrieval and RAG](./hybrid-search.md) - How knowledge is retrieved, and what is not implemented
- [Suite Apps Status](../../desktop/interface/apps/suite-apps-status.md) - Per-application state
