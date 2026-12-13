"use strict";

/*
 * Offline source contract for issue #3357.
 *
 * The suite cannot be opened in a browser in this environment, so this test
 * pins the source-level guarantees that the phone layout, the RBAC denial
 * surfaces and the contextual-Chat handoff depend on. It intentionally reads
 * files only: no server, no DOM and no network.
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.join(__dirname, "..");

function source(relativePath) {
  const file = path.join(ROOT, relativePath);
  assert.ok(fs.existsSync(file), "missing source file: " + relativePath);
  return fs.readFileSync(file, "utf8");
}

function includes(file, needle, why) {
  assert.ok(file.includes(needle), "expected " + why + " in source: " + needle);
}

function excludes(file, needle, why) {
  assert.ok(!file.includes(needle), "forbidden " + why + " found in source: " + needle);
}

function assertPhoneBreakpoint(relativePath, query) {
  const css = source(relativePath);
  includes(css, "#3357", relativePath + " must stay tagged with the issue");
  includes(css, query, relativePath + " must keep the phone breakpoint");
  includes(css, "min-height: 44px", relativePath + " must keep 44px touch targets");
}

// 1. Phone layouts for the business apps (360–390px is inside every query).
assertPhoneBreakpoint("admin/admin-states-responsive.css", "@media (max-width: 480px)");
assertPhoneBreakpoint("people/people-layout.css", "@media (max-width: 480px)");
assertPhoneBreakpoint("people/people-detail-forms.css", "@media (max-width: 480px)");
assertPhoneBreakpoint("hr/hr.css", "@media (max-width: 480px)");
assertPhoneBreakpoint("xrm/xrm-detail-forms.css", "@media (max-width: 480px)");
assertPhoneBreakpoint("vault/vault.css", "@media (max-width: 600px)");

const xrm = source("xrm/xrm-workspace.css");
includes(xrm, "#3357", "XRM workspace must stay tagged with the issue");
includes(xrm, "@container xrm (max-width: 480px)", "XRM workspace must keep the phone container query");
includes(xrm, "min-height: 44px", "XRM workspace must keep 44px touch targets");

// The closed admin drawer must be fully off-screen at phone widths; the base
// 1024px rule parks it at -260px while the phone rule widens it to 280px.
const admin = source("admin/admin-states-responsive.css");
includes(admin, "left: calc(-1 * min(280px, 86vw))",
  "closed admin drawer must not leave a visible sliver");

// 2. RBAC denials are visible and actionable, never a silent empty pane.
const rolesCss = source("admin/roles-inline.css");
includes(rolesCss, ".rbac-denied", "roles page must style the denial region");
includes(rolesCss, ".rbac-denied[hidden] { display: none; }",
  "roles denial region must respect the hidden attribute");

const rolesHtml = source("admin/roles.html");
includes(rolesHtml, 'id="rbac-denied"', "roles page must expose the denial region");
includes(rolesHtml, 'role="alert"', "roles denial region must be announced");
includes(rolesHtml, 'aria-live="assertive"', "roles denial region must use assertive live updates");
includes(rolesHtml, "event.detail.successful",
  "a denied create-role request must not close and reset the form");

const rolesJs = source("admin/modals/04_roles.js");
includes(rolesJs, "admin-rbac-denied", "roles denial must explain the missing permission");
includes(rolesJs, "admin-rbac-signin", "an expired session must ask the user to sign in again");
includes(rolesJs, "function showDenied(", "roles denial must have one render path");
includes(rolesJs, 'htmx:responseError', "initial HTMX role loads must surface denials");
includes(rolesJs, "403", "roles denial handling must cover 403 responses");
includes(rolesJs, "function clearDenied(", "a successful RBAC call must clear a stale denial");
includes(rolesJs, 'htmx:afterRequest', "successful HTMX role calls must clear a stale denial");

const orgJs = source("admin/organization-switcher-inline.js");
includes(orgJs, "admin-org-denied", "organization list denial must be explained");
includes(orgJs, "admin-org-create-denied", "organization create denial must be explained");
includes(orgJs, "response.status === 403 || response.status === 401",
  "organization actions must branch on 401/403");

const orgCss = source("admin/organization-switcher-inline.css");
includes(orgCss, ".org-status", "organization denials need an inline status region");
includes(orgCss, ".org-status:empty { display: none; }",
  "the organization status region must collapse when empty");

// 3. The contextual Chat handoff writes a reviewed draft only. No helper may
//    send a message or submit a form on the user's behalf.
const entityChat = source("js/entity-chat.js");
includes(entityChat, "Nothing is sent", "contextual Chat must say the draft is not sent");
includes(entityChat, 'dispatchEvent(new Event("input"', "contextual Chat must only update the composer");
excludes(entityChat, "sendMessage(", "contextual Chat must never call sendMessage");
excludes(entityChat, ".send(", "contextual Chat must never call a transport send");
excludes(entityChat, "requestSubmit(", "contextual Chat must never submit the composer");

const askAbout = source("chat/chat-ask-about.js");
includes(askAbout, "nothing is sent automatically",
  "Chat remember/reply must document the no-autosend rule");
excludes(askAbout, "sendMessage(", "Chat remember/reply must not send automatically");
excludes(askAbout, ".send(", "Chat remember/reply must not use a transport send");

// 4. People and HR keep ambiguous imports visible for a human decision.
const peopleIo = source("people/modules/people-io.js");
includes(peopleIo, "people-import-review", "People importer must expose the review list");
includes(peopleIo, "state.importReview = review", "People importer must keep unreviewed rows");
includes(peopleIo, "import-review-row", "People importer must render each row with its line");
excludes(peopleIo, "rows.slice(0, 20)", "People review must not silently hide rows after the first 20");
includes(source("people/people-detail-forms.css"), "max-height: 40vh",
  "the People review list must scroll instead of growing the page");

const candidates = source("hr/modules/04_candidates.js");
includes(candidates, "hr_candidate_reviews", "HR review decisions must be persisted");
includes(candidates, "hr-review-state-advance", "HR review must offer an advance decision");
includes(candidates, "hr-review-state-unrelated", "HR review must be able to mark a row unrelated");
includes(candidates, "hr-review-reason-required", "HR review must record a reason");
includes(candidates, "data-hr-reason", "HR review must bind the reason field");

process.stdout.write("issue_3357_offline: all source contracts hold\n");
