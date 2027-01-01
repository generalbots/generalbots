# Infrastructure Operations Guide

<p align="center"><img src="logo.svg" alt="General Bots" width="200"></p>

NEVER INCLUDE CREDENTIALS OR COMPANY INFORMATION — THIS GUIDE IS GENERIC AND USES PLACEHOLDERS SUCH AS `<tenant>`, `<domain>`, `<host>` AND `<container-ip>`.

Authorities: component pins, ports and installer registrations live in
`botserver/3rdparty.toml` and `botserver/crates/botcorepkg/src/installer_regs/`;
the generated stack contract is `conf/topology.json`. Product runbooks live in
`botbook/src/10-configuration-deployment/operations/`. Deployment is owned by
`.github/workflows/server.yml`, `srv1-bot-deploy.yml` and `release.yml`.

## CRITICAL RULES — READ FIRST

- Back up configuration/data outside the repository (for example
  `~/.cache/vibe/tmp/`) with a timestamp before editing.
- Manage services with **systemd inside the `bot` container**. Do not run
  platform binaries directly; they miss the service environment and supervision.
- Never push secrets, tokens, unseal keys, private hostnames/IPs or `init.json`
  to git. Documentation uses placeholders only; `check-doc-ips` rejects literal
  public IPs in tracked Markdown. Credentials belong outside the repo.
- Only Vault/OpenBao connection values belong in `.env` (`VAULT_ADDR`,
  `VAULT_TOKEN` or `VAULT_TOKEN_FILE`, `VAULT_CACERT`, and development-only
  `VAULT_SKIP_VERIFY`). Service endpoints and ports belong to the installer and
  service units.
- **Never deploy manually via scp/ssh or restart production services by hand.**
  Push the commit; GitHub Actions builds/tests the verified server bundle and
  `srv1-bot-deploy.yml` installs it with backup, health checks and rollback.
- `config.csv` is **retired**: the Drive monitor imports it once per bot and then
  ignores it. Change values in Settings, Integrations, `.gbot` prompt files or the
  bot record. There is no restart or ETag reload that makes `config.csv` live.
- Use **Incus** only. `lxc`/`lxd` are not a supported runtime.
- Never modify iptables or production services/configs without explicit operator
  approval.

---

## Environment Context

All examples use placeholders. Identify the target environment (production,
staging or local rootless stack) before running commands.

| Setting | Where it lives |
|---|---|
| Public API/UI hostnames | `<system-domain>`, `<chat-domain>`, `<login-domain>`, `<alm-domain>` (generated in `conf/topology.json`) |
| Platform container | `bot` (systemd units `botserver.service` and `botui.service`; logical API port 5858, UI port 5859) |
| Rootless dev stack | `${GB_LOCAL_PREFIX:-.local}/web-stack`; `./restart.sh --user` uses `PORT=3080` and UI ports 3000/4000/5000 |
| Service credentials | Vault/OpenBao `secret/gbo/*` (never plain env files or repo files) |
| Operator hosts/credentials | Private operator record outside this repository |

### Platform runtime (role binaries)

The Linux server bundle contains the 13 executables listed in
`scripts/server-binaries.txt`: `botserver`, `botserver-tools`, `botui`,
`botgateway`, `botrealtime`, `botoffice`, `botagents`, `botinference`,
`botvibe-control`, `botvibe-host`, `botmail`, `botscheduler` and
`botintegrationworker`.

On an installed host the systemd drop-ins start:

- `botserver.service` → `botgateway --noconsole --local-services` with `PORT=5858`
  (HTTP API, auth, HTMX and WebSocket routing).
- `botui.service` → `botrealtime` with `BOTUI_PORT=5859`,
  `BOTSERVER_URL=http://127.0.0.1:5858` and working directory `/opt/gbo/bin`
  (suite/cloud/login surfaces).

`botgateway` supervises the eight workers (`botoffice`, `botagents`,
`botinference`, `botvibe-control`, `botvibe-host`, `botmail`, `botscheduler`,
`botintegrationworker`) after migrations and credential resolution. A missing
executable fails startup; a failed worker takes down the group so systemd can
restart a complete set. `GB_SERVER_ROLE=all` selects the compatibility
`botserver` + `botui` pair.

