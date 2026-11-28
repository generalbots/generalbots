# Intercom Migration Guide 🟡 BETA

This guide maps Intercom messaging and support workflows to the Chat and Drive surfaces of General Bots Desktop.

![The desktop guide map: Chat and Drive, the four engines, settings and help](../assets/guides/desktop-map.svg)

## Overview

| Capability | What ships |
|---|---|
| Surfaces | Chat and Drive only in the government edition (`apps=chat,drive`) |
| Engines | On this computer, own server or key, free model, subscription agent |
| Data | Local engine keeps text on the machine; other engines are chosen explicitly |
| Install | Offline installer with SHA-256 checked assets in `botserver-installers/` |
| Version | 7.1.2 from the root `Cargo.toml` |

## Why Migrate

The motive is data control and versioned conversation logic; the trade-off is that the desktop edition has only Chat and Drive, not a hosted messenger.

## Cost Comparison

No price table is published. Any external engine is paid directly by the user; the community code is MIT.

## Intercom Pricing (per seat/month)

Provider-side; this page does not restate it.

## General Bots

No per-seat price is defined in the repository. Component pins are in `botserver/3rdparty.toml`.

## Feature Mapping

| Intercom feature | General Bots Desktop |
|---|---|
| Messenger | Chat in the desktop shell |
| Resolution bot | Prompt plus knowledge base |
| Custom bot | BASIC script in the bot repository |
| Help center | Documents in `.gbkb/` |
| Inbox | Not part of the desktop edition |

## Core Features

Chat, Drive and the four engines are the shipped surfaces. There is no shared team inbox in `apps=chat,drive`.

## Bot Capabilities

Answers come from the configured engine and the bot knowledge base; tools run as registered scripts.

## Migration Process

1. Export conversations, help articles and qualifying rules.
2. Write the bot prompt and one script per workflow.
3. Copy help articles into `.gbkb/`.
4. Verify with a fixed question set.
5. Deploy the desktop installer.

## Step 1: Export Intercom Data

Keep the export in `/tmp` and classify each artifact as script, document or setting.

## Step 2: Migrate Knowledge Base

Copy articles into `.gbkb/` and verify retrieval from a fresh session.

## Step 3: Create Support Bot

Commit `PROMPT.md` in the bot repository; without it the chat uses a generic fallback prompt.

## Step 4: Implement Human Handoff

Handoff is a tool or app command in the full platform; no dedicated handoff UI is part of the desktop edition.

## Recreating Intercom Features

| Feature | Handling |
|---|---|
| Messenger widget | Desktop Chat window |
| Qualification bot | Script with one `HEAR` field at a time |
| Proactive messages | Suggestions added by `start.bas` |
| AI answers | Prompt plus `.gbkb/` documents |
| Segments / campaigns | Not shipped in the desktop edition |

## Messenger Widget

The assistant shell shows the window only after the local service answers (root `AGENTS.md`, Sidecar Lifecycle).

## Qualification Bot

Use `HEAR` for one field at a time and store the value with a registered memory or table keyword.

## Proactive Messages

`ADD_SUGGESTION` in `start.bas` seeds suggestion buttons for the session.

## Resolution Bot (AI Answers)

Answers come from the selected engine and the knowledge base; no confidence threshold is published here.

## Customer Segments

Segments from the source system must be recreated as bot data; there is no import tool.

## Targeted Campaigns

Not part of the desktop edition; do not document a campaign keyword without checking the BASIC reference.

## Multi-Channel Support

The full platform has channel crates; the government edition is Chat and Drive only.

## Intercom Channels

List which channels the old bot served and decide whether the full platform is needed.

## General Bots Channels

No channel integration is configured from this page.

## Reporting and Analytics

The full platform has an analytics crate; the desktop edition does not publish a reporting dashboard.

## Conversation Metrics

Ask in an issue before assuming a metric is available in the reduced edition.

## Migration Checklist

1. Export articles and rules.
2. Write prompt and scripts in the bot repo.
3. Import documents into `.gbkb/`.
4. Verify answers in a fresh session.
5. Retire Intercom only after verification.

## Pre-Migration

Record the product version 7.1.2 from the root `Cargo.toml`.

## Migration

Edit the bot repository, not the materialized work-dir copy.

## Post-Migration

Compare a fixed set of questions before switching users over.

## What You Gain

Local data control, versioned scripts and a private knowledge base.

## See Also

Authority: root `AGENTS.md`, `DESIGN-SYSTEM.md` §0, `.product.gblite` and the BASIC reference.

## Limits

- No Intercom importer, shared inbox or campaign module exists in the desktop edition.
- No competitor price, date or version is published here.
- No confidence score or threshold is documented.

## Related

- [Platform Comparison Matrix](./comparison-matrix.md)
- [Projects](../03-knowledge-ai/projects.md)
- [HEAR Keyword](../04-basic-scripting/keyword-hear.md)
- [Knowledge Base](../03-knowledge-ai/README.md)
