# Runbook: edge failover — Caddy, CoreDNS and LiveKit

Alert: public hostnames answer `502`/`503`, a tenant name stops resolving, or a
video room cannot be joined while the platform itself is up. Panels:
**Analytics → Operations** (request error rate) and **Monitoring** (host and
process health).

## What the edge is

| Layer | Process | What serves traffic | Rendered by |
|-------|---------|---------------------|-------------|
| HTTP | Caddy | every public site: `system`, `chat`, `login`, `alm` | `botserver/crates/botcorepkg/src/proxy_config.rs` (single replica) and `.../src/edge_ha/caddy.rs` (replicas) |
| DNS | CoreDNS | the tenant zone, one `A` record per service replica | `.../src/dns_config.rs` and `.../src/edge_ha/zone.rs` |
| Media | LiveKit | rooms over TLS on port 7880, RTC on 7881/7882 | `.../src/meet_config.rs` and `.../src/edge_ha/meet.rs` |

All three are **generated**, not hand-edited: the tenant facts come from
`conf/topology.json` (`InfraDefaults::from_stack`), the replica list from
`conf/edge-replicas.json` (see below), and a write replaces a file only after
backing it up. An operator who edits a generated file in a container is editing
the wrong copy — the next render replaces it.

The two properties that make failover work:

- **Caddy** lists every replica of a service, probes each one
  (`health_uri` — `/health` on botserver and botui, `/api/healthz` on Forgejo),
  ejects a replica that fails `max_fails` probes or answers `5xx`, and retries a
  request on another replica for `lb_try_duration`. `response_header_timeout`
  bounds a hung socket; `read_timeout` is deliberately absent so an SSE or
  WebSocket stream is not cut.
- **CoreDNS** publishes the whole RRset: a service with two replicas has two `A`
  records. A resolver therefore reaches the surviving node after one TTL, and no
  client configuration changes.
- **Certificates** are part of the same generated file: when
  `CaddyHa::shared_storage_root` is set, the global block renders
  `storage file { root … }`, so both proxy replicas read one certificate and ACME
  store. A per-node store is how two ACME accounts and two renewals happen.

## Declaring more than one replica

A fresh install is single-replica until an operator declares otherwise. The
declaration is one file in the stack, `<stack>/conf/edge-replicas.json`, read
before an edge component starts:

```json
{
  "roles": {
    "system": ["10.0.0.11", "10.0.0.12"],
    "chat":   ["10.0.0.11", "10.0.0.12"]
  },
  "caddy": { "shared_storage_root": "/opt/gbo/data/caddy" },
  "meet":  { "redis_address": "cache:6379" }
}
```

Role names are the DNS labels (`ns`, `system`, `api`, `suite`, `chat`, `cloud`,
`login`, `alm`, `mail-admin`). A `roles` entry is the **whole** address list of
that role — it replaces the shipped single address, so a removed replica is
really removed. The first address is the preferred member (`lb_policy first`);
the others are failover members. `caddy` overrides the shipped proxy policy
(body limit, health timings, admin allow-list, shared certificate store) and
`meet` adds the Redis coordination block. Omitted fields keep the shipped
values; an unknown role, a misspelled key or an address that is not an IP is
refused, never guessed.

The order is fixed — **render, parse, write**:

1. the Caddyfile, the tenant zone and (when `meet.redis_address` is set) the
   LiveKit config are rendered for the declared set;
2. each render goes through its structural guard
   (`validate_caddyfile_ha`, `validate_zone`, `validate_meet_ha` — the same checks
   `check-edge-configs` runs over the committed fixtures);
3. only a render that passed is written, by the writer that backs the previous
   file up (`<name>.prev-<epoch>`) and renames the new one into place.

A render that fails its guard is **not written**: the live file keeps exactly the
bytes it had, no backup is created, and the component start is aborted with the
offending site or zone owner in the message. With no `edge-replicas.json` the
shipped single-replica writers keep every file, so an install that never declares
replicas behaves as before.

## The chat host is two upstreams, not one

Every other site is one process: `system` is botserver, `login` is the login
server, `alm` is Forgejo. The chat host is the exception, and it is the site
whose routing is easiest to get wrong:

