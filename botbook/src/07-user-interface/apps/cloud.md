# Cloud Home

When you switch workspaces or return to a cached Home page, Cloud refreshes your bot list and plan. Earlier replies cannot replace the new list. Wait for the current tiles before choosing **Open chat**.

A paused bot stays visible on Home with a **Paused** badge. Open chat and Copy link are unavailable until the bot is active again.

Home lists the signup/default bot first as the current bot and marks the newest additional bot as **New**. The server returns that deterministic order and role set, so the first and second bot keep their tiles after a refresh or when the response order changes. Selecting another workspace shows only bots whose organization matches that workspace; the Standard invitation appears only for one verified Free workspace and stays hidden on ambiguous organization lists or the administrator overview.

Choose **New bot** on the Home page to open the creation dialog. Cloud uses your signed-in organization to find the destination. Owners and administrators can create bots when the plan has room. If you lack permission, ask a workspace owner or administrator. Pending bots count toward the limit. For a partner contract, Cloud uses the bot allowance saved with your offer revision. If the plan is full, compare plans when that option is available or contact your provider. Check the destination workspace, name, template and allowance before submitting. Press **Escape** or choose **Cancel** to return to the tile without creating a bot. When session storage is available, reopening the dialog in the same tab restores the draft for that workspace.

Home shows the setup status while a bot is being prepared or if setup fails.
Open chat becomes available when the bot is ready and active. Only a public
bot offers **Copy link**. If setup fails, read the recovery message before
retrying. A dashboard return link opens Home. Press Enter on **New bot** to
open the dialog without leaving Home.

Members need a workspace branch to list organizations. Only platform
administrators can list every organization. The Standard invitation appears
for a single verified Free workspace and stays hidden on the administrator
overview.

**Compare Standard** shows the terms your provider has published. Opening
the comparison does not start a trial or change your subscription. If Cloud
cannot identify one matching active or trial subscription, it leaves the
plan unchanged. Check the workspace and ask your provider to confirm the
subscription before trying again.

Confirming **Upgrade to Standard** first creates a server-priced quote from
the selected seller's published offer revision. The quote records the seller,
offer revision, plan/SKU, monthly or yearly term, currency, amount and expiry
in PostgreSQL; Cloud ignores browser-supplied prices or expiry hints, and an
expired or mismatched quote is refused. A trial starts only after a recorded
trial voucher exists for that quote. A paid upgrade becomes active only after
a recorded payment settlement confirms the quoted amount and currency; a
declined or missing settlement leaves the previous plan active. Retrying the
same upgrade with the same idempotency key in the same workspace replays the
stored receipt even after a server restart, while reusing that key for another
subscription is refused. Only the selected subscription moves to Standard:
existing Standard subscriptions, other subscriptions, bots, Drive data,
invoices and quotas stay unchanged. The upgrade request requires a verified
signed-in workspace session and the normal CSRF protection. If the server
refuses activation with HTTP 402 `payment_required` because the quote has no
recorded payment settlement yet, Cloud keeps the previous plan active and
offers a direct link to checkout for that quote; paying checkout does not
silently change another subscription.

Choose **Stay on Free** to dismiss the invitation. Cloud can remember that
choice in this browser when it can identify your account, organization and
the published offer revision. A different offer or a new revision can appear
again. If Cloud cannot confirm a single monthly price, open **Compare Standard**
to check the terms.

The **Users** meter shows the number of users in the organization and the
plan’s seat limit. A dash means Cloud has no confirmed figure to display.
**Unlimited** means the plan explicitly has no cap for that resource.

## Provider support access

In the provider workspace, Support staff can find a customer, check service
health and retry synchronization with a reason. A sync retry does not repeat
a payment. Commercial totals, invoices, quotes, contact details, documents,
usage and audit history stay hidden. Administrators must choose a different
role for staff who need additional permissions.

## Published offers and checkout handoff

The Offers page lists only published Products revisions. Select **Subscribe**
on the card for the intended seller. The checkout link keeps that seller and
revision even when another seller publishes the same offer code. An empty
catalog means no published offers are available, and a loading error appears
separately. The seller directory, signup offer picker, quote resolver and
provider workspace read that same published Products revision instead of a
separate storefront offer catalog.

Signup keeps the chosen seller when a pinned offer is unavailable and shows
that seller's current offers so you can choose another offer without silently
switching sellers. Cloud rechecks the browser-bound seller and offer selection
when signup starts and again before verification creates the customer
workspace or invoice. A stale, expired or conflicting selection is rejected
for review.

## AI usage

Open the Model Browser to review AI subscription usage for the current
workspace. Each available subscription shows its allowance, prepaid balance,
reset time and next charge type. Usage and hard caps are separate. A failed
lookup leaves the affected subscription unavailable. Only the subscribed customer's branch can view its balance and key ownership. Sellers see their own usage summary.