---

## Infrastructure Overview

The host runs Incus. Instances follow `{tenant}-{component}`; each component has a
registration that declares its binary, config, data mount, ports and service.
Configuration is rendered by the installer from `conf/topology.json`, not
hand-maintained inside containers.

| Component | Instance | Software / role | Default port(s) | Notes |
|---|---|---|---|---|
| `vault` | `{tenant}-vault` | OpenBao (`bao` CLI) — secrets + internal CA | 8200 | Secret mounts `secret/gbo/*`; unseal material stays outside git |
| `tables` | `{tenant}-tables` | PostgreSQL | 5432 | Fresh installs bootstrap role `gbuser`; legacy hosts may use `postgres` |
| `cache` | `{tenant}-cache` | Valkey | 6379 | Sessions, suggestions, queues |
| `vector_db` | `{tenant}-vector_db` | Qdrant | 6333 HTTP / 6334 gRPC | Knowledge-base vectors |
| `drive` | `{tenant}-drive` | OtterIO — S3-compatible storage | 9100 API / 9101 console | `oc` client (also installed as `mc`) |
| `directory` | `{tenant}-directory` | Zitadel | 8300 | Identity/OIDC/MFA; health `/debug/healthz` |
| `llm` | `{tenant}-llm` | llama.cpp | 8081 chat / 8082 embeddings | Local models |
| `dns` | `{tenant}-dns` | CoreDNS | 53 | Generated zone under `conf/dns/` |
| `email` | `{tenant}-email` | Stalwart | 25 SMTP / 465 submissions / 993 IMAPS / 8025 HTTP+JMAP | No plaintext IMAP or submission port |
| `proxy` | `{tenant}-proxy` | Caddy | 80 / 443 | Renders `conf/Caddyfile` from topology |
| `meet` | `{tenant}-meet` | LiveKit | 7880 / 7881 / 7882 | Media server |
| `alm` | `{tenant}-alm` | Forgejo | 4747 | Optional git hosting |
| `alm-ci` | `{tenant}-alm-ci` | Forgejo Actions runner | — | Optional; srv1 product deploys use GitHub Actions |
| `timeseries_db` | `{tenant}-timeseries_db` | InfluxDB | 8086 / 8083 | Optional metrics |
| `observability` | `{tenant}-observability` | Vector | 8686 / 8687 | Optional log/metrics pipeline |

Desktop editions install the reduced set: `tables`, `cache`, `drive`,
`directory`, `llm`, `vector_db`. A product file can switch `cache`,
`vector_db` and `directory` off with `services_off=`.

Stack paths on a container host: binaries `bin/<component>/` (platform binaries
in `/opt/gbo/bin/`), data `data/<component>/`, logs `logs/<component>/`,
generated config `conf/` (per-component subdirectories and `conf/topology.json`).
Legacy layouts may mount `/opt/gbo/{bin,conf,data,logs}`.

### Network access

| Service | External URL | Internal address |
|---|---|---|
| API | `https://<system-domain>` | `http://127.0.0.1:5858` inside `bot` (dev default 8080; rootless 3080) |
| Suite / Cloud / Login | `https://<chat-domain>`, `https://<login-domain>` | `http://127.0.0.1:5859` inside `bot` (dev 3000/4000/5000) |
| Zitadel | `https://<login-domain>` | `http://<directory-ip>:8300` |
| Forgejo (optional) | `https://<alm-domain>` | `http://<alm-ip>:4747` |

The API and UI expose `/health`; the public API also accepts `/api/health`.
Caddy routes come from `conf/topology.json`; do not append hand-written site
blocks to a generated config.

---

## Mailbox credentials — where they live and how to reset one

A user mailbox has **two copies of the secret** that must agree:

| Side | Where | Notes |
|---|---|---|
| Product | `user_email_accounts.password_encrypted` in the product database | Sealed product copy; the product also keeps an auth hash for its own login |
| Mail server | Stalwart principal credential in the `email` container | Hash on the principal; a reset re-hashes the value written |

