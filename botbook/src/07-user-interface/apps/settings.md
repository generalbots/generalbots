# Settings 🟢 GA - User Preferences

> **Your profile, security, and preferences**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/settings-screen.svg" alt="Settings Interface Screen" width="960" height="600"></div></figure>

Settings is the one place for everything that belongs to you rather than to an
app: profile and password, appearance, language, notifications, integrations,
memory and — for administrators — the workspace itself. It is a single page with
a section sidebar, not a set of separate windows.

The sections it shows depend on three things: the deployment edition (cloud,
desktop or the OS appliance), whether **Preview** mode is on, and whether you
are an administrator. The rules live in one table, `settings/nav-registry.js`.

## What is inside

| Group | Sections |
|---|---|
| **Personal** | Profile, Security, Protection, Custom instructions, Appearance, Language, Notifications |
| **Workspace** | Storage, Integrations, AI accounts, Agent Mode, Command sandbox, Usage & limits, Vibe, Privacy, Memory, and Billing in cloud deployments |
| **Administration** (admins only) | Model, On-device AI, Ledger, Users, Groups, Bots, DNS, Audit Log, Organizations, Site Builder |
| **System** | Operating System and Updates (shell editions only), About, Licenses, Versions |

Advanced sections stay hidden until **Preview** mode is switched on in the left
sidebar. Administration sections are hidden for non-administrators and the
server checks authorization again on every request behind them — the hiding is a
convenience, not the gate.

## Shared window frame

Settings uses the frame the Assistant renders. The section list is the left rail
and **Find a setting** moves into the header, so destinations and commands stay
apart. The rail collapses to 48px and remembers the choice; below 900px of frame
width the same section model becomes one select and the old off-canvas drawer
never opens, so the page cannot show two navigation systems.

## Appearance and wallpaper

In **Appearance**, choose Light, Dark or System and select an accent independently.
System follows changes to your operating system's color scheme. Default restores
the Light scheme and the General Bots accent. Saved choices are shared by the
desktop and Assistant in the same browser. Applying a wallpaper changes the desktop background immediately, stores the choice in
`localStorage` under `gb-wallpaper`, and tells the desktop to repaint. The
choice survives a reload and applies to every suite page of that browser.

### Finding a setting and previewing appearance

The sidebar carries a **Find a setting** field (`/` or `Ctrl/Cmd+K`). It
searches section names, card and group headings, control labels, descriptions
and select options. Each result names the control Enter will focus — a nested
toggle in a grouped card shows its own title, never the card heading — and
describes that control's effect, with the section and group as supporting
context. Enter jumps to the match and highlights the control.

Theme, text size and compact density preview in place. While any of them differ
from the values in effect when the section opened, a sticky footer shows the
number of pending changes with **Apply**, **Revert** and **Cancel preview**.
Revert and Cancel restore the original appearance without saving. Apply verifies
the browser actually stored the value; if the write is refused, the edited
control stays on screen and the footer explains the restriction instead of
claiming the change was saved.

## Memory

**Settings › Memory** is one of two memory surfaces. It holds the short notes
the assistant keeps per person — the ones a chat message such as “remember
that …” writes — lets you edit or delete them, and carries the **memory on/off**
switch that stops them being saved or injected into a conversation.

The [Memory app](./memory.md) is the other surface: a longer, explorable list of
durable memories with pinning, kinds and import/export. The Memory app's **Edit
in Settings** button deep-links to this section.

## AI accounts

**Settings › AI accounts** lists the subscription agents this edition can run —
Claude Code, ChatGPT plan, Codex and Antigravity. Each agent's card carries its
connection state and the actions that belong to that state: **Connect** while
nothing is linked, **Disconnect**, **Use in chat** and **Use for Vibe** once it
is.

Under the card is the agent's model list. For a connected agent each row is a
switch: the models switched on are the ones the chat menu offers, a model
switched off leaves the menu, and a conversation that still had it selected is
refused with a sentence pointing back here. The list is read from the agent
itself (`GET /api/ai-accounts/:provider/models`), saved in one call
(`PUT /api/ai-accounts/:provider/models`) and survives a reload.

For an agent that is *not* connected the same catalogue is shown read-only, with
the reason: the chat menu only lists models of a connected agent, so the
switches would save a choice that changes nothing. **Use in chat** and **Use for
Vibe** appear only after the account is connected.

## Administrators

An `admin` deep link — the old Admin panel, or `/suite/settings/index.html?view=admin`
— opens Settings and jumps to the first administration section you are allowed
to see, falling back to Profile if you are not an administrator. `/suite/admin/index.html`
is kept as a redirect stub so bookmarks keep working.

**Model** and **On-device AI** are administrator sections: a non-admin who
reaches them through the API is refused by the server, which is why the panel
also says "Only the administrator can change the model."

## Operating System (shell editions only)

On the Tauri desktop app, the desktop-local build and the General Bots OS kiosk
image, an **Operating System** section appears for administrators. It shows
hostname, OS, kernel, architecture, uptime, timezone, service status, disk usage
and a log tail.

- Hostname and timezone are read-only in this phase.
- **Restart** is the only mutating control; it asks you to type the service name
  and records the restart in the audit log.
- The OS appliance pages — Network, Power & Battery, Display, Sound, Keyboard &
  Region, Accessibility, Peripherals, Firmware, Storage & Reset, Users,
  Diagnostics — appear in the same edition. They report the host state and
  degrade to an explicit unavailable state when the backend probe fails.

None of this appears in a normal browser or cloud deployment, and the server
refuses the OS routes unless shell mode, an administrator and a loopback request
all hold.

## Limits

- Settings does not override policy: password rules, MFA enrolment and
  integrations are governed by the directory/deployment, so some toggles are
  informational rather than actionable.
- There is no Settings › App permissions section; app grants are reviewed and
  revoked from the chat bar (see [Approving what the assistant does](../consent-prompts.md)).

## Related

- [Settings architecture](../../13-ai-os/settings-architecture.md) — the nav registry, edition detection and OS routes
- [Approving what the assistant does](../consent-prompts.md) — where permissions are actually revoked
- [Memory](./memory.md) — the durable memory list
- [Admin - Administration Panel](./admin.md) — the administration pages behind these sections
- [Apps overview](./) — stability classification for the whole suite
