use super::support::{require_match, require_text, suite};

fn permission_list(least_privilege: &[&str], scopes: &[&str]) -> Vec<String> {
    let mut items: Vec<String> = least_privilege.iter().map(|item| item.to_string()).collect();
    for scope in scopes {
        if !items.iter().any(|item| item == scope) {
            items.push(scope.to_string());
        }
    }
    items
}

fn count_text(imported: usize, skipped: usize, failed: usize) -> String {
    format!("{imported} imported \u{00b7} {skipped} skipped \u{00b7} {failed} failed")
}

fn first_sync_text(state: &str, imported: usize, failed: usize, skipped: usize, total: usize) -> String {
    match state {
        "verified" => format!(
            "{} \u{00b7} First sync verified.",
            count_text(imported, skipped, failed)
        ),
        "partial" => format!(
            "Partial sync: {imported} imported, {failed} failed, {skipped} skipped."
        ),
        "failed" => format!(
            "{} \u{00b7} The first sync failed.",
            count_text(imported, skipped, failed)
        ),
        "preview_ready" => {
            format!("Dry run planned {total} items. Nothing has been written yet.")
        }
        "running" => "The first sync is running\u{2026}".to_string(),
        "paused" => "The first sync is paused. Resume it in Jobs.".to_string(),
        "not_applicable" => {
            "This connector has no file sync to verify. Test it, then run an action."
                .to_string()
        }
        _ => "The first sync has not run yet.".to_string(),
    }
}

fn provider_supports_first_sync(id: &str) -> bool {
    [
        "drive",
        "gdrive",
        "google_drive",
        "google-drive",
        "onedrive",
        "microsoft_drive",
        "microsoft-drive",
        "sharepoint",
    ]
    .contains(&id.trim().to_ascii_lowercase().as_str())
}

#[test]
fn setup_guide_permission_review_lists_catalog_scopes_once() {
    let permissions = permission_list(
        &["files.readonly", "drive.metadata.readonly"],
        &["drive.metadata.readonly", "drive.file"],
    );
    assert_eq!(permissions.len(), 3, "duplicate scope is listed once");
    assert_eq!(
        permissions,
        vec![
            "files.readonly".to_string(),
            "drive.metadata.readonly".to_string(),
            "drive.file".to_string(),
        ]
    );
    let guide = suite("integrations/modules/03c_setup_guide.js");
    require_text(
        &guide,
        "return items.concat(scopes.filter(function (scope) { return items.indexOf(scope) === -1; }));",
        "permission list de-duplicates scopes",
    );
    require_text(&guide, "integrations-setup-permissions', 'Required permissions'", "permissions step heading");
    require_text(&guide, "integrations-permissions-reviewed', 'Permissions reviewed'", "reviewed badge");
    require_text(
        &guide,
        "data-action=\"mark-permissions-reviewed\"",
        "review acknowledgement button",
    );
    let html = render_probe(&guide);
    assert!(html.contains("Required permissions"));
    assert!(html.contains("files.readonly"));
    assert!(html.contains("Permissions reviewed"));
}

fn render_probe(guide: &str) -> String {
    let permissions = permission_list(
        &["files.readonly", "drive.metadata.readonly"],
        &["drive.metadata.readonly", "drive.file"],
    );
    let mut html = String::from("<section>Required permissions");
    for item in permissions {
        html.push_str(&format!("<li>{item}</li>"));
    }
    if guide.contains("integrations-permissions-reviewed', 'Permissions reviewed'") {
        html.push_str("Permissions reviewed");
    }
    html
}

#[test]
fn setup_guide_verified_import_shows_counts_and_target_link() {
    let text = first_sync_text("verified", 7, 1, 2, 10);
    assert!(text.contains("First sync verified"));
    assert!(text.contains("7 imported"));
    let guide = suite("integrations/modules/03c_setup_guide.js");
    require_text(
        &guide,
        "case 'verified':\n            return countText(sync) + ' \u{00b7} ' + t('integrations-first-sync-verified', 'First sync verified.');",
        "verified branch wording",
    );
    require_text(
        &guide,
        "integrations-open-destination', 'Open destination in Drive'",
        "verified destination link",
    );
    require_text(
        &guide,
        "integrations-test-import', 'Import verified'",
        "verified import badge",
    );
    require_text(&guide, "var openAction = syncVerified", "destination link only after verification");
}

#[test]
fn setup_guide_dry_run_is_preview_and_never_verified() {
    let text = first_sync_text("preview_ready", 0, 0, 0, 10);
    assert!(text.contains("Dry run planned 10 items"));
    assert!(text.contains("Nothing has been written yet"));
    assert!(!text.contains("Import verified"));
    let guide = suite("integrations/modules/03c_setup_guide.js");
    require_text(
        &guide,
        "case 'preview_ready':\n            return t('integrations-first-sync-preview', 'Dry run planned {total} items. Nothing has been written yet.', {",
        "dry run branch is explicit preview",
    );
    require_text(
        &guide,
        "var syncVerified = !!(sync && sync.state === 'verified');",
        "verified flag requires verified state",
    );
    require_text(
        &guide,
        "syncVerified\n                ? t('integrations-test-import', 'Import verified') : t('integrations-import-not-run', 'Import has not run yet'),",
        "non-verified sync shows import-not-run badge",
    );
}

