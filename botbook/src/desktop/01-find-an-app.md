# Find an app

## What it is

The Desktop shell opens apps in windows. Its launcher reads the same catalog as the [generated app registry](../07-user-interface/apps/generated/registry.md); every registered entry has a category, a status and a launcher rule. Short descriptions of each entry are in the [generated app cards](../07-user-interface/apps/generated/cards.md).

The same two markers are used everywhere in this guide: 🟢 GA for a `Supported` entry, 🟡 PREVIEW for a `Preview` entry. The support decision itself is in the [supported matrix](../07-user-interface/app-support-matrix.md).

## Open it

| Task | Where | Label you will see |
|---|---|---|
| Open the launcher | Taskbar, left | **Start** |
| Find an app by name | Taskbar search or sidebar **Apps** filter | **Search...**, **Filter apps…** |
| Find an app by goal | Taskbar search | **Search apps, files… or type a goal for the Concierge** |
| Show preview entries | Sidebar **Preview mode** | **Show the applications that are still in preview** |
| Read about an app | Generated registry or cards | Title with status marker |

1. Click **Start**.
2. Type the app name, for example **Chat** or **Explorer**.
3. Select the tile to open its window.
4. If the tile is missing, turn on **Preview mode** and search again.

## Categories in the launcher

| Category in the registry | Examples |
|---|---|
| AI & Assistants | Chat 🟢 GA, Automations 🟡 PREVIEW, Vibe 🟡 PREVIEW |
| Business | CRM 🟢 GA, Billing 🟢 GA, Tickets 🟡 PREVIEW |
| Office & Productivity | Calendar 🟢 GA, Docs 🟢 GA, Tasks 🟢 GA |
| Development | Integrations 🟢 GA, Editor 🟡 PREVIEW |
| System & Tools | Explorer 🟢 GA, Settings 🟢 GA, Calculator 🟢 GA |

## Limits

- 🟡 PREVIEW entries are withheld from the launchers until **Preview mode** is on. The marker is a support decision, not a broken app.
- Mail 🟢 GA needs the mail server (Stalwart) and Meet 🟡 PREVIEW needs the meeting server (LiveKit). A fixed image without that component hides the app instead of showing a pane that cannot load.
- Hidden and deprecated ids are not advertised; the [generated registry](../07-user-interface/apps/generated/registry.md) is the authoritative list of what ships.

## Related

[Chat](./02-chat.md) · [Suite apps status](../07-user-interface/apps/suite-apps-status.md) · [Help](./08-help.md)