Hosted model calls on a bot with an active provider-sold AI subscription
reserve their estimated token units in the AI subscription ledger before the
provider request. A completed call with provider-reported usage settles those
units in included, prepaid and consented overage order; when provider usage is
missing or estimated, the hold stays in pending review rather than charging an
estimate. A failed, stopped or refused attempt releases its hold with zero
charge. Calls on bots without an active subscription keep the workspace plan's
platform LLM budget.

BYOK calls on a subscribed bot record zero hosted-credit usage and never spend
the included or prepaid balance. Unlimited subscriptions have no included cap
but still honor their hard cap. A zero included allowance requires prepaid
credits or explicit overage consent, and an unknown allowance fails closed
until corrected. A top-up is posted only after a verified payment and is
idempotent on the payment identity, so a duplicate confirmation adds credits
once. Refunds reduce only remaining credits on the matching bucket and cannot
add credits or cross the seller boundary. Each subscription keeps the rate
revision it was sold with when a seller publishes a new revision; a quote and
its revision must belong to the same offer and seller. A reset rollover
expires only due unreserved buckets while active holds remain settleable, and
the last available unit can be reserved by only one concurrent caller. Prompt,
response, attachment and key content never appear in subscription usage views
or seller summaries.

## Private Cloud requests

Choose the workspace you want to review before checking requests. In the
**Private Cloud requests** section on Home, press **Check requests** to view requests
for that selected workspace. Each result shows its provider, reference and
status. Checking requests leaves billing, compute resources and checkout
unchanged. **Open Private Cloud** opens the full offer view.

On **Private Cloud**, choose the organization and a published offer. Each offer
shows only the buying and deployment modes the seller enabled: **Request
quote** or **Configured order**, with **Provider-managed deployment** or
**Customer-managed installation**. The comparison lists who operates upgrades
and backups, support, region and residency, capacity, data separation,
retention, network requirements, availability, included AI usage, setup and
recurring charges. A starting price appears only when a complete purchasable
minimum configuration is published; otherwise the offer says **Request
pricing**.

Submitting a quote request requires contact details, consent and an approved
region. The request appears with its provider, reference and status. It creates
no charge, invoice, active Private Cloud subscription or server order. A
configured customer-managed order also requires the readiness checks for region,
network, capacity and ownership; it validates readiness without ordering
infrastructure. Provider-managed deployment requests show infrastructure
readiness and workspace readiness separately. If a prerequisite is missing, the
request stays in **Needs attention** with the missing prerequisite listed.

Each deployment row offers the next allowed server transitions based on its
state and mode: approve a requested deployment, start or retry provisioning for
a provider-managed deployment after confirming the payment gate, start or resume
validation, complete validation after health, ownership and routing checks pass,
flag needs attention, or clean up a seller-owned unused resource after explicit
ownership, unused and approval confirmations. Customer-managed installations
never expose provisioning or provider cleanup actions. Actions call the
organization's deployment transition endpoint and refresh the list; validation
or cleanup refusals keep the server message visible and show the updated state.

Cloud workspace migrations use a separate workflow from the legacy Suite XRM
table import. Open **Workspace migrations** to choose an organization and
workspace, review a migration plan, inspect preflight checks and unsupported
items before approval, rehearse restore, verify the destination, cut over and
keep a recoverable source. A job without a reported item total uses an
indeterminate progress bar. Pause and resume never duplicate work; rollback
before destination writes restores routing, while rollback after writes needs a
fresh two-sided comparison with explicit conflict dispositions. Exporting the
audit downloads the recorded events. Removing the retained source is a separate
action after customer acceptance and retention.

## Follow an offer to your first bot

Open the Cloud Store or the link supplied by your hosting provider. Check the
seller, plan and billing period before continuing. If you have an account,
choose **Sign in** on the signup page. The public provider, offer and plan
stay with the link if you return to signup. Contact the seller if the offer
is unavailable. A link by itself does not confirm a purchase.

After signing in, go to **Dashboard**. If an existing bot is listed, open its
tile. If this is a new workspace, finish verification and wait for setup to
complete before creating another bot. If a list fails to load, retry the list
and check the workspace before submitting a creation request again.

When your session expires, sign in again to return to Cloud. Cloud does not
resubmit a failed change after sign-in. Check the workspace before trying
again. A return link
from **Create bot** reopens the dialog on Dashboard. Confirm the selected
workspace and offer before submitting. Return links keep the public selection
and omit credentials and contact details.

See [Cloud and Login components](../../12-ecosystem-reference/component-reference.md)
for details about the services involved.

## Store calculator

