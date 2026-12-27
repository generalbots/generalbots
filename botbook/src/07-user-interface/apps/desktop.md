# Desktop 🟡 PREVIEW - Virtual Desktop

> **Remote desktop via VNC**

> **Not a launcher app.** the desktop shell itself, not an app running inside it. This page is kept here because it documents part of the suite, but it does not appear in the app menu and has no [stability](./) classification.
<!-- botbook:not-an-app reason="the desktop shell itself, not an app running inside it" -->

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/desktop-screen.svg" alt="Desktop shell: app rail, open window, taskbar" width="960" height="600"></div></figure>

> **This is the shell, not an app.** The artwork is generated from
> `suite/desktop.html`: the app rail, the open window and the taskbar with its
> Start and Search controls.

---

## Overview

Desktop provides remote desktop access to virtual machines and servers directly from General Bots Suite. Connect via VNC, control the remote session with full keyboard and mouse support, and manage your saved connections for quick access.

---

## Features

### Connections

Manage your saved VNC connections:

- **Quick Connect** — Enter a host, optionally with a port; port 3389 selects RDP and ports 5900–5999 select VNC. Invalid ports are rejected before connecting.
- **Saved Connections** — Store frequently used hosts with credentials
- **Connection Groups** — Organize connections by environment (dev, staging, prod)
- **Auto-Reconnect** — Automatically reconnect on network interruption
- **Connection History** — View recently connected hosts

### VNC Session

Full remote desktop control:

- **Keyboard Input** — Send keystrokes including special keys
- **Mouse Control** — Full mouse movement, click, and scroll support
- **Clipboard Sync** — Copy and paste between local and remote
- **Screenshot** — Capture the current remote screen
- **Disconnect** — Gracefully end the session

### Resolution

Configure the remote desktop resolution:

- **Auto** — Match the browser viewport size
- **Custom** — Set a specific resolution (e.g., 1920x1080)
- **Fullscreen** — Expand to fill the entire browser window

### Scaling

Adjust the remote desktop display:

- **Fit to Window** — Scale the remote screen to fit the browser
- **Original Size** — Display at native resolution (scrollable)
- **Custom Zoom** — Manually adjust the zoom level

### Ctrl+Alt+Del

Send special key combinations to the remote session:

- **Ctrl+Alt+Del** — Trigger the system menu on Windows hosts
- **Ctrl+Alt+Esc** — Alternative system menu
- **Ctrl+Alt+Backspace** — Reset X server on Linux hosts
- **Custom Combo** — Send any key combination via dropdown

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `F11` | Toggle fullscreen mode |
| `Ctrl+Alt+D` | Send Ctrl+Alt+Del to remote |
| `Ctrl+Alt+F` | Toggle fit-to-window scaling |
| `Ctrl+Shift+C` | Copy to clipboard |
| `Ctrl+Shift+V` | Paste from clipboard |
| `Escape` | Release mouse capture |
| `N` | New connection |
| `/` | Search connections |

---

## Desktop via Chat

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Connect to my desktop</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Establishing VNC connection to <code>desktop1.generalbots.org</code>...</p>
      <p>Session started. You now have full control of the remote desktop.</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Go fullscreen</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Fullscreen mode activated. Press <code>Escape</code> to exit.</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
</div>

---

## API Reference

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/desktop/connections` | GET | List saved connections |
| `/api/desktop/connections` | POST | Save a new connection |
| `/api/desktop/connections/:id` | GET | Get connection details |
| `/api/desktop/connections/:id` | PUT | Update connection |
| `/api/desktop/connections/:id` | DELETE | Delete connection |
| `/api/desktop/connect` | POST | Start a new VNC session |
| `/api/desktop/connect/:id` | POST | Connect to a saved connection |
| `/api/desktop/sessions` | GET | List active VNC sessions |
| `/api/desktop/sessions/:id` | DELETE | Disconnect an active session |
| `/api/desktop/sessions/:id/screenshot` | GET | Capture current screen |

---

## Related Pages

- [Admin](./admin.md) — Server and container management
- [Tickets](./tickets.md) — Support cases, ITSM incidents and problem management
- [Chat](./chat.md) — Discuss issues while sharing a remote session
