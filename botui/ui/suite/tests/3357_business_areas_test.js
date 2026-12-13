"use strict";
/*
 * #3357 — source-level regression checks for the business apps.
 *
 * Run: node botui/ui/suite/tests/3357_business_areas_test.js
 *
 * These checks are offline and deterministic. They do not claim a browser PASS:
 * they pin the mobile breakpoints, RBAC declarations, contextual-Chat handoff
 * and People/HR reconciliation contract that the live UAT exercises.
 */
const fs = require("fs");
const path = require("path");
const assert = require("assert");

const suite = path.resolve(__dirname, "..");
const repo = path.resolve(suite, "../../..");
const read = (rel) => fs.readFileSync(path.join(suite, rel), "utf8");
const readRepo = (rel) => fs.readFileSync(path.join(repo, rel), "utf8");

function has(file, pattern, label) {
  assert.ok(pattern.test(file), label);
}

// 1 — Mobile layouts at 360/390px ------------------------------------------

const peopleLayout = read("people/people-layout.css");
const peopleForms = read("people/people-detail-forms.css");
const hrCss = read("hr/hr.css");
const adminCss = read("admin/admin-states-responsive.css");
const adminRoles = read("admin/roles-inline.css");
const xrmWorkspace = read("xrm/xrm-workspace.css");
const xrmForms = read("xrm/xrm-detail-forms.css");
const vaultCss = read("vault/vault.css");

has(peopleLayout, /@media \(max-width: 480px\)/, "People has a phone breakpoint");
has(peopleLayout, /\.back-btn \{ display: inline-flex; \}/, "People drill-down exposes Back");
has(peopleLayout, /min-height: 44px/, "People controls keep a 44px touch target");
has(peopleForms, /@media \(max-width: 480px\)/, "People form dialogs fit a phone");

