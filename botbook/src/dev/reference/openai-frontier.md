# OpenAI Frontier and General Bots 🟡 BETA

OpenAI Frontier and General Bots Desktop overlap as assistants, but differ in where the model and the data live.

![The desktop guide map: Chat and Drive, the four engines, settings and help](../../assets/guides/desktop-map.svg)

## What OpenAI Frontier is

This page treats Frontier as an external enterprise assistant platform; no version, release date or feature list is asserted from a source outside this repository.

## Where they overlap

| Shared idea | General Bots Desktop |
|---|---|
| Assistant that answers questions | Chat with a configured engine |
| Work over private documents | `.gbkb/` documents in Drive |
| Agent-style actions | Tools and app commands in the full platform |
| User-level setup | Settings › Model |

## Where they differ

| Dimension | General Bots Desktop |
|---|---|
| Deployment | Runs on the user's machine with an offline installer |
| Model choice | Four engines, selected in Settings |
| Data control | Local engine keeps text on the machine |
| Source | Open code under MIT; component pins in `botserver/3rdparty.toml` |

## When Frontier is the better fit

If an organization already relies on that provider's hosted governance and the data policy accepts sending text to it, the hosted platform may fit better. No claim about its capabilities is made here.

## When General Bots is the better fit

When the data must stay in the building, the installer must work offline, or conversation logic must be versioned in git alongside the bot.

## An honest note on scale

The desktop edition is a single-user Chat and Drive product. Multi-user SaaS, channel integrations and team collaboration belong to the full platform.

## Summary

The comparison is about deployment and data control, not about a feature-by-feature parity claim.

## See Also

Authority: `DESIGN-SYSTEM.md` §0, `.product.gblite`, root `AGENTS.md` and `botserver/3rdparty.toml`.

## Limits

- No release date, version or price is claimed for the external platform.
- No model name is fixed for every General Bots deployment.
- The desktop edition ships Chat and Drive only.

## Related

- [Platform Comparison Matrix](./comparison-matrix.md)
- [OpenClaw and General Bots](./openclaw.md)
- [Security Policy](../../admin/security/security-policy.md)
- [Choose where your words go](../../lite/04-settings.md)
