# Chapter 9: Security 🟡 BETA

Secure a General Bots deployment by verifying the controls the code enforces, then recording the evidence.

![The admin operating loop](../assets/guides/admin-map.svg)

## Overview

Security is a set of code contracts plus operator procedures, not a single switch. The repository `AGENTS.md` fixes the rules that cannot be improvised: no panics in production, `SafeCommand` for process execution, `log_and_sanitize` for error responses, `sql_guard` for identifiers, CSRF on state-changing endpoints and a fixed set of response headers. Rate-limit defaults are 100 req/s general, 10 req/s auth and 50 req/s API per token, implemented with `governor`.

| Contract | Authority | Operator check |
|---|---|---|
| Headers on every response | repository `AGENTS.md` (IMP-09) | `curl -sI http://localhost:8080/health` |
| CSRF on POST/PUT/DELETE/PATCH | repository `AGENTS.md` (IMP-08) | Bearer-token API endpoints are exempt |
| Rate limits | repository `AGENTS.md` (IMP-07) | 100 / 10 / 50 req/s |
| Tenant scoping | [multi-tenant isolation](./multi-tenant-isolation.md) | no cross-tenant read |
| Secrets in Vault | [secrets management](../10-configuration-deployment/secrets-management.md) | no secret in `.env` |
| Dependency audit | `cargo audit` (IMP-10) | no unpatched critical advisory |

## In This Chapter

| Runbook | Use when |
|---|---|
| [Initial setup](./initial-setup.md) | creating the first administrator |
| [User auth](./user-auth.md) | verifying login, tokens and TOTP |
| [Password security](./password-security.md) | confirming the directory service owns passwords |
| [API endpoints](./api-endpoints.md) | checking auth and exposure of routes |
| [Bot authentication](./bot-auth.md) | checking bot identity and data isolation |
| [Security features](./security-features.md) | reviewing the implemented feature flags |
| [Browser policy](./browser-policy.md) | reviewing browser task budgets |
| [Input guardrails](./input-guardrails.md) | checking SSRF, DLP, injection and file guards |
| [Security policy](./security-policy.md) | recording organisational policy |
| [Incident response](./incident-response.md) | handling and authorising publication |
| [RBAC overview](./rbac-overview.md) | choosing a role model |
| [Permissions matrix](./permissions-matrix.md) | reading the effective permission set |
| [RBAC configuration](./rbac-configuration.md) | applying roles and groups |
| [Organizations](./organizations.md) | managing tenants and members |
| [KB permissions](./kb-permissions.md) | scoping knowledge-base folders |
| [Multi-tenant isolation](./multi-tenant-isolation.md) | proving tenant separation |
| [Security matrix](./security-matrix.md) | reading the code-level control map |
| [System limits](./system-limits.md) | reading enforced resource limits |

The advisory-programme pages in this chapter ([immutable bulletin mirrors](./immutable-bulletin-mirrors.md), [offline bundle](./offline-advisory-bundle.md), [advisory feeds](./advisory-feeds-osv-nvd.md), [subscriptions](./advisory-subscriptions.md), [CVE strategy](./cve-issuance-strategy.md), [production verification](./production-verification.md) and the [pentest results](./production-pentest-results.md)) record publication authority and dated evidence. Treat a dated result as evidence for that date, not as a permanent guarantee.

## Quick Links

Start with [security features](./security-features.md) for what exists, [security matrix](./security-matrix.md) for where checks happen, and [production verification](./production-verification.md) for how to reproduce the checks. Change nothing until [secrets management](../10-configuration-deployment/secrets-management.md) and the [operations runbooks](../10-configuration-deployment/operations/README.md) have been read.

## Best Practices

- Verify against the running service and the source; do not infer a control from a page title.
- Keep credentials in Vault and token or unseal key files under `/tmp`; the `.env` file holds only `VAULT_*` variables.
- Use hostnames and environment variables, never internal IP addresses.
- Re-run the verification table after every change and record the evidence with [incident response](./incident-response.md).
- Share, revoke, transfer, comment and version events are appended to the collaboration ledger. Document permission changes are owner-only: revoke and ownership transfer are owner-only operations. The transfer route updates the ACL and the audit row but is metadata-only today — document bytes and sidecar comments/versions stay in the previous owner's namespace.

## Related

- [Admin guide](../admin/index.md)
- [Incident response](./incident-response.md)
- [RBAC design](./rbac-design.md)
- [Role-based tools](./role-based-tools.md)
- [SOC 2 compliance](./soc2-compliance.md)
- [Billing](../12-ecosystem-reference/billing.md)
- [Peer network](../13-ai-os/peer-network.md)
