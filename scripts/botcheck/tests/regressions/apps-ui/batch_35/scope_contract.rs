use crate::batch_35::session_isolation::{identity_of, Isolation, MemoryStorage, UserIdentity};
use crate::batch_35::support::{between, ordered, read, root};
use regex::Regex;
use std::collections::BTreeSet;
use std::fs;

const INVENTORY: &str = "security/assurance/suite-data-scope.md";
const HEADER: &str = "| App ID | Resource and operations | Owner scope | Source files | Observed behavior or gap |";

struct InventoryRow {
    app: String,
    resource: String,
    scope: String,
    sources: Vec<String>,
}

fn inventory_rows() -> Vec<InventoryRow> {
    let source = read(INVENTORY);
    let lines: Vec<&str> = source.lines().collect();
    let header = lines.iter().position(|line| *line == HEADER);
    assert!(header.is_some(), "inventory has expected table header");
    let header = header.unwrap_or(0);
    let mut rows = Vec::new();
    let mut index = header + 2;
    while index < lines.len() && !lines[index].trim().is_empty() {
        let fields: Vec<String> = lines[index].split('|').map(|cell| cell.trim().to_string()).collect();
        assert_eq!(fields.len(), 7, "inventory row {} has five cells", index + 1);
        rows.push(InventoryRow {
            app: fields[1].clone(),
            resource: fields[2].clone(),
            scope: fields[3].clone(),
            sources: fields[4]
                .split(',')
                .map(|source| source.trim().trim_matches('`').to_string())
                .collect(),
        });
        index += 1;
    }
    rows
}

fn row_for<'a>(rows: &'a [InventoryRow], app: &str, resource_part: &str) -> Option<&'a InventoryRow> {
    rows.iter().find(|row| row.app == app && row.resource.contains(resource_part))
}

fn registry_apps() -> BTreeSet<String> {
    let directory = root().join("botserver/src/apps/registry");
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "read registry {}: {error}", directory.display());
            return BTreeSet::new();
        }
    };
    let re = match Regex::new(r#"\bid:\s*"([^"]+)""#) {
        Ok(regex) => regex,
        Err(error) => {
            assert!(false, "registry regex: {error}");
            return BTreeSet::new();
        }
    };
    let mut ids = BTreeSet::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                assert!(false, "registry entry: {error}");
                continue;
            }
        };
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("rs") {
            continue;
        }
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                assert!(false, "read {}: {error}", path.display());
                continue;
            }
        };
        for capture in re.captures_iter(&text) {
            if let Some(id) = capture.get(1) {
                ids.insert(id.as_str().to_string());
            }
        }
    }
    ids
}

#[test]
fn inventory_covers_every_registered_app() {
    let rows = inventory_rows();
    let apps = registry_apps();
    let inventory_apps: BTreeSet<String> = rows.iter().map(|row| row.app.clone()).collect();
    assert!(!apps.is_empty(), "registry scan found app ids");
    for app in &apps {
        assert!(inventory_apps.contains(app.as_str()), "registry app {app} has an inventory row");
    }
    for app in &inventory_apps {
        assert!(apps.contains(app.as_str()), "inventory app {app} is registered");
    }
}

#[test]
fn inventory_classifications_and_source_evidence_stay_intact() {
    let rows = inventory_rows();
    let expected = [
        ("automations", "Schedule management", "branch"),
        ("attendant", "Attendance agent roster", "branch"),
        ("banking", "Account listing", "branch"),
        ("docs", "Documents, shared", "user"),
        ("fraud", "Alerts and fraud", "branch"),
        ("handoff", "Queues, transfers", "branch"),
        ("hr", "Employees", "branch"),
        ("kyc", "Verifications", "branch"),
        ("meet", "Conversations", "branch"),
        ("minutes", "Meeting, transcript", "branch"),
        ("paper", "Document list", "user"),
        ("photos", "Drive photos", "user"),
        ("plan", "Plans, tasks", "branch"),
        ("pos", "Orders", "branch"),
        ("research", "Recent searches", "branch"),
        ("retail", "Branches, stock", "branch"),
        ("slides", "Presentations", "user"),
        ("tasks", "Tasks, autotasks", "branch"),
        ("tax", "Fiscal document", "branch"),
        ("timeclock", "Timeclock entries", "branch"),
        ("vision", "Image analysis", "branch"),
    ];
    for &(app, resource, scope) in &expected {
        let Some(row) = row_for(&rows, app, resource) else {
            assert!(false, "{app} / {resource} inventoried");
            return;
        };
        assert_eq!(row.scope.as_str(), scope, "{app} / {resource} scope");
        let evidence = row.sources
            .iter()
            .map(|rel| read(rel).to_lowercase())
            .collect::<Vec<_>>()
            .join("\n");
        let token = if scope == "user" { "owner" } else { "branch" };
        assert!(evidence.contains(token), "{app} cites source naming its {scope} boundary");
    }
    let Some(notes) = row_for(&rows, "notes", "Sticky note") else {
        assert!(false, "notes row");
        return;
    };
    assert_eq!(notes.scope, "user");
    let Some(drive_personal) = row_for(&rows, "drive", "Personal file") else {
        assert!(false, "personal drive row");
        return;
    };
    assert_eq!(drive_personal.scope, "user");
    let Some(drive_bot) = row_for(&rows, "drive", "Bot file") else {
        assert!(false, "bot drive row");
        return;
    };
    assert_eq!(drive_bot.scope, "bot");
    let Some(business_plan) = row_for(&rows, "goals", "Company business") else {
        assert!(false, "business plan row");
        return;
    };
    assert_eq!(business_plan.scope, "organization");
    let Some(storefront) = row_for(&rows, "products", "Public storefront") else {
        assert!(false, "storefront row");
        return;
    };
    assert_eq!(storefront.scope, "shared catalog");
    let Some(metadata) = row_for(&rows, "store", "Built-in app") else {
        assert!(false, "store metadata row");
        return;
    };
    assert_eq!(metadata.scope, "shared catalog");
    let mut local_apps: Vec<String> = rows
        .iter()
        .filter(|row| row.scope == "local")
        .map(|row| row.app.clone())
        .collect();
    local_apps.sort();
    assert_eq!(local_apps.join(","), "calculator,clock,notepad,store,timer,weather");
}

