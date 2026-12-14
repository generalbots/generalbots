# Chapter 7: User Interface 🟡 BETA

Customize your bot's appearance and build complete productivity suites.

## Overview

Themes control colors, fonts, logos, and overall visual presentation of your bot interface.

## Quick Start

```csv
# In config.csv
name,value
theme-color1,#0d2b55
theme-color2,#fff9c2
theme-title,My Bot
theme-logo,https://example.com/logo.svg
```

## Theme Structure

```
mybot.gbai/
└── mybot.gbtheme/
    └── style.css
```

## Configuration Options

| Setting | Description | Example |
|---------|-------------|---------|
| `theme-color1` | Primary color | `#0d2b55` |
| `theme-color2` | Secondary color | `#fff9c2` |
| `theme-title` | Bot name in header | `My Assistant` |
| `theme-logo` | Logo URL | `https://...` |

## CSS Customization

Create `style.css` in your `.gbtheme` folder:

```css
:root {
  --primary: #0d2b55;
  --secondary: #fff9c2;
}

.chat-header {
  background: var(--primary);
}

.user-message {
  background: var(--secondary);
}
```

## Chapter Contents

- [Theme Structure](./structure.md) - File organization
- [CSS Customization](./css.md) - Styling reference

## See Also

- [UI Reference](../07-user-interface/) - Interface options
- [.gbot Configuration](../10-configuration-deployment/) - All settings

## More pages in this chapter

- [UI Structure](./ui-structure.md)
- [Conversation Workspace](./conversation-workspace.md)
- [People](./apps/people.md)
- [Learn](./apps/learn.md)
- [Social](./apps/social.md)
- [Lists](./apps/lists.md)
- [About](./apps/about.md)
- [Auth](./apps/auth.md)
- [Banking](./apps/banking.md)
- [Handoff](./apps/handoff.md)
- [HR](./apps/hr.md)
- [Integrations](./apps/integrations.md)
- [Templates](./apps/templates.md)
- [Bot Templates](./apps/templates-app.md)
- [Automations](./apps/automations.md)
- [Biometry](./apps/biometry.md)
- [Editor](../12-ecosystem-reference/dev-tools/editor.md)
- [JukeBox](./apps/jukebox.md)
- [Memory](./apps/memory.md)
- [Sticky Notes](./apps/notes.md)
- [Photos](./apps/photos.md)
- [Plan](./apps/plan.md)
- [Recycle Bin](./apps/recycle.md)
- [Retail](./apps/retail.md)
- [App Store](./apps/store.md)
- [Virtual Desktop (VDI)](./apps/vdi.md)
- [Weather](./apps/weather.md)
- [App Action Model](./app-action-model.md)
- [Supported Matrix](./app-support-matrix.md)
- [Dev Chat Widget](./dev-chat.md)
- [First-Run Wizard (Desktop Edition)](./first-run-wizard.md)
- [Attendant](./apps/attendant.md)
- [Minutes](./apps/minutes.md)
- [Vision](./apps/vision.md)
## Related

- [Suite manual](./suite-manual.md) — task-by-task use of the interface
- [Permissions reference](../09-security/permissions-reference.md) — which app actions a role may take
- [Architecture overview](../02-architecture-packages/architecture.md) — the services the UI calls
