# Browser 🟡 PREVIEW - Web Browser

> **Built-in web browser**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/browser-screen.svg" alt="Browser Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Browser is the built-in web browser module in General Bots Suite. Browse the web, research information, and capture screenshots without leaving the Suite environment. Browser integrates seamlessly with other apps for research and content gathering.

---

## Features

### Tabs

Manage multiple browser tabs for multitasking.

| Action | Description |
|--------|-------------|
| **Open Tab** | Create new browser tab (up to 10) |
| **Close Tab** | Close current or specific tab |
| **Switch Tabs** | Navigate between open tabs |
| **Reopen Tab** | Restore the most recently closed tab (`Ctrl+Shift+T`) |

### VM-controlled tabs (#1843)

Tabs opened by an assistant inside the user's agent workspace are shared by
every conversation, instead of each chat spawning its own browser. They are
marked with a **green VM badge** so they never look like the user's personal
tabs. Selecting a VM tab attaches that tab to the current conversation and
streams its frames into the visible surface.

Sharing is explicit: another conversation must attach to an existing tab, and
credentials entered in a VM tab stay in that tab's profile. The current build
uses the existing CDP frame stream as the VNC-like transport; the full X11
surface (`Xvfb` + `x11vnc`/`websockify` inside the container) is the next step.

When Chromium runs inside the agent container, set
`BROWSER_CDP_URL_TEMPLATE=http://{vm}:9222` (or `BROWSER_CDP_URL` for a single
shared host). Every tab of that VM then attaches to the same browser process
instead of launching a new one.

### Navigation

Standard browser navigation controls.

| Action | Description |
|--------|-------------|
| **Back** | Return to previous page |
| **Forward** | Go to next page in history |
| **Refresh** | Reload current page |
| **Home** | Return to homepage |
| **Stop** | Cancel page loading |

### URL Bar and Suggestions

Address bar with search, navigation and suggestions.

| Feature | Description |
|---------|-------------|
| **URL Entry** | Type URLs directly (bare hosts open over HTTPS) |
| **Search** | Search using the fallback search engine |
| **Autocomplete** | Suggestions from saved bookmarks and visited pages |
| **Security Indicator** | Shows HTTPS status |
| **Page Title** | Displays current page title |

### Bookmarks and Session History

Manage saved pages and revisit earlier pages from the **Bookmarks and history**
panel (`History` toolbar button or `Ctrl+H`).

| Action | Description |
|---------|-------------|
| **Add Bookmark** | Save the current page with the Bookmark toolbar button |
| **Open Bookmark** | Navigate the active tab to a saved page |
| **Remove Bookmark** | Delete a saved bookmark |
| **Session History** | List visited pages for the signed-in owner |
| **Clear History** | Remove every history entry |
| **Address Suggestions** | Complete URLs from bookmarks and history |
| **Load Sample Data** | Seed the deterministic browser fixture (`?fixture=1` also triggers it) |

Bookmarks and history are kept in the browser's local storage and synchronized
with the tenant/branch-scoped browser API (`/api/browser/bookmarks` and
`/api/browser/history`) when a signed-in session is available. The URL bar
datalist merges both lists. Opening the panel on the dedicated sample branch
auto-seeds the deterministic sample library; **Load sample data** (or
`?fixture=1`) calls `POST /api/browser/fixtures/seed`, which is idempotent and
preserves user-added entries.

### Screenshots and Browser Tasks

Capture page screenshots and run bounded browser tasks from the **Agent** panel.

| Feature | Description |
|---------|-------------|
| **Screenshot** | Captures the current `http(s)` page through a temporary server session and downloads a PNG; falls back to the system screen picker when unavailable |
| **Browsing Memory** | Remember page facts and ask cited questions per domain |
| **Browser Task** | Start a task contract with goal, policy and step budget, record steps and complete it |

Screenshots require an open page. Failed captures stop with an explicit message
and never open a page automatically. Browser tasks use the authenticated
`/api/vibe/browser-driver` contract and show the generated plan, step budget
and completion controls.

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `Ctrl+T` | New tab |
| `Ctrl+Shift+T` | Reopen closed tab |
| `Ctrl+W` | Close tab |
| `Ctrl+L` | Focus URL bar |
| `Ctrl+R` | Refresh page |
| `Ctrl+H` | Open bookmarks and history |
| `Ctrl+F` | Find in page |
| `Alt+Left` / `Alt+Right` | Back / Forward |
| `Alt+Home` | Home |
| `Alt+C` | Ask about the Browser |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |

---

## Browser via Chat

### Opening a Website

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Open GitHub</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>🌐 Opening GitHub:</p>
      <p>URL: https://github.com</p>
      <p>Tab: GitHub (1 of 3)</p>
      <p>✅ Page loaded successfully</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
</div>

### Taking a Screenshot

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Take a screenshot</p>
      <div class="wa-time">14:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📸 Screenshot captured:</p>
      <p>📁 Saved to: Drive/Screenshots/github-2024-01-15.png</p>
      <p>📐 Size: 1920x1080</p>
      <p>🔗 Share or attach to a document?</p>
      <div class="wa-time">14:30</div>
    </div>
  </div>
</div>

---

## API Reference

Browser operations are available via REST API:

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/browser/session` | POST | Open an isolated session (used by server screenshot capture) |
| `/api/browser/session/:id` | DELETE | Close an isolated session |
| `/api/browser/tabs` | GET | List open tabs |
| `/api/browser/tabs` | POST | Open new tab |
| `/api/browser/tabs/:id` | DELETE | Close tab |
| `/api/browser/vm/:vm/tabs` | GET | List the shared container/VM tab strip |
| `/api/browser/vm/:vm/tabs` | POST | Open a tab in the shared VM tab set |
| `/api/browser/vm/:vm/tabs/:id/attach` | POST | Explicitly attach a tab to this conversation |
| `/api/browser/vm/:vm/tabs/:id` | DELETE | Close a shared VM tab |
| `/api/browser/session/:id/navigate` | POST | Navigate to URL (alias: `/api/browser/tabs/:id/navigate`) |
| `/api/browser/session/:id/screenshot` | GET | Capture screenshot (alias: `/api/browser/tabs/:id/screenshot`) |
| `/api/browser/tabs/:id/back` | POST | Go back |
| `/api/browser/tabs/:id/forward` | POST | Go forward |
| `/api/browser/tabs/:id/refresh` | POST | Refresh page |
| `/api/browser/bookmarks` | GET | List bookmarks (owner/scope filtered) |
| `/api/browser/bookmarks` | POST | Add bookmark idempotently |
| `/api/browser/bookmarks/:id` | DELETE | Remove bookmark |
| `/api/browser/history` | GET | List visited pages (owner/scope filtered) |
| `/api/browser/history` | POST | Record a visit |
| `/api/browser/history/:id` | DELETE | Remove one history entry |
| `/api/browser/history` | DELETE | Clear history |
| `/api/browser/fixtures/seed` | POST | Seed the deterministic sample library |

---

## Related Pages

- [Research App](./research.md) — Advanced research tools
- [Drive App](./drive.md) — Store screenshots and files
- [Chat App](./chat.md) — AI assistance for web research
- [Paper App](./paper.md) — Document creation with web content
- [Suite Manual](../suite-manual.md) — Full Suite overview