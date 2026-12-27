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

## SaaS provider administration (#4224)

Platform superadmins register and manage sellers from the Cloud
`/saas-providers` page and `/api/cloud/admin/saas-providers`. Every admin route
requires a verified platform superadmin; a missing, forged or non-admin token
receives `403` with `Platform superadmin access is required.` The Cloud sidebar
link appears only after its admin probe succeeds, and the page hides its admin
area when denied. Labels and accessible names use the `cloud-saas-providers-*`
keys present in all ten locale catalogs.

The page lists providers and exposes the admin API:

- `GET|POST /api/cloud/admin/saas-providers`, `GET .../search` and
  `GET .../eligible-organizations` — list/create providers and search the
  organization/branch picker. New providers start as draft or active, and a new
  provider is draft by default (`Save draft` is safe by default). Eligible
  organizations exclude active seller organizations and upstream compute/LLM
  providers, and list their active branches; the same picker is used for a
  transfer target.
- `GET|PUT /api/cloud/admin/saas-providers/:provider_id` — read or update name,
  slug, status, settlement status, offers flag or installation default with
  `expected_revision`. A stale revision returns `409` with the current revision,
  current record and a field-by-field current/proposed diff, which the page
  displays. Ordinary updates reject an operating organization or branch change;
  that requires the separate transfer route.
- `POST .../:provider_id/transfer` — audited operating-organization and
  commercial-branch transfer with `expected_revision` and a reason. The target
  organization and branch must belong together in the same installation, an
  active provider cannot move onto an organization that already has an active
  provider, and upstream providers cannot act as a seller. The audit entry
  records the previous and new organization/branch.
- `GET .../:provider_id/impact?action=pause|retire` — read-only preview of
  pausing or retiring (the only accepted actions). It reports whether new sales
  stop, existing access is preserved, contracts are reassigned (never), active
  customer accounts, active service bindings, existing invoices preserved, and
  currency totals. Pausing or retiring through `PUT` requires
  `confirm_impact: true` after the preview; without it the API returns `409
  impact_confirmation_required` with the preview. Pausing requires a reason;
  retiring requires both a reason and a resolved customer disposition.
- `POST .../:provider_id/domains` — add, verify or revoke a custom domain host.
  The host must be a bare lowercase hostname (no scheme, port, path, wildcard or
  IP suffix); verifying and revoking together is refused, and only one provider
  may hold an active verified host (`409` domain conflict). The page lists each
  domain as Verified, Pending verification or Revoked.
- `POST .../:provider_id/grants` and
  `DELETE .../:provider_id/grants/:grant_id` — grant or revoke delegated
  operator/admin access, with an audit entry.

Provider statuses are **Draft**, **Active**, **Paused** and **Retired**;
allowed transitions are draft to active/retired, active to paused/retired, and
paused to active/retired. Slugs are normalized to lowercase letters, digits and
hyphens (1–120 characters); reserved platform slugs and upstream compute/LLM
providers are refused. A duplicate slug in the installation or a second active
provider for the same operating organization returns `409`. Only an active
provider can be the installation default, guarded by the installation revision.

Provider sale readiness is projected from the real published offer rows,
verified active domains and settlement status, not from the denormalized
`offers_published` flag. A provider is `Offer ready` only when it is active and
at least one published offer is sale-ready. A published offer requires an
active provider, a published offer, a verified non-revoked delivery host (or an
available platform URL when it has no custom host), and configured settlement
when its price is greater than zero. Missing requirements are exposed per
provider and per offer (`offer_not_published`, `domain_unverified`,
`settlement_unconfigured`, `provider_not_active`, `provider_paused`,
`provider_retired`) and rendered with **Offer ready** / **Offer not ready**
badges, offer prices, delivery hosts and the preview storefront link
`/cloud/store?seller=<slug>`. The page also shows the empty-provider state and
the superadmin-denied state.

Sellers manage offers through `/api/cloud/provider/offers` (`GET|POST`,
`PUT /api/cloud/provider/offers/:offer_id` and
`POST /api/cloud/provider/offers/:offer_id/publish`) under the shared
commercial resolver; seller writes require the multi-seller gate to be enabled.
Offers start as drafts, and publishing (or changing status to published)
validates provider, domain and settlement readiness. Successful offer changes
synchronize `saas_providers.offers_published` from the actual published offers.

## Partner plan quota policies (#4655)

Partner offers that declare a structured `quota_policy` in
`provider_offers.requirements` are validated by
`botserver/crates/botbilling/src/partner_quota/` before publication. The policy
covers storage bytes, bots, users, apps, KB documents, daily messages/API
calls/emails/builds, hourly uploads, daily/monthly LLM tokens and spend,
throughput/minute, concurrency, and the reset period/timezone. `QuotaPolicy`
is also derived from the platform catalog plans, so platform and partner plans
share one shape.

Platform safety ceilings are separate from partner limits
(`partner_quota/ceilings.rs`). The default finite ceilings cover cell/storage,
model-token/spend and concurrency capacity; a policy above them is rejected
unless an operator-approved tier override (`enterprise`) is attached. Partner
publish requests cannot embed an operator override. Publication in
`botserver/crates/botcloud/src/provider_workspace/products.rs` seals the
canonical policy and SHA-256 into the immutable offer revision row, records
the policy hash in the `offer_revision_publish` audit entry, and returns the
structured policy in the offer list response.

Activating a provider offer revision pins its exact snapshot to the customer
contract through `provider_commercial_links`
(`link_kind = 'contract_quota_snapshot'`, `metadata` = sealed snapshot) in
`botserver/crates/botcloud/src/partner_plan/activation.rs`. The pin verifies
the contract's customer organization/branch and the offer revision's provider
organization/branch and policy hash; repeating the same pin is idempotent and
a different snapshot for the same contract is refused. Later partner revisions
do not change already pinned customers.

Runtime quota resolution (`botbilling/src/quotas/plan_resolution.rs`) consults
the unified resolver in precedence order: active contract pinned snapshot,
contract offer-revision reference, then the platform catalog plan. Partner
policies are clamped to the effective ceiling tier; unknown, ambiguous or
cross-provider/cross-branch policies fail closed. Platform Free/Standard/Private
Cloud contracts without a pinned partner snapshot continue through the existing
catalog path. `botserver/crates/botproducts/src/partner_plan/` binds the same
immutable snapshot to Products-owned commerce offer revisions. Deterministic,
tenant/branch-scoped fixtures live in `botbilling/src/partner_quota/fixture.rs`
and seed revisions and contract pins idempotently.

## Rollback

Disabling the per-installation switch never deletes ownership mappings,
quarantine rows, audit links or issuer columns. Existing customers remain
readable under their last verified account scope; new sales and provider
offer writes return `feature_disabled`. Historic invoices retain the legal issuer
captured on their commercial record link.
