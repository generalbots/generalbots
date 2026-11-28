# Common Migration Concepts 🟡 BETA

Migration concepts are the same across sources: export data, rebuild conversations as scripts and documents, then verify each answer.

![The desktop guide map: Chat and Drive, the four engines, settings and help](../../assets/guides/desktop-map.svg)

## Understanding the Fundamental Shift

| Capability | What ships |
|---|---|
| Surfaces | Chat and Drive only in the government edition (`apps=chat,drive`) |
| Engines | On this computer, own server or key, free model, subscription agent |
| Data | Local engine keeps text on the machine; other engines are chosen explicitly |
| Install | Offline installer with SHA-256 checked assets in `botserver-installers/` |
| Version | 7.1.2 from the root `Cargo.toml` |

## Component Equivalencies

| Source concept | Where it goes |
|---|---|
| Conversation flow | `.bas` script in the bot repository |
| Prompt / persona | `PROMPT.md` or `PROMPT-{CHANNEL}.md` in `.gbot/` |
| Documents and FAQs | `.gbkb/` knowledge base in Drive |
| User files | `.gbdrive/` in Drive |
| Runtime state | Bot memory or an application table |
| Deployment | Desktop installer or self-hosted Incus stack |

## The Migration Process

1. Export a copy of the source data into `/tmp`.
2. Classify each artifact as script, document, file or setting.
3. Recreate it with the mechanisms in the table above.
4. Verify with a fixed question set and a fresh session.
5. Keep the export until the new bot answers correctly.

## Common Challenges

| Challenge | Handling |
|---|---|
| Visual flow has no script equivalent | Rewrite as linear BASIC and verify each branch |
| Documents carry stale dates | Check the content before copying it into `.gbkb/` |
| Prompt is missing on the channel | Commit `PROMPT-{CHANNEL}.md` in the bot repo |
| Data lives in Drive | Use `oc` with Vault credentials, never local paths |

## Tools and Approaches

`oc` moves Drive content, `git` versions scripts and prompts, and the BASIC reference defines the available keywords. No converter from another vendor is shipped.

## Managing Risk

Work on a copy, keep one reversible change per step, and never paste credentials or internal addresses into an issue. Production changes require explicit approval.

## Moving Forward

Track the remaining work as issues with measured evidence; documentation describes the mechanism, not the plan.

## Limits

- An equivalence is a mapping for review, not an automated import.
- The desktop edition exposes Chat and Drive; other source features need the full platform.
- No chunk size, threshold or model name is documented here.

## Related

- [Migration Overview](./overview.md)
- [Knowledge Base Migration](./kb-migration.md)
- [Validation](./validation.md)
- [Automation Scripts](./automation.md)
