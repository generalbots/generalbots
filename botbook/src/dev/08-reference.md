# Reference

Part of [Dev](./index.md). Use the generated tables for exhaustive lists; this
page only tells you which table to open and what source produced it. Do not copy
a generated table into hand-written prose.

| Question | Published table | Built from |
|---|---|---|
| Which BASIC keyword exists, with what signature and status? | [Generated BASIC reference](./basic/generated/index.md) and its [agent](./basic/generated/agent.md), [data](./basic/generated/data.md) and [messaging](./basic/generated/messaging.md) families | `botserver/crates/botbasic_*/src/**` and `botserver/src/basic/keywords/**`, plus compiler directives and rewrite aliases |
| Which HTTP route and method are mounted? | Generated REST families: [apps](./api/generated/api-apps.md), [agent](./api/generated/api-agent.md), [WebSocket](./api/generated/api-ws.md) | `botserver/src/main_module/routes/`, crate routers, `api_catalog/` and `endpoint_inventory*.rs` |
| Which table or column exists? | [Generated database reference](./reference/schema/index.md) | `botschema/src/**` and `botserver/migrations/*/up.sql` |
| Which app is in the catalog? | [Generated app registry](../desktop/interface/apps/generated/registry.md) | `botserver/src/apps/registry/` |
| Which skills ship in the repository? | [Skills Catalog](./ai-os/skills-catalog.md) | `botskills/**/SKILL.md` |
| Which dependency version is pinned? | [Version matrix](./reference/generated/versions.md) | `botserver/3rdparty.toml` and the root `Cargo.toml` |
| What CLI commands are available? | [CLI reference](./reference/cli-reference.md) | Hand-written chapter page |

## Reading a generated REST row

The generated families carry four columns: method, normalized path (`:param`
for any parameter), summary and inventory flag, plus the file that mounts the
route. A `schema not modeled` summary means the handler has no typed schema;
the table does not invent request or response fields. A catalog-only row
usually comes from a nested router, where the mount prefix is unresolved.

## Keeping the tables honest

Regenerate with `scripts/gen_basic_reference.py`, `scripts/gen_api_reference.py`,
`scripts/gen_schema_reference.py` and `scripts/gen_catalogs.py`; each has a
`--check` mode used by [Quality](./07-quality.md). The markers `🟡 BETA` on
generated pages describe the generated table, not a promise of endpoint
stability. For prose about the API, use the hand-written pages in
[API examples](./api/examples.md).

## Related

- [Contribute](./09-contribute.md)
- [Dev index](./index.md)
