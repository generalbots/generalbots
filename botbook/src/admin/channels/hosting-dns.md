# Hosting, DNS, and MDA Integration 🟡 BETA

Domain provisioning uses the `botdomains` registrar adapters, while the running stack is created as Incus instances with TLS terminated at the proxy.

![The Admin guide path: hosting and DNS belong to Admin.](../../assets/guides/admin-map.svg)

## When to use

- Provisioning a domain and its DNS records for a new deployment.
- Choosing a registrar adapter and understanding what it can safely change.
- Deploying the stack on a single Linux host and terminating TLS in front of it.

## Before you start

| Check | Requirement |
|---|---|
| Container layer | Incus only. `lxc` and `lxd` are not substitutes (root `AGENTS.md`). |
| Ports | API `8080`, suite `3000`, cloud `4000`, login `5000` (root `AGENTS.md`). |
| Registrar credentials | Kept in Vault; a deployment supplies account id, client IP or zone as options. |
| Versions | Component versions come from `botserver/3rdparty.toml`, not from prose. |
| Authority | `botserver/crates/botdomains/src/` for adapters and `botserver/src/main_module/` for deployment. |

## Steps

1. Select a registrar from the adapter registry. Names are resolved in `botdomains/src/registry.rs`: `porkbun`, `dynadot`, `namecheap`, `cloudflare` and `desec`. An unknown name returns no adapter.

| Adapter | Extra deployment configuration |
|---|---|
| `porkbun`, `dynadot` | none required by the registry |
| `namecheap` | a registered egress client IP for production; sandbox otherwise |
| `cloudflare` | an account id |
| `desec` | a zone name |

2. Keep Namecheap's zone-replace hazard in mind: `domains.dns.setHosts` replaces the **entire** zone, and there is no per-record create/update/delete. The adapter reads the current zone, computes an explicit diff and refuses a change that would delete records. Never treat a single-record edit as safe at this registrar.

3. Supply deployment-specific values through the configured-registrar path, using environment variables or configuration — never a literal address in a page or a script.

4. Deploy the server stack as Incus instances on the host. Use `incus` for instance creation, resource limits, port proxy devices and snapshots; keep data on host mounts so deleting an instance does not delete the data directory.

5. Terminate TLS at the proxy in front of the API. Validate its configuration before reloading it; a status code alone does not prove the right site was served.

6. Configure mail delivery with the bundled Stalwart service, or an external SMTP/IMAP account whose credentials live in Vault. Publish the provider's DNS records for the sending domain and verify them at the provider.

7. Select an LLM provider and an object-storage backend as described in [LLM Providers](./llm-providers.md) and [Storage Services](./storage.md).

## Verify

| Check | Expected result |
|---|---|
| Registrar lookup | `registrar_for_name` returns an adapter for the chosen name. |
| DNS change | Only intended records changed; the Namecheap diff did not delete a record. |
| Instance state | `incus list` shows each component running. |
| API health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` → `200`. |
| TLS | The proxy validates and serves the expected site, not the fallback page. |
| Mail | A test message is accepted and its DNS records verify at the provider. |

## Roll back

1. Restore the previous DNS zone from the registrar's own history; re-check that no record was silently dropped.
2. Revert to the previous Incus snapshot by copying it to a new instance and swapping names. Incus has no in-place restore for a running instance. Keep backups outside the repository.
3. Restore the previous proxy configuration, validate it, then reload.
4. Re-run the Verify table. If a credential was exposed, rotate it at the provider.

Installation prerequisites are in [Installation](../../desktop/getting-started/installation.md); channel registration is in [Channel Integrations](./channels.md) and identity in [Directory Services](./directory.md).

## Related

- [Installation](../../desktop/getting-started/installation.md) — local stack setup.
- [Channel Integrations](./channels.md) — registering the inbound routes.
- [Directory Services](./directory.md) — identity provider configuration.
- [LLM Providers](./llm-providers.md) — model provider selection.
- [Storage Services](./storage.md) — object storage backends.
