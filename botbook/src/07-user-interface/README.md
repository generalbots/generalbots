# Chapter 7: User Interface 🟡 BETA

**What it is.** The user interface is the suite shell plus the app windows it hosts. The shell draws the title bar, the sidebar, the taskbar and the launcher; an app such as Chat or Drive opens as a window inside that shell. The theme layer supplies the identity tokens that every one of those surfaces uses.

**Open it.** Start the suite service and open the shell at its HTTP address. The launcher lists the apps registered for the current product; a named app route opens the same window directly.

**Do this.** Pick an app from the launcher, work in its window, and switch apps without losing the window. Use the sidebar for conversation history and the taskbar for search, notifications and lock screen.

![Desktop app map: Chat, Office, Tasks, Meet, Work apps, Settings and Help](../assets/guides/desktop-map.svg)

## Overview

| Surface | What it gives you | Where to read more |
|---|---|---|
| Shell | Title bar, sidebar, taskbar, app launcher | [UI Structure](./ui-structure.md) |
| Chat | Conversation, suggestions, attachments | [Suite User Manual](./suite-manual.md) |
| Drive | Files, folders, upload, use in chat | [Suite User Manual](./suite-manual.md) |
| Theme | Tokens, stylesheet layers, overrides | [Theme Structure](./structure.md) |
| Custom CSS | Local stylesheet changes | [CSS Customization](./css.md) |

## Quick Start

1. Open the shell. The default app opens in its window.
2. Use **All Apps** in the launcher to list the registered apps.
3. Open **Chat** to talk, or **Drive** to upload a file and then use it in chat.
4. Open **Settings** to change the theme, language and model.

Bot-level settings live in the bot's `config.csv`; system-level settings live in environment variables. The two are separate: see the configuration chapter for the complete key list.

```csv
# In config.csv
key,value
```

## Theme Structure

1. `botui/ui/suite/identity/tokens.css` is a three-line shim that imports the canonical token file.
2. `botui/ui/suite/css/identity-tokens.css` defines the `--id-*` values for light and dark.
3. `botui/ui/suite/public/themes/` holds the selectable theme stylesheets; the default theme only aliases legacy variables onto the tokens.

Changing an accent changes only the accent tokens. Neutrals, type scale, spacing and radii stay the same.

## Configuration Options

| Scope | Authority | Effect |
|---|---|---|
| Product | `.product` / product API | Which apps the launcher advertises |
| Bot | `config.csv` | Bot behaviour and prompts |
| Session | Shell state | Open windows, selected theme, language |

## CSS Customization

Edit a local theme stylesheet rather than a generated page. Keep colours behind `--id-*` tokens, use local fonts, and do not add external stylesheets.

## Chapter Contents

- [Suite User Manual](./suite-manual.md)
- [Admin vs User Views](./admin-user-views.md)
- [UI Structure](./ui-structure.md)
- [single.gbui - Simple Chat](./single-gbui.md)
- [Console Mode](./console-mode.md)
- [First-Run Wizard (Desktop)](./first-run-wizard.md)
- [Mobile and Compact Form Factors](./mobile.md)
- [Monitoring Dashboard](./monitoring.md)
- [HTMX Architecture](./htmx-architecture.md)
- [Conversation Workspace](./conversation-workspace.md)
- [Theme Structure](./structure.md)
- [CSS Customization](./css.md)
- [WebSocket Protocol](./ws-protocol.md)
- [How To... Tutorials](./how-to/README.md)
- [Localization (i18n)](./i18n/README.md)

## See Also

- [This chapter](../07-user-interface/README.md)
- [Configuration and deployment](../10-configuration-deployment/README.md)
- [Theme Structure](./structure.md)
- [CSS Customization](./css.md)