**Drift symptom:** Mail list/send returns an authentication error (for example
`IMAP login failed … [AUTHENTICATIONFAILED]`) while web login still works.

**Fix:** change the password through the product (Settings › Account or
`POST /api/auth/password`), which updates the directory and every local mailbox
and rolls back the mailbox update if the directory refuses. Do not edit the
product row by hand — it is re-sealed on the next save.

For an operator-only mailbox reset, use the Stalwart management API as the
current code in `botserver/crates/botcoredirectory/src/mail_admin.rs` does:

1. Admin credentials resolve from `STALWART_ADMIN_URL`, `STALWART_ADMIN_USER`
   and `STALWART_ADMIN_SECRET` environment overrides, then Vault
   `secret/gbo/email` (`stalwart_admin_url`, `stalwart_admin_user`,
   `stalwart_admin_secret`), then the generated stack files
   (`conf/email/admin.secret`, `admin_secret.txt`).
2. Exchange the fallback administrator credentials at `POST /api/oauth` for an
   authorization code, then at `POST /auth/token` for a bearer access token.
3. `PATCH /api/principal/<url-encoded-email>` with the access token and body
   `[{"action":"set","field":"secrets","value":"<password>"}]`. The item route
   takes the principal e-mail, not the numeric id.
4. Verify mail client authentication and the Mail app list/send flow. Never log
   passwords or tokens.

Mail ports are `25` (SMTP), `465` (TLS submissions), `993` (IMAPS) and `8025`
(HTTP/JMAP/health); plaintext IMAP/143 and submission/587 are not published. See
`botbook/src/10-configuration-deployment/operations/runbook-mail-outage.md`.

---

## Daily Operations

### Daily health check

```bash
sudo incus list

# Platform units and role processes inside the bot container
sudo incus exec bot -- systemctl is-active botserver botui
sudo incus exec bot -- pgrep -fa '/opt/gbo/bin/bot'
curl -sf https://<system-domain>/health

# Data services (commands assume the standard service units/paths)
sudo incus exec vault -- curl -ksf https://localhost:8200/v1/sys/health
sudo incus exec tables -- pgrep -f postgres
sudo incus exec drive -- pgrep -f otterio
sudo incus exec cache -- pgrep -f valkey
sudo incus exec directory -- curl -sf http://localhost:8300/debug/healthz
sudo incus exec llm -- curl -sf http://localhost:8081/health
sudo incus exec proxy -- systemctl is-active caddy 2>/dev/null || sudo incus exec proxy -- pgrep -f caddy
sudo incus exec email -- curl -ksf --max-time 5 https://localhost:8025/health

# Recent platform errors
sudo incus exec bot -- journalctl -u botserver -u botui -n 50 --no-pager
```

### Weekly deep check

```bash
for c in bot vault tables cache vector_db drive directory llm dns email proxy meet; do
  printf '%-12s ' "$c"
  sudo incus exec "$c" -- df -h / 2>/dev/null | tail -1
done

sudo incus exec tables -- psql -U gbuser -d botserver \
  -c "SELECT count(*), state FROM pg_stat_activity GROUP BY state;"

sudo incus exec vault -- curl -ksf https://localhost:8200/v1/sys/health \
  | grep -q '"sealed":false' && echo "OpenBao unsealed" || echo "OpenBao SEALED - CRITICAL"

sudo incus exec drive -- bash -c 'export PATH=/opt/gbo/bin:$PATH && oc admin info local' | head -10

sudo incus snapshot list bot | head -5
df -h /
```

Watch host disk before creating Vibe containers or new snapshots; accumulated
containers and old snapshots are the usual cause of full disks.

---

## Alert Response Playbook

### OpenBao/Vault sealed

Secrets are unavailable until the engine is unsealed. Unseal keys must come from
the operator's secure store, never from the repository or a chat log.

```bash
# Inside the vault container, repeat for the required key threshold (usually 3 of 5)
sudo incus exec vault -- bao status
sudo incus exec vault -- bao operator unseal <key-1>
sudo incus exec vault -- bao operator unseal <key-2>
sudo incus exec vault -- bao operator unseal <key-3>
sudo incus exec vault -- bao status
```

