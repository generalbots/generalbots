# Multi-Tenant Data Isolation 🟢 STABLE

Prove that every CRUD path resolves the tenant from a verified source and that no client-supplied value can widen a query.

*Admin guide · tenant isolation verification runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| Adding a data app, after a route change, during a tenant audit | Running server, two test tenants | Inspect the resolver, query scoped rows | No cross-tenant read or write | Revert the handler and redeploy |

## When to use

Use this runbook before a new data app is accepted, when an object-level access bug is reported, or when an audit asks for evidence that tenants cannot read each other.

## Before you start

- Tenant identity is resolved from a verified source; a client-supplied tenant value is never trusted. The resolver verifies a signature before reading a claim.
- Every CRUD path carries the scope predicate. Writes do not silently fall back to a default branch, and object-storage namespaces carry the verified owner.
- The mechanical gates are described in [security features](./security-features.md#mechanical-gates-in-ci); this page is the operator-side proof.
- Use two test tenants with distinguishable data. Never point a probe at production tenant data.

## Steps

```bash
# 1. Inspect the resolver and confirm signature verification precedes the claim.
grep -RIn "resolve.*tenant\|verify.*signature\|branch_id" botserver/src botserver/crates \
  --include='*.rs' | head -40

# 2. List the bots and their owning scopes.
psql -h localhost -U postgres -d botserver -c \
  "SELECT id, name, org_id, branch_id FROM bots ORDER BY name;"

# 3. In a test tenant session, ask for an object id owned by the other tenant.
#    The request must be refused (404/403), not return a row.

# 4. Repeat for a write: the other tenant's id must not be updated.
psql -h localhost -U postgres -d botserver -c \
  "SELECT id, org_id FROM <table> WHERE id = '<other-tenant-object-id>';"
```

## Tenancy Model

A bucket tree (`.gborg` → `.gbai`) is materialised into bots; the server resolves the acting tenant from the verified identity and scopes each query. Suite mode has a default branch for reads, but writes never fall back to it.

## The Canonical Resolver

### The resolver verifies the signature before reading a claim

A token is verified before any tenant claim in it is used. An unverified claim is not a scope.

### One verifier for the whole tree

There is one verification path for the whole repository; a second, weaker verifier would create an inconsistent scope and is a defect.

### Fallback rule

When no verified tenant can be resolved, the request is refused. It is not routed to a default branch for a write.

## Never trust client-supplied tenant

A query parameter or request body that names a tenant is input, not authority. Every handler must derive the scope from the session or token.

## Suite-mode default branch

Reads may use the suite default branch where the code permits it. Writes never fall back to the default branch, and object keys carry the verified owner.

## Covered Apps

Check each data app independently: CRM by-id endpoints, Drive and KB folders, Slides and Paper persistence, and the collaboration socket. A gate on one app does not cover the others.

## Adding a New Data App: Checklist

| Check | Pass condition |
|---|---|
| Scope predicate | `org_id` / `branch_id` on every read and write |
| Object-level check | by-id access authorised against the verified owner |
| Object keys | storage prefixes carry the owner |
| Verifier | uses the one canonical resolver |
| Fallback | no default-branch write |
| Test | cross-tenant read and write both refused |

## Verify

| Check | Command / surface | Pass condition |
|---|---|---|
| Resolver | source grep | signature check precedes claim use |
| Read isolation | cross-tenant object request | refused |
| Write isolation | cross-tenant update | no row changed |
| Object storage | bucket prefix | verified owner present in the key |
| Mechanical gates | [security features](./security-features.md#mechanical-gates-in-ci) | gate present in CI |

## Roll back

🔴 Revert the handler or mapping through version control and redeploy with the [deploy runbook](../10-configuration-deployment/operations/runbook-deploy-rollback.md). A confirmed cross-tenant read is an incident: follow [incident response](./incident-response.md) and keep the probe evidence under `/tmp`.

## Related

- [Security features](./security-features.md)
- [Security matrix](./security-matrix.md)
- [RBAC overview](./rbac-overview.md)
- [Organization multi-tenancy](./organizations.md)
- [Endpoint checklist](./endpoint-checklist.md)

