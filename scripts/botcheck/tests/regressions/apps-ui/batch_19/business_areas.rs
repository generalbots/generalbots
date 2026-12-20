use super::{check, read, repo_root};
use regex::Regex;
use std::path::Path;

fn suite_read(root: &Path, rel: &str) -> String {
    read(root, &format!("botui/ui/suite/{rel}"))
}

fn has(source: &str, pattern: &str, label: &str) {
    let re = match Regex::new(pattern) {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "bad pattern {pattern}: {error}");
            return;
        }
    };
    check(re.is_match(source), label);
}

fn role_gate(routes: &str, prefix: &str, method: &str) {
    let needle = format!("RoutePermission::new(\"{prefix}\", \"{method}\", \"\")");
    let at = routes.find(&needle);
    check(at.is_some(), &format!("{prefix} {method} is declared"));
    if let Some(at) = at {
        let tail: String = routes[at..].chars().take(260).collect();
        check(
            tail.contains(".with_roles(vec![\"Admin\".into(), \"SuperAdmin\".into()])"),
            &format!("{prefix} {method} must be Admin/SuperAdmin only"),
        );
    }
}

pub fn run() {
    let root = repo_root();

    // 1 — Mobile layouts at 360/390px
    let people_layout = suite_read(&root, "people/people-layout.css");
    let people_forms = suite_read(&root, "people/people-detail-forms.css");
    let hr_css = suite_read(&root, "hr/hr.css");
    let admin_css = suite_read(&root, "admin/admin-states-responsive.css");
    let admin_roles = suite_read(&root, "admin/roles-inline.css");
    let xrm_workspace = suite_read(&root, "xrm/xrm-workspace.css");
    let xrm_forms = suite_read(&root, "xrm/xrm-detail-forms.css");
    let vault_css = suite_read(&root, "vault/vault.css");

    has(&people_layout, r"@media \(max-width: 480px\)", "People has a phone breakpoint");
    has(&people_layout, r"\.back-btn \{ display: inline-flex; \}", "People drill-down exposes Back");
    has(&people_layout, r"min-height: 44px", "People controls keep a 44px touch target");
    has(&people_forms, r"@media \(max-width: 480px\)", "People form dialogs fit a phone");

    has(&hr_css, r"@media \(max-width: 480px\)", "HR has a phone breakpoint");
    has(&hr_css, r"\.tab-bar \{[\s\S]*?overflow-x: auto", "HR tabs scroll inside their row");
    has(&hr_css, r"min-height: 44px", "HR controls keep a 44px touch target");

    has(&admin_css, r"@media \(max-width: 480px\)", "Admin has a phone breakpoint");
    has(&admin_css, r"width: min\(280px, 86vw\)", "Admin sidebar is a bounded drawer");
    has(&admin_css, r"min-height: 44px", "Admin controls keep a 44px touch target");
    has(&admin_roles, r"@media \(max-width: 900px\)", "Admin roles stack the list above the detail");

    has(&xrm_workspace, r"@container xrm \(max-width: 480px\)", "XRM has a phone container query");
    has(&xrm_workspace, r"min-height: 44px", "XRM controls keep a 44px touch target");
    has(&xrm_forms, r"@media \(max-width: 480px\)", "XRM detail forms fit a phone");

    has(&vault_css, r"@media \(max-width: 600px\)", "Vault has a phone breakpoint");
    has(
        &vault_css,
        r"\.vault-main\.has-drawer \.vault-table-wrap \{ display: none; \}",
        "Vault turns the drawer into the phone view",
    );
    has(&vault_css, r"min-height: 44px", "Vault controls keep a 44px touch target");

    // 2 — Detail, pipeline, campaign and prompt edits persist
    let xrm_records = suite_read(&root, "xrm/xrm-records.js");
    has(
        &xrm_records,
        r"var method = id \? 'PUT' : 'POST';",
        "an existing XRM record is updated with PUT, a new one created with POST",
    );
    has(
        &xrm_records,
        r"refreshEntity\(entity\);",
        "a saved record reloads its grid instead of trusting the local row",
    );
    has(
        &xrm_records,
        r"request\('/api/ui/xrm/records/' \+ entity \+ '/' \+ id",
        "the detail pane is re-read from the server, not patched from the form",
    );
    let xrm_pipeline = suite_read(&root, "xrm/xrm-pipeline-move.js");
    has(&xrm_pipeline, r"card\.setAttribute\('tabindex', '0'\)", "pipeline cards are keyboard reachable");
    has(&xrm_pipeline, r"xrm:stages-rendered", "pipeline edits survive an HTMX rerender");
    let xrm_automation = suite_read(&root, "xrm/xrm-automation.js");
    has(&xrm_automation, r"status === 409", "a stale prompt version is refused, not overwritten");
    has(
        &xrm_automation,
        r"record\.version > previous\.version",
        "a published prompt must advance the server version",
    );
    has(
        &xrm_automation,
        r#"credentials: "same-origin", cache: "no-store""#,
        "automation reads and writes bypass a stale browser cache",
    );

    // 2/3 — Contextual Chat drafts
    let chat = suite_read(&root, "js/entity-chat.js");
    check(
        !Regex::new(r"fetch\(|XMLHttpRequest|WebSocket|\.send\(").map(|re| re.is_match(&chat)).unwrap_or(true),
        "the Chat handoff never sends: it only writes into the composer",
    );
    has(&chat, r"const types = new Set\(\[", "the handoff accepts an allowlist of record types");
    has(&chat, r#"excluded = new Set\(\["chat", "vault""#, "Chat/Vault cannot be used as an entity context");
    has(
        &chat,
        r#"replace\(/\[\\u0000-\\u001f\\u007f@<>\\u202a-\\u202e\\u2066-\\u2069\]/g, " "\)"#,
        "entity names and context are stripped of control and mention characters",
    );
    has(&chat, r"function ready\(input\)", "the handoff waits for the real Chat composer");
    has(&chat, r"selectedMentions", "the record becomes a removable mention, not a hidden recipient");
    has(&chat, r"function mount\(config\)", "toolbar apps get the same contextual panel");
    has(
        &chat,
        r#"if \(typeof config\.recheck === "function"\)"#,
        "a panel re-checks access before handing the record to Chat",
    );
    has(
        &chat,
        r"if \(verdict === false \|\| \(verdict && verdict\.allowed === false\)\)",
        "a revoked selection is refused instead of leaking its context",
    );
    has(
        &chat,
        r"Added to Chat as a draft\. Nothing is sent from here\.",
        "the panel tells the user the draft is not sent",
    );

    has(
        &suite_read(&root, "people/modules/people-state/05_profile_handoff.js"),
        r"GBEntityChat\.attach",
        "People attaches an authorized profile to a draft",
    );
    has(
        &suite_read(&root, "people/modules/people-state/02b_contact_profile.js"),
        r"gb-chat-draft:person:",
        "People keeps the older scoped draft path for the contact action",
    );
    let people_html = suite_read(&root, "people/people.html");
    let people_actions = suite_read(&root, "people/modules/people-state/04_profile_actions.js");
    check(
        people_html.contains("/suite/js/entity-chat.js") || people_actions.contains("/suite/js/entity-chat.js"),
        "People loads the shared Chat handoff",
    );
    has(
        &suite_read(&root, "hr/modules/07_chat.js"),
        r"GBEntityChat\.open\(\{[\s\S]*type: 'person'",
        "HR hands a candidate to Chat as a person draft",
    );
    has(
        &suite_read(&root, "hr/hr.html"),
        r"/suite/js/entity-chat\.js",
        "HR loads the shared Chat handoff",
    );
    has(
        &suite_read(&root, "xrm/xrm.html"),
        r"/suite/js/entity-chat\.js",
        "XRM loads the shared Chat handoff",
    );
    let vault_html = suite_read(&root, "vault/vault.html");
    has(&vault_html, r"/suite/js/entity-chat\.js", "Vault loads the shared Chat handoff");
    has(&vault_html, r#"id="vault-ask-chat""#, "Vault offers an explicit ask-about action");

    // 4 — People/HR reconciliation
    let candidates = suite_read(&root, "hr/modules/04_candidates.js");
    has(
        &candidates,
        r"APPLICATION_KINDS[\s\S]*APPLICATION_STAGES[\s\S]*application_id",
        "HR classifies application evidence",
    );
    has(&candidates, r"legacy && !applicant", "rows without evidence stay in review");
    has(&candidates, r"employeeKeys[\s\S]*keys\.has\(key\)", "already-employed rows are not imported");
    has(&candidates, r"seen\.has\(key\)", "a queue cannot list the same person twice");
    has(&candidates, r"identity\(person\)", "identity is normalized before de-duplication");
    check(
        !Regex::new(r"INSERT INTO|DELETE FROM").map(|re| re.is_match(&candidates)).unwrap_or(true),
        "saving a review never rewrites or deletes the contact",
    );

    let people_io = suite_read(&root, "people/modules/people-io.js");
    let people_actions = suite_read(&root, "people/modules/people-state/04_profile_actions.js");
    has(&people_actions, r"function identityKey\(contact\)", "People has one identity function");
    has(
        &people_actions,
        r"contactIdentityKey: identityKey",
        "People exports its identity function to import and dedupe",
    );
    has(
        &people_io,
        r"scope\.contactIdentityKey\(contact\)",
        "People import reuses the shared identity function",
    );
    has(
        &people_actions,
        r"return JSON\.stringify\(\[first, last, email, phones\]\);",
        "identity covers name, mailbox and normalized phones",
    );
    has(
        &people_io,
        r"if \(!key && !String\(data\.email\)\.trim\(\) && !/\[0-9\]/\.test\(data\.phone\)\)",
        "a row without name and contact evidence goes to review",
    );
    has(&people_io, r"renderImportReview\(review\)", "unclassified imports stay visible for review");
    has(
        &people_io,
        r"if \(known\.has\(key\)\) \{\s*duplicates\+\+;",
        "known contacts are skipped, not re-imported",
    );

    let candidate_rust = read(&root, "botserver/crates/bothr/src/candidates.rs");
    has(
        &candidate_rust,
        r"ON CONFLICT \(branch_id, contact_id\) DO UPDATE",
        "one review row per contact per branch",
    );
    has(
        &candidate_rust,
        r"Advancing a candidate requires a vacancy\.",
        "advancing needs a vacancy",
    );
    has(&candidate_rust, r"mod candidate_review_tests", "candidate review rules have unit tests");

    check(
        root.join("scripts/botcheck/src/bin/xrm-tests.rs").exists(),
        "the people importer has offline tests",
    );
    // 5 — Admin and Vault authorization
    let routes = read(
        &root,
        "botserver/crates/botsecurity-auth/src/rbac_middleware/routes_admin.rs",
    );
    for (prefix, method) in [
        ("/api/admin/**", "GET"),
        ("/api/admin/**", "POST"),
        ("/api/admin/**", "PUT"),
        ("/api/admin/**", "DELETE"),
        ("/api/users", "GET"),
        ("/api/groups/**", "POST"),
        ("/api/hr/**", "POST"),
        ("/api/hr/**", "PUT"),
        ("/api/hr/**", "DELETE"),
        ("/api/hr/candidates", "GET"),
        ("/api/hr/candidates/**", "GET"),
        ("/api/people/**", "POST"),
        ("/api/people/**", "PUT"),
        ("/api/people/**", "DELETE"),
    ] {
        role_gate(&routes, prefix, method);
    }

    let acl = read(&root, "botserver/src/vault/acl.rs");
    has(&acl, r"owner \|\| shared_viewer \|\| admin", "a Vault viewer needs a share, ownership or admin");
    has(&acl, r"owner \|\| shared_revealer \|\| admin", "only a revealer, owner or admin reveals");
    has(&acl, r"owner \|\| admin", "only an owner or admin manages");
    has(&acl, r"WHERE v\.id = \$1 AND v\.org_id = \$2", "Vault loads an item inside the caller org");
    let models = read(&root, "botserver/src/vault/models.rs");
    has(
        &models,
        r"url: if can_reveal \|\| can_manage \{ self\.url\.clone\(\) \} else \{ None \}",
        "Vault hides the URL from a plain viewer",
    );
    has(
        &models,
        r"metadata: if can_reveal \|\| can_manage \{[\s\S]*else \{\s*serde_json::json!\(\{\}\)\s*\}",
        "Vault hides metadata from a plain viewer",
    );

    has(
        &suite_read(&root, "admin/modals/04_roles.js"),
        r"function showDenied\(status\)",
        "Admin shows denied RBAC calls instead of an empty pane",
    );
    has(
        &suite_read(&root, "admin/roles.html"),
        r#"id="rbac-denied"[\s\S]*role="alert"[\s\S]*aria-live="assertive""#,
        "the Admin denied region is announced to assistive technology",
    );

    let vault_tests = read(&root, "botserver/src/vault/tests.rs");
    has(
        &vault_tests,
        r"owner_share_and_admin_are_separate_permissions",
        "Vault role separation has a unit test",
    );
    has(
        &vault_tests,
        r"assert!\(!stranger\.can_view && !stranger\.can_reveal && !stranger\.can_manage\)",
        "a stranger cannot view, reveal or manage",
    );
    let rbac_tests = read(
        &root,
        "botserver/crates/botsecurity-auth/src/rbac_middleware/tests.rs",
    );
    has(
        &rbac_tests,
        r"test_hr_writes_are_admin_only_and_reads_reach_authenticated_employees",
        "HR write authorization has a unit test",
    );
}