has(hrCss, /@media \(max-width: 480px\)/, "HR has a phone breakpoint");
has(hrCss, /\.tab-bar \{[\s\S]*?overflow-x: auto/, "HR tabs scroll inside their row");
has(hrCss, /min-height: 44px/, "HR controls keep a 44px touch target");

has(adminCss, /@media \(max-width: 480px\)/, "Admin has a phone breakpoint");
has(adminCss, /width: min\(280px, 86vw\)/, "Admin sidebar is a bounded drawer");
has(adminCss, /min-height: 44px/, "Admin controls keep a 44px touch target");
has(adminRoles, /@media \(max-width: 900px\)/, "Admin roles stack the list above the detail");

has(xrmWorkspace, /@container xrm \(max-width: 480px\)/, "XRM has a phone container query");
has(xrmWorkspace, /min-height: 44px/, "XRM controls keep a 44px touch target");
has(xrmForms, /@media \(max-width: 480px\)/, "XRM detail forms fit a phone");

has(vaultCss, /@media \(max-width: 600px\)/, "Vault has a phone breakpoint");
has(vaultCss, /\.vault-main\.has-drawer \.vault-table-wrap \{ display: none; \}/,
  "Vault turns the drawer into the phone view");
has(vaultCss, /min-height: 44px/, "Vault controls keep a 44px touch target");

const sales = read("sales/sales.html");
has(sales, /url=\/suite\/xrm\/xrm\.html\?view=quotes/, "Sales lands on the XRM quotes view");
has(sales, /window\.location\.replace\("\/suite\/xrm\/xrm\.html\?view=quotes"\)/,
  "Sales has a scripted fallback for old links");

// 2 — Detail, pipeline, campaign and prompt edits persist --------------------

const xrmRecords = read("xrm/xrm-records.js");
has(xrmRecords, /var method = id \? 'PUT' : 'POST';/,
  "an existing XRM record is updated with PUT, a new one created with POST");
has(xrmRecords, /refreshEntity\(entity\);/,
  "a saved record reloads its grid instead of trusting the local row");
has(xrmRecords, /fetch\('\/api\/ui\/xrm\/records\/' \+ entity \+ '\/' \+ id/,
  "the detail pane is re-read from the server, not patched from the form");
const xrmPipeline = read("xrm/xrm-pipeline-move.js");
has(xrmPipeline, /card\.setAttribute\('tabindex', '0'\)/,
  "pipeline cards are keyboard reachable");
has(xrmPipeline, /xrm:stages-rendered/, "pipeline edits survive an HTMX rerender");
const xrmAutomation = read("xrm/xrm-automation.js");
has(xrmAutomation, /status === 409/, "a stale prompt version is refused, not overwritten");
has(xrmAutomation, /record\.version > previous\.version/,
  "a published prompt must advance the server version");
has(xrmAutomation, /credentials: "same-origin", cache: "no-store"/,
  "automation reads and writes bypass a stale browser cache");

// 2/3 — Contextual Chat drafts ---------------------------------------------

const chat = read("js/entity-chat.js");
assert.ok(!/fetch\(|XMLHttpRequest|WebSocket|\.send\(/.test(chat),
  "the Chat handoff never sends: it only writes into the composer");
has(chat, /const types = new Set\(\[/, "the handoff accepts an allowlist of record types");
has(chat, /excluded = new Set\(\["chat", "vault"/, "Chat/Vault cannot be used as an entity context");
has(chat, /replace\(\/\[\\u0000-\\u001f\\u007f@<>\\u202a-\\u202e\\u2066-\\u2069\]\/g, " "\)/,
  "entity names and context are stripped of control and mention characters");
has(chat, /function ready\(input\)/, "the handoff waits for the real Chat composer");
has(chat, /selectedMentions/, "the record becomes a removable mention, not a hidden recipient");
has(chat, /function mount\(config\)/, "toolbar apps get the same contextual panel");
has(chat, /if \(typeof config\.recheck === "function"\)/,
  "a panel re-checks access before handing the record to Chat");
has(chat, /if \(verdict === false \|\| \(verdict && verdict\.allowed === false\)\)/,
  "a revoked selection is refused instead of leaking its context");
has(chat, /Added to Chat as a draft\. Nothing is sent from here\./,
  "the panel tells the user the draft is not sent");

has(read("people/modules/people-state/05_profile_handoff.js"), /GBEntityChat\.attach/,
  "People attaches an authorized profile to a draft");
has(read("people/modules/people-state/02b_contact_profile.js"), /gb-chat-draft:person:/,
  "People keeps the older scoped draft path for the contact action");
assert.ok(read("people/people.html").includes("/suite/js/entity-chat.js") ||
  read("people/modules/people-state/04_profile_actions.js").includes("/suite/js/entity-chat.js"),
  "People loads the shared Chat handoff");
has(read("hr/modules/07_chat.js"), /GBEntityChat\.open\(\{[\s\S]*type: 'person'/,
  "HR hands a candidate to Chat as a person draft");
has(read("hr/hr.html"), /\/suite\/js\/entity-chat\.js/, "HR loads the shared Chat handoff");
has(read("xrm/xrm.html"), /\/suite\/js\/entity-chat\.js/, "XRM loads the shared Chat handoff");
has(read("vault/vault.html"), /\/suite\/js\/entity-chat\.js/, "Vault loads the shared Chat handoff");
has(read("vault/vault.html"), /id="vault-ask-chat"/, "Vault offers an explicit ask-about action");

// 4 — People/HR reconciliation ---------------------------------------------

const candidates = read("hr/modules/04_candidates.js");
has(candidates, /APPLICATION_KINDS[\s\S]*APPLICATION_STAGES[\s\S]*application_id/,
  "HR classifies application evidence");
has(candidates, /legacy && !applicant/, "rows without evidence stay in review");
has(candidates, /employeeKeys[\s\S]*keys\.has\(key\)/, "already-employed rows are not imported");
has(candidates, /seen\.has\(key\)/, "a queue cannot list the same person twice");
has(candidates, /identity\(person\)/, "identity is normalized before de-duplication");
assert.ok(!/INSERT INTO|DELETE FROM/.test(candidates),
  "saving a review never rewrites or deletes the contact");

const peopleIo = read("people/modules/people-io.js");
has(peopleIo, /function identityKeys\(contact\)/, "People import has one identity function");
has(peopleIo, /return name && phone \? \["person:" \+ name \+ "\|" \+ phone\] : \[\];/,
  "a row without email or phone has no key and goes to review");
has(peopleIo, /renderImportReview\(review\)/, "unclassified imports stay visible for review");
has(peopleIo, /keys\.some\(\(key\) => known\.has\(key\)\)/, "known contacts are skipped, not re-imported");

const candidateRust = readRepo("botserver/crates/bothr/src/candidates.rs");
has(candidateRust, /ON CONFLICT \(branch_id, contact_id\) DO UPDATE/,
  "one review row per contact per branch");
has(candidateRust, /Advancing a candidate requires a vacancy\./, "advancing needs a vacancy");
has(candidateRust, /mod candidate_review_tests/, "candidate review rules have unit tests");

assert.ok(fs.existsSync(path.join(repo, "scripts/tests/test_xrm_import_people.py")),
  "the people importer has offline tests");
assert.ok(fs.existsSync(path.join(suite, "hr/tests/candidate_review_test.js")),
  "the HR queue has an offline test");

// 5 — Admin and Vault authorization ----------------------------------------

const routes = readRepo("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_admin.rs");
function roleGate(prefix, method) {
  const at = routes.indexOf('RoutePermission::new("' + prefix + '", "' + method + '", "")');
  assert.ok(at >= 0, prefix + " " + method + " is declared");
  const tail = routes.slice(at, at + 260);
  assert.ok(tail.includes('.with_roles(vec!["Admin".into(), "SuperAdmin".into()])'),
    prefix + " " + method + " must be Admin/SuperAdmin only");
}
roleGate("/api/admin/**", "GET");
roleGate("/api/admin/**", "POST");
roleGate("/api/admin/**", "PUT");
roleGate("/api/admin/**", "DELETE");
roleGate("/api/users", "GET");
roleGate("/api/groups/**", "POST");
roleGate("/api/hr/**", "POST");
roleGate("/api/hr/**", "PUT");
roleGate("/api/hr/**", "DELETE");
roleGate("/api/hr/candidates", "GET");
roleGate("/api/hr/candidates/**", "GET");
roleGate("/api/people/**", "POST");
roleGate("/api/people/**", "PUT");
roleGate("/api/people/**", "DELETE");

const acl = readRepo("botserver/src/vault/acl.rs");
has(acl, /owner \|\| shared_viewer \|\| admin/, "a Vault viewer needs a share, ownership or admin");
has(acl, /owner \|\| shared_revealer \|\| admin/, "only a revealer, owner or admin reveals");
has(acl, /owner \|\| admin/, "only an owner or admin manages");
has(acl, /WHERE v\.id = \$1 AND v\.org_id = \$2/, "Vault loads an item inside the caller org");
has(readRepo("botserver/src/vault/models.rs"),
  /url: if can_reveal \|\| can_manage \{ self\.url\.clone\(\) \} else \{ None \}/,
  "Vault hides the URL from a plain viewer");
has(readRepo("botserver/src/vault/models.rs"),
  /metadata: if can_reveal \|\| can_manage \{[\s\S]*else \{\s*serde_json::json!\(\{\}\)\s*\}/,
  "Vault hides metadata from a plain viewer");

has(read("admin/modals/04_roles.js"), /function showDenied\(status\)/,
  "Admin shows denied RBAC calls instead of an empty pane");
has(read("admin/roles.html"), /id="rbac-denied"[\s\S]*role="alert"[\s\S]*aria-live="assertive"/,
  "the Admin denied region is announced to assistive technology");

const vaultTests = readRepo("botserver/src/vault/tests.rs");
has(vaultTests, /owner_share_and_admin_are_separate_permissions/,
  "Vault role separation has a unit test");
has(vaultTests, /assert!\(!stranger\.can_view && !stranger\.can_reveal && !stranger\.can_manage\)/,
  "a stranger cannot view, reveal or manage");

const rbacTests = readRepo("botserver/crates/botsecurity-auth/src/rbac_middleware/tests.rs");
has(rbacTests, /test_hr_writes_are_admin_only_and_reads_reach_authenticated_employees/,
  "HR write authorization has a unit test");

console.log("[PASS] #3357 mobile, RBAC, contextual Chat and People/HR source contracts hold");
