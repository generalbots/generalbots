# Channel Setup Guide 🟡 BETA

Channel setup links a bot to an external service through a catalog provider, a stored connection and a registered adapter that executes its actions.

![Administrator guide map](../assets/guides/admin-map.svg)

## Overview

There are two layers to configure. The catalog in `botserver/src/apps/integration_catalog/` declares providers, authentication profiles and action templates; the registry in `botserver/crates/botintegrations/src/providers/` declares which provider/action pairs can actually run. A catalog badge is derived from that registry, so a planned seed cannot advertise a working action.

## Configuration Methods

| Step | Where it happens |
|---|---|
| 1. Choose a provider | Integration catalog seeds (`providers/`), grouped by category |
| 2. Create a connection | `botintegrations` connection routes; credentials stored in Vault |
| 3. Confirm an adapter exists | `implemented_action_names` in the adapter registry |
| 4. Invoke from chat or a script | `@integration` mention or an LLM-safe action |

## Provider Categories

| Category | Examples from the catalog seeds |
|---|---|
| Featured and productivity | Gmail, Outlook, Drive, Notion, Slack and other office tools |
| Developer | GitHub and developer platforms |
| Messaging and social | Instagram, Bluesky, WhatsApp-adjacent social providers |
| Finance and small business | Stripe, PayPal, accounting and commerce providers |
| LLM | Provider entries in the `llm` catalog group |

The full, generated list is in [Connectors](../06-channels/connectors/index.md); do not rely on remembered names.

## Testing Your Configuration

| Check | Expected result |
|---|---|
| Connection status | Active, non-revoked connection for the current scope |
| Action availability | The action key appears in the adapter's implemented action list |
| A test invocation | Outcome is summarised and redacted before it reaches chat or API output |

## Troubleshooting

| Error sentinel | Meaning |
|---|---|
| `unknown_action` | The provider or action name is not registered. |
| `action_not_available` | The catalog lists the action but no adapter implements it. |
| `connection_not_found` | No active connection for the scope and provider. |
| `vault_unavailable` | Credentials could not be loaded from Vault. |
| `storage_unavailable` | The connection could not be resolved from the database. |

## Security Best Practices

Credentials are loaded from Vault immediately before an invocation and outcomes pass through redaction before they are returned. Token-shaped values and credential keys never enter LLM-safe action metadata.

## Limits

- A catalog entry without a registered adapter cannot execute; the badge reflects that.
- Credentials are never accepted as plain configuration values in this flow.
- Provider names and action keys must be checked against the generated catalog, not guessed.

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## Related Topics

- [POST TO Keyword](../04-basic-scripting/keyword-post-to.md) - Posting from BASIC
- [Multi-Channel Architecture](./channels.md) - System design
- [Integrations app](../07-user-interface/apps/integrations.md) - UI surface