Run the threshold commands in one session; do not chain them with failing SQL
commands that could roll back a transaction. The persisted
`conf/vault/init.json` is sanitized in current installs, but still treat it and
any separate unseal-key file as secrets: never commit or paste them. See
`botbook/src/10-configuration-deployment/operations/runbook-identity-secrets-outage.md`.

### Botserver/UI not responding

```bash
sudo incus exec bot -- systemctl status botserver botui --no-pager
sudo incus exec bot -- journalctl -u botserver -u botui -n 100 --no-pager
sudo incus exec bot -- ss -tlnp | grep -E ':(5858|5859)\b'
sudo incus exec bot -- curl -s http://localhost:5858/health
sudo incus exec bot -- curl -s http://localhost:5859/health
sudo incus exec bot -- curl -s http://localhost:5859/suite/desktop.html -o /dev/null -w '%{http_code}\n'
```

- Missing shared library: `ldd /opt/gbo/bin/<binary> | grep 'not found'`. Rebuild
  in the CI environment (the workflow builds on `ubuntu-latest`) and deploy via
  the server bundle; do not rebuild inside a mismatched container image.
- Port conflict: `ss -tlnp` inside `bot`; stop the conflicting process or fix
  the unit drop-in, then restart through systemd.
- Do not run `botserver` manually with `nohup` in production.

### Mail outage

Check the generated config, listeners and health probe; never hand-edit
`conf/email/config.toml` (it is regenerated by the installer):

```bash
sudo incus exec email -- pgrep -a stalwart-mail
sudo incus exec email -- ss -tlnp | grep -E ':(25|465|993|8025)\b'
sudo incus exec email -- curl -ksf --max-time 5 https://localhost:8025/health
sudo incus exec email -- head -40 /opt/gbo/conf/email/config.toml
```

If DNS resolution fails inside the container, verify `/etc/resolv.conf` and
routing; if the service is stopped, restart the component through the installer
or its systemd unit. Full recovery, DKIM and outbound-queue details:
`botbook/src/10-configuration-deployment/operations/runbook-mail-outage.md`.

### CI/deploy failure

Read the failing GitHub Actions run (`gh run list`, `gh run view --log-failed`)
and the reusable build/smoke job `.github/workflows/server.yml`. Do not bypass a
failing guard, deploy manually or hand-copy binaries. For srv1 deployment the
workflow installs a verified archive and restores the previous files and
systemd drop-ins if health checks fail; fix forward or rerun the workflow on the
known-good commit. Database migrations are separate from the file rollback —
inspect the migration step before retrying.

### Container has no IPv4

```bash
sudo incus list <container> -c n4
sudo incus exec <container> -- ip addr show eth0
sudo incus config show <container>
```

Set the network through an Incus profile/device or the guest image's network
configuration, then restart the instance and verify `eth0`:

```bash
sudo incus restart <container>
sudo incus exec <container> -- ip addr show eth0
```

---

## Services Detail

### Platform container (`bot`)

- Systemd units: `botserver.service` (drop-in runs `botgateway` on 5858 and
  sets `INCUS_SOCKET=/tmp/incus.sock`) and `botui.service` (drop-in runs
  `botrealtime` on 5859 with `BOTSERVER_URL=http://127.0.0.1:5858`). Both are
  installed by `scripts/install-server-bundle.sh`, which backs up previous
  binaries/drop-ins and restores them on a failed health check.
- Terminal / Agent Mode runtime: the `bot` container gets `incus-client` and the
  `/tmp/incus.sock` proxy from the host default profile; the deploy workflow
  runs `scripts/provision-bot-incus-client.sh` before the bundle swap. See the
  [Terminal / Agent Mode Incus provisioning](ops/runbooks/runbook-terminal-incus-provisioning.md)
  runbook.
- Role binaries are supervised by `botgateway`; check `pgrep -fa '/opt/gbo/bin/bot'`.
- Health: `http://localhost:5858/health` and `http://localhost:5859/health`
  (plus `/suite/desktop.html`). Never copy binaries by hand; see Deployment.

