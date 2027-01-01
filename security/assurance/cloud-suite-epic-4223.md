# Cloud and Suite epic assurance audit (#4223)

This is an offline assurance and evidence checklist for epic #4223 and its
children #4224–#4244. It records what the current working tree implements,
which source gaps remain, and which evidence is still required before any child
can close. It is not a roadmap; implementation plans stay in GitHub issues.
This audit was refreshed offline against the shared `ci-fast` worktree after the
storefront mount, signup shell, Home and additional-bot wiring landed. Source
checks below describe what is implemented; it is not a release or UAT sign-off,
and production still needs seeded multi-seller data and live browser/payment
evidence.

No real charges, production migrations or live customer data are part of this
checklist. Use synthetic providers, organizations, accounts and test-mode
settlement profiles only.

## Offline check

Run the Rust botcheck audit from the repository root:

```sh
cargo run --offline --locked --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin security-tools -- \
  cloud-epic-audit
```

Add `--strict` to treat every open wiring gap as a failure; use `--json` for
machine-readable output and `--root <path>` for another checkout.

## Child issue audit

| Issue | Source evidence in this worktree | Remaining gap or dependency | Evidence state |
|---|---|---|---|
| #4224 | Additive migration `6.9.100-saas-providers-and-accounts`; canonical tables in `botschema/src/commercial.rs`; pure registry policy and tests in `saas_provider_policy.rs` / `saas_provider_policy_tests.rs`; admin API routes, grants, domains, impact preview and audit payloads in `api/saas_providers*.rs` and `saas_provider_readiness.rs`. | No Cloud `SaaS providers` management page/JS and no admin HTMX fragment routes (for example `/cloud/partials/admin/eligible-organizations`). Domain verification is stored, but no verification workflow or screen is wired. The default-provider choice and multi-seller enablement need a protected operator action. Depends on #4225 for customer ownership context. | Offline tests only; no UI or persisted-state UAT. |
| #4225 | Typed commercial context and policy in `botbilling/src/commercial_*.rs`; Cloud adapters `commercial_scope.rs` and `commercial_record_scope.rs` with list/count/search/detail/mutate/bulk/export/notification/job/event endpoints; Products and XRM adapters; migration `6.10.10-commercial-scope-policies`; DB reconciliation/checkpoint/quarantine admin store and API routes; per-installation feature switch and redacted ownership-summary HTMX fragment; localized dashboard CSS/JS and `cloud-ownership-*` keys in all ten catalogs; finance role denied customer documents; BotBook page `cloud-multi-seller-scope.md`. | DB-backed migration/copy rehearsal, reused physical DB connection/two-seller persisted isolation, live browser accessibility/360px/zoom/theme evidence and deployed rollback evidence still require a running build and database. Depends on #4224. | Pure/static regression tests and fixture only; no live DB/browser UAT. |
| #4226 | Offer lifecycle, resolver, quote snapshots and projection invalidation in `botbilling/src/commerce/`; Products draft/preview/publish/retire API and tests in `botproducts/src/cloud_offers*.rs`; public projection cache in `botcloud/src/offer_projection.rs`. | Offer store is an in-memory `OnceLock<Mutex<CloudOfferStore>>`, not the database, and is separate from `saas_provider_offers` and `provider_offers`. Products Suite has no “Sell in Cloud” editor or preview/publish controls. Public storefront, quote and provider workspace paths must resolve one canonical published offer source. Depends on #4224 and #4225. | Pure store/API tests only; no persisted offer or browser price-change UAT. |
| #4227 | Migration `6.10.1-storefront-selection-context`; browser-bound signed selection/context logic and tests in `storefront_context.rs` / `storefront_context_tests.rs`; storefront routes mounted in `api::configure_cloud_api_routes` with public/RBAC/CSRF entries; `signup-storefront.js` seller/offer picker wired into `signup.html`; `storefront-context.js` loaded on signup and Cloud pages. | Production has no seeded opted-in sellers/published offers and `multi_seller_enabled` is still false, so the live multi-seller directory and partner link flow remain unverified. Depends on #4226 canonical published offers and #4224 provider registration. | Mounted route/source tests and `issue_4227_storefront_offline.js`; live seller/offer browser handoff pending. |
| #4228 | Active uncommitted work in `botui/ui/cloud/js/cloud-shell.js` and `cloud-shell.css` adds theme resolution, shared styles, workspace/provider context and an accessible drawer shell. | This work is being edited by another agent and is not verified. Paired Assistant/Cloud screenshots, the 22-page inventory, long localized labels, keyboard/focus behavior, dark/light, 200% zoom and 44 px targets are still pending. Do not treat the uncommitted shell change as delivered until its own tests and UAT exist. | In-progress source only; no visual or keyboard evidence. |
| #4229 | Standalone `signup-review.js`, `signup-review.css` and localized `signup-review-*` keys across all ten Login catalogs; `signup.html` now loads `signup-resume.js`, `signup-progress.js`, `signup-review.js` and `signup-storefront.js`. | Mobile review, language switch, interrupted-network retry and keyboard flow still need live browser evidence on one build. Depends on #4227. | Offline shell/source tests; no full signup browser UAT. |
| #4230 | `resume/` durable attempt/stage/rules/provision/store modules; signup resume API and login-cookie reconciliation; migration `6.9.71-signup-resume`; `signup-resume.js` and `signup-progress.js` loaded by `signup.html`. | Submit retry, lost response, second browser verification and single-effect checks still need end-to-end UAT against a running database. Depends on #4229 and #4241. | Module/offline progress tests; no persisted retry/resume UAT. |
| #4231 | `home_first_bot.rs` deterministic first/newest policy and loading shell; `/cloud/partials/home/bots` served; `cloud-home-first-bot.js`/`cloud-home-offer.js` and CSS; dashboard requests the fragment; `list_bots` selects `created_at`/default flags and returning clients sort deterministically. New-bot and create tiles stay side by side at phone width. | Live entitled/new-account, multi-organization switch, plan/role matrix and full accessibility/zoom evidence still need one verified build; production UAT was partial. Depends on #4232. | In-tree JS/Rust policy tests pass; live new-account UAT pending. |
| #4232 | `bot_create/` quota, placement, provisioning, fragment and API modules; migration `6.9.100-cloud-bot-provisions`; `/api/cloud/bots/*` and `/cloud/partials/bots/*` routes authenticated for Cloud/Suite sessions; `dashboard.html` includes `#bot-sheet`, `cloud-bot-create.js` and `cloud-bot-create-dashboard.js`; draft restoration and quota/error fragments covered offline. | Entitled second-bot provisioning, concurrent last-slot reservation, interrupted-copy retry and `/ws/free-router` unrelated; browser UAT with an eligible workspace still pending. Depends on #4231 and commercial quota resolution from #4225. | Module/offline JS tests; live provisioning pending. |
| #4233 | Server-priced `quote_service.rs`, `quote_api.rs`, `quote_checkout.rs`, settlement profiles/registry, order/quote/invoice binding checks and tests in `checkout_order_binding*`; quote routes registered; migration `7.2.6-quote-order-authority` adds durable `cloud_quote_revisions` and `cloud_orders`; checkout/webhook binding rehydrates quote history and orders from PostgreSQL on restarts; offline restore tests and ignored DB roundtrip test in `quote_service_tests.rs`. | `CloudOfferStore` still resolves offers from process memory rather than durable rows, and the ignored PostgreSQL roundtrip test plus real restart/browser checkout and test-mode settlement UAT have not been run against a live migrated database. Depends on #4226 and #4234. | Offline service/JS tests only; ignored DB test and live restart/settlement UAT pending. |
| #4234 | Seller/subscription-scoped webhook reconciliation modules, processor mapping, invoice repository, refunds and renewal/failure handling in `webhook/`; pure reconciliation tests and flow tests. | Test-mode payment reconciliation, failed-event replay, refund totals and issuer/currency matching need a real event harness and persisted processor mapping evidence. Existing legacy invoice rows still need reconciliation review. Depends on #4233. | Pure rules/flow tests only; no processor test-mode evidence. |
| #4235 | Standard/shared alias policy, trial eligibility, mutation, idempotency ledger and tests in `botbilling/src/plans/upgrade*.rs`; billing UI upgrade handler uses the decision. | In-place Free → Standard browser flow, preserving existing `shared` subscriptions/invoices, stale-revision conflict and payment-declined recovery remain unverified. The Cloud UI must consistently show Standard while persisting `shared`. Depends on #4226 and #4233. | Pure policy tests only; no upgrade UAT. |
| #4236 | Private Cloud quote-request and deployment models/stores/APIs in `quote_request*`, `private_cloud_deployment*`, migration `6.9.101-private-cloud-quote-delivery`; API routes registered; `private-cloud-delivery.js` client module. | `private-cloud-delivery.js` and the quote-request/deployment routes are not referenced by any Cloud page. Inquiry, provider-managed deployment and customer-managed installation screens are not wired. Depends on #4233 and #4238. | Module tests only; no quote/deployment UAT. |
| #4237 | Workspace migration engine steps, planning, rehearsal, cutover, rollback, manifest/inventory, recovery and audit modules plus APIs in `workspace_migration/`; migration `6.9.102-cloud-workspace-migrations`; routes registered. | No Cloud UI drives plan/review/approve/cutover/rollback. Real rehearsal with two organizations, versioned files, XRM, roles and scheduled jobs, plus restore/rollback evidence and explicit approval, is still required. Never run this against production as epic evidence. Depends on #4236 and #4238. | Pure engine tests only; no migration rehearsal evidence. |
| #4238 | Durable outbox table/rules, deduplicating enqueue, projection worker and XRM guard in `integration/commercial_events.rs`, `commercial_projection.rs`, `commercial_rules.rs`, `botxrm/src/commercial_isolation.rs`. | Signup, checkout, quote and webhook paths do not call `enqueue_event_inner`/the projection runner; outbox producers are only exercised by module tests. No account activity timeline deep links are wired in XRM UI. Consent, mapping-missing review items and replay recovery need UAT. Depends on #4227, #4230, #4233, #4234 and #4236. | Pure rule tests only; no outbox/projection integration evidence. |
| #4239 | Provider workspace authz, overview, customers, products, billing, settings, grants, handoff and routes in `provider_workspace/`; `xrm-provider-workspace.js` and offline test asset; Cloud shell provider context in progress. | `xrm-provider-workspace.js` is not loaded by XRM HTML/loader, and no Cloud provider console page is wired. Role matrix, A→B in-flight cancellation, handoff reauthorization and server-side grant revocation need browser/API evidence. Provider workspace tables (`provider_offers`, `provider_commercial_*`) must be reconciled with the main commercial registry and offer model. Depends on #4224, #4225, #4226, #4234 and #4238. | Handler/module tests only; no role or browser UAT. |
| #4240 | AI subscription offers, packs, quotes, subscriptions, overage consent, durable usage ledger/allocation, verified top-up, adjustments, provider summary, Vault key ownership, persistent AI meters and API routes; migration `6.9.100-ai-subscriptions`; Cloud AI usage panel wired in `cloud-ai-usage.js` with customer-read contract tests. | Hosted inference middleware does not call subscription reserve/settle/release yet; two-seller rate changes, concurrent final-unit requests, rollover and refund reconciliation still need database/browser evidence. Depends on #4226, #4234, #4239 and #4655. | Store/API/database and Cloud panel offline tests; inference/reserve-settle evidence pending. |
| #4241 | Commit `12f8674` wires Login/Cloud fragment proxies, allowed query preservation, public/protected route policy, local asset MIME and cross-origin redirects in `botui/src/ui_server/{cloud,proxy,local_static,mod}.rs`; offline route tests. | Staging route matrix, verified partner deep link, existing-session return, transient proxy failure and the original Cloud connection-reset symptom still need human/browser evidence. Do not claim the production reset is explained. Depends on #4228, #4227 and #4229 for live pages. | Committed source plus offline tests; no staging matrix. |
| #4242 | Docs selection/article/inline-command modules and `issue_4242_docs_selection_commands_offline.js` exist in the worktree; existing docs modules are being edited by other agents. | The new UI test is not ported into the Rust botcheck catalog; paragraph selection, progressive Ctrl+A, inline commands, keyboard/touch and locale UAT remain pending. Suite work, independent of Cloud commerce. | Offline JS asset only; no browser UAT. |
| #4243 | Desktop window system-menu fix is in the dirty Suite desktop files and the issue carries `committed`; source is shared with active Suite agents. | Reproduce double-click close behavior in the desktop shell with mouse and touch emulation and verify only the intended window state changes. Suite work, independent of Cloud commerce. | Source/UAT pending; avoid editing shared dirty files. |
| #4244 | Settings → Sample workday flow issue carries `committed`; sample templates/data live in Settings assets with active Suite changes. | Full signed-in workday across 71 apps, 10 industries and 10 languages, including test colleagues and locale switching, is still the required acceptance evidence. Suite work, independent of Cloud commerce. | UAT pending; no epic evidence attached. |