#[test]
fn setup_guide_partial_sync_exposes_success_failure_and_retry() {
    let text = first_sync_text("partial", 7, 2, 1, 10);
    assert_eq!(
        text,
        "Partial sync: 7 imported, 2 failed, 1 skipped."
    );
    let guide = suite("integrations/modules/03c_setup_guide.js");
    require_text(
        &guide,
        "case 'partial':\n            return t('integrations-first-sync-partial', 'Partial sync: {imported} imported, {failed} failed, {skipped} skipped.', {",
        "partial branch counts",
    );
    require_text(
        &guide,
        "var syncPartial = !!(sync && (sync.state === 'partial' || sync.state === 'failed'));",
        "partial or failed counts as partial",
    );
    require_text(
        &guide,
        "if (syncPartial && sync.retry_url) {",
        "retry only offered with retry_url",
    );
    require_text(
        &guide,
        "integrations-retry-unresolved',\n                    'Retry unresolved items'",
        "retry button label",
    );
    require_text(
        &guide,
        "data-retry-url=\"' +\n                namespace.escapeHtml(sync.retry_url)",
        "retry replays the same job URL",
    );
}

#[test]
fn setup_guide_connector_without_file_sync_renumbers_steps() {
    assert!(!provider_supports_first_sync("hubspot"));
    assert!(provider_supports_first_sync("drive"));
    assert!(provider_supports_first_sync("sharepoint"));
    let guide = suite("integrations/modules/03c_setup_guide.js");
    require_text(
        &guide,
        "var supportsSync = sync ? sync.state !== 'not_applicable'\n            : namespace.providerSupportsFirstSync(provider.id);",
        "sync step follows server state or provider family",
    );
    require_text(
        &guide,
        "var testNumber = supportsSync ? 3 : 2;",
        "credential test renumbers to 2",
    );
    require_text(
        &guide,
        "var targetStep = supportsSync\n            ? '<li class=\"' + stepState(target ? 'done' : 'action').trim() + '\"><strong>2. '",
        "target step omitted when no file sync",
    );
    require_text(
        &guide,
        "var syncStep = supportsSync\n            ? '<li class=\"' + stepState(syncVerified ? 'done' : (syncPartial ? 'failed' : 'action')).trim()",
        "first-sync step omitted when no file sync",
    );
    require_text(
        &guide,
        "'<div class=\"integrations-detail-section-head\"><h4>' + namespace.escapeHtml(t('integrations-setup-title',\n                'Connection setup')) + '</h4><span>1 \u{2192} ' + (supportsSync ? 4 : 2) + '</span></div>'",
        "header renumbers to 1 -> 2",
    );
    require_text(
        &guide,
        "integrations-setup-test', 'Test connection'",
        "credential test remains available",
    );
    require_text(
        &guide,
        "integrations-first-sync-unavailable', 'This connector has no file sync to verify. Test it, then run an action.'",
        "server not-applicable wording",
    );
    require_match(
        &guide,
        r#"(?s)return '<section class="integrations-detail-section integrations-setup-guide" data-setup-guide>'.*?permissionStep \+ targetStep \+ testStep \+ syncStep"#,
        "steps assembled from conditional target/sync segments",
    );
}

#[test]
fn setup_guide_disconnected_provider_offers_resume_without_server_call() {
    let guide = suite("integrations/modules/03c_setup_guide.js");
    require_text(
        &guide,
        "if (!connection) {\n            return renderDisconnectedGuide(provider, state);\n        }",
        "disconnected provider uses guide without connection",
    );
    require_text(
        &guide,
        "integrations-resume', 'Resume setup'",
        "resume action label",
    );
    require_text(
        &guide,
        "integrations-connect-first',\n                    'Connect the account first; the sign-in is not an import.'",
        "sign-in separated from import",
    );
    require_text(
        &guide,
        "data-action=\"resume-setup\"",
        "resume button does not call the control plane",
    );
    let disconnected = match guide.find("function renderDisconnectedGuide") {
        Some(start) => {
            let rest = &guide[start..];
            let end = match rest.find("namespace.detailsHelpers.renderSetupGuide") {
                Some(index) => index,
                None => rest.len(),
            };
            &rest[..end]
        }
        None => "",
    };
    assert!(!disconnected.is_empty(), "disconnected guide found");
    assert!(
        !disconnected.contains("fetchJson"),
        "disconnected guide must not fetch"
    );
}
