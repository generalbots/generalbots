# Suite Apps Status 🟡 BETA

The counts below are derived from the app registry
(`botserver/src/apps/registry/` — `entries.rs`, `entries_extra.rs` and
`all_apps()`) and from the per-app ownership table
(`botserver/src/apps/registry/ownership.rs`, `OWNERSHIP`). A generator
(`scripts/docs_suite_apps_status.py`) does **not** exist yet, so this page is
maintained by hand: re-run the counts before editing it.

**Verified against `all_apps()` and `OWNERSHIP` (December 2026).** 74
applications in the catalog (`entries.rs` 36 + `entries_extra.rs` 38), 73 with a
page and a generated screen diagram, 1 deprecated application (`clock`) with
neither. The status split is 27 Supported, 45 Preview, 1 Hidden (`research`) and
1 Deprecated (`clock`).

## Coverage

<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 660 380" font-family="system-ui, -apple-system, sans-serif" role="img" aria-label="Suite documentation coverage: 73 of 74 catalog apps have a page and a screen diagram; clock is deprecated">
  <rect width="660" height="380" rx="12" fill="#0d1117"/>
  <text x="330" y="38" text-anchor="middle" fill="#e6edf3" font-size="17" font-weight="600">Suite Documentation Coverage</text>
  <text x="330" y="62" text-anchor="middle" fill="#8b949e" font-size="12">73 of 74 catalog apps documented · 73 with a screen diagram · clock is deprecated</text>
  <text x="20" y="104" fill="#8b949e" font-size="12">AI &amp; Assistants</text>
  <rect x="180" y="92" width="360" height="16" rx="4" fill="#161b22"/>
  <rect x="180" y="92" width="360" height="16" rx="4" fill="#3fb950"/>
  <text x="556" y="105" fill="#e6edf3" font-size="12">9/9 pages · 9 screens</text>
  <text x="20" y="150" fill="#8b949e" font-size="12">Business</text>
  <rect x="180" y="138" width="360" height="16" rx="4" fill="#161b22"/>
  <rect x="180" y="138" width="360" height="16" rx="4" fill="#3fb950"/>
  <text x="556" y="151" fill="#e6edf3" font-size="12">21/21 pages · 21 screens</text>
  <text x="20" y="196" fill="#8b949e" font-size="12">Development</text>
  <rect x="180" y="184" width="360" height="16" rx="4" fill="#161b22"/>
  <rect x="180" y="184" width="360" height="16" rx="4" fill="#3fb950"/>
  <text x="556" y="197" fill="#e6edf3" font-size="12">5/5 pages · 5 screens</text>
  <text x="20" y="242" fill="#8b949e" font-size="12">Office &amp; Productivity</text>
  <rect x="180" y="230" width="360" height="16" rx="4" fill="#161b22"/>
  <rect x="180" y="230" width="344" height="16" rx="4" fill="#3fb950"/>
  <text x="556" y="243" fill="#e6edf3" font-size="12">22/23 pages · 22 screens</text>
  <text x="20" y="288" fill="#8b949e" font-size="12">System &amp; Tools</text>
  <rect x="180" y="276" width="360" height="16" rx="4" fill="#161b22"/>
  <rect x="180" y="276" width="360" height="16" rx="4" fill="#3fb950"/>
  <text x="556" y="289" fill="#e6edf3" font-size="12">16/16 pages · 16 screens</text>
  <text x="20" y="336" fill="#8b949e" font-size="11">Counts from all_apps() and OWNERSHIP; clock is the single Clock app and widget</text>
</svg>

## Stability

Status is the support decision in `OWNERSHIP`, not the label on a page that
has not been re-reviewed. `Supported` means the app is in `apps=` of at least
one tier and covered by the matrix SLA; `Preview` ships without the SLA;
`Hidden` is compiled and routed but never advertised; `Deprecated` is announced
for removal.

| Status | Count |
|---|---|
| Supported | 27 |
| Preview | 45 |
| Hidden | 1 |
| Deprecated | 1 |

## Application inventory

