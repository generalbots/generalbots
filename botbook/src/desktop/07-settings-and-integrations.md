# Settings and integrations

## What it is

> **Settings 🟢 GA** — Unified Settings: profile, appearance, wallpaper, language, security and admin sections (RBAC-gated). Open it from **Start → Settings** or the taskbar clock. App page: [Settings 🟢 GA](../07-user-interface/apps/settings.md).

> **Integrations 🟢 GA** — Configure provider connections, repositories, models, MCP servers and LLM action verbs. App page: [Integrations 🟢 GA](../07-user-interface/apps/integrations.md).

## Change your settings

| Task | Section in Settings | Label you will see |
|---|---|---|
| Change your name and photo | Profile | **Profile**, **Display Name**, **Profile Photo** |
| Sign in details and local data | Security | **Security**, **Connected Devices**, **Local data** |
| Change interface language | Language | **Language**, **Display Language** |
| Choose light, dark or system | Appearance | **Theme**, **Light**, **Dark**, **System** |
| Turn notices on or off | Notifications | **Notifications** |
| Create a token or webhook | Security / Integrations | **Create API Key**, **Add Webhook** |
| Apply a settings change | Save | **Save Changes** |

1. Open **Settings → Profile** and edit **Display Name**.
2. Open **Language → Display Language** to change the interface language; the app reports when a reload is required.
3. Open **Appearance → Theme** and choose **Light**, **Dark** or **System**.

Sections such as **Administration**, **Versions**, **Updates** and **Storage** are also in Settings; the admin rows are role-gated.

## Connect a service

| Task | Where in Integrations | Label you will see |
|---|---|---|
| Browse what can be connected | Explore | **Connection catalog**, **Cards**, **List** |
| Find a provider or action | Explore | **Search providers and actions**, **Search AWS, messaging, storage...** |
| Check a stored connection | Connected services | **Connected services**, **Refresh connected** |
| Look at MCP servers, repositories, models and keys | Inbound ingestion | **Inbound ingestion**, **Refresh sources** |
| Schedule an action | Automations | **New automation**, **Provider \***, **Action \***, **Schedule \*** |
| Verify or renew a credential | Provider detail | **Test**, **Retest**, **Rotate / renew**, **Revoke connection** |

## Other platform apps

| App | What it does (registry description) | App page |
|---|---|---|
| About 🟢 GA | Product, version and licensing information | [About 🟢 GA](../07-user-interface/apps/about.md) |
| Memory 🟡 PREVIEW | View, edit and export the personal memory profile your assistant learns from | [Memory 🟡 PREVIEW](../07-user-interface/apps/memory.md) |
| Store 🟡 PREVIEW | Browse, install and manage applications for the desktop | [App Store 🟡 PREVIEW](../07-user-interface/apps/store.md) |
| Plugins 🟡 PREVIEW | Install, enable and configure suite plugin modules | Generated [cards](../07-user-interface/apps/generated/cards.md) |

## Limits

- The registry marks **Settings 🟢 GA** and **Integrations 🟢 GA** `Supported`; Memory 🟡 PREVIEW, App Store 🟡 PREVIEW and Plugins 🟡 PREVIEW are `Preview` and need **Preview mode** to appear.
- Settings admin sections are RBAC-gated. **Rotate / renew** can report **Credential rotation is unavailable in this build**.
- Editor 🟡 PREVIEW, Database 🟡 PREVIEW, Terminal 🟡 PREVIEW and Vibe 🟡 PREVIEW are development surfaces. They belong in the [Developer guide](../dev/index.md), not in daily settings.

## Related

[Find an app](./01-find-an-app.md) · [Help](./08-help.md) · [Supported matrix](../07-user-interface/app-support-matrix.md)