### Directory (Zitadel)

Zitadel runs in the `directory` container on port **8300** (not 8080/9000).
Health: `http://<directory-container>:8300/debug/healthz`; console is served
through the proxy at `https://<login-domain>/ui/console`. The admin PAT is
written to `/opt/gbo/conf/directory/admin-pat.txt` in the container.

Always use the **v2 API** (`/v2/organizations`, `/v2/users`); v1 is deprecated.
For direct container calls include `Host: <directory-ip>` if virtual hosting
requires it.

```bash
PAT=$(sudo incus exec directory -- cat /opt/gbo/conf/directory/admin-pat.txt)

# Create a human user
curl -X POST "http://<directory-ip>:8300/v2/users/human" \
  -H "Content-Type: application/json" -H "Authorization: Bearer $PAT" \
  -H "Host: <directory-ip>" \
  -d '{"username":"testuser","profile":{"givenName":"Test","familyName":"User"},
       "email":{"email":"test@example.com","isVerified":true},
       "password":{"password":"<password>","changeRequired":false}}'

# List users
curl -X POST "http://<directory-ip>:8300/v2/users" \
  -H "Content-Type: application/json" -H "Authorization: Bearer $PAT" \
  -H "Host: <directory-ip>" -d '{"query":{"offset":0,"limit":100}}'

# Update password
curl -X POST "http://<directory-ip>:8300/v2/users/<user-id>/password" \
  -H "Content-Type: application/json" -H "Authorization: Bearer $PAT" \
  -H "Host: <directory-ip>" \
  -d '{"newPassword":{"password":"<password>","changeRequired":false}}'
```

If a PAT fails with `AUTH-7fs1e`, regenerate it through the directory admin flow;
never commit it.

### Vault / OpenBao security architecture

The bundled secrets engine is **OpenBao** (`bao`), compatible with the Vault API.
Botserver reads `VAULT_ADDR` and the token from the environment/service unit or
`.env`, then resolves service credentials at startup from `secret/gbo/*` (kv2):

| Path | Contents |
|---|---|
| `secret/gbo/tables` | PostgreSQL host/port/database/username/password |
| `secret/gbo/cache` | Valkey host/port/password |
| `secret/gbo/drive` | OtterIO accesskey/secret/port |
| `secret/gbo/directory` | Zitadel configuration |
| `secret/gbo/email` | Mail/stalwart admin and DKIM configuration |
| `secret/gbo/llm` | Global LLM fallback |
| `secret/gbo/vectordb` | Qdrant configuration |
| `secret/gbo/alm` | Forgejo configuration |
| `secret/gbo/meet` | LiveKit configuration |
| `secret/gbo/encryption` | Master encryption key |
| `secret/gbo/{org}/{branch}/{bot}` | Per-bot settings/credentials (LLM, messaging, integrations) |
| `gbo/orgs/{org_id}/bots/{bot_id}` / `gbo/tenants/{tenant}/infrastructure` | Tenant/org paths from `botcoresecrets::paths` |

Credential resolution checks the most specific path first (per-bot/org), then
falls back to global defaults, then documented development fallbacks only in
non-production paths. Do not configure production through environment variables.
See `botbook/src/10-configuration-deployment/secrets-management.md` and
`botbook/src/10-configuration-deployment/environment-variables.md`.

```bash
# Read a secret from the vault container (use the bundled CA if TLS is enabled)
sudo incus exec vault -- bao kv get secret/gbo/tables
# Verify seal state
sudo incus exec vault -- curl -ksf https://localhost:8200/v1/sys/health
```

The internal CA is mounted at `/opt/gbo/conf/system/certificates/ca/ca.crt` for
components that call OpenBao. Never commit `init.json` or unseal keys; persisted
init files are sanitized in current installs, but separate unseal material is
still sensitive. Back up OpenBao data with the host snapshot/copy procedure
below (copy snapshot → new instance → swap names); Incus has no in-place
`snapshot restore` for a running instance.

---

## DriveMonitor & Bot Configuration