Use Tab to move between choices and Enter to select a profile or package.
The selected button reports its pressed state to assistive technology.
Changing the profile keeps your package selection.

If the Store asks you to create an account, choose **Sign in** to use an
existing account. The dialog opens with focus on **Close**. Press **Escape**
or choose **Close** to return to the calculator without submitting the form.

## Managing sign-in providers

Platform superadmins can open **Authentication → Identity providers** and choose Google or Microsoft. The list shows whether each provider is configured, enabled, disabled or needs attention together with the last update information and copyable login and callback URLs. Save the configuration before saving a new client secret; Microsoft also accepts `common` or a tenant UUID and optional allowed email domains. The form never displays a stored secret, and rotating a secret replaces the Vault entry without putting the value in storage, URLs, attributes or logs.

**Test connection** applies to the selected provider. If you switch providers while a test is running, run a new test for the selected provider. **Reload** reads the saved configuration again. If access is denied, Cloud hides the editor and clears the unsaved secret. Changes take effect on the login page the next time it loads; the navigation entry stays hidden for non-admins and every admin API call is authorized server-side.

## Managing SaaS providers

Platform superadmins can open **Provider operations → SaaS Providers**. Search for an existing operating organization and choose its commercial branch; the public name and slug identify the seller in the Store. Other members do not see the navigation entry or provider data.

The organization search and provider list are also available as protected
HTMX fragments (`/cloud/partials/admin/eligible-organizations` and
`/cloud/partials/admin/saas-providers`) and use the same superadmin check as the
JSON actions. A customer or delegated operator receives a denial without any
provider data, and the navigation entry stays hidden.

**Save draft** creates or edits a provider safely without enabling sales. Add a custom domain host, confirm it belongs to the seller, then verify or revoke it before using it for links. Publish an offer with valid settlement configuration before paid sales. A listed provider may use a platform URL without a custom domain.

Preview the impact before pausing or retiring a provider. Pausing stops new sales while preserving existing access, support, invoices and contracted renewals. Retirement requires a customer disposition. Changing the operating organization uses the separate transfer action with its own reason; it is not an ordinary edit. If another administrator changed the provider first, reload before saving to keep the newer revision. Organizations and branches referenced by a provider cannot be removed.

Under **Delegated operator grants**, a superadmin can grant a user ID the
operator or admin role for one provider with an audit reason, review active
grants and revoke them. A grant only manages that provider's offers; it cannot
register or impersonate another provider.

## Navigate Cloud on a phone

Open **Menu** to move focus into navigation. Tab moves through the links
and wraps at the end. Shift+Tab moves in reverse. Press Escape to close
navigation and return to **Menu**. If you use Back or Forward to move
within the same page while the menu is open, Cloud closes it and returns
focus to **Menu**.

Use the language picker in the top bar to choose a language by its native
name. The **Invoices** table and its column headings follow that choice.
On **Authentication**, use the arrow keys to switch between **System**,
**Light** and **Dark**. Choose **System** to follow your device settings.

In **Invoices**, use All, Paid, Open or Overdue to filter the latest 50 records for your signed-in branch. If loading fails, choose **Retry**. Summary cards are hidden for incomplete lists and mixed currencies. The paid total uses the UTC month of the recorded payment date.

On Machines, 3D Printing and Invoices, scroll inside the table to see the
remaining columns. With a keyboard, focus the table region and use the
arrow keys. On Plans, the billing period switch appears when a yearly
offer is available.

## Provider workspace console

Verified provider staff manage their operating organization from **Provider workspace** (`/provider`, also mounted on Organizations when memberships exist). A single available workspace is selected automatically when the stored provider is missing; multiple workspaces require an explicit choice. Switching the operating organization aborts in-flight requests, increments the search generation, clears the pending search and its timer, customer detail, cached cards, filters, cursors and stale handoffs. A revoked membership expires the view instead of falling back to another seller. Workspace settings show the operating branch, default currency and time zone; null branch, currency or time zone values fall back to **Not configured**, `USD` and `UTC`. Support grants can read service health and queue safe retries only. They cannot see invoices, quotes, products or documents.

The onboarding readiness card turns each step into an action: settlement setup opens the seller settlement settings, first offer opens Products, domain verification opens Domains, sales pipeline mapping explains the XRM mapping, and test checkout opens the customer preview in a new tab without claiming completion. The shareable offer block copies the server-generated link or explains that an active offer must be published first; refreshing readiness and publishing an offer reload the checklist.

Handoffs open the exact allowed object in the target app instead of that app's default view: Products receives `product` (plus `view=catalog`), Billing receives `document` with `document_kind=invoice|quote` and the matching `view=invoices|quotes`, and XRM receives `record` plus `account_id` or `deal_id`. The provider console resolves the operating branch from workspace settings or the seller's configured commercial branch so a seller without a dedicated settings row can still operate.