#[test]
fn shared_resolver_policy_and_scheduler_implement_documented_precedence() {
    let resolver = read("botserver/crates/botsecurity-core/src/scope.rs");
    let branch_function = between(
        &resolver,
        "pub fn branch_from_jwt(",
        "/// Resolves the branch for the caller using a connection from the pool",
    );
    ordered(
        &branch_function,
        &[
            "branch_from_claim(headers)",
            "email_from_jwt(headers).or_else(|| email_from_session(headers))",
            "SELECT branch_id FROM xrm_contacts",
            "crate::tenant::branch_from_user_binding",
        ],
        "branch resolver",
    );
    assert!(!branch_function.contains("x-user-id") && !branch_function.contains("X-User-ID"));
    assert!(between(&resolver, "pub fn branch_from_claim(", "/// The Bearer token").contains("verify_saas_jwt"));
    assert!(between(&resolver, "pub fn email_from_session(", "/// Extracts the server-minted").contains("lookup_session_cache"));

    let policy = read("botserver/crates/botsecurity-auth/src/access_policy.rs");
    let tenant = between(&policy, "pub fn tenant_in_scope(", "/// The authorization decision");
    ordered(
        &tenant,
        &[
            "let (Some(resource_org), Some(caller_org))",
            "resource_org.is_nil() || caller_org.is_nil() || resource_org != caller_org",
            "None => true",
            "!branch.is_nil() && caller_branch == Some(branch)",
        ],
        "tenant scope",
    );
    let evaluate = between(&policy, "pub fn evaluate(", "#[cfg(test)]");
    ordered(
        &evaluate,
        &[
            "Decision::Deny(DenyReason::Unauthenticated)",
            "Decision::Deny(DenyReason::MissingScope)",
            "Decision::Deny(DenyReason::CrossOrganization)",
            "Decision::Deny(DenyReason::CrossBranch)",
            "resource.owner_id",
        ],
        "evaluation",
    );

    let automation = read("botserver/crates/botcore/src/automation/mod.rs");
    assert!(automation.contains("BranchMismatch") && automation.contains("bot_branch_id != automation_branch_id"));
    let delayed = read("botserver/crates/botautomation/src/delayed_authorization.rs");
    for field in ["owner_user_id", "org_id", "branch_id"] {
        let marker = format!("pub {field}");
        assert!(delayed.contains(marker.as_str()), "DelayedWorkScope carries {field}");
    }
    for refusal in ["MissingOwner", "OrgChanged", "BranchChanged"] {
        let marker = format!("Refusal::{refusal}");
        assert!(delayed.contains(marker.as_str()), "delayed work refuses {refusal}");
    }
    let count_stats = read("botserver/crates/bottickets/src/ui/handle_stats_by_status.rs");
    let branch_eq = match Regex::new(r"branch_id\.eq\(branch_id\)") {
        Ok(regex) => regex,
        Err(error) => {
            assert!(false, "regex: {error}");
            return;
        }
    };
    assert!(branch_eq.find_iter(&count_stats).count() >= 4, "ticket counts and stats filter branch");
    assert!(read("botserver/crates/botpeople/src/export.rs").contains("branch_id"));
    assert!(read("botserver/crates/botanalytics/src/goals/export_scope.rs").contains("record.branch_id != branch_id"));
    assert!(read("botserver/crates/botretail/src/mutations.rs").contains("WHERE branch_id = $1"), "top product sales query is scoped to the resolved branch");
    assert!(read("botserver/crates/botproducts/src/create_product.rs").contains("products::is_public.eq(true)"));
}

#[test]
fn branch_switch_is_an_identity_boundary_in_personal_state() {
    let local = MemoryStorage::with(&[("gb-offline-draft:doc-1", "private draft")]);
    let mut isolation = Isolation::new(local, MemoryStorage::new());
    let user_a = UserIdentity::new("u1").org("org-a").branch("branch-a1");
    let user_a_other_branch = UserIdentity::new("u1").org("org-a").branch("branch-a2");
    let user_b = UserIdentity::new("u2").org("org-a").branch("branch-a1");
    let user_c = UserIdentity::new("u3").org("org-b").branch("branch-b1");
    assert_ne!(identity_of(&user_a), identity_of(&user_a_other_branch));
    assert_ne!(identity_of(&user_a), identity_of(&user_b));
    assert_ne!(identity_of(&user_a), identity_of(&user_c));
    let first = isolation.apply_identity(&user_a);
    assert_eq!(first.current, "org-a|branch-a1|u1");
    let switched = isolation.apply_identity(&user_a_other_branch);
    assert!(switched.changed);
    assert_eq!(isolation.local.get("gb-offline-draft:doc-1"), None);
}
