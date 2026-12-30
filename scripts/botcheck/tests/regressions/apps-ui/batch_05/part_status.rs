use super::*;

// ─────────────────────────────────────────────────────────────────────────────
// 3. integrations_status.test.js
// ─────────────────────────────────────────────────────────────────────────────

pub(crate) fn status_state_view(
    mark: &str,
    title: &str,
    copy: &str,
    action: &str,
    action_label: &str,
    is_error: bool,
) -> String {
    catalog_state_view(mark, title, copy, action, action_label, is_error)
}

#[derive(Default)]
pub(crate) struct StatusState {
    pub(crate) connectors: Vec<CatalogConnection>,
}

pub(crate) fn status_render_connected(root: &mut CatalogRoot, state: &StatusState) {
    let count = state.connectors.len();
    root.node_mut("[data-connected-status]").text_content = format!(
        "{} connected service{}",
        count,
        if count == 1 { "" } else { "s" }
    );
    if count == 0 {
        root.node_mut("[data-connected-view]").inner_html = status_state_view(
            "0",
            "No connected services yet",
            "Open an available provider in Explore and use Connect to store its credentials in the secure vault.",
            "show-explore",
            "Explore providers",
            false,
        );
        return;
    }
    let rows: String = state
        .connectors
        .iter()
        .map(|row| {
            let name = if row.display_name.is_empty() {
                title_case(&row.provider_slug, "Connection")
            } else {
                row.display_name.clone()
            };
            let scopes = if row.granted_scopes.is_empty() {
                "No scopes recorded".to_string()
            } else {
                row.granted_scopes.join(", ")
            };
            format!(
                "<tr><td><span class=\"integrations-connected-name\">{}</span></td><td>{}</td><td><span class=\"integrations-shared\">{}</span></td></tr>",
                escape_html(&name),
                escape_html(&row.status),
                escape_html(&scopes)
            )
        })
        .collect();
    root.node_mut("[data-connected-view]").inner_html = format!(
        "<div class=\"integrations-table-wrap\"><table class=\"integrations-connected-table\"><tbody>{}</tbody></table></div><p class=\"integrations-readonly-note\">Credentials stay in the server-side vault; this inventory only shows sanitized metadata.</p>",
        rows
    );
}

pub(crate) fn status_render_connected_unavailable(root: &mut CatalogRoot) {
    root.node_mut("[data-connected-status]").text_content = "Status unavailable".to_string();
    root.node_mut("[data-connected-view]").inner_html = status_state_view(
        "!",
        "Status unavailable",
        "The workspace context service did not answer, so connections cannot be listed right now. This is a status check failure, not a disconnected account. The provider catalog in Explore remains available.",
        "retry-connected",
        "Check again",
        true,
    );
}

pub(crate) fn status_render_connected_error(root: &mut CatalogRoot, reason: &str) {
    root.node_mut("[data-connected-status]").text_content = "Status unavailable".to_string();
    let mut copy = "The connection service did not answer this request, so the list cannot be shown. This is a status check failure, not a disconnected account.".to_string();
    if !reason.is_empty() {
        copy.push_str(&format!(" Reported cause: {reason}."));
    }
    root.node_mut("[data-connected-view]").inner_html = status_state_view(
        "!",
        "Status unavailable",
        &copy,
        "retry-connected",
        "Check again",
        true,
    );
}

#[test]
pub(crate) fn integrations_status_fixtures_and_source_contracts() {
    let mut c = Checker::new();

    let mut root = CatalogRoot::default();
    let mut state = StatusState::default();
    state.connectors = vec![CatalogConnection {
        id: "conn-1".to_string(),
        display_name: "Work Gmail".to_string(),
        provider_slug: "gmail".to_string(),
        auth_kind: "oauth2".to_string(),
        status: "connected".to_string(),
        granted_scopes: vec!["gmail.readonly".to_string()],
        visibility: "private".to_string(),
        credential_version: 2,
        expires_at: None,
    }];
    status_render_connected(&mut root, &state);
    c.check(
        root.text("[data-connected-status]") == "1 connected service",
        "success branch reports the real count",
    );
    c.check(
        root.html("[data-connected-view]").contains("Work Gmail"),
        "success branch renders the connection row",
    );
    c.check(
        root.html("[data-connected-view]").contains("gmail.readonly"),
        "success branch shows the granted scope",
    );

    let mut root = CatalogRoot::default();
    let state = StatusState::default();
    status_render_connected(&mut root, &state);
    c.check(
        root.text("[data-connected-status]") == "0 connected services",
        "empty success reports zero, not a failure",
    );
    c.check(
        root.html("[data-connected-view]")
            .contains("No connected services yet"),
        "empty success offers the explore action",
    );

    let mut root = CatalogRoot::default();
    status_render_connected_unavailable(&mut root);
    let unavailable = root.html("[data-connected-view]");
    c.check(
        root.text("[data-connected-status]") == "Status unavailable",
        "load failure reports status unavailable",
    );
    c.check(
        unavailable.contains("Status unavailable"),
        "card headline is the failure, not a connection",
    );
    c.check(
        unavailable.contains("data-action=\"retry-connected\""),
        "failure offers a retry action",
    );
    c.check(
        !unavailable.contains("could not be loaded"),
        "no 'could not be loaded' string is presented as a connection state",
    );
    c.check(
        unavailable.contains("not a disconnected account"),
        "copy explicitly distinguishes failure from disconnected",
    );

    let mut root = CatalogRoot::default();
    status_render_connected_error(&mut root, "HTTP 504");
    let errored = root.html("[data-connected-view]");
    c.check(
        errored.contains("HTTP 504"),
        "reported cause is shown",
    );
    c.check(
        errored.contains("data-action=\"retry-connected\""),
        "error branch offers retry",
    );
    c.check(
        !errored.contains("could not be loaded"),
        "error branch never claims a connection state",
    );

    let render_src = format!(
        "{}\n{}",
        read_repo("botui/ui/suite/integrations/modules/02_render.js"),
        read_repo("botui/ui/suite/integrations/modules/02_render_connected.js"),
    );
    let test_cell_src = read_repo("botui/ui/suite/integrations/modules/02a_render_test_cell.js");
    for marker in [
        "namespace.renderConnected = function",
        "connected service\" + (state.connectors.length === 1 ? \"\" : \"s\")",
        "No connected services yet",
        "namespace.renderConnectedUnavailable = function",
        "Status unavailable",
        "not a disconnected account",
        "namespace.renderConnectedError = function",
        "Reported cause: ",
        "\"retry-connected\", \"Check again\"",
        "namespace.buildTestCell = function",
    ] {
        let source = if marker.starts_with("namespace.buildTestCell") {
            &test_cell_src
        } else {
            &render_src
        };
        c.contains(source, marker, &format!("integrations module keeps {marker}"));
    }
    c.finish();
}