| App | Title | Category | Status | Page | Screen |
|-----|-------|----------|--------|:----:|:------:|
| `about` | About | System & Tools | Supported | ✅ | ✅ |
| `analytics` | Analytics | Business | Preview | ✅ | ✅ |
| `approvals` | Approvals | Office & Productivity | Preview | ✅ | ✅ |
| `attendant` | Attendant | Business | Preview | ✅ | ✅ |
| `automations` | Automations | AI & Assistants | Preview | ✅ | ✅ |
| `banking` | Banking | Business | Preview | ✅ | ✅ |
| `billing` | Billing | Business | Supported | ✅ | ✅ |
| `browser` | Browser | System & Tools | Supported | ✅ | ✅ |
| `calculator` | Calculator | System & Tools | Supported | ✅ | ✅ |
| `calendar` | Calendar | Office & Productivity | Supported | ✅ | ✅ |
| `campaigns` | Campaigns | Business | Preview | ✅ | ✅ |
| `canvas` | Canvas | Office & Productivity | Preview | ✅ | ✅ |
| `chat` | Chat | AI & Assistants | Supported | ✅ | ✅ |
| `clock` | Clock | Office & Productivity | Supported | ✅ | ✅ |
| `crm` | CRM | Business | Supported | ✅ | ✅ |
| `database` | Database | Development | Preview | ✅ | ✅ |
| `designer` | Designer | Office & Productivity | Preview | ✅ | ✅ |
| `desktop` | Desktop | System & Tools | Preview | ✅ | ✅ |
| `docs` | Docs | Office & Productivity | Supported | ✅ | ✅ |
| `drive` | Explorer | System & Tools | Supported | ✅ | ✅ |
| `editor` | Editor | Development | Preview | ✅ | ✅ |
| `events` | Event stream (Admin) | System & Tools | Preview | ✅ | ✅ |
| `fraud` | Anti-Fraud | Business | Preview | ✅ | ✅ |
| `goals` | Goals | Office & Productivity | Preview | ✅ | ✅ |
| `handoff` | Handoff | Business | Preview | ✅ | ✅ |
| `hr` | HR | Business | Preview | ✅ | ✅ |
| `integrations` | Integrations | Development | Supported | ✅ | ✅ |
| `jukebox` | JukeBox | AI & Assistants | Supported | ✅ | ✅ |
| `kyc` | KYC | Business | Preview | ✅ | ✅ |
| `learn` | Learn | AI & Assistants | Preview | ✅ | ✅ |
| `lists` | Lists | Business | Preview | ✅ | ✅ |
| `mail` | Mail | Office & Productivity | Supported | ✅ | ✅ |
| `meet` | Meet | Office & Productivity | Preview | ✅ | ✅ |
| `memory` | Memory | System & Tools | Preview | ✅ | ✅ |
| `migration` | Migration | System & Tools | Preview | ✅ | ✅ |
| `minutes` | Minutes | Office & Productivity | Preview | ✅ | ✅ |
| `monitoring` | Monitoring | System & Tools | Preview | ✅ | ✅ |
| `notepad` | Notepad | Office & Productivity | Supported | ✅ | ✅ |
| `notes` | Sticky Notes | Office & Productivity | Supported | ✅ | ✅ |
| `o365` | o365 | Office & Productivity | Preview | ✅ | ✅ |
| `paper` | Paper | Office & Productivity | Supported | ✅ | ✅ |
| `people` | People | Business | Preview | ✅ | ✅ |
| `photos` | Photos | System & Tools | Supported | ✅ | ✅ |
| `plan` | Plan | Office & Productivity | Preview | ✅ | ✅ |
| `player` | Player | System & Tools | Supported | ✅ | ✅ |
| `plugins` | Plugins | Development | Preview | ✅ | ✅ |
| `pos` | POS | Business | Preview | ✅ | ✅ |
| `preview` | Preview | Office & Productivity | Preview | ✅ | ✅ |
| `products` | Products | Business | Supported | ✅ | ✅ |
| `project` | Project | Business | Preview | ✅ | ✅ |
| `recycle` | Recycle Bin | System & Tools | Preview | ✅ | ✅ |
| `research` | Research | AI & Assistants | Hidden | ✅ | ✅ |
| `retail` | Retail | Business | Preview | ✅ | ✅ |
| `settings` | Settings | System & Tools | Supported | ✅ | ✅ |
| `sheet` | Sheets | Office & Productivity | Supported | ✅ | ✅ |
| `slides` | Slides | Office & Productivity | Supported | ✅ | ✅ |
| `social` | Social | Business | Preview | ✅ | ✅ |
| `store` | App Store | System & Tools | Preview | ✅ | ✅ |
| `tasks` | Tasks | Office & Productivity | Supported | ✅ | ✅ |
| `tax` | Tax | Business | Preview | ✅ | ✅ |
| `terminal` | Terminal | Development | Preview | ✅ | ✅ |
| `tickets` | Tickets | Business | Preview | ✅ | ✅ |
| `timeclock` | Time Clock | Office & Productivity | Preview | ✅ | ✅ |
| `timer` | Timer | Office & Productivity | Supported | ✅ | ✅ |
| `translation` | Translation | Office & Productivity | Supported | ✅ | ✅ |
| `vibe` | Vibe | AI & Assistants | Preview | ✅ | ✅ |
| `video` | Video AI | AI & Assistants | Preview | ✅ | ✅ |
| `vision` | Vision | AI & Assistants | Preview | ✅ | ✅ |
| `weather` | Weather | System & Tools | Supported | ✅ | ✅ |
| `workspace` | Workspace | System & Tools | Preview | ✅ | ✅ |