| Path | Upstream | Why |
|------|----------|-----|
| `/api/*` | botserver | the whole REST surface, including `/api/health` and `/api/ready` |
| `/ws`, `/ws/*` | botserver | the chat, task-progress and speech sockets |
| `/ready` | botserver | the deep readiness map (build metadata, admission telemetry) |
| `/health` | botserver | liveness, the path a monitor or a balancer probes |
| everything else | the suite UI | pages, assets, the desktop shell |

The static UI server has no `/ready`, so a request that falls through to it
answers `404` — a response that looks like "this install has no readiness
route" while the process is perfectly healthy. That is exactly the production
incident behind it: botserver answered `/ready` on loopback in about a tenth of
a second with a token error, and the same path on the public host returned
`404`, because only `/api/*` and `/ws*` were proxied. The two probe paths are
part of the botserver side of the split for that reason, and they are named in
one place:

- the template `botserver/crates/botcorepkg/testdata/edge/chat-vhost.caddy`
  (matcher `@gb_chat_botserver`);
- the gate `check-edge-configs`, which fails when that matcher stops
  naming `/ready` or `/health` (and when the catch-all `handle` for the UI is
  gone, or both sides point at the same upstream).

A vhost that publishes a probe path on the UI side is a violation, not a
preference. To confirm the split on a live host:

```bash
# 200 from botserver, not 404 from the UI.
curl -s -o /dev/null -w '%{http_code}\n' https://system.<platform-domain>/health
curl -s -o /dev/null -w '%{http_code}\n' https://system.<platform-domain>/api/health
# The deep map refuses without a token; a 404 here means the split is broken.
curl -s -o /dev/null -w '%{http_code}\n' https://system.<platform-domain>/ready
# The chat host serves the UI for everything botserver did not take.
curl -s -o /dev/null -w '%{http_code}\n' https://chat.<platform-domain>/
```

## Symptoms and first check

| What the user reports | What it usually is | Check |
|-----------------------|--------------------|-------|
| A site returns `502` on some requests, works on refresh | One replica dead, still in the pool | `curl -fsS -o /dev/null -w '%{http_code}\n' https://<host>/health` against each replica |
| Every request to one host fails | The site block, the certificate or the whole container | `incus exec proxy -- /opt/gbo/bin/caddy validate --adapter caddyfile --config /opt/gbo/conf/Caddyfile` |
| A name resolves to a dead address | The zone still lists the removed replica, or the TTL has not expired | `dig +short <name> @<authoritative-node>` |
| `/login` or `/signup` answers somewhere it should not | The login-only redirect was lost | grep the generated file for `redir @edge_ha_auth_paths` |
| `/ready` or `/health` answers `404` while the process answers on loopback | The chat/API vhost lost the botserver side of the split | `grep -n '@gb_chat_botserver' <generated file>` — `/ready` and `/health` must be on that matcher |
| A room joins empty, or a call drops when a node restarts | A media node is not coordinated through Redis | `curl -k -s -o /dev/null -w '%{http_code}\n' https://<meet-host>:7880/` on each node |

## Impact

Losing one Caddy replica is invisible: the VIP or the DNS round-robin moves the
traffic and the surviving replica serves every site. Losing one media node ends
only the rooms on that node; with Redis coordination the other nodes know the
other rooms, and clients reconnect.

What does **not** degrade:

- chat and WebSocket traffic already on a live replica,
- DNS for names whose other `A` record still answers,
- `/login` and `/signup`, which stay on the login host (port 5000) — the other
  sites only redirect there, so an auth outage is one host, not four.

## Diagnosis

```bash
# 1. Caddy: is the generated file valid, and is the process the unit's?
incus exec proxy -- /opt/gbo/bin/caddy validate --adapter caddyfile \
  --config /opt/gbo/conf/Caddyfile
incus exec proxy -- ps -o pid,ppid,lstart,cmd -C caddy   # exactly one, PPID 1
incus exec proxy -- ss -tlnp | grep ':443'               # one listener

# 2. Which upstream is being drained? A replica that fails its probe is logged
#    by Caddy; the generated probe path names the service.
incus exec proxy -- tail -n 80 /opt/gbo/logs/caddy/access.log
incus exec proxy -- tail -n 80 /opt/gbo/logs/caddy/stderr.log

# 3. Replica health, one at a time (the path is `health_uri` in the file).
curl -fsS -o /dev/null -w '%{http_code}\n' https://<replica>/health

# 4. DNS: the RRset must carry every live address.
dig +short system.<platform-domain> @<authoritative-node>
# and the SOA serial must move when a record changes:
dig +short SOA <platform-domain> @<authoritative-node>

# 5. LiveKit: the readiness probe the component itself uses.
curl -k -fsS -o /dev/null -w '%{http_code}\n' https://<meet-host>:7880/
```

