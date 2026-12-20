# Cloud seller and customer scope (#4225)

Cloud, Products, Billing and XRM share one typed commercial context. It
resolves the installation, seller provider, operating organization/branch,
customer organization/branch, relationship binding, authenticated actor and
requested operation before any scoped query runs. Seller identity is never
read from an e-mail address or a client-supplied organization id.

## Data model

Migration `6.9.100-saas-providers-and-accounts` adds:

- `saas_installations` with the per-installation `multi_seller_enabled`
  switch (default off);
- `saas_providers` with composite branch membership;
- `saas_customer_accounts` and `saas_customer_service_bindings` with one
  active seller per customer branch/service scope;
- `saas_commercial_record_links` carrying seller/account ownership beside
  historic `legal_issuer_org_id` and `historic_owner_org_id` columns;
- `saas_legacy_owner_mappings`, `saas_reconciliation_runs` and
  `saas_reconciliation_quarantine`.

Migration `6.10.10-commercial-scope-policies` enables row policies on the
commercial record links and service bindings. Scoped queries enter a
transaction-local `gb.commercial.*` context with
`set_config(..., true)` and clear pooled connection state afterwards.

## Reconciliation and feature switch

Platform administrators use the installation-scoped API:

- `GET /api/cloud/admin/installations/:id/ownership-summary` — read-only,
  redacted counts.
- `POST /api/cloud/admin/installations/:id/reconciliation/dry-run` — pure
  dry-run plan, no writes.
- `POST /api/cloud/admin/installations/:id/reconciliation/apply` — bounded
  idempotent batch that upserts links/quarantine rows and stores the checkpoint
  in `saas_reconciliation_runs`.
- `GET /api/cloud/admin/installations/:id/review-queue` and
  `POST .../quarantine/:quarantine_id/resolve` — permission-checked review
  queue.
- `GET|PUT /api/cloud/admin/installations/:id/feature-switch` — enabling
  requires a clear quarantine queue; disabling stops new seller writes while
  preserving mappings, links, audit entries, legal issuers and external ids.

Approved legacy owner mappings require an explicit superadmin subject and
reason. Ambiguous contacts, missing/orphan branches, conflicting mappings and
unapproved mappings stay quarantined, and seller writes are gated until the
queue is clear.

## Scoped surface and UI

`/api/cloud/commercial/records/:record_type` exposes list, count, search,
export, bulk-archive and job/event partition endpoints through the shared
resolver. Public storefront reads use only the published offer projection.

The Cloud dashboard includes the localized ownership check section
(`/cloud/partials/admin/ownership-summary`) backed by
`cloud-ownership-report.css` and `cloud-ownership-report.js`. Labels and
accessible names live in all ten locale catalogs under `cloud-ownership-*`
and `cloud-refresh-check`. Controls keep 44 px targets, visible focus, polite
live status announcements and responsive 360 px layout using `--id-*` tokens.

## Rollback

Disabling the per-installation switch never deletes ownership mappings,
quarantine rows, audit links or issuer columns. Existing customers remain
readable under their last verified account scope; new sales and provider
offer writes return `feature_disabled`. Historic invoices retain the legal issuer
captured on their commercial record link.