DriveMonitor is a background service inside botserver that polls OtterIO buckets.
It watches:

- `.gbdialog/` — compiles BASIC tool scripts to `.ast` for tool execution;
- `.gbkb/` — downloads/indexes knowledge-base documents for retrieval;
- `.gbdrive/` — user files and media;
- `.gbot/` — prompts (`PROMPT.md`, `PROMPT-{CHANNEL}.md`) and the retired
  `config.csv` one-time import. `config.csv` is read once, imported into its
  current owners (`bot_configuration`, Vault, Settings, `.gbot` files) with a
  `config-csv-imported-at` marker, and then ignored; editing it later has no
  effect.

For git-owned bots, `.gbdialog/` and `.gbot/` are materialized from the bot's
git repository by `git_bot_monitor`; edit them in git and push. `.gbkb` and
`.gbdrive` remain Drive-owned and are managed with `oc`.

**Check settings:** query `bot_configuration` (read-only) or use the Settings app
for the bot. `bot_configuration` stores non-secret keys per bot; credentials belong
in Vault; prompts are files in `.gbot/`.

```bash
sudo incus exec tables -- psql -U gbuser -d botserver \
  -c "SELECT config_key, config_value FROM bot_configuration WHERE bot_id = (SELECT id FROM bots WHERE name = '<botname>') ORDER BY config_key;"

sudo incus exec bot -- journalctl -u botserver -n 200 --no-pager | grep -E "drive_monitor|config.csv"
```

---

## OtterIO (Drive) Operations

Use the `oc` CLI inside the `drive` container (or an installed client):

```bash
sudo incus exec drive -- bash -c 'export PATH=/opt/gbo/bin:$PATH && oc <command>'
```

The current tenancy layout is `{org}.gborg/{workspace}.gbai/{bot}.gb{dialog,gbot,gbkb,gbdrive}/`
(no per-bot bucket). Legacy/local stacks may still expose a single `{bot}.gbai/`
bucket; confirm with `oc ls local/`.

Common commands: `oc ls local/`, `oc ls local/<bucket>/`, `oc cat
local/<bucket>/<path>`, `oc cp local/<bucket>/<file> /tmp/file` (download),
`oc cp /tmp/file local/<bucket>/<path>` (upload), `oc stat
local/<bucket>/<path>` (ETag/metadata), `oc mb local/<bucket>` (create bucket to
an explicit path), `oc admin info local` (health). If the `local` alias is
missing, configure it from Vault `secret/gbo/drive` (`accesskey`, `secret`,
`port`) with `oc alias set local http://127.0.0.1:<port> <key> <secret> --api s3v4`.
For current installs the bundle also installs `mc` and symlinks `oc` to it.

Never upload local `work/` trees or scratch copies into Drive; materialized bot
files come from the bot's git repo and Drive-owned content is edited in
`{bot}.gbkb/` or `{bot}.gbdrive/`.

---

## DNS and Caddy Configuration

Both DNS and Caddy are generated from `conf/topology.json` by the installer and
written under `conf/` (`conf/Caddyfile`, `conf/dns/<domain>.zone`). Do not hand-edit
generated files or append site blocks to an old path:

- Site hosts come from `platform_domain` / `hosts[]` in topology; `tls_mode`
  selects ACME or internal TLS; changing topology re-renders `conf/Caddyfile`.
  A previous file is backed up as `Caddyfile.bak-<epoch>` and
  `caddy validate --config conf/Caddyfile` must pass before reload.
- The DNS zone serial is managed by the installer renderer; publish matching
  external DNS records at the authoritative DNS provider when the host is public.
- Mail admin UI is opt-in: `mail.admin_public=false` (default) exposes no admin
  site; `true` renders `mail-admin.<domain>` backed by Stalwart HTTP on 8025.

Troubleshooting TLS:

- Use one exact-host site block per public host. A wildcard block with
  `on_demand` can suppress exact-host certificates; ensure the exact host block
  exists in generated topology.
- Ensure only **one** Caddy process runs in the `proxy` container (`systemctl`
  unit, PPID 1). A stale manually started process shares `:443` via
  `SO_REUSEPORT` and causes intermittent TLS failures.
