# Domains & Bot Subdomains

Route a hostname to the correct service with Caddy, using hostnames and environment variables rather than internal addresses.

*Admin guide · domain routing runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| Adding a site or bot host, after a 404 or wrong title | Caddy config access, DNS control | Edit config, validate, reload, compare titles | Correct page served for the host | Restore the previous Caddy config |

## When to use

Use this runbook when a new hostname must reach a service, or when a site returns the home page for every path.

## Before you start

- Service endpoints are fixed by the repository `AGENTS.md`: suite on 3000, cloud on 4000, login on 5000 and API on 8080. Only the login surface serves sign-in; cloud redirects `/login` and `/signup` to the login host.
- Live hostnames and routing are defined in Caddy's site blocks in `/opt/gbo/conf/config` inside the `proxy` container. Never record an internal IP in documentation or configuration.
- A bot's context comes from the host header in suite mode; test a bot on its own platform host, not with a query parameter on another bot's host.
- Caddy ends its site block with `try_files {path} {path}/ /index.html`, so a missing page returns the home page with status `200`.

## Steps

```bash
# 1. Take a copy of the current Caddy config before editing.
sudo incus exec proxy -- cp /opt/gbo/conf/config /tmp/config.pre-change

# 2. Edit the site block inside the proxy container, using hostnames.
sudo incus exec proxy -- vi /opt/gbo/conf/config

# 3. ALWAYS validate before reload.
sudo incus exec proxy -- /opt/gbo/bin/caddy validate --adapter caddyfile --config /opt/gbo/conf/config
sudo incus exec proxy -- /opt/gbo/bin/caddy reload --adapter caddyfile --config /opt/gbo/conf/config

# 4. Verify the page you requested is the page you got.
curl -s https://<host>/<page> | grep -o '<title>[^<]*</title>'
curl -s https://docs.generalbots.org/ | sha256sum
```

## Platform Subdomain Mode

A bot is addressed as a subdomain of the platform host; the shell derives the bot name from the Host header. Add the DNS record and the Caddy site block together, then verify on that host.

### Self-hosting DNS setup

CoreDNS serves zones from `/opt/gbo/data/<domain>.zone` in the `dns` container. Test resolution by querying the DNS container with `dig`, then confirm routing with `curl` on the hostname.

## Custom Domain Mode

### Database

A custom domain is recorded for the tenant; read the current field names from the source before writing a row.

### API

The public entry point stays the same service; Caddy maps the host to it. Do not expose the API process directly on a new port.

## Resolution Order

DNS resolves the hostname → Caddy selects the site block by host → the request is proxied to the documented service endpoint → the bot context comes from the host header. A failure at any step can look like a `200` home page, so always compare the title or checksum.

## Verify

| Check | Command / surface | Pass condition |
|---|---|---|
| DNS | `dig @<dns-host> <host>` | resolves to the intended host |
| Config | `caddy validate` | exit `0` |
| Page identity | `<title>` comparison | requested page, not the fallback |
| Checksum | deployed vs built `sha256sum` | identical bytes |
| Sign-in | login host | login served only there |

## Roll back

🔴 Push the copied `/tmp/config.pre-change` back into the `proxy` container, validate, then reload. Never leave an unvalidated config in place; a wrong vhost can take the whole site down with a Caddy 404 that a status-code-only check would accept.

## Related

- [Admin guide](../admin/index.md)
- [Operations runbooks](./operations/README.md)
- [Security chapter](../09-security/README.md)
- [OtterIO storage](./otterio.md)
