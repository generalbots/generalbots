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
| **Workspace** | Storage, Integrations, AI accounts, Agent Mode, Command sandbox, Usage & limits, Vibe, Privacy, App permissions, Memory, and Billing in cloud deployments |
| **Administration** (admins only) | Model, On-device AI, Ledger, Users, Groups, Directory policy, Bots, DNS, Audit Log, Organizations, Site Builder |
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
the Light scheme and the General Bots accent. Applying a wallpaper changes the
desktop background immediately, stores the choice in `localStorage` under
`gb-wallpaper`, and tells the desktop to repaint. Theme, wallpaper, date/time
format and first day of week are saved to the signed-in account in
`user_preferences` through `GET|PUT /api/user/preferences`; language persists to
the same `user_preferences.locale` key through `POST /api/i18n/preference`.
The same choices return on a reload or another browser, and the preferences
endpoint validates every key (accent ids, wallpaper ids, supported locales and
formats) before storing it. The deterministic Settings sample fixture
(`botsettings::sample_fixture::seed_sample_fixture`) seeds theme, locale,
wallpaper and regional values for the sample tenant when the sample-data seed
runs. The **Sample templates** section's saved language follows the same
`locale` key.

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

## Sample workday

**Settings › Sample** starts a private training company for the signed-in
person. Opening, searching and previewing the ten industry templates writes
nothing; the default is off. The branch-scoped common app pack and the ten UAT
vertical overlays it composes with are described in
[Sample Data](./sample.md). Choose **Full workday** (all available groups) or
**Customize** to adjust individual switches, preview the selection, then choose
**Start workday**. Applying verifies the selected company/locale pack from the
fixed `raw.githubusercontent.com/generalbots/botsampledocs/main/` catalog
(checking byte length and SHA-256 before extracting), persists an isolated run,
copies the brief, tracker, request mail and meeting calendar into the learner's
Drive working copy under a per-run folder, and seeds typed records for every
enabled app group. Repeat activation reuses the verified cached pack; turning
samples off never needs the network.

The Drive working copy is mirrored in the reserved `.sample/<owner>/<run>/...`
namespace. Normal Drive listings and search hide any path that contains an exact
`.sample` segment, so internal sample mirrors are not exposed as ordinary files;
a real user folder named `Sample` and names such as `sample-workday.docx` or
`.sample-report` remain visible. Samples coexist with real workspace data: each
run is private to its owner, samples never enter real totals, exports or reports,
and multiple active runs in the same branch share the branch POS sample pack
rather than clearing it when one run turns off.

Enabling the **Store** group also seeds the branch-scoped POS sample pack:
`gb-sample-*` products (category `sample`) appear in the branch POS catalog
marked **Sample data**, and sample orders appear in the branch order history.
The products are display-only and cannot be sold; POS refuses them in the grid,
by scan and at checkout. Turning the Store group off, or turning all samples
off, clears only registered POS sample rows and keeps edited rows and other
sample groups untouched.

A run has the learner as owner plus five fictional colleagues. Use **Test
colleagues** in the workday card to issue or rotate a one-time credential. The
password is shown once in a no-store response and is never returned again;
rotate it if dismissed or lost. Each colleague signs in at
`/suite/settings/sample-colleague.html` (or the **Colleague sign-in** link) in a
separate browser profile with the generated email and password. Colleague tokens
are bound to that run and role, cannot administer accounts or reveal credentials,
and are revoked on rotation, **Turn off**, company switch or expiry.

The workday card lists the localized Drive folders and working copies, can
download them, and lets a colleague complete tasks, approve or return an
approval (only the designated reviewer can approve/return), reply to mail/chat,
and edit the tracker's **Checked** column (for example `E8`). Saving `E8` updates
the workbook formulas/totals, the linked lists and analytics, and records one
audit event per transition; an idempotency key makes a retried action a no-op.
**Start over** asks for confirmation and recreates only that run; **Turn off**
suspends the run, revokes colleague sessions and removes its Drive mirror while
keeping the run for a deliberate **Resume workday**.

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
Vibe** appear only after the account is connected. The Settings sample fixture
includes one expired `claude-code` account state with no credentials, e-mail or
Vault path, so the panel shows a real non-connected state instead of pretending
an account is linked.

## App permissions

**Settings › App permissions** lists the stored consent grants the assistant
holds for your account — app, action class, scope (always, this run, this
workspace or this conversation), expiry and whether the grant is active — from
`GET /api/user/app-permissions`. **Revoke** deletes one grant with
`DELETE /api/user/app-permissions/:id`; the next action asks for consent again.
The list is scoped to the signed-in user on the server, so a grant id from
another account is never addressable. The list shows the effective expiry,
including the end-of-month cap that applies to sensitive `payment` grants, and
sensitive per-call prompts such as a payment or destructive action still happen
in the chat bar.

## Administrators

An `admin` deep link — the old Admin panel, or `/suite/settings/index.html?view=admin`
— opens Settings and jumps to the first administration section you are allowed
to see, falling back to Profile if you are not an administrator. `/suite/admin/index.html`
is kept as a redirect stub so bookmarks keep working.

**Model** and **On-device AI** are administrator sections: a non-admin who
reaches them through the API is refused by the server, which is why the panel
also says "Only the administrator can change the model."

**Directory policy** (admins only) edits the identity directory's password
complexity rules — minimum/maximum length and the four character-class
switches — through `GET|PUT /api/directory/policy`; saving pushes them into the
directory, and the maximum length is applied by General Bots when a password is
set because the directory has no maximum-length field. The effective MFA policy
is shown read-only from the directory login policy with the reason stated on the
page: forcing MFA before accounts enrol a factor can lock them out, so it stays
a directory-console decision. Non-admins are refused by the server as well as
having the section hidden.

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
  integrations are governed by the directory/deployment. The admin **Directory
  policy** section can push the password complexity rules through the directory
  API and reports the effective MFA policy, but MFA enforcement remains a
  read-only directory-console decision.
- App grants are listed and revoked in **Settings › App permissions**; sensitive
  per-call prompts such as payments and destructive actions still appear in the
  chat bar (see [Approving what the assistant does](../consent-prompts.md)).

## Related

- [Settings architecture](../../13-ai-os/settings-architecture.md) — the nav registry, edition detection and OS routes
- [Approving what the assistant does](../consent-prompts.md) — how consent prompts work in the chat bar
- [Memory](./memory.md) — the durable memory list
- [Admin - Administration Panel](./admin.md) — the administration pages behind these sections
- [Apps overview](./) — stability classification for the whole suite
