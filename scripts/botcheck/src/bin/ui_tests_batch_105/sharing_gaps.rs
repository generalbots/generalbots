use super::support::{absent, between, find_index, read, require_file, require_text};

const SHARE_UI: &str = "botui/ui/suite/js/collab-share.js";
const LINK_DTO: &str = "botserver/src/main_module/routes/collab_routes/dto.rs";
const LINK_PERMISSIONS: &str = "botserver/src/main_module/routes/collab_routes/links.rs";
const SHARED_LINK: &str = "botserver/crates/botdocs/src/shared_link.rs";
const EXPORT_HANDLERS: &str = "botserver/crates/botdocs/src/handlers_api/export.rs";

#[test]
fn generic_share_dialog_has_no_built_in_link_policy_controls() {
    require_file(
        "botui/ui/suite/docs/modules/15_readonly.js",
        "expires_in_hours",
        "Docs adapter sends the supported expiry field",
    );
    require_file(SHARE_UI, "function createLink() {", "createLink is shipped");
    require_file(
        SHARE_UI,
        r#"id="gbs-create-link""#,
        "the Create-link button is shipped",
    );
    require_file(
        SHARE_UI,
        r#"id="gbs-link-role""#,
        "the link-role selector is shipped",
    );

    let mint = between(SHARE_UI, "function createLink() {", "\n  function revokeLink(");
    for marker in [
        r#"api("/api/collab/links", {"#,
        r#"method: "POST","#,
        "resource_type: state.resourceType,",
        "resource_id: state.resourceId,",
        "role: role",
    ] {
        require_text(&mint, marker, &format!("mint POST must still carry {marker}"));
    }

    require_file(
        LINK_DTO,
        "pub expires_in_hours: Option<i64>,",
        "backend LinkBody accepts an expiry",
    );
    require_file(
        LINK_PERMISSIONS,
        ".expires_in_hours",
        "backend reads the requested expiry",
    );

    absent(
        &mint,
        &[
            "expires_in_hours",
            "expires_at",
            "expiry",
            "expires",
            "password",
            "watermark",
            "allow_download",
            "allowlist",
            "domain_allow",
            "domain-allow",
        ],
        "link-policy fields in the mint POST",
    );

    let ui = read(SHARE_UI);
    absent(
        &ui,
        &[
            "gbs-expiry",
            "gbs-password",
            "gbs-domain",
            "gbs-watermark",
            "gbs-download",
            "expires_in_hours",
            "expires_at",
            "password",
            "watermark",
            "allow_download",
            "domain_allowlist",
            "domain-allowlist",
        ],
        "link-policy controls in the share dialog",
    );
}

#[test]
fn shared_link_capability_endpoint_reads_by_link_owner_only() {
    let shared_src = read(SHARED_LINK);
    require_text(
        &shared_src,
        "pub async fn handle_shared_document(",
        "shared-document route is shipped",
    );
    require_text(&shared_src, "async fn load_link(", "token lookup is shipped");
    require_text(
        &shared_src,
        "FROM resource_links WHERE token = $1",
        "lookup is keyed by token alone",
    );
    require_text(
        &shared_src,
        "resolve_owner(&state, &link)",
        "namespace comes from the link owner",
    );
    require_text(
        &shared_src,
        "load_document_from_drive(&state, &owner_id, &link.resource_id)",
        "content is loaded from the link owner's namespace",
    );

    let handler = between(
        SHARED_LINK,
        "pub async fn handle_shared_document(",
        "async fn load_link(",
    );
    let lookup = between(
        SHARED_LINK,
        "async fn load_link(",
        "/// Owner namespace of the linked document.",
    );
    let no_scope = [
        "decide(",
        "principal",
        "org_id",
        "organization_id",
        "AuthenticatedUser",
        "DocUser",
        "grantee_id",
        "grantee_type",
    ];
    absent(&handler, &no_scope, "principal org scope / decide() in the shared route");
    let mut lookup_forbidden = no_scope.to_vec();
    lookup_forbidden.push("AND owner_id");
    lookup_forbidden.push("AND org_id");
    absent(&lookup, &lookup_forbidden, "principal org scope in the token lookup");
    absent(
        &shared_src,
        &["decide(", "principal", "org_id"],
        "any ACL decision in shared_link.rs",
    );
}

#[test]
fn export_handlers_gate_by_role_before_loading_any_document() {
    const FORMATS: &[&str] = &["pdf", "docx", "odt", "md", "html", "txt"];
    let src = read(EXPORT_HANDLERS);
    require_text(&src, "export_decision(", "export gate is shipped");
    for fmt in FORMATS {
        require_text(
            &src,
            &format!("pub async fn handle_export_{fmt}("),
            &format!("export handler {fmt} is shipped"),
        );
    }
    let loader = between(
        EXPORT_HANDLERS,
        "fn load_export_document(",
        "pub async fn handle_export_md(",
    );
    let gate = find_index(&loader, "export_decision(", "loader role gate");
    let load = find_index(
        &loader,
        "load_document_from_drive(",
        "loader document load",
    );
    assert!(
        gate < load,
        "role gate must precede document load :: <{}>",
        loader.chars().take(500).collect::<String>()
    );
}
