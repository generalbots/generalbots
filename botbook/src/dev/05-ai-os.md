# AI OS

Part of [Dev](./index.md). AI OS is the name for the additive capabilities
around the bot server: agent workspaces, automations, skills, memory, consent
and connectors. The feature-flag contract is stated in `botserver/Cargo.toml`
and in the owning crates.

## Capability map

Every capability is behind a Cargo feature in `botserver/Cargo.toml` and keeps
legacy behavior when disabled.

| Feature | Crate | Book page |
|---|---|---|
| `agent-vm` | `botagent` | [Agent Mode & Snapshots](./ai-os/agent-mode.md) |
| `automations` | `botautomation`, `botautotask` | [Adaptive Automations](./ai-os/automations.md) |
| `marketplace` | `botmarketplace` | [Skills Marketplace](./ai-os/marketplace.md) |
| `consent` | `botconsent` | [Consent System](./ai-os/consent.md) |
| `memory-os` | `botmemory` | [Memory OS](./ai-os/memory-os.md) |
| `connectors` | `botconnectors` | [Connector catalog](../admin/channels/connectors/index.md) |
| `browser-policy` | `botbrowserpolicy` | [Browser app](../desktop/interface/apps/browser.md) |
| `channel-bindings` | `botchannelbindings` | Per-bot default number and domain bindings |

Model routing is different: it lives in `botllm` and activates when
`GB_LLM_PROFILES` is present; see
[Model Routing and Fallback](./ai-os/model-routing.md).

## Skills are files, not compiled code

A skill is instructions plus optional support files under
`botskills/<category>/<skill>/SKILL.md`. The repository currently has 101 such
files. The [Skills Catalog](./ai-os/skills-catalog.md) is generated from
them by `scripts/gen_catalogs.py`; do not edit the catalog table by hand. A
change to a skill starts in its `SKILL.md`, then the catalog is regenerated and
checked.

## Working on a capability

| Question | Authority |
|---|---|
| Is the feature enabled? | `botserver/Cargo.toml` feature list and the runtime flag read in the owning crate. |
| Which app exposes it? | `botserver/src/apps/registry/` and the generated registry. |
| Which table stores its state? | `botschema/src/**` and the generated database reference. |
| Which HTTP surface does it add? | The crate's router and the generated API family page. |

Start from [Extend](./06-extend.md) for the edit sites, then run the checks in
[Quality](./07-quality.md).

## Related

- [Extend](./06-extend.md)
- [Dev index](./index.md)
