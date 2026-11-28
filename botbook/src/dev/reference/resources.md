# Migration Resources 🟡 BETA

This page points to the repository files and published guides that support a move to General Bots Desktop.

![The desktop guide map: Chat and Drive, the four engines, settings and help](../../assets/guides/desktop-map.svg)

## Migration Toolkit

| Resource | Where it lives |
|---|---|
| Drive client | `oc`, configured with Vault credentials |
| Basic keywords | Generated reference under `04-basic-scripting/generated/` |
| Bot templates | `bottemplates/` |
| Guides | [Lite](../../index.md) and [Desktop](../../desktop/index.md) |

## Data Import Utilities

No dedicated import utility exists; use `oc` for Drive content and ordinary export tools for source data.

## BASIC Migration Scripts

Scripts live in the bot repository `.gbdialog/` and compile to `.ast` in the work dir; the `.ast` is a build artifact.

## API Compatibility

The generated REST reference is authoritative for request and response shapes; prose does not repeat endpoints.

## REST API Mapping

Register a route in source before documenting it; a route inferred from a vendor API is not available.

## Identity Federation

The full product uses Zitadel; the government desktop edition uses the administrator created by the wizard.

## Industry Templates

`bottemplates/` holds reference templates in the monorepo; a template is reference material, not a bot runtime source.

## Deployment Guides

| Topic | Source |
|---|---|
| Startup | [Start using GB Lite](../../lite/01-start.md) |
| Components | [Component Reference](./component-reference.md) |
| Updates | [Updating Components](./updating-components.md) |
| Recovery | [Backup and Recovery](./backup-recovery.md) |

## Infrastructure Sizing

No sizing table is published; measure on the target machine.

## High Availability

The desktop edition is single-user; high availability is a full-platform deployment topic.

## Backup Strategy

Back up the database, secret store, buckets and configuration before any change (see [Backup and Recovery](./backup-recovery.md)).

## Training Resources

| Audience | Resource |
|---|---|
| End user | [Lite guide](../../index.md) |
| Developer | Generated BASIC and API reference |
| Operator | [Troubleshooting](./troubleshooting.md) |

## Administrator Training

Use the Operations sections of root `AGENTS.md` for container and secret handling.

## Developer Training

Read the Basic Scripting chapter and the generated reference before writing a keyword.

## End User Training

Teach the four engines and the privacy line in Settings.

## ROI Calculator

No calculator is shipped; costs are hardware plus any external engine the user selects.

## Support Resources

| Resource | Use |
|---|---|
| Issues | Bugs, features and tracking with evidence |
| BotBook | Current behaviour, generated from source |
| Licences | `LICENSES-desktop.md` for third-party notices |

## Documentation

Start from the [Migration Overview](./overview.md) and the [Platform Comparison Matrix](./comparison-matrix.md).

## Community

See [Community Guidelines](./community.md) for how the project works in issues and review.

## Professional Services

No service offering is documented in this repository.

## Migration Checklist

1. Export and classify data.
2. Recreate scripts and prompts in the bot repository.
3. Copy documents into `.gbkb/` with `oc`.
4. Verify a fixed question set.
5. Deploy and record the result in an issue.

## Pre-Migration

Record the product version 7.1.2 from the root `Cargo.toml` and keep the export in `/tmp`.

## Migration

Change the bot repository; the materialized Drive copies are not the source of truth.

## Post-Migration

Close the tracking issue only with per-criterion evidence.

## Case Study Template

A case study is an issue with measured evidence: source, mapping, verification results and deployed version.

## See Also

Authority: root `AGENTS.md`, botbook `AGENTS.md`, `.product.gblite` and `bottemplates/`.

## Limits

- No converter, calculator or professional-service offer is published here.
- No secret, token or internal address belongs in a migration artifact.
- Templates are reference material, not runtime bot sources.

## Related

- [Migration Overview](./overview.md)
- [Platform Comparison Matrix](./comparison-matrix.md)
- [Validation](./validation.md)
- [Quick Start](../../desktop/getting-started/quick-start.md)
