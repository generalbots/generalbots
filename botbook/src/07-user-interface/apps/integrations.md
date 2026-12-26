# Integrations 🟡 PREVIEW - Connector Platform

> **Connect external services**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/integrations-screen.svg" alt="Integrations Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Integrations is the connector platform of General Bots Suite. Browse available connectors, manage active integrations, create ETL jobs, and monitor data synchronization across all your connected services.

---

## Features

### Available Connectors

Browse and activate connectors for external services:

- **Catalog** — Browse all available connectors by category
- **Search** — Find connectors by name or service type
- **Details** — View connector documentation and requirements
- **Activate** — Enable a connector with your credentials

**Connector Categories:**

| Category | Examples |
|----------|----------|
| **CRM** | Salesforce, HubSpot, Dynamics 365 |
| **Communication** | Slack, Microsoft Teams, Twilio |
| **Email** | Gmail, Outlook, SendGrid |
| **Storage** | Google Drive, Dropbox, OneDrive, OtterIO |
| **Finance** | Stripe, PayPal, QuickBooks |
| **Marketing** | Mailchimp, Sendinblue, ActiveCampaign |
| **Databases** | PostgreSQL, MySQL, MongoDB |
| **Social** | Instagram, Facebook, Twitter |

Every catalog entry ships a vendor help link ("Open official documentation")
and a numbered credential setup guide that walks through where to create the
key or OAuth app, which scope to grant, where to paste it, and when to rotate
it. Providers that issue credentials also show a direct "Open credential page"
button that opens the exact vendor screen where the token, key or OAuth app is
created. The guide is read-only: secrets are submitted through the connect form
and stored in the vault, never shown back in the detail panel.

The connect form is offered for every provider the control plane actually wires
up: one with a live adapter, or one consumed by a channel or carrier module
(`botwhatsapp`, `botmsteams`, `botbasic_comms`). A provider with neither keeps
the read-only *Configuration requires adapter* badge, because asking for a
secret that nothing reads would be misleading
(`botui/ui/suite/integrations/modules/03_details_fields.js`,
`canStoreCredentials`). Storing a connection and serving it to the assistant are
separate questions: the WhatsApp, Microsoft Teams and SMS carrier seeds declare
no LLM action, yet their connection record is the only place the keys are read
from, so the same form is what stores them.

The same form is available without leaving the conversation. When the assistant
explains how to connect a provider it offers an `app://integrations?provider=…`
link, and the chat renders that provider's own fields as a card in the message,
next to the *Open in app* button. The card reads the same catalog entry
(`GET /api/apps/integrations/catalog/:provider`) and posts the same body to the
same route the app uses (`POST /api/bots/{bot_id}/integration-connections`,
resolved by `GET /api/apps/integrations/context`), so a provider with a
credential completes there and a provider without one links to its consent
screen. Secrets are typed into `type=password` inputs and go straight from the
browser to the control plane: they never enter the WebSocket frame, the stored
message, the prompt or a log, and the card reports the outcome in a live status
region.

### Connect with OAuth

A packaged desktop ships a **managed public client** for Google and Microsoft,
so **Authorize Gmail/Drive/Outlook** works on a fresh install with no cloud
project of your own. The client is a public identifier, not a secret; the flow
uses PKCE and the exchanged token stays in the vault.

- **Desktop / loopback.** The sidecar listens on `127.0.0.1`, so the redirect
  URI is `http://127.0.0.1:<port>/api/integrations/oauth/<provider>/callback`
  — the plain-http loopback form providers accept for installed apps.
- **Self-hosted.** Register one app at the provider console, paste its client
  id under *App configuration* (no client secret is required with PKCE), and
  every user in that installation connects with their own account.
- **Precedence.** A client stored in the vault always wins over the managed
  one, so an operator can replace the shipped app without a rebuild.
- **Cancel and resume.** Dismissing the provider consent screen returns to the
  same catalog with nothing changed. Authorizing a provider that already has an
  active connection updates that grant instead of creating a second connection.

### Guided setup

Opening a provider shows a four-step setup pane: required permissions, target
location, credential test and first sync. The permission review is recorded as
an acknowledgement; the scopes themselves are not widened. The credential test
validates the stored envelope and is reported as *ready*, never as an import.

A dry run is a preview: it reports how many items the first import would touch
and writes nothing. After an import, the pane reports imported, skipped and
failed counts from the transfer job. A partial job keeps the successful items
and offers a retry that replays the same request; the import ledger skips what
was already written, so only unresolved items are attempted. A verified first
sync links to the destination view.

### Connected Services

Manage your active integrations:

- **Status** — Online, Offline, Error
- **Configuration** — Update credentials and settings
- **Disable** — Temporarily disable without deleting
- **Remove** — Disconnect and remove integration

