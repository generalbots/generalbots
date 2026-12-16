# Suite Apps 🟡 PREVIEW

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/app-launcher.svg" alt="Application launcher" width="960" height="760"></div></figure>

> **Everything you need, all in one place**

---

## What is stable, and what is preview

The suite ships one **stable** surface and many **preview** applications. This distinction matters when you decide what to put in front of real users.

Every app page carries its status in the title, so you never have to guess:

| Marker | Meaning | Apps |
|---|---|---|
| **🟢 GA** | Supported. Safe to depend on. | **Chat**, **Explorer** (Drive), **Vibe** |
| **🟡 PREVIEW (advanced)** | Functional and close to stable, but not yet supported. | **Mail**, **Sheets** |
| **🟡 PREVIEW — IN TEST** | Under active test. Behaviour and interface may change. | **Docs**, **Slides** |
| **🟡 PREVIEW** | Usable, but not yet supported. | Every other app in the catalog |

Preview applications are **installed and working** — they are simply withheld from the launcher and the sidebar until you turn on the **Preview** switch. That switch lives in the left sidebar and is remembered per browser.

In the shipped 7.0 configuration these apps appear **without** Preview mode: Chat,
Explorer (Drive), Sheets, Player, Calculator, Sticky Notes, Photos, Timer, Weather,
JukeBox, the Clock widget and Integrations. Every other app is preview-only. The
split lives in the app registry (`launcher_visibility` in
`botserver/src/apps/registry`), which the launchers read; the `.product` file
mirrors it — see [Product configuration](../../12-ecosystem-reference/#preview_apps)
for how to promote or hide an app.

### App manifest consistency

Three manifests must stay in sync: the window-manager registry
(`botui/ui/suite/js/window-manager/01_registry.js`), the product lists in
`botserver/.product` (`apps`, `preview_apps`, `hidden_apps`), and the `hxGet`
targets under `botui/ui/suite/`. Run the checker before editing any of them:

```bash
cargo run --locked --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin check-app-manifest
```

It fails on drift (unclassified registered apps, listed ids with no launcher
tile, missing `hxGet` files, or duplicate classifications) and CI runs it on
every PR that touches `.product*`, `01_registry.js`, `suite/*/*.html`, or
`botserver/src/apps/`. Core surfaces (`about`, `admin`, `settings`, `auth`) are
always available without being listed in `apps=`.

---



## The stable apps

| App | What It Does |
|-----|--------------|
| 💬 **Chat** | Talk to your AI assistant |
| 📁 **Explorer** | Store and organize your files |
| ⚡ **Vibe** | Build and run agents as a project |

---

## Preview apps worth knowing about

These are the most complete of the preview applications:

| App | What It Does |
|-----|--------------|
| ✉ **Mail** | Send and receive email with AI triage |
| 📊 **Sheets** | Spreadsheets with formulas, charts, filtering and CSV/XLSX import-export |
| 📅 **Calendar** | Schedule meetings and events |
| 🎥 **Meet** | Video calls with your team |
| 📝 **Paper** | Write documents with AI help |
| ✅ **Tasks** | Task management with Autotask execution |
| 🔍 **Research** | Search and discover across web, docs and knowledge bases |
| 🎬 **Player** | Watch videos and listen to audio |
| ⚙️ **Automations** | Natural-language scheduled agents |

---

## Quick Access

**Keyboard shortcuts** to open apps fast:

| Press | Opens |
|-------|-------|
| `Alt + 1` | Chat |
| `Alt + 2` | Explorer |
| `Alt + 3` | Tasks |
| `Alt + 4` | Mail |
| `Alt + 5` | Calendar |
| `Alt + 6` | Meet |

---

## Tips

- **Turn on Preview mode** to reach the remaining applications.
- **Switch apps quickly** — use the app menu or the keyboard shortcuts.
- **Stay in one place** — all your work is saved automatically.
- **Ask for help** — the Chat app can help you with any app.

---

## App Guides

Learn more about each app:

- [Chat](./chat.md) - Talk to your AI assistant
- [Drive](./drive.md) - Manage your files
- [Vibe](./vibe.md) - Build agents as a project
- [Mail](./mail.md) - Handle your email
- [Sheets](./sheet.md) - Work with spreadsheets
- [Docs](./docs.md) - Documents (in test)
- [Slides](./slides.md) - Presentations (in test)
- [Tasks](./tasks.md) - LLM-powered intelligent execution
- [Calendar](./calendar.md) - Manage your schedule
- [Meet](./meet.md) - Join video calls
- [Player](./player.md) - Play media files
- [Paper](./paper.md) - Write with AI
- [Research](./research.md) - Search smarter
- [Analytics](./analytics.md) - See your data

---

## Coverage

For the full list of applications and which of them are documented, see
[Suite Apps Status](./suite-apps-status.md).

---

## Need Help?

Just ask in **Chat**: "How do I use [app name]?"

Your AI assistant knows all the apps and can guide you step by step.
