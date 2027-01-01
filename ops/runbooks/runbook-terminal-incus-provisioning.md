# Runbook: Terminal / Agent Mode Incus provisioning in the bot container

Use this when `GET /api/product` reports
`agent_runtime_state=runtime_not_installed`, or `POST /api/terminal/create`
returns 503 (`agent_runtime_unavailable` or `incus_unavailable`), while the
public API and UI are otherwise healthy.

## Architecture

- The host runs Incus. The `bot` container is a regular Incus container; the
  web terminal must never spawn a PTY on the host filesystem.
- The host installer (`register_host`) adds a proxy device named `incus-sock`
  to the Incus `default` profile:

  ```text
  connect=unix:/var/lib/incus/unix.socket
  listen=unix:/tmp/incus.sock
  bind=container uid=0 gid=0 mode=0660
  ```

  Inside every container on that profile (including `bot`), `/tmp/incus.sock`
  is the host daemon. The device is root-only inside the container; never
  expose Incus over TCP or add a host PTY fallback.
- The bot container needs two things the base `bot` image does not ship:
  1. the `incus` CLI client on `PATH` (`incus-client` package);
  2. `INCUS_SOCKET=/tmp/incus.sock` in the botserver service environment and in
     every child process it spawns.
- `scripts/install-server-bundle.sh` writes
  `Environment=INCUS_SOCKET=/tmp/incus.sock` into the `botserver.service`
  drop-in. `SafeCommand` clears its child environment, so it explicitly
  forwards `INCUS_SOCKET` to `incus` commands; the Web terminal PTY launcher
  does the same. This covers `botagent`, Terminal and the other
  `SafeCommand`-based `incus` callers in the bot container.

## Diagnosis

Run these from the host (read-only):

```bash
# 1. Host profile proxy device exists and points at the host daemon socket.
sudo incus profile device show default | grep -A6 incus-sock

# 2. Inside the bot container: is the socket mounted and the client present?
sudo incus exec bot -- ls -l /tmp/incus.sock
sudo incus exec bot -- sh -c 'command -v incus || echo MISSING'
sudo incus exec bot -- sh -c 'INCUS_SOCKET=/tmp/incus.sock incus version'

# 3. Service environment and recent logs.
sudo incus exec bot -- systemctl show -p Environment botserver
sudo incus exec bot -- journalctl -u botserver -n 100 --no-pager | grep -iE 'incus|terminal'
```

Expected failure signatures:

- `command -v incus` prints `MISSING`: `agent_runtime_state` is
  `runtime_not_installed` and `/api/terminal/create` returns 503.
- `/tmp/incus.sock` absent: host default profile lacks the `incus-sock` proxy
  device, or the `bot` container was launched on a different profile.
- `incus version` says connection/permission denied: the client is present but
  the bot container cannot reach the host socket, or the service user does not
  match `uid=0 gid=0 mode=0660`.

## Provisioning (supported path)

The `srv1-bot-deploy.yml` workflow now provisions this before installing the
bundle:

1. It verifies the host `default` profile contains `incus-sock`; a missing
   device fails the deploy before any container files change.
2. It pushes and runs `scripts/provision-bot-incus-client.sh` inside `bot`.
   The script is idempotent: it installs `incus-client` with `apt-get` only
   when `incus` is missing, checks `/tmp/incus.sock` is a socket, and verifies
   `INCUS_SOCKET=/tmp/incus.sock incus version` plus `incus list` as root.
3. It runs `scripts/install-server-bundle.sh`, which writes the
   `INCUS_SOCKET=/tmp/incus.sock` drop-in and restarts botserver/botui with the
   existing backup, health-check and rollback path.
4. It verifies the daemon is reachable through the socket again and that the
   running `botserver.service` environment contains `INCUS_SOCKET=/tmp/incus.sock`.

Deploy through the workflow (push the change to the deploy branch / run the
workflow). Do not copy binaries or edit the production container by hand.

If a fresh host is missing the proxy device, provision the host through the
repo installer (`register_host` / `PROFILE` host step) rather than adding a
one-off host PTY. The equivalent idempotent host command is:

```bash
sudo incus profile device show default | grep -q incus-sock ||
  sudo incus profile device add default incus-sock proxy \
    connect=unix:/var/lib/incus/unix.socket \
    listen=unix:/tmp/incus.sock bind=container uid=0 gid=0 mode=0660
```

## Verification

```bash
sudo incus exec bot -- sh -c 'INCUS_SOCKET=/tmp/incus.sock incus list --format csv -c n'
sudo incus exec bot -- systemctl show -p Environment botserver | grep INCUS_SOCKET
curl -fsS https://<system-domain>/api/product |
  python3 -c 'import json,sys; d=json.load(sys.stdin); print(d["agent_runtime_state"], d.get("agent_backend_unavailable"))'
```

`agent_runtime_state` must be `ready` with `agent_backend_unavailable` null.
Then open Terminal from an existing workspace VM (or start one in Chat) and
confirm `/api/terminal/create` returns 200 with `"transport": "incus"`; the
shell must be attached to a project/workspace container, never the host.

## Capacity / stale workspace VMs

If Terminal reports `instance_image_failed` or Incus storage is full after the
CLI is reachable, check disk and stale workspace containers before creating new
ones:

```bash
df -h /
sudo incus list --format table -c ns
sudo incus storage info default
```

Delete only containers confirmed stale/abandoned and authorized for removal
(`sudo incus delete --force <container>`); never delete shared service
containers (`bot`, `vault`, `tables`, `cache`, `drive`, `directory`, `llm`,
`proxy`, `email`, `meet`). Re-run the verification above after cleanup.

## Rollback / escalation

- Binary/UI/drop-in rollback follows
  [deploy and rollback](./runbook-deploy-rollback.md); the previous drop-in is
  restored by `install-server-bundle.sh`.
- If the host profile is missing the device, escalate to `platform-oncall`
  with the output of the diagnosis commands above (redact hostnames/tokens).