### Removed launcher entries

The duplicate clock widget, `concierge` (dead goal-plan wrapper) and
`compliance` (empty dashboard) were removed from the launcher (#3424, #3430,
#3432). `clock` is the single Clock app and desktop widget. Old clock widget
links open Clock; `app://compliance` shows the "app removed" window with its
surviving Settings destination. `app://concierge` and `/concierge` open Chat
with an editable "Help me break down a goal" draft, and the goal-planning
control also stays beside the empty-conversation actions; nothing is sent or
executed until the person reviews it (#3542). `Preview` and `Minutes` stay
routed but are internal: Preview opens a specific file, and Minutes lives in
Meet's meeting details (#3377, #3378).

## Documented surfaces that are not launcher apps

These pages document part of the suite that cannot be opened from the app menu:
the shells, the authentication surface, API reference material, sub-views and
redirect notes. Each states what it is at the top of the page.

| Page | What it is |
|---|---|
| `admin` | redirect note — the settings shell is the registry app `settings` |
| `auth` | login and authentication surface, served by the login UI on port 5000 |
| `biometry` | biometric capture surface with no catalogue entry |
| `compliance-api` | REST API reference — belongs with the API chapter, not the app catalogue |
| `dashboards` | not in the launcher catalogue; dashboard content is reached through Analytics |
| `erp` | redirect note — ERP is unified into Billing |
| `itsm` | redirect note — ITSM is unified into Tickets |
| `sales` | redirect note — the CRM pipeline is the registry app `crm` |
| `sheet-parity-plan` | build plan for the Sheet app, tracked in the issue tracker |
| `sources` | feature-flagged with no catalogue entry, so it cannot be launched today |
| `suite` | the suite shell itself, not an app running inside it |
| `templates-app` | not in the catalogue — Message Templates moved into Campaigns' Templates tab |
| `tools` | security dashboard without a catalogue entry |
| `vdi` | virtual-desktop view of the `desktop` app |
| `vibe-db` | Vibe database view, reached from the Vibe app |
| `vibe-deploy` | Vibe deployment view, reached from the Vibe app |
| `vibe-graph` | Vibe knowledge-graph view, reached from the Vibe app |
| `vibe-members` | Vibe member view, reached from the Vibe app |
| `vibe-metering` | Vibe compute-metering view, reached from the Vibe app |
| `vibe-metrics` | Vibe metrics view, reached from the Vibe app |

## Screens for surfaces outside the catalog

These diagrams illustrate surfaces that are documented but are not launcher
applications, so they have no catalog id to match. They are all in use — this
list exists to keep the naming distinction visible, not to flag them for
removal.

- `admin-screen.svg` — redirect diagram to Settings
- `auth-screen.svg` — login surface
- `biometry-screen.svg` — biometric capture
- `sales-screen.svg` — redirect diagram to CRM
- `sources-screen.svg` — feature-flagged repository surface
- `suite-screen.svg` — suite shell
- `templates-app-screen.svg` — bot template catalog page
- `tools-screen.svg` — security dashboard
- `vdi-screen.svg` — virtual desktop
- `vibe-db-screen.svg` — Vibe database view
- `vibe-deploy-screen.svg` — Vibe deployment view
- `vibe-graph-screen.svg` — Vibe knowledge graph
- `vibe-members-screen.svg` — Vibe members
- `vibe-metering-screen.svg` — Vibe compute metering
- `vibe-metrics-screen.svg` — Vibe metrics

## Planned against done

Progress is stated as counts, not dates — nothing here promises a release
window. The "done" column is measured from the repository every time this page
is regenerated.

| Area | Done | Outstanding |
|---|---|---|
| App pages | 73 documented | 1 deprecated application (`clock`) has no page |
| Screen diagrams | 73 apps have a screen | 1 deprecated application has none |
| Non-app pages | 20 classified | 0 pages still need a decision |
| Screens for non-catalog surfaces | 15 documented | 0 removed |

Per-application migration to the documented set is tracked in the issue tracker
rather than on this page, so the two cannot disagree.

## See Also

- [Apps overview](./) - What the suite contains
- [Supported Matrix](../app-support-matrix.md) - Tier, owner and support status
- [Product configuration](../../12-ecosystem-reference/#preview_apps) - The `apps` and `preview_apps` lists
