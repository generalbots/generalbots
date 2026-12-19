# Virtual Desktop (VDI) 🟡 PREVIEW

> **Preview application.** Usable today, not yet part of the supported surface.


<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/vdi-screen.svg" alt="Vdi Interface Screen" width="960" height="600"></div></figure>

VDI connects the suite to remote desktops. Instead of leaving the browser to reach a machine elsewhere, the remote session opens inside the suite as a window.

## What it does

| Capability | Detail |
|---|---|
| **Managed desktops** | Create a desktop from a profile (CPU, RAM, disk) and connect without knowing a host, port or password |
| **Provisioning stages** | The card shows the real stage: container creation, start, network address and remote viewer, or the failing stage with a retry |
| **Lifecycle** | Start, stop, reset and delete a desktop from its card; delete removes the Incus container and its disk |
| **Auto-connect** | The first ready desktop connects automatically when the app opens (the preference is remembered per browser) |
| **VNC** | Connect to VNC servers, including password authentication |
| **RDP** | Remote Desktop Protocol connections |
| **Advanced** | The manual `host:port` connection form is kept under **Advanced** for external hosts |
| **Session window** | The remote session runs inside the suite's window manager |
| **Find and resume** | One **Find a desktop** field groups matches into **Current sessions** and **Saved connections**, with a **Running** filter; selecting a row only opens its detail, where **Resume**, **Show** and **End** stay explicit buttons |
| **Personal label** | A label kept in this browser distinguishes similarly named sessions without changing the machine name or host; the row shows authoritative last-used time when the API supplies it |

## How a desktop is created

The **New desktop** wizard sends `POST /api/desktop/managed` with a name and a
profile (`standard`, `power` or `custom`). The server resolves the profile to
Incus limits, creates a row in `desktop_vms` and provisions in the background:

| Stage | Meaning |
|---|---|
| `queued` | Request accepted, nothing started yet |
| `launching` | `incus launch` from the desktop image with the profile limits |
| `starting` | `incus start` |
| `network` | Waiting for the container's IPv4 address |
| `vnc` | Probing the remote viewer on port 5900 |
| `ready` | The card offers **Connect** and auto-connect |
| `failed` | The stage and the underlying error are shown; **Retry** resets the desktop |

Provisioning needs two things on the host: the `incus` CLI reachable by the
botserver user, and a desktop image that already runs a VNC server. The image
alias defaults to `gb-desktop-vnc`; set `GB_VDI_IMAGE` to use another alias. If
the alias is missing, or Incus is not installed or not accessible, the wizard
answers with the exact command or group membership to fix — it does not create
a container and leave it half-provisioned.

The per-user quota defaults to two desktops and is raised with `GB_VDI_QUOTA`.
Ownership is the authenticated account: another user cannot list or connect to
the desktop.

## Why it is useful

Operational work often requires a machine that is not the one you are sitting at — a build host, a legacy system, a machine on another network. VDI keeps that session alongside the tasks and notes that describe why you opened it.

## Opening it

VDI is a **preview** application. Turn on the **Preview** switch in the left sidebar, then open **VDI** from the app menu.

## Finding the right session

The **Find a desktop** field matches a row's personal label, machine name, host or protocol and splits the answer into **Current sessions** and **Saved connections**. **Running** limits the current group to connected or ready sessions; saved connections have no running state and drop out of that filter. **Clear** empties the field and resets the filter without touching a session.

Selecting a row opens its detail. **Resume** (or **Show** for a ready session) and **End** are buttons inside that detail, so neither typing in the field nor pressing Enter starts, resumes or ends anything; Enter only selects the first result and Escape closes the detail and returns focus to the selected row. The selection is remembered in the browser session and restored when the same session is present again.

Confirming **End** stops that session's local transport and waits for the server's deletion acknowledgment before dropping the entry and reporting **Session ended**. A refused, missing, malformed or interrupted response keeps the session visible as **End unconfirmed** with retry and resume still available, and never clears another active session's canvas or a saved connection.

A personal label is stored in this browser's local storage, not on the server, and never renames the remote machine or changes its host. When the API includes a last-used timestamp, the detail and saved results show it; otherwise the row omits the field rather than inventing one. Every control is reachable by keyboard, and buttons keep a minimum 44 px touch target.

## API

| Endpoint | Method | Description |
|---|---|---|
| `/api/desktop/managed` | GET | List the caller's managed desktops (admins see all) |
| `/api/desktop/managed` | POST | Create a desktop from a profile |
| `/api/desktop/managed/profiles` | GET | Profile catalogue, quota and Incus availability |
| `/api/desktop/managed/:id` | GET | One desktop, including its current stage and error |
| `/api/desktop/managed/:id/start` | POST | Start a stopped desktop |
| `/api/desktop/managed/:id/stop` | POST | Stop a running desktop |
| `/api/desktop/managed/:id/reset` | POST | Delete and re-provision the container |
| `/api/desktop/managed/:id/delete` | POST | Delete the container, its disk and the row |
| `/api/desktop/managed/:id/connect` | POST | Register the proxy session and return the WebSocket path |
| `/api/desktop/connect` | POST | Manual `host:port` connection (Advanced) |
| `/api/desktop/connections` | GET | Saved manual connections |

## Security note

A remote desktop connection carries credentials and full control of the target machine. Restrict who can define connections, prefer key-based or directory-backed authentication over stored passwords, and confirm that the target is reachable only from networks you intend. Nothing here should be exposed to the public internet directly — reach it through your normal access path (VPN, tunnel or the [Browser](./browser.md) proxy).

## See Also

- [Browser](./browser.md) - Web sessions inside the suite
- [Terminal](../../12-ecosystem-reference/dev-tools/terminal.md) - Command line access
- [Security Policy](../../09-security/security-policy-admin.md) - Access rules
- [Apps overview](./) - Stability classification for the whole suite
