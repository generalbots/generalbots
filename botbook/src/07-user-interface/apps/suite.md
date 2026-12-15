# Suite 🟡 PREVIEW - Full Desktop Interface

> **Complete productivity suite with integrated applications**

> **Not a launcher app.** the suite shell itself, not an app running inside it. This page is kept here because it documents part of the suite, but it does not appear in the app menu and has no [stability](./) classification.
<!-- botbook:not-an-app reason="the suite shell itself, not an app running inside it" -->

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/suite-screen.svg" alt="Suite shell: app rail, open window, taskbar" width="960" height="600"></div></figure>

> **This is the shell.** The artwork is generated from `suite/desktop.html`
> (app rail, open window, taskbar) — see [UI Structure](../ui-structure.md) for
> the region diagram.

---

## Overview

The Suite provides a complete desktop interface with multiple integrated applications for web, desktop, and mobile platforms. It serves as the primary interface for General Bots, combining AI-powered chat with productivity tools.

---

## Features

### Multi-Application Layout

The Suite includes integrated applications:

| App | Purpose |
|-----|---------|
| 💬 Chat | AI assistant conversations |
| 📁 Drive | File management |
| ⚡ Tasks | LLM-powered intelligent execution |
| ✉ Mail | Email client |
| 📅 Calendar | Scheduling |
| 🎥 Meet | Video calls |
| 🎬 Player | Media viewer |
| 📝 Paper | AI writing |
| 🔍 Research | AI search |
| 📊 Analytics | Dashboards |

### Desktop shell and taskbar

The desktop is a window manager over a persistent app rail:

- **Taskbar** — one 30 px strip (`--taskbar-h`) pinned to the viewport edge:
  Start and universal search on the left, running apps centred, tray and clock
  on the right. It is a single global element, so it does not inherit chat
  styles and does not grow a second row. In the **OS edition** the tray adds
  host indicators (battery, network, volume, brightness, updates, power) with
  a quick-action popover and settings shortcuts; indicators collapse into an
  overflow menu on narrow widths and show explicit unavailable states when
  host telemetry APIs are not present (#2465). Battery and power indicators
  poll `GET /api/system/power/status` (sysfs-backed, OS-panel-gated) when
  available to show live charge/state/AC and estimated time remaining with
  level colors, and announce low-battery notifications at 20%, 10%, and 5%
  while discharging; lid policy and configurable critical actions remain
  follow-up work (#2445).
- **Maximized windows** use `position: fixed` and fill the viewport above the
  taskbar, covering the app rail; the taskbar stays reachable to restore or
  switch windows.
- **Snap Assist** arranges desktop windows inside the workspace above the
  taskbar. Hover over the window’s Fullscreen control, or focus it and press
  Shift+F10, to choose a layout. Alt+Left and Alt+Right apply halves.
  Alt+Shift+Left and Alt+Shift+Right apply thirds. Dragging a title bar to a
  workspace edge previews a half or corner layout. Choose **Restore floating
  window** in the picker to recover the original position and size.
- **One scrollbar per window** — the window frame clips (`overflow: hidden`)
  and only `.window-body`/the app's own list scrolls.
- **Session lifetime** — suite sessions last seven days by default (sliding
  work sessions no longer expire after one hour), configurable through
  `GB_SESSION_TTL_SECS`.

### Responsive Design

The Suite adapts to any screen size:

- **Desktop (>1024px)**: Full multi-panel layout with persistent navigation
- **Tablet (768-1024px)**: Collapsible sidebar with touch-optimized controls
- **Mobile (<768px)**: Single column with bottom navigation and swipe gestures

### Theme Support

- **Default** — the suite's identity theme: warm paper surface, orange accent, hairline borders and the Fira Sans / Inter pair, matching the assistant module's look. It is selected out of the box; chat keeps its full feature set (suggestions, tool buttons, streaming) on the same conversation surface.
- Light and dark mode
- Custom color schemes via `.gbtheme`
- Automatic system preference detection

---

## Navigation

### Header Bar

The header provides quick access to:
- Logo and branding
- App selector grid
- Theme switcher
- User menu and settings

### App Launcher

Click the grid icon (⋮⋮⋮) to access all applications in a dropdown menu.

### Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `Alt+1` | Chat |
| `Alt+2` | Drive |
| `Alt+3` | Tasks |
| `Alt+4` | Mail |
| `Alt+5` | Calendar |
| `Alt+6` | Meet |
| `Esc` | Close menus |

---

## Usage

### As Desktop App

Use the `botui` Tauri application for native desktop experience:

```bash
# From the botui directory
cd botui
cargo tauri dev
# Opens Suite in native window
```

Or build the standalone app:

```bash
cd botui
cargo tauri build
# Creates distributable app in target/release
```

### As Web Interface

Default template for browser access:

```bash
./botserver
# Browse to http://localhost:3000
# Loads Suite interface
```

### As Mobile PWA

Install as Progressive Web App:
1. Open in mobile browser
2. Add to home screen
3. Launches as standalone app

---

## Example Workflows

### Quick Task Creation

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Create a task to review the quarterly report by Friday</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>✅ Task created:</p>
      <p>📋 Review quarterly report</p>
      <p>📅 Due: Friday</p>
      <p>View in Tasks app?</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
</div>

### File Sharing

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Share the project proposal with the team</p>
      <div class="wa-time">14:20</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📎 project-proposal.pdf</p>
      <p>Shared with: Team Members</p>
      <p>Link: https://...</p>
      <div class="wa-time">14:20</div>
    </div>
  </div>
</div>

### Meeting Scheduling

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Schedule a meeting with Sarah tomorrow at 2pm</p>
      <div class="wa-time">09:15</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📅 Meeting scheduled:</p>
      <p>👤 With: Sarah</p>
      <p>🕐 Tomorrow at 2:00 PM</p>
      <p>📍 Video call link generated</p>
      <p>Invitation sent!</p>
      <div class="wa-time">09:15</div>
    </div>
  </div>
</div>

---

## Performance

| Metric | Target |
|--------|--------|
| Initial Load | < 200KB |
| WebSocket Latency | < 50ms |
| Touch Response | 60fps animations |
| Offline Support | Service worker caching |

---

## Browser Support

- Chrome/Edge 90+
- Firefox 88+
- Safari 14+
- Mobile browsers (iOS Safari, Chrome Mobile)

---

## Configuration

Customize Suite behavior in `config.csv`:

```csv
key,value
theme-color1,#0d2b55
theme-color2,#e3f2fd
theme-title,My Company Suite
theme-logo,https://example.com/logo.svg
suite-default-app,chat
suite-sidebar-collapsed,false
```

---

## See Also

- [Chat App](./chat.md) - AI assistant
- [Drive App](./drive.md) - File management
- [Tasks App](./tasks.md) - Task management
- [HTMX Architecture](../htmx-architecture.md) - Technical details
