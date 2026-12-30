use super::support::{
    locale_catalog, require, require_locale_key, require_text, suite, translate,
};
use std::collections::BTreeMap;

const DOCS_KEYS: [&str; 6] = [
    "docs-shared-by",
    "docs-shared-with-you",
    "docs-role-viewer",
    "docs-role-commenter",
    "docs-role-editor",
    "docs-role-owner",
];

#[derive(Clone, Debug)]
struct Row {
    id: &'static str,
    title: &'static str,
    shared: bool,
    owner_id: Option<&'static str>,
    owner_name: Option<&'static str>,
    shared_role: Option<&'static str>,
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn role_label(row: &Row, catalog: &BTreeMap<String, String>) -> Result<String, String> {
    let raw = match &row.shared_role {
        Some(value) => value.to_string(),
        None => String::new(),
    };
    let role = raw.to_lowercase();
    let fallback = match role.as_str() {
        "viewer" => "Can view",
        "commenter" => "Can comment",
        "editor" => "Can edit",
        "owner" => "Owner",
        _ => return Ok(String::new()),
    };
    translate(catalog, &format!("docs-role-{role}"), fallback, &[])
}

fn share_badge(row: &Row, catalog: &BTreeMap<String, String>) -> Result<String, String> {
    if !row.shared {
        return Ok(String::new());
    }
    let owner = match &row.owner_name {
        Some(value) => value.trim().to_string(),
        None => String::new(),
    };
    let label = if owner.is_empty() {
        translate(catalog, "docs-shared-with-you", "Shared with you", &[])?
    } else {
        translate(
            catalog,
            "docs-shared-by",
            "Shared by { $owner }",
            &[("owner", &owner)],
        )?
    };
    let role = role_label(row, catalog)?;
    let badge = format!(
        "<span class=\"dc-share-badge\">{}</span>",
        escape_html(&label)
    );
    if role.is_empty() {
        Ok(badge)
    } else {
        Ok(format!(
            "{badge}<span class=\"dc-share-role\">{}</span>",
            escape_html(&role)
        ))
    }
}

fn row_html(row: &Row, catalog: &BTreeMap<String, String>) -> Result<String, String> {
    let title = if row.title.is_empty() {
        "Untitled Document"
    } else {
        row.title
    };
    let badge = share_badge(row, catalog)?;
    let share_line = if badge.is_empty() {
        String::new()
    } else {
        format!("<span class=\"dc-share-line\">{badge}</span>")
    };
    Ok(format!(
        "<button type=\"button\" class=\"dc-file-row\" data-doc-id=\"{}\" style=\"display:block;width:100%;text-align:left;padding:10px 12px;margin:0 0 4px;border:0;border-radius: var(--id-radius-sm);background:transparent;color:var(--id-ink);font-size: var(--id-text-xs);cursor:pointer;\">{}{}</button>",
        escape_html(row.id),
        escape_html(title),
        share_line
    ))
}

fn role_label_for(row: &Row, catalog: &BTreeMap<String, String>) -> Result<String, String> {
    role_label(row, catalog)
}

#[test]
fn issue_4129_docs_shared_sidebar_offline() -> Result<(), String> {
    let rows = suite("docs/modules/00c_sidebar_row.js")?;
    for needle in [
        "function shareBadge(row)",
        "function rowHtml(item)",
        "window.DocsSidebarRows = { badge: shareBadge, html: html, roleLabel: roleLabel, row: rowHtml };",
    ] {
        require_text(&rows, needle, "sidebar row renderer shipped")?;
    }
    let html = suite("docs/docs.html")?;
    require_text(&html, "00c_sidebar_row.js", "docs.html loads the row renderer")?;
    let boot = suite("docs/modules/00_boot.js")?;
    require_text(
        &boot,
        "window.DocsSidebarRows.html(items)",
        "offline fallback delegates to the shared row renderer",
    )?;

    let en = locale_catalog("en", "docs-nav.ftl")?;
    let pt = locale_catalog("pt-BR", "docs-nav.ftl")?;

    let own_row = Row {
        id: "own-1",
        title: "My draft",
        shared: false,
        owner_id: None,
        owner_name: None,
        shared_role: None,
    };
    let shared_row = Row {
        id: "shared-1",
        title: "Quarterly plan",
        shared: true,
        owner_id: Some("550e8400-e29b-41d4-a716-446655440000"),
        owner_name: Some("Alice"),
        shared_role: Some("editor"),
    };
    let renamed_row = Row {
        id: shared_row.id,
        title: "Quarterly plan (renamed)",
        shared: true,
        owner_id: shared_row.owner_id,
        owner_name: shared_row.owner_name,
        shared_role: shared_row.shared_role,
    };

    let own_html = row_html(&own_row, &en)?;
    require(
        own_html.contains("My draft"),
        "owned row keeps its title",
    )?;
    require(
        !own_html.contains("dc-share-badge"),
        "owned row has no share badge",
    )?;
    require(
        !own_html.contains("Shared by"),
        "owned row has no share copy",
    )?;

    let shared_html = row_html(&shared_row, &en)?;
    require(
        shared_html.contains("dc-share-badge"),
        "shared row carries a badge",
    )?;
    require(
        shared_html.contains("Shared by Alice"),
        "shared row names the owner",
    )?;
    require(
        shared_html.contains("Can edit"),
        "shared row shows the effective role",
    )?;
    require(
        shared_html.contains("data-doc-id=\"shared-1\""),
        "shared row still opens by id",
    )?;
    let badge = share_badge(&shared_row, &en)?;
    require(
        !badge.contains("shared-1"),
        "badge text is not a document id",
    )?;
    require(
        !badge.contains("550e8400"),
        "badge text is not a raw account id",
    )?;
    require(
        role_label_for(&shared_row, &en)? == "Can edit",
        "role label helper returns the effective role",
    )?;

    let renamed_html = row_html(&renamed_row, &en)?;
    require(
        renamed_html.contains("Quarterly plan (renamed)"),
        "renamed title renders",
    )?;
    require(
        renamed_html.contains("dc-share-badge"),
        "renamed shared row keeps the badge",
    )?;
    require(
        renamed_html.contains("Shared by Alice"),
        "renamed shared row keeps the owner",
    )?;

    let unknown = Row {
        id: "shared-2",
        title: "Incoming",
        shared: true,
        owner_id: None,
        owner_name: None,
        shared_role: None,
    };
    let unknown_html = row_html(&unknown, &en)?;
    require(
        unknown_html.contains("Shared with you"),
        "missing owner falls back to a generic badge",
    )?;
    require(
        !unknown_html.contains("dc-share-role"),
        "missing role does not invent a role",
    )?;

    let pt_html = row_html(&shared_row, &pt)?;
    require(
        pt_html.contains("Compartilhado por Alice"),
        "pt-BR badge uses the localized copy",
    )?;
    require(
        pt_html.contains("Pode editar"),
        "pt-BR role uses the localized copy",
    )?;

    for key in DOCS_KEYS {
        require_locale_key("botlib/locales/{locale}/docs-nav.ftl", key)?;
    }

    let metadata = read_server("botserver/crates/botdocs/src/types_core.rs")?;
    require_text(&metadata, "pub shared: bool", "metadata carries the share flag")?;
    require_text(
        &metadata,
        "pub owner_name: Option<String>",
        "metadata carries the owner label",
    )?;
    require_text(
        &metadata,
        "pub shared_role: Option<String>",
        "metadata carries the effective role",
    )?;

    let list = read_server("botserver/crates/botdocs/src/handlers_api/list.rs")?;
    require_text(
        &list,
        "shared_owner_and_role",
        "list resolves owner and role from the ACL",
    )?;
    require_text(
        &list,
        "owner_display_name",
        "list resolves an owner display name",
    )?;
    require_text(&list, "shared: true", "shared rows are marked as shared")?;
    require_text(
        &list,
        "role_token(role)",
        "list carries a stable role token",
    )?;

    let acl = read_server("botserver/crates/botdocs/src/handlers_api/export_acl.rs")?;
    require_text(
        &acl,
        "shared_owner_and_role",
        "ACL resolves owner and role together",
    )?;

    let share = read_server("botserver/crates/botdocs/src/handlers_api/export_acl_share.rs")?;
    for (needle, label) in [
        (
            "fn preferred_owner_label",
            "owner label prefers a name over an id",
        ),
        ("fn is_display_name", "id-shaped values are rejected as names"),
        (
            "pub(crate) fn owner_display_name",
            "owner lookup helper shipped",
        ),
        ("pub(crate) fn role_token", "role token helper shipped"),
    ] {
        require_text(&share, needle, label)?;
    }

    let fragments = read_server("botserver/crates/botdocs/src/ui_fragments/mod.rs")?;
    for (needle, label) in [
        ("if !m.shared", "server card branches on the share flag"),
        (
            "data-i18n=\"docs-shared-by\"",
            "server badge uses the catalog key",
        ),
        (
            "data-i18n=\"docs-role-editor\"",
            "server role uses the catalog key",
        ),
        ("dc-metadata-card", "server card still opens the document"),
    ] {
        require_text(&fragments, needle, label)?;
    }
    Ok(())
}

fn read_server(rel: &str) -> Result<String, String> {
    super::support::read(rel)
}