`200` on `/` means the node started, holds its TLS pair and reached the Redis
that coordinates rooms; a node that cannot reach Redis refuses to run, so a
`200` is enough for a load balancer to send joins to it.

## Recovery

1. **A dead replica.** Put it back into rotation by fixing the process, not by
   editing the proxy. Caddy re-adds it after `fail_duration` once its probe
   succeeds; nothing needs a reload.
2. **A bad generated file.** The old file is kept as `Caddyfile.prev-<epoch>` (or
   `.bak-<epoch>`, depending on which writer ran). Restore it, then
   `caddy validate` **before** a reload:

   ```bash
   incus exec proxy -- /opt/gbo/bin/caddy validate --adapter caddyfile \
     --config /opt/gbo/conf/Caddyfile
   incus exec proxy -- /opt/gbo/bin/caddy reload --adapter caddyfile \
     --config /opt/gbo/conf/Caddyfile
   ```

   A failed validation on a candidate file must leave the running config alone;
   a reload that fails keeps the previous one loaded.
3. **A DNS record for a removed node.** Bump the zone serial and let the
   secondaries transfer; the renderer does this when a replica leaves the set.
   A stale negative answer is bounded by the zone `TTL`.
4. **A media node.** Drain it before maintenance: it stops accepting new rooms
   and the others keep the rooms they already hold. After the restart, wait for
   the `/` probe to answer `200` before returning it to the balancer.

## Verification after recovery

```bash
# Every site, one request each: status and the absence of a 5xx body.
for host in system chat login alm; do
  printf '%s ' "$host"
  curl -s -o /dev/null -w '%{http_code}\n' "https://$host.<platform-domain>/health"
done

# Login exclusivity: the login host serves the form, the others redirect.
curl -s -o /dev/null -w '%{http_code}\n' "https://login.<platform-domain>/login"   # 200
curl -s -o /dev/null -w '%{http_code} %{redirect_url}\n' \
  "https://chat.<platform-domain>/signup"                                          # 308 -> login

# The whole edge config, offline, before the next deploy.
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin check-edge-configs -- --check
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin check-edge-configs -- --self-test
```

The gate above validates the committed fixtures `testdata/edge/Caddyfile.ha`,
`example.org.zone` and `meet-config.yaml` with the same structural checks the
renderers run, and with `caddy validate` / `named-checkzone` when those binaries
are installed.

## Failure modes this runbook exists for

| Failure | Behaviour today | What only a two-replica test can prove |
|---------|------------------|----------------------------------------|
| One botserver replica dies | Probe fails, replica is ejected, retry lands on the survivor | Time from process death to the first successful retry |
| A replica answers `5xx` but passes `/health` | `unhealthy_status` ejects it between probes | Whether `max_fails` is tight enough for the observed error rate |
| A Caddy replica restarts | The VIP moves traffic; the config is validated before reload | That the certificate is shared, so no divergent cert |
| A media node restarts | Its rooms end; Redis lets clients rejoin on another node | Room rejoin time, packet loss and jitter during the drain |
| A DNS node dies | The other authoritative node answers | That secondaries transferred before the loss |

## See also

- [Operations: on-call, SLOs and runbooks](./README.md)
- [Deploy and rollback](./runbook-deploy-rollback.md)
- [Restore PostgreSQL/OtterIO](./runbook-restore-backup.md)
- [Domains & Bot Subdomains](https://github.com/generalbots/botbook/blob/main/src/10-configuration-deployment/domains-and-subdomains.md)
- [Secrets Management](https://github.com/generalbots/botbook/blob/main/src/10-configuration-deployment/secrets-management.md)