- Validate before reload, then restart `proxy` through systemd:

```bash
sudo incus exec proxy -- /opt/gbo/bin/caddy validate --adapter caddyfile --config /opt/gbo/conf/Caddyfile
sudo incus exec proxy -- systemctl reload proxy 2>/dev/null || sudo incus exec proxy -- systemctl restart proxy
sudo incus exec proxy -- ps -o pid,ppid,lstart,cmd -C caddy
sudo incus exec proxy -- ss -tlnp | grep :443
```

---

## Container & Program Quick Reference

| Program | Container | Path | Notes |
|---|---|---|---|
| Platform API (`botgateway` drop-in) | `bot` | `/opt/gbo/bin/botgateway` | Started by `botserver.service`; port 5858 |
| Platform UI (`botrealtime` drop-in) | `bot` | `/opt/gbo/bin/botrealtime` | Started by `botui.service`; port 5859 |
| Compatibility binaries | `bot` | `/opt/gbo/bin/{botserver,botui,bot*}` | Manifest: `scripts/server-binaries.txt` |
| `oc` (OtterIO CLI) | `drive` | `/opt/gbo/bin/oc` (or `mc`) | Set `PATH=/opt/gbo/bin:$PATH` |
| `psql` | `tables` | `/usr/bin/psql` | `psql -U gbuser -d botserver` on fresh installs |
| `bao` / `vault` CLI | `vault` | `<stack>/bin/vault/bao` | Use Vault connection env; never log tokens |
| `zitadel` | `directory` | `/opt/gbo/bin/zitadel` | Port 8300; v2 API |
| `stalwart-mail` | `email` | `/opt/gbo/bin/stalwart-mail` | Ports 25/465/993/8025 |

| Container | Check | Restart |
|---|---|---|
| `bot` | `systemctl is-active botserver botui` | `systemctl restart botserver botui` |
| `tables` | `pgrep -f postgres` | `systemctl restart postgresql` |
| `vault` | `curl -ksf https://localhost:8200/v1/sys/health` | `systemctl restart vault` |
| `drive` | `pgrep -f otterio` | `systemctl restart otterio` |
| `cache` | `pgrep -f valkey` | `systemctl restart valkey` |
| `directory` | `curl -sf http://localhost:8300/debug/healthz` | `systemctl restart directory` |
| `vector_db` | `curl -sf http://localhost:6333/healthz` | `systemctl restart qdrant` |
| `proxy` | `systemctl is-active proxy` / `caddy` | `systemctl restart proxy` |
| `email` | `curl -ksf https://localhost:8025/health` | `systemctl restart stalwart-mail` (or `incus restart email`) |
| `llm` | `curl -sf http://localhost:8081/health` | `systemctl restart llm` |
| `meet` | `pgrep -f livekit` | `systemctl restart meet` |

---

## Troubleshooting Quick Reference

| Symptom | Check / fix |
|---|---|
| `incus: command not found` | Install Incus; `lxc`/`lxd` are not supported |
| Terminal 503 / `runtime_not_installed` in the `bot` container | The host profile needs the `incus-sock` proxy device, and `bot` needs `incus-client` plus `INCUS_SOCKET=/tmp/incus.sock` in the botserver drop-in; the deploy workflow provisions this — see [Terminal / Agent Mode Incus provisioning](ops/runbooks/runbook-terminal-incus-provisioning.md) |
| Permission denied on Incus socket | Add user to `incus-admin` group and re-login (host); inside `bot`, verify the proxy device is mounted at `/tmp/incus.sock` root-only (`uid=0 gid=0 mode=0660`) and `INCUS_SOCKET` matches |
| Container won't start | `incus info --show-log <container>`; check limits and mounts |
| Port conflict on host | `incus config device list <container>`; check NAT rules |
| `GLIBC_*.not found` | Rebuild in the CI build environment (`ubuntu-latest`) and redeploy the bundle; do not rebuild inside a mismatched container |
| `failed SASL auth` / DB auth error | Read credentials from Vault `secret/gbo/tables`; confirm `gbuser`/legacy role and database |
| `certificate verify failed` | Use `/opt/gbo/conf/system/certificates/ca/ca.crt` inside components |
| `address already in use` | `ss -tlnp` inside the container; fix the service or drop-in |
| `AUTH-7fs1e` / directory PAT invalid | Regenerate the Zitadel admin PAT; never commit it |
| Email auth failure with valid web login | Mailbox secret drift — see Mailbox credentials above |
| `config.csv` edit has no effect | Expected: retired one-time import; change the setting in its owner |
| `botui` can't reach API | Confirm `BOTSERVER_URL=http://127.0.0.1:5858` in the `botui.service` drop-in |
| DNS resolution timeouts from containers | Check container `/etc/resolv.conf`, routing and IPv6 settings |

