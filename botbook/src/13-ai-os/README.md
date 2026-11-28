# AI OS 🟡 BETA

This chapter documents the opt-in agent, automation, memory, consent and settings capabilities that extend the chat server, each a Cargo feature that leaves classic bot behaviour unchanged when disabled.

![The developer build path](../assets/guides/dev-map.svg)

## In this chapter

| Page | What it covers |
|---|---|
| [Agent Mode & Snapshots](./agent-mode.md) | Session VMs, snapshots and sandboxed execution |
| [Model Routing and Fallback](./model-routing.md) | Provider resolution and the unused router library |
| [Workspace Tabs](./workspace-tabs.md) | Persistent, per-session chat tabs |
| [Adaptive Automations](./automations.md) | Schedules, run engine and delivery |
| [Goal Runs](./goal-runs.md) | Bounded checkpoint runners |
| [Skills Marketplace](./marketplace.md) | Package format and marketplace endpoints |
| [Skills Catalog](./skills-catalog.md) | Generated list of the curated skills |
| [Memory OS](./memory-os.md) | Durable, editable per-user memory |
| [Consent System](./consent.md) | Action gating and audit |
| [Unified Settings](./unified-settings.md) | One Settings app with two views |
| [Peer Network (P2P), Privacy and Data Retention](./peer-network.md) | Opt-in mesh and what it exposes |
| [General Bots OS (laptop appliance)](./appliance.md) | The kiosk image at runtime |

Curated skills are listed in the generated [skills catalog](./skills-catalog.md);
prose pages link to that catalog instead of copying its rows.

## Feature flags (botserver Cargo features)

Every namespace below is additive: the routes and crates compile out when the feature is off. The names are the ones declared in `botserver/Cargo.toml`.

| Feature | Crate | Surface |
|---|---|---|
| `agent-vm` | `botagent` | Session VMs, snapshots, sandbox exec, org API keys |
| `automations` | `botautomation` | Schedules, run engine, delivery loop, dashboard API |
| `marketplace` | `botmarketplace` | Public catalog, publish/install |
| `consent` | `botconsent` | Permission matrix, prompt cards, audit |
| `memory-os` | `botmemory` | Extraction hook, recall, memory API |
| `connectors` | `botconnectors` | Third-party ingestion with ACL filtering |
| `browser-policy` | `botbrowserpolicy` | Browsing policy, budgets, page facts |
| `channel-bindings` | `botchannelbindings` | Default number/domain bindings per bot |

Model routing (multi-profile fallback, circuit breakers, council mode) lives in
`botllm` and is a library API with no caller on the chat path; single-provider
deployments are unchanged. See
[Model Routing and Fallback](./model-routing.md).

## Related

- [Architecture](../02-architecture-packages/architecture.md) — where these crates fit.
- [Skills Catalog](./skills-catalog.md) — the generated curated-skill list.