### AI products, top-ups and Billing reconciliation

The Products card publishes AI offers and prepaid credit packs with the same catalog grant as ordinary offers. Each AI offer states its model class, billable unit, allowance mode, included units, reset period/time zone, hard cap, currency and retail rate; a new publication creates an immutable next revision without changing running subscriptions. Packs name their offer, units, price, currency and expiry policy.

The Billing card reconciles settled AI usage per currency from the provider usage summary: accepted units, charge micros and platform fees are shown per currency and never summed across currencies. Customer detail shows settled usage per currency only to Admin, Finance and Support, and never exposes prompts, responses, attachments or keys. Hosted inference with an active customer AI subscription reserves input and output tokens against that subscription's included/prepaid allowance before the provider call, settles actual usage on completion and releases both reservations when the call fails or is cancelled; BYOK calls record usage without consuming hosted credits.

## Private Cloud delivery

Open **Private Cloud** from the sidebar or the Home and Plans panels. Choose
**How to buy** (request a quote or a fixed configured order) and **Where it
runs** (provider-managed or customer-managed). The comparison table shows the
operator, upgrades and backups, support, region and residency, capacity, data
separation, retention, network prerequisites, availability, included AI usage,
setup charges, recurring charges and published price for each mode. A starting
price appears only when a complete purchasable minimum configuration exists;
otherwise the page shows request pricing.

A quote request asks for contact name, contact email, company, region,
capacity, data residency, network requirements and notes, and requires explicit
contact consent. The browser keeps one idempotency key per retry so resubmitting
does not create duplicate inquiries. Submitting a quote request never charges,
creates an invoice or subscription, or provisions a server. The request is
linked to a workspace XRM contact for provider follow-up. When the provider
marks a request quoted, it can attach an approved Billing quote; the request
card shows the XRM contact and Billing quote references. Quote request controls
follow the provider state order: submitted → in review → quoted, with close and
withdraw actions while open.

Deployments and orders link back to the quoted request. Each deployment card
shows ownership, operator, data location, billing start, infrastructure and
workspace readiness, external resource and the link to its quote request.
Available actions follow the ordered deployment states: approve, begin
provisioning (provider-managed only, after the payment/approval gate), begin
validation, complete validation with health, ownership and routing checks,
flag needs attention, resume provisioning or validation, and cleanup. Ready is
never shown until all validation checks pass. Customer-managed deployments
never provision infrastructure through the provider and provider cleanup is
refused for customer infrastructure. Signup with the Private Server plan
remembers the chosen buying and deployment mode and continues to Private Cloud
after account creation. Use the locale switcher; all delivery labels are
translated in the ten catalogs. At 360px width controls stack, meet the 44px
touch target, and tables scroll inside their own labelled region.

## Workspace migrations

Open **Workspace migrations** from the sidebar to plan and operate a recoverable
Standard workspace migration to Private Cloud. Select the source workspace and
enter the destination organization, branch, workspace, provider, region,
owner, seller, approved regions, supported features, capacity, compatibility
and approved credential store references. **Create migration plan** asks the
server to collect inventory from the real workspace tables (branch and
workspace, bots, published URLs and aliases, members and roles, Drive objects,
structured resources, XRM records, conversations, scheduled automations,
model settings and integrations). Caller-supplied inventory, exclusions or
unsupported-data lists are ignored. Secret-bearing settings are excluded and
must be rebound through an approved credential binding; unsupported Drive
object types are listed as unsupported data and block approval.

The review preview shows the sealed manifest digest, plan revision, copy size,
estimated downtime, server-collected inventory counts, preflight checks with
owner and evidence, exclusions and unsupported items. Plans save a migration
job and link to the status controls. Approvals are revision-bound and require
separate customer and seller approvers when the destination seller differs.
**Refresh inventory** re-collects the source and returns a drifted plan to Draft
with stale approvals refused.

The status panel refreshes through the authenticated HTMX fragment and shows
phase, plan revision, manifest digest, inventory items, active writer, stage,
paused state, preflight checks and recorded approvals. Controls follow the
engine state machine: create a server backup from the real source, rehearse by
restoring the durable backup manifest, copy snapshot or delta into the durable
destination copy ledger, verify destination content hashes and counts from
that ledger, freeze the source, switch cutover inside the approved window,
accept after the customer owner verifies access, pause and resume at any
point, roll back routing before destination writes or roll back with a
two-sided comparison after writes (choosing a disposition for each conflict),
and decommission the retained source only after retention and explicit
authorization. The source stays live on rehearsal failure, and the destination
is never reported verified from browser-supplied hashes. Rationale, details and
evidence are recorded in the migration audit trail.
