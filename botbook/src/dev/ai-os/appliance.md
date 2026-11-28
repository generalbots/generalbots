# General Bots OS (laptop appliance)

The desktop edition can ship as the whole operating system: a Debian 13 image built with mkosi in which the General Bots kiosk shell is the only user interface (`desktop/os/`).

![The developer build path](../../assets/guides/dev-map.svg)

## Session model

| Piece | Behaviour |
|---|---|
| Display | `cage` (Wayland) owns tty1; no display manager, greeter or X11 |
| Login user | `gbdesk`, a system account with `nologin` and home `/var/lib/gbdesk` |
| Session bus | The user manager's bus at `/run/user/<uid>/bus`; `gb-session` falls back to a private `dbus-run-session` only if it never appears |
| User services | PipeWire, WirePlumber, xdg-desktop-portal and gvfs are enabled per user through `default.target.wants` |
| Recovery | No console, rescue shell or SSH: recovery means reprovisioning from a fresh image |

## Networking

NetworkManager owns the interfaces (`systemd-networkd` is disabled), with
`wpasupplicant`, `wireless-regdb` and `firmware-iwlwifi` so a laptop joins
WPA2/WPA3 Wi-Fi from Settings → Network. DNS is `systemd-resolved`.

| Rule | Behaviour |
|---|---|
| Inbound | Denied by an nftables ruleset loaded at boot |
| Stack | botserver, Vault, PostgreSQL, Valkey, OtterIO, Qdrant and Zitadel listen on loopback |
| Shell mode | `botserver` binds loopback even with `no_security=false` |
| LAN exposure | Deliberate: set `GB_ALLOW_LAN=1` in the sidecar environment and add the client address to the `gb_lan_allowed` nftables set |
| Settings switch | None yet; the appliance ships closed |

## Sound

1. PipeWire with WirePlumber is the audio server.
2. ALSA clients reach it through `pipewire-alsa`.
3. The GStreamer set (base/good/bad/ugly, libav, pipewire) supplies codecs for Meet, Player and Jukebox.
4. The kiosk unit allows the `/dev/snd` nodes explicitly, because `PrivateDevices=yes` would otherwise hide them.

## Time, locale and keyboard

`systemd-timesyncd` keeps the clock right, since a wrong clock breaks TLS and
OTP. `tzdata` supplies the real zone database, so a name resolves with DST
instead of a fixed offset. `locales` and `console-setup`/`keyboard-configuration`
are installed with a generated `en_US.UTF-8` and a `/etc/default/keyboard` file.

The suite's Settings → Language & region zone picker is still client-side: it
stores `gb-timezone` and formats dates in the browser, and does not call
`timedatectl`/`localectl`. The image's zone, keymap and locale change by editing
those files or with `timedatectl set-timezone`.

## Removable media

`udisks2` with `gvfs` makes an inserted USB stick visible to the file picker,
mountable and safely ejectable. `exfatprogs`, `ntfs-3g` and `dosfstools` cover
the filesystems phones and cameras leave behind.

## Power

The start menu, control center and kiosk close request open one power menu:
**Lock, Sign out, Suspend, Restart, Shut down**.

| Item | Behaviour |
|---|---|
| Confirmation | Suspend, restart and shutdown ask first, then call `POST /api/system/power` |
| Authorization | Administrator plus loopback only; written to the audit log |
| Helper | `/usr/local/libexec/gb-power`, root-owned with a fixed action list; no request data reaches a command line |
| Telemetry | The tray and Power & Battery page poll `GET /api/system/power/status` (sysfs-backed, OS-panel-gated) for presence, charge, state, AC status and remaining time |
| Key policy | `HandlePowerKey=ignore`; the lid still suspends; a polkit rule denies the kiosk user logind's `PowerOff`/`Reboot`/`Suspend` and NetworkManager's system settings |

Lid policy and configurable critical actions remain follow-up work.

## Locking and the media grant

The lock screen is a UI overlay; the session's real boundary is the account.
It locks after inactivity (`lock-screen.js`) and on explicit lock signals
(`gb-lock`, `gb-suspend`, logind `Lock`) or a lock set by another tab. Switching
windows, resuming or opening the lid does not lock the session.

Microphone and camera are granted per origin: the WebKit permission handler
allows media only for the shell's own loopback origins, plus any host named in
`GB_MEDIA_ORIGINS`; it denies everything else and logs the origin it refused.
There is no password check on the lock overlay yet.

## Web process sandbox and the IPC surface

| Measure | Detail |
|---|---|
| Sandbox | `bubblewrap` and `libseccomp2` are pinned in the image; the session exports `WEBKIT_FORCE_SANDBOX=1`, so a web process that cannot be sandboxed fails visibly |
| File scope | Tauri's `list_files`, `upload_file`, `create_folder` and `delete_path` resolve every path through a scope check: absolute, no `..`, canonicalised (so a symlink cannot escape), inside home / Downloads / application data / the stack / `/var/lib/gbdesk` |
| Secret files | `.env`, `vault-unseal-keys` and `admin-credentials.json` are never in scope; deleting a scope root is refused |

## What the image still does not do

| Gap | State |
|---|---|
| Signed boot | The image is unsigned (`SecureBoot=no`, unsigned UKI); a signed path and an OVMF smoke are wired in CI but no signed image has been observed booting. Use the shipped fallback runbook `generalbots-os-secure-boot-fallback.txt` and `desktop/os/README-secure-boot.md` on machines that refuse to boot with Secure Boot on. TPM-sealed keys and A/B updates remain future work. |
| Data protection | Scripts for first-boot LUKS2/btrfs provisioning, snapshots, encrypted archives, restore and reset live under `desktop/os/data-protection/` with actions in `settings-os-appliance.js`; no encrypted first boot, scheduled backup or destructive restore has been verified, and the actions degrade to a localized "backend unavailable" message until `/api/os/data-protection` exists. |
| Peripherals and accessibility | Groundwork packages and config exist for Bluetooth/printing/input tools, AT-SPI/Orca/Squeekboard and brightness/display sensors; Settings wiring, runtime behaviour and hardware verification remain follow-up work. |
| Sidecar identity | The Vault token and unseal keys still live in the stack directory owned by `gbdesk`; separating the sidecar into a system account is the next step. |

## Vibe on the appliance (#2479)

The appliance does not provision Incus, so Vibe's VM-backed project kinds cannot
run there. The app stays available for its non-VM surfaces, and an app whose
required component is absent from the image (for example Mail without Stalwart
or Meet without LiveKit) is shown in the launcher with an explicit "Needs …"
explanation instead of opening a pane that can never load data. The registry
declares each requirement and the shell publishes `unavailable_reason` from
`/api/apps/catalog`; this is a product decision for the laptop image, not a
missing backend.

## Related

- [Unified Settings](./unified-settings.md) — the Settings shell and its OS panel.
- [Agent Mode & Snapshots](./agent-mode.md) — the workspace service the image hosts.