Connection test diagnostics show the recorded latency in milliseconds,
including zero when measured. If no latency measurement is recorded, no
latency line is shown.

### ETL Jobs

Create and schedule data transformation jobs:

- **Extract** — Pull data from source systems
- **Transform** — Apply mapping, filtering, and aggregation rules
- **Load** — Push transformed data to destination systems
- **Schedule** — Run jobs on a cron schedule or trigger

**ETL Job Statuses:**

| Status | Description |
|--------|-------------|
| **Draft** | Job configured but not scheduled |
| **Scheduled** | Waiting for next run time |
| **Running** | Currently executing |
| **Completed** | Finished successfully |
| **Failed** | Encountered an error |
| **Paused** | Temporarily suspended |

### Sync Monitoring

Track data synchronization status:

- **Sync Status** — Last sync result and duration
- **Sync History** — Log of all past sync operations
- **Conflict Resolution** — Handle data conflicts during sync
- **Error Log** — View and retry failed sync operations

### Data Sources

The **Data Sources** tab folds the former standalone Sources page into the
Integrations app, so outbound actions and inbound ingestion share one home.
It surfaces the same live `botsources` backend — no new endpoints:

| Section | Contents | Served by |
|---------|----------|-----------|
| **MCP Servers** | Registered Model Context Protocol servers, tool counts, enable/disable | `GET /api/sources/mcp`, `POST /api/sources/mcp/:name/enable\|disable` |
| **Repositories** | Git repositories available as task context | `GET /api/ui/sources/repositories` |
| **Models** | Language models and the active configuration | `GET /api/ui/sources/models` |
| **Accounts** | IMAP accounts connected as LLM context sources | `GET /api/ui/sources/accounts` |
| **API Keys** | BYOK keys for LLM providers | `GET /api/ui/sources/api-keys` |

The `/sources` URL resolves to the Integrations app (desktop alias), and the
legacy standalone `botui/ui/suite/sources/` page has been removed — this tab
is its replacement.

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `N` | New ETL job |
| `R` | Refresh sync status |
| `E` | Edit selected integration |
| `Escape` | Close modal |
| `/` | Focus search |
| `Ctrl+J` | Run selected ETL job |

---

## Integrations via Chat

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Show available integrations</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Available connectors in the catalog:</p>
      <p>| Connector | Category | Status |</p>
      <p>| Salesforce | CRM | Available |</p>
      <p>| Slack | Communication | Connected |</p>
      <p>| Gmail | Email | Connected |</p>
      <p>| Stripe | Finance | Available |</p>
      <p>| PostgreSQL | Database | Connected |</p>
      <p>Showing 5 of 42 connectors. Would you like to filter by category?</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Create an ETL job</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Let's create an ETL job. What would you like to do?</p>
      <p>1. <strong>Extract</strong> — Pull data from a source</p>
      <p>2. <strong>Transform</strong> — Apply rules to existing data</p>
      <p>3. <strong>Load</strong> — Push data to a destination</p>
      <p>4. <strong>Full Pipeline</strong> — Extract, transform, and load</p>
      <p>Which option do you prefer?</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
</div>

---

## API Reference

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/integrations/connectors` | GET | List available connectors |
| `/api/integrations/connectors/:id` | GET | Get connector details |
| `/api/integrations/connected` | GET | List active integrations |
| `/api/integrations/connected` | POST | Activate a new integration |
| `/api/integrations/connected/:id` | PUT | Update integration configuration |
| `/api/integrations/connected/:id` | DELETE | Remove integration |
| `/api/integrations/connected/:id/toggle` | POST | Enable or disable integration |
| `/api/integrations/etl` | GET | List ETL jobs |
| `/api/integrations/etl` | POST | Create ETL job |
| `/api/integrations/etl/:id` | GET | Get ETL job details |
| `/api/integrations/etl/:id` | PUT | Update ETL job |
| `/api/integrations/etl/:id/run` | POST | Trigger ETL job immediately |
| `/api/integrations/etl/:id/pause` | POST | Pause ETL job |
| `/api/integrations/etl/:id/history` | GET | Get ETL job run history |
| `/api/integrations/sync/status` | GET | Get sync status for all integrations |
| `/api/integrations/sync/history` | GET | Get sync operation history |
| `/api/integrations/sync/retry` | POST | Retry a failed sync operation |

---

## Related Pages

- [Database](../../12-ecosystem-reference/dev-tools/database.md) — Direct database connections
- [Analytics](./analytics.md) — Visualize data from integrations
- [Admin](./admin.md) — Integration permissions and administration

> The standalone Sources app page was merged into this app's **Data Sources**
> tab. MCP server configuration (`mcp.csv`), @mention behavior and BYOK keys
> work exactly as described there — see the MCP section below.