---

## Deployment & Rollback

GitHub Actions owns the pipeline:

- **Continuous build/test:** `.github/workflows/ci.yml` (guards, security,
  tests, botbook) and `.github/workflows/server.yml` (builds the 13-binary
  bundle per role, verifies it, boot-smokes it with disposable PostgreSQL/Redis).
- **Deploy to srv1:** `.github/workflows/srv1-bot-deploy.yml` triggers on push
  to `ci-fast` and manual dispatch. It runs guards, builds the tested server bundle
  (or packages static UI-only changes), then SSHes to the host, verifies the
  host default profile has the `incus-sock` proxy device, pushes the archive
  plus provisioning/install scripts into the `bot` container, provisions
  `incus-client` and verifies `/tmp/incus.sock`, then runs
  `scripts/install-server-bundle.sh`.
  The installer backs up the previous binaries, UI tree and systemd drop-ins,
  swaps in the new set, restarts `botserver`/`botui`, verifies both services,
  both HTTP listeners, `/suite/desktop.html` and every worker process, then
  records the previous state; a failed check restores the old files and drop-ins.
  Database migrations are separate from that file rollback.
- **Release artifacts:** `.github/workflows/release.yml` on `v*.*.*` tags builds
  server/desktop installers; macOS has `.github/workflows/desktop-macos.yml`.
- **ALM/Forgejo:** `.forgejo/workflows/` runs the security/supply-chain mirrors
  on the `gbo` host executor; the deploy repo `generalbots/gb` handles release
  downloads where configured. See `.forgejo/workflows/README.md`. srv1 product
  deployment does not depend on an `alm-ci` container.

Verify a deploy through the workflow's health checks rather than copying files
by hand. For rollback, rerun the workflow on the previous verified commit/artifact
and let the installer restore/replace the complete bundle; never swap single
binaries into a running production container.

---

## Backup, Snapshots & Maintenance

```bash
# Create a named snapshot before maintenance
sudo incus snapshot create <container> pre-change-$(date +%Y%m%d%H%M%S)

# Inspect snapshots
sudo incus info <container>

# Copy a snapshot to a new instance (there is no in-place restore on a running instance)
sudo incus copy <container>/<snapshot-name> <container>-restored
# stop old/new and swap names through your operator procedure after verifying the copy
```

- Data mounts persist when an instance is deleted; still back up `data/` and
  `conf/` before destructive maintenance and keep backups outside the repository.
- Resource limits: `sudo incus config set <container> limits.cpu 2`,
  `limits.memory 4GiB`, and `incus config device set <container> root size 20GiB`
  when allowed.
- Keep an eye on `df -h /`, old snapshots and Vibe containers; a full host disk
  breaks PostgreSQL and CI/ALM auth.
- For service-specific recovery (mail, LLM, identity/secrets, disk/queue,
  restore, deploy/rollback), use the runbooks under
  `botbook/src/10-configuration-deployment/operations/`.

---

## Contact Escalation

If quick fixes fail:

1. Capture service logs and `incus info --show-log` output in a private temp
   directory (never include credentials/IPs in issues).
2. Check `AGENTS.md`, `UAT.md` and the relevant `botbook` runbook for the
   symptom.
3. Review recent commits/workflow runs for the breaking change.
4. Snapshot before changes; restore from a known-good snapshot/copy as a last
   resort.
