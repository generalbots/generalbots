# Container Deployment (Incus) 🟡 BETA

Containers are **Incus** instances. `lxc`/`lxd` are not a supported runtime for
this project: `AGENTS.md` states Incus is the only container layer, and the
bootstrap code calls `incus` directly
(`botserver/crates/botcore/src/package_manager/container/bootstrap_container_inner.rs`).

> ⚠️ All container commands run on the **host**, not inside a container.

## Table of Contents

- [Prerequisites](#prerequisites)
- [Automatic setup](#automatic-setup)
- [Default install set](#default-install-set)
- [Run contract of a container](#run-contract-of-a-container)
- [Generated reverse-proxy configuration](#generated-reverse-proxy-configuration)
  - [Mail administration UI](#mail-administration-ui)
- [Naming and mounts](#naming-and-mounts)
- [Common operations](#common-operations)
- [Limits and snapshots](#limits-and-snapshots)
- [Troubleshooting](#troubleshooting)
- [Runtime rules the build enforces](#runtime-rules-the-build-enforces)
- [Generated DNS configuration](#generated-dns-configuration)
- [Generated LiveKit configuration](#generated-livekit-configuration)
- [Migration](#migration)
- ["Brother mode"](#brother-mode)
- [See also](#see-also)

## Prerequisites

```bash
sudo apt install incus
sudo incus admin init --auto
sudo usermod -aG incus-admin "$USER"   # then log out and back in
```

Membership of `incus-admin` is what lets a non-root user talk to the Incus
socket; without it every `incus` command fails with a permission error.

## Automatic setup

```bash
./botserver --container
```

`--container` selects container mode (`botserver/src/main_module/init.rs`,
`botserver/crates/botcorepkg/src/cli.rs`). The installer then, per component:

1. creates `{tenant}-{component}` as an Incus instance
   (`botserver/crates/botcore/src/package_manager/facade/install.rs`),
2. copies the component's binaries and configuration,
3. adds an `eth0` NIC and the port proxy devices
   (`bootstrap_container_inner.rs`),
4. starts the systemd unit inside the instance.

Images are tried in order: `ubuntu:24.04`, `ubuntu:22.04`, `images:debian/12`,
`images:debian/11` — the first that launches wins.

## Default install set

A fresh server installs the infrastructure defaults of a new tenant, not a
subset of them. The membership is
`botcorepkg::install_plan::SERVER_COMPONENTS`
(`botserver/crates/botcorepkg/src/install_plan.rs`), and the install order is
derived from the `dependencies` each registration declares in
`botcorepkg/src/installer_regs/` — a component is never installed before
something it needs:

| Order | Component | Instance | Position because |
|---|---|---|---|
| 1 | `vault` | `{tenant}-vault` | secrets engine, and the internal CA that signs every generated certificate |
| 2 | `tables` | `{tenant}-tables` | PostgreSQL; `directory` and `alm` open a database connection while starting |
| 3 | `cache` | `{tenant}-cache` | Valkey |
| 4 | `vector_db` | `{tenant}-vector_db` | Qdrant |
| 5 | `drive` | `{tenant}-drive` | OtterIO object storage |
| 6 | `directory` | `{tenant}-directory` | Zitadel identity provider (`tables` first) |
| 7 | `llm` | `{tenant}-llm` | llama.cpp |
| 8 | `dns` | `{tenant}-dns` | CoreDNS; renders `conf/dns/Corefile` and the tenant zone |
| 9 | `email` | `{tenant}-email` | Stalwart; presents a certificate from the CA |
| 10 | `proxy` | `{tenant}-proxy` | Caddy; its hosts come from DNS (`dns` first) |
| 11 | `meet` | `{tenant}-meet` | LiveKit; presents a certificate from the CA |
| 12 | `alm` | `{tenant}-alm` | Forgejo (`tables` first) |
| 13 | `alm-ci` | `{tenant}-alm-ci` | Forgejo Actions runner (`alm` first) |
| 14 | `timeseries_db` | `{tenant}-timeseries_db` | InfluxDB |
| 15 | `observability` | `{tenant}-observability` | Vector pipeline (`timeseries_db` first) |

Two rules keep this list honest:

- **Editions.** The desktop editions install the reduced set in
  `install_plan::DESKTOP_COMPONENTS` — `tables`, `cache`, `drive`, `directory`,
  `llm`, `vector_db`. A product file can switch `cache`, `vector_db` and
  `directory` off with `services_off=`; a switched-off component is never
  installed, started or health-checked.
- **No reference host.** Nothing in the install names another machine: there is
  no source remote, no reference-tenant container list and no "clone from a
  remote" step. Every instance is created from its own registration's
  `ContainerSettings` and provisions itself from the generated configuration.

Installing again is idempotent: a component whose binary is already in
`bin/<component>/` is skipped (`is_installed`), and the configuration files are
owned by their renderers (`dns_config`, `proxy_config`, `stalwart_config`,
`meet_config`, `observability_config`), which write only when the rendered bytes
change and back the previous file up first.

## Run contract of a container

How a component is isolated, how much it may consume and which ports leave the
instance is one typed declaration, not a set of literals spread over the
installer: `botcorepkg::container::ContainerSettings`
(`crates/botcorepkg/src/container.rs`). The container creation path
(`facade/install_container.rs`), the proxy devices
(`facade/setup_port_forwarding.rs`) and the host NAT path
(`container/configure_iptables_nat.rs`) consume it; none of them decides a
limit, a `security.*` flag or a bind address on its own.

`ComponentConfig::container_settings(tenant)` resolves the contract for a
registration. A registration with `container: None` gets the documented
defaults, which are the pre-#3112 install: `{tenant}-{name}`, user `gbuser`,
working directory `/opt/gbo`, `security.privileged=true`, no CPU, memory or
disk ceiling, and every declared port in `ports` treated as both internal and
published. Registering `container: Some(...)` overrides only the fields it sets.

| Declaration | Consumed as |
|---|---|
| `isolation.privileged` / `isolation.nesting` | `incus launch -c security.privileged=…`, `security.nesting=true` |
| `resources.cpu` / `resources.memory` | `incus launch -c limits.cpu=…`, `limits.memory=…` |
| `resources.root_disk` | `incus config device set <name> root size=…` after creation |
| `network.nameservers` | `/etc/resolv.conf` inside the instance (invalid entries dropped) |
| `network.bridge` | the `eth0` network (default: the profile's network) |
| `internal_ports` | listeners inside the container; reachable from the host and Incus network |
| `published_ports` | one proxy device **and** one NAT rule per port; nothing else is published |
| `published_bind` / `publish_target` | `listen=tcp:<bind>:<port>`, `connect=tcp:<target>:<port>` |

The exposure rule is therefore: **a port is published only when it is listed in
`published_ports`**. A database, cache or vault keeps its listener off the host
by declaring `internal_ports` and leaving `published_ports` empty; the derived
default publishes everything the registration declared, which is what a fresh
install did before the contract existed.

## Generated reverse-proxy configuration

The proxy is a registered component but, unlike the data services, it has no
hand-written config on a fresh host: `botcorepkg::proxy_config` renders
`conf/Caddyfile` from the tenant defaults (`infra_defaults::InfraDefaults`) just
before the proxy starts (`installer/manager_run.rs`, `PackageManager::start`).
The security hardener and the systemd unit
(`package_manager/container/mod.rs::proxy_service`) read the same path, so there
is no `conf/Caddyfile` versus `/opt/gbo/conf/config` split.

The default routing is four sites, each a loopback upstream:

| Site | Upstream | Where the port is declared |
|---|---|---|
| `system.<domain>` | `127.0.0.1:8080` (botserver API) | `api` platform listener in `conf/topology.json` |
| `chat.<domain>` | `127.0.0.1:3000` (suite) | `suite` platform listener |
| `login.<domain>` | `127.0.0.1:5000` (login UI) | `login` platform listener |
| `alm.<domain>` | `127.0.0.1:4747` (Forgejo) | `alm` component of the installer manifest |

Every input of the renderer is a field of the generated `conf/topology.json`
(`botcorepkg::stack_topology`, written by the installer from its component
manifest): host names come from `platform_domain` and `hosts[]`; `tls_mode`
selects `acme` (public DNS, no TLS directive) or `internal` (emits
`tls internal`), and `acme_email` sets the ACME account. Re-running with
unchanged settings writes nothing —
identical inputs produce identical bytes. An edited file is copied to
`Caddyfile.bak-<epoch>` before it is replaced, and
`caddy validate --config conf/Caddyfile` must pass before the proxy starts; a
rejected file aborts the start with Caddy's own output.

### Mail administration UI

The mail server's own administration UI is **not** part of the default routing,
which is what the reference host does: the proxy owns 443 and publishes only the
mail protocols. The decision is code-owned (`MailAdminExposure` in
`proxy_config`) and reads one switch:

| `mail.admin_public` in `conf/topology.json` | Rendered site | URL |
|---|---|---|
| `false` (default) | none | none |
| `true` | `mail-admin.<domain>` | `https://mail-admin.<domain>` |

On a host that has no topology file yet the one-time import still honours
`GB_MAIL_ADMIN_PUBLIC=1`.

In the opt-in branch the upstream is the HTTP/admin listener declared by
`stalwart_config` (`HTTP_PORT = 8025`), which the document carries as the
`email` component's `8025` port (`port_of("email", 8025)`).
The proxy adds no authentication of its own, so the mail server's administrator
login is the only gate — that is why the private default is the safer one. The
renderer emits a comment inside that site block stating the same, and flipping
the switch rewrites `conf/Caddyfile` (with the usual backup) instead of
requiring an edit inside a container.

## Naming and mounts

Every instance follows `{tenant}-{component}`, the same rule for every
component of the default install set:

| Instance | Component |
|---|---|
| `{tenant}-vault` | secrets engine (OpenBao-compatible) |
| `{tenant}-tables` | PostgreSQL |
| `{tenant}-cache` | Valkey |
| `{tenant}-vector_db` | Qdrant |
| `{tenant}-drive` | object storage (OtterIO) |
| `{tenant}-directory` | Zitadel identity provider |
| `{tenant}-llm` | llama.cpp |
| `{tenant}-dns` | CoreDNS |
| `{tenant}-email` | Stalwart mail server |
| `{tenant}-proxy` | Caddy reverse proxy |
| `{tenant}-meet` | LiveKit media server |
| `{tenant}-alm` | Forgejo |
| `{tenant}-alm-ci` | Forgejo Actions runner |
| `{tenant}-timeseries_db` | InfluxDB |
| `{tenant}-observability` | Vector |

Data lives on host mounts, so deleting an instance does not delete data:

```
botserver-stack/tables/data/  → /opt/gbo/data/
botserver-stack/tables/conf/  → /opt/gbo/conf/
botserver-stack/tables/logs/  → /opt/gbo/logs/
```

## Common operations

```bash
incus list
incus exec default-tables -- psql -U gbuser botserver
incus exec default-tables -- journalctl -u tables
incus stop  default-tables
incus start default-tables
incus delete default-tables --force     # host mounts persist
```

## Limits and snapshots

```bash
incus config set default-tables limits.cpu 2
incus config set default-tables limits.memory 4GiB

incus snapshot create default-tables pre-upgrade-$(date +%Y%m%d)
incus info default-tables                       # lists snapshots
incus copy default-tables/pre-upgrade-20260101 default-tables-restored
```

Restore in place by copying the snapshot to a new instance and swapping names;
`incus` has no in-place `restore` for a running instance.

## Troubleshooting

| Symptom | Cause / fix |
|---|---|
| `incus: command not found` | install Incus (above); `lxd` is not a substitute |
| Permission denied on the socket | user is not in `incus-admin` |
| Instance won't start | `incus info --show-log default-tables` |
| Port already bound on the host | check the proxy devices: `incus config device list <instance>` |
| Port reachable only from the host | NAT rules: `configure_iptables_nat.rs` writes them; DNAT must use the external interface |

## Runtime rules the build enforces

Two rules are checked mechanically (issue #2126,
`python3 scripts/check_container_runtime.py --check`) instead of in review:

| Rule | What fails the build |
|---|---|
| Incus is the only container layer | any spawn of `lxc`, `lxd` or `lxc-execute` — `SafeCommand` does not make LXC supported |
| Incus is spawned through `SafeCommand` | `std::process::Command::new("incus")` or `tokio::process::Command::new("incus")` |

`SafeCommand` (`botsecurity-core/src/command_guard.rs`) is what adds the binary
allowlist, argv validation and a scrubbed environment; a raw `Command` skips all
three. The one accepted exception is
`portable_pty::CommandBuilder::new("incus")` in the suite terminal
(`botserver/src/api/terminal/`), which builds an argv for the container shell
rather than a host command.

Container names are a third rule, enforced at each call site rather than by the
gate. A name is derived, never taken verbatim from user input:

- the installer uses `{tenant}-{component}`
  (`botcore/src/package_manager/facade/install.rs`);
- Vibe derives `{project}-{env}[-runner]` (`production` shortened to `prod`) and
  refuses the platform's own names (`is_protected_container_name`: `bot`,
  `system`, `tables`, `cache`, `drive`, `vault`, `directory`, `proxy`, `dns`,
  `email`, `webmail`, `meet`, `vectordb`, `llm`, `alm`, `alm-ci`,
  `table-editor`, `vibe`, `vibe-runner`, `host`, `incus`);
- the deployment gateway accepts only `[A-Za-z0-9_-]`, rejects a leading `-` and
  an empty name before it reaches the `incus` argv
  (`botdeployment/src/gateway_runtime.rs`).

Pre-existing `lxc` call sites are recorded in
`scripts/container_runtime_allowlist.txt`, which is shrink-only: fixing a file
means deleting its line, and a stale line is reported as a failure.

## Generated DNS configuration

CoreDNS is a registered component whose start command reads
`conf/dns/Corefile`. The file is generated, not hand-written: the installer
(`botcorepkg/src/facade.rs`, `botcore/src/package_manager/facade/install.rs`)
and the start path (`botcorepkg/src/installer/manager_run.rs`,
`botcore/src/package_manager/installer/with_base_path.rs`) call
`dns_config::ensure_defaults`, which renders two files and writes them before
the binary runs:

| File | Content |
|---|---|
| `conf/dns/Corefile` | one server block on `.:<dns-port>` with `bind`, `errors`, an `acl` that allows only the document's `dns.private_subnet`, the `file` plugin for the tenant zone, optional `forward`, `cache` and `log` |
| `conf/dns/<platform-domain>.zone` | `SOA`, `NS` and one `A` record per service: `ns`, `system`, `api`, `suite`, `chat`, `cloud`, `login`, `alm`, `mail-admin` |

`infra_defaults::InfraDefaults` is the only source of those values, and it is
filled from the generated `conf/topology.json`: `platform_domain`, the `dns`
block (`bind`, `port`, `private_subnet`, `cache_ttl_seconds`, `log_queries`,
`forwarders`) and the per-role `address` in `hosts[]`. The install environment
is read once, to import those values on a stack that has no document yet. When
no forwarder is configured the `forward` line is omitted rather than pointing
at a hardcoded public resolver.

Both writes are idempotent: identical inputs produce identical bytes and the
zone serial (`next_serial`) is unchanged. When the bytes change, the previous
file is copied to `<name>.prev-<timestamp>` first and both paths are logged. A
serial never decreases; an address change bumps it exactly once.

## Generated LiveKit configuration

The media server (component `meet`, binary `livekit-server`) starts with
`--config conf/meet/config.yaml --key-file …/meet/server.key --cert-file
…/meet/server.crt`. Neither file is shipped: the installer
(`botcorepkg/src/facade.rs`, `botcore/src/package_manager/facade/install.rs`)
and the start path (`botcorepkg/src/installer/manager_run.rs`,
`botcore/src/package_manager/installer/with_base_path.rs`) call
`meet_config::ensure_meet_config`, which writes them before the binary runs.

| File | Content |
|---|---|
| `conf/meet/config.yaml` | `port` and `bind_addresses`, `rtc.tcp_port` + `rtc.udp_port` (single-port mode), `use_external_ip: false`, the `keys` block and `logging.level`; a `turn` stanza only when the tenant configured TURN |
| `conf/system/certificates/meet/server.crt` / `server.key` | the TLS pair for the HTTP/WebSocket listener, valid for `localhost`, `127.0.0.1` and the meet host |

The declared ports are `meet_config::MEET_PORTS` (`ComponentConfig.ports` reads
the same constant), so the component and the file cannot disagree. The API key
pair comes from Vault `secret/gbo/meet` (`app_id` / `app_secret`), then the
environment (`MEET_APP_ID` / `MEET_APP_SECRET`), then `conf/meet/secrets.env`
from a previous render; only when all three are absent is a pair generated and
persisted `0600`. No value is logged.

`register_secrets` creates the certificate pair from the internal CA next to the
other services, with the meet host in the SAN. When it is missing — a container
install, a failed CA step, a deleted file — the renderer generates a self-signed
pair instead, so the media service always boots with TLS. An existing pair is
never replaced. Both writes are idempotent, and a changed file is backed up to
`<name>.prev-<timestamp>` first.

`meet_config_install::push_container_meet_config` renders on the host and pushes
the three files into the component container, which shares no filesystem with the
host.

## Migration

```bash
# host → container
pg_dump botserver > /tmp/backup.sql
./botserver --container
incus exec default-tables -- psql -U gbuser botserver < /tmp/backup.sql

# container → host
incus exec default-tables -- pg_dump -U gbuser botserver > /tmp/backup.sql
./botserver uninstall tables
./botserver install tables --local
psql -U gbuser botserver < /tmp/backup.sql
```

## "Brother mode"

To let `botserver` manage Incus on the host from inside a container, expose the
host socket as a proxy device:

```bash
incus config device add default incus-sock proxy \
  connect=unix:/var/lib/incus/unix.socket \
  listen=unix:/tmp/incus.sock \
  bind=container uid=0 gid=0 mode=0660
```

## See also

- [Installation](../01-getting-started/installation.md)
- [Docker Deployment](./docker-deployment.md) — experimental, no Dockerfile
- [Infrastructure Design](./infrastructure.md)

## Related

- [Installation](../01-getting-started/installation.md) — the supported install path
- [Production readiness](../10-configuration-deployment/production-readiness.md) — hardening the containers
- [Building from source](./building.md) — producing the binary the container runs
