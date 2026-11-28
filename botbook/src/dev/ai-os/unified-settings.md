# Unified Settings App

All settings live in one window, opened from the desktop launcher, with a personal view and an administration view for administrators.

![Desktop app categories](../../assets/guides/desktop-map.svg)

## Overview

The desktop used to expose several overlapping settings windows. They are now
one **Settings** app. The launcher's Settings entry opens your own preferences;
the Administration entry opens the same app on its administration view. Old
direct links to the separate pages redirect here instead of showing a broken
page.

## Architecture

| View | Route | What it shows |
|---|---|---|
| Personal settings | `/suite/settings/index.html` | Theme, profile, wallpapers, keyboard and accessibility |
| Administration | `/suite/settings/index.html?view=admin` | Groups, users, organizations, security and integrations |

| Old page | Now opens |
|---|---|
| `admin/index.html` | The unified Settings app |
| `settings/security.html` | The security section of the personal view |
| `settings/profile.html` | The profile section of the personal view |
| `settings/wallpapers.html` | The wallpapers section of the personal view |

## Wallpaper picker

The Settings page includes a wallpaper gallery with a live preview. Each entry
shows a thumbnail and an **Apply** action; applying it changes the desktop
background immediately and remembers your choice across reloads.

## RBAC gating

Administration sections appear only for an administrator session. If you are
not an administrator you see your personal settings, and an attempt to open the
administration view returns to the personal view instead.

## Operating System panel (shell mode only)

| Item | Behaviour |
|---|---|
| Where | The Tauri desktop app, the desktop-local build and the General Bots OS kiosk image only |
| Not in | A normal browser or cloud deployment |
| Shows | Hostname, OS/kernel/architecture, uptime, timezone, service status, disk use and a log tail |
| Read-only | Hostname and timezone cannot be changed here |
| Mutating action | **Restart** requires you to type the service name; it writes an audit entry |
| Security | Shell mode, administrator access and a loopback host are all required |

### OS appliance pages (#2466, OS edition)

In the OS edition the navigation also includes **Network**, **Power & Battery**,
**Display**, **Sound**, **Keyboard & Region**, **Storage & Reset**, **Users** and
**Diagnostics**. These pages show a read-only status and explain what is not
available. When the matching backend is absent they stay explicit and read-only
rather than offering actions that cannot work. **Power & Battery** shows live
battery and power state when the status API is available; low-battery notices
are emitted while the battery is discharging, while lid behaviour and custom
critical actions remain future work. Labels are translated in all eight
supported languages.

## Verification

1. Open **Settings** from the launcher; the unified page appears.
2. Open it with an administrator session; the administration sections appear.
3. Visit one of the old page addresses; it redirects to the unified page.
4. Apply a wallpaper and reload; the background stays applied.
5. Sign in as a non-administrator; the administration view falls back to personal settings.

## Related

- [Consent System](./consent.md) — where grants are reviewed and revoked.
- [Memory OS](./memory-os.md) — the entries kept between conversations.
