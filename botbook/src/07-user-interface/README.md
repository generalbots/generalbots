# Chapter 7: User Interface 🟡 BETA

The General Bots Suite is one desktop shell that hosts Chat, Drive, Docs,
Sheets, Slides, Mail, Calendar, Tasks and the other applications as windows.
Each app is a module under `botui/ui/suite/<app>/`; BotUI serves the shell and
the application fragments from a single Rust binary.

## Start here

- [Suite manual](./suite-manual.md) — task-by-task use of the desktop shell
- [Suite Apps](./apps/README.md) — app catalogue, launcher visibility and
  per-app guides
- [Office in the Suite](../14-office/README.md) — Docs, Sheets and Slides,
  fidelity rules and current limitations
- [Localization (i18n)](./i18n/README.md) — locale catalogues and the
  `content-tools` i18n gate
- [How To...](./how-to/README.md) — common desktop and app workflows
- [UI structure](./ui-structure.md) — window manager, apps and shared shell

## Themes and styling

Themes are selected per user or in the product file (`theme=` in
`botserver/.product`). Theme assets are served from `botui/ui/suite/`; see
[CSS customization](./css.md) and [theme structure](./structure.md) for the
current `.gbtheme` package layout. `config.csv` is retired — bot settings live
in the Settings app and the bot's `.gbot/` package, not in a CSV file.

## Chapter pages

- [UI Structure](./ui-structure.md)
- [Conversation Workspace](./conversation-workspace.md)
- [App Action Model](./app-action-model.md)
- [Supported Matrix](./app-support-matrix.md)
- [Dev Chat Widget](./dev-chat.md)
- [First-Run Wizard (Desktop Edition)](./first-run-wizard.md)
- [Operational pages](./apps/README.md) and the per-app guides

## Related

- [Suite manual](./suite-manual.md) — task-by-task use of the interface
- [Permissions reference](../09-security/permissions-reference.md) — which app actions a role may take
- [Architecture overview](../02-architecture-packages/architecture.md) — the services the UI calls
