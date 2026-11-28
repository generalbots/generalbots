# Zapier and Make Migration Guide 🟡 BETA

This guide maps Zapier and Make automations to BASIC scripts, scheduled jobs and API calls in General Bots.

![The desktop guide map: Chat and Drive, the four engines, settings and help](../assets/guides/desktop-map.svg)

## Overview

This guide maps Zapier and Make automations to BASIC scripts and scheduled jobs; no importer exists in this repository.

## Why Migrate

The reason is to keep the automation logic and its data in the bot repository and on the user's machine rather than in a hosted automation service.

## Cost Comparison

No price table is published. An external engine is paid directly by the user; the community code is MIT.

## Zapier Pricing

Provider-side; not restated here.

## Make Pricing

Provider-side; not restated here.

## General Bots

No per-operation price is defined in the repository; component pins are in `botserver/3rdparty.toml`.

## Trigger Mapping

| Source trigger | General Bots counterpart |
|---|---|
| Schedule | Registered scheduling keyword / job |
| Webhook | API-side workflow in the full platform |
| New email | `ON EMAIL` where registered |
| App event | `ON` handler where registered |

## Action Mapping

| Source action | General Bots counterpart |
|---|---|
| Send email | `SEND MAIL` where registered |
| Write file | File keywords where registered |
| Create row | Data keywords where registered |
| Call webhook | `GET` / `POST` keywords where registered |

## Migration Examples

Start with a scheduled sync, then a conditional path, then error handling.

## Simple Zap: Form to Email

Collect fields with `HEAR`, then call a registered mail keyword; do not assume an email address is configured.

## Multi-Step Zap: Lead Processing

Split each step into a small tool script and store intermediate values in a bot table.

## Scheduled Sync

Use a registered scheduling keyword to run the tool on a defined interval.

## Error Handling

Use registered error handling and log the failing step; never hide a failure behind a default value.

## Conditional Paths

Use BASIC `IF` / `ELSE` blocks with registered comparison syntax.

## Data Transformation

Check the generated BASIC reference for the exact string or table keyword before using it.

## App-Specific Migrations

| Source app | Handling |
|---|---|
| Gmail / email | Mail keyword or stack mail service |
| Slack | Channel support in the full platform |
| Google Sheets / Airtable | Import data into a bot table |
| CRM | CRM tables in the full platform |

## Gmail/Email

Credentials stay in Vault; the bot does not store a provider password.

## Slack

Not part of `apps=chat,drive`; use the full platform channel support.

## Google Sheets

Export to a file, then load the data into a bot table through a registered keyword.

## Airtable

Export to a file and map fields to columns in `botschema` before loading.

## HubSpot

Recreate the required fields in the CRM tables of the full platform; no connector is assumed here.

## What You Gain

Versioned scripts, Vault-held credentials and chat access through tools.

## No Operation Limits

No operation quota is defined by the community code; an external engine may have its own limits.

## Native AI Integration

Answers come from the selected engine and the bot knowledge base.

## Multi-Channel Chat

Full platform only; the desktop edition is Chat and Drive.

## Built-in Productivity

Apps are selected by the product file; the government edition hides all but Chat and Drive.

## Migration Checklist

1. Export workflow definitions and credentials lists.
2. Map triggers and actions to registered keywords.
3. Write small tools in the bot repository.
4. Store credentials in Vault.
5. Verify each workflow against a fixed input.

## Pre-Migration

Record the product version 7.1.2 from the root `Cargo.toml`.

## Migration

Keep scripts in `.gbdialog/`; `.ast` files are build artifacts.

## Post-Migration

Compare outputs from the old and new workflow before disconnecting the source.

## Best Practices

Small tools, no hardcoded secrets, no invented keyword, and test data instead of live provider calls.

## See Also

Authority: root `AGENTS.md` (Bot Scripts Architecture), the generated BASIC reference and `.product.gblite`.

## Limits

- No Zapier or Make importer, connector or operation-limit comparison exists here.
- No keyword is assumed available without the generated BASIC reference.
- The desktop edition exposes Chat and Drive only.

## Related

- [Platform Comparison Matrix](./comparison-matrix.md)
- [BASIC vs Automation Tools](../04-basic-scripting/basic-vs-automation-tools.md)
- [Webhook Integrations and Jobs Examples](../04-basic-scripting/examples-consolidated.md)
- [Migration Overview](./overview.md)
