# Enterprise Platform Migration

General Bots can replace a cloud productivity suite, but the migration is a
connector configuration plus a manual data move — not a turnkey import.

## What ships

| Component | Role |
|---|---|
| `botm365` | Microsoft 365 connector: SharePoint/SP, calendar, OneDrive/Drive and Teams, exposed as `/api/m365/*` with `/api/o365/*` aliases |
| `botemail` | Mail accounts and the Google/Microsoft OAuth flows; IMAP/SMTP for other providers |
| Stalwart | Native mail server for the deployed stack |
| OtterIO | S3-compatible object storage behind Drive |
| Zitadel | Directory and identity provider |

## What does not ship

There is no bulk import tool, no API-compatibility layer and no
data-validation suite. Files are moved into Drive with the Files API or the
desktop client; mail is reached through the IMAP/OAuth connector. Plan the data
move as a manual phase.

The repository contains no price list and no benchmark comparing the two
deployments. The cost of a self-hosted deployment is the hardware, the storage
and the LLM provider you choose; size those from the architecture pages.

## Feature parity

The suite's own apps (Calendar, Drive, Mail, Tasks, Identity) are separate from
the Microsoft tenant. o365 mirrors Microsoft resources and does not replace the
native records; use o365 when Microsoft is the source of truth and the native
apps for data the bot stores itself. See
[o365](./../07-user-interface/apps/o365.md).