## Epic acceptance evidence

All six scenarios from #4223 remain pending on one build. Attach redacted
evidence to each child before closure.

| Scenario | Pass condition | Status |
|---|---|---|
| Four synthetic sellers | Four providers with one operating org each, same product codes, two Standard prices, overlapping customer names/email; only seller B's newly eligible quotes change. | Pending; generated policy tests exist, registry/admin UI and persisted quote flow missing. |
| Directory/partner/neutral signup | Verified seller and offer agree through link, reload, locale change, second browser and retry; one account binding, one bot, one intended commercial effect. | Pending; storefront API not mounted and signup UI modules not loaded. |
| Products price change | B changes 699 → 799 minor units; B's new quote is 799, accepted quote stays 699, A stays 399; caches/invalidations scoped per provider. | Pending; pure cache/store tests exist, Products UI and DB persistence missing. |
| Upgrade and Private Cloud | Free → Standard in place preserves data; Private Cloud quote, failed provision and retry succeed with rollback evidence. | Pending; upgrade/deployment engines exist, UI wiring and rehearsal evidence missing. |
| Provider timeline and reconciliation | One customer timeline and one reconciled sale in the correct provider Suite; no customer private workspace access implied. | Pending; outbox producers and workspace UI not wired. |
| Device and isolation evidence | Phone/desktop UX, test-mode payment reconciliation, migration rehearsal and redacted tenant-isolation results on one build; no real charges or production migrations. | Pending; no screenshots, test settlement profile or isolation capture attached. |

## Cross-execution dependencies

1. Resolve the one canonical seller/ownership context (#4224/#4225) and the one
   canonical published offer source (#4226) before wiring storefront, quote,
   provider workspace and AI screens.
2. Wire offer persistence and Products publication (#4226), then mount the
   storefront handlers and load its browser controller (#4227) through the
   verified Login/Cloud routing (#4241).
3. Wire signup review/resume, first-bot Home and + bot creation (#4229–#4232),
   including enriching `list_bots` with deterministic first/new identity.
4. Wire durable quote/order/invoice binding and webhook reconciliation
   (#4233/#4234), then Standard upgrade, Private Cloud and migration screens
   (#4235–#4237).
5. Wire commercial outbox producers and provider workspace UI/handoffs
   (#4238/#4239), then AI allowance UI and inference reserve/settle/release
   (#4240).
6. Finish the Cloud shell (#4228) and attach paired device, keyboard, locale,
   theme, payment test-mode, migration and isolation evidence on one build
   before closing any child.
