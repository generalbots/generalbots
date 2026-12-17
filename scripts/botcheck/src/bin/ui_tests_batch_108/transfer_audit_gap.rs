use super::support::{assert_scan_absent, find_index, read, require_text, scan_sources, span};

const TRANSFER: &str = "botserver/src/main_module/routes/collab_routes/transfer.rs";
const COLLAB_DIR: &str = "botserver/src/main_module/routes/collab_routes";
const STORAGE_CORE: &str = "botserver/crates/botdocs/src/storage_core.rs";
const STORAGE_DRIVE: &str = "botserver/crates/botdocs/src/storage_drive.rs";
const BOOK_SECURITY: &str = "botbook/src/09-security/README.md";

const LOGIN: &str = "botserver/crates/botcloud/src/api/login.rs";
const LOGIN_HELPERS: &str = "botserver/crates/botcloud/src/api/login_helpers.rs";
const LOGIN_UI: &str = "botui/ui/login/index.html";
const COMMAND_CATALOG: &str = "botserver/src/apps/commands/deep_link_params_for_app.rs";
const PREFIX_MAP: &str = "botserver/src/core/bot/endpoint_prefix_map.rs";
const RBAC_PUBLIC: &str = "botserver/crates/botsecurity-auth/src/rbac_middleware/routes_public.rs";

const DEV_LOGIN_DIRS: &[&str] = &["botserver/crates/botcloud/src", "botui/ui/login"];
const SKIP_DIRS: &[&str] = &[
    "vendor",
    "node_modules",
    "target",
    "tests",
    "webtest-office-fidelity",
];

fn contains(rel_path: &str, needle: &str, msg: &str) {
    require_text(&read(rel_path), needle, msg);
}

fn between(rel_path: &str, start_marker: &str, end_marker: &str) -> String {
    let src = read(rel_path);
    span(
        &src,
        start_marker,
        end_marker,
        &format!("{rel_path} span"),
    )
    .to_string()
}

fn absent(text: &str, tokens: &[&str], what: &str) {
    let snippet: String = text.chars().take(200).collect();
    for token in tokens {
        assert!(
            !text.contains(token),
            "{what} must still be absent: found <{token}> :: <{snippet}>"
        );
    }
}

#[test]
fn transfer_is_metadata_only_no_document_bytes_move_between_namespaces() {
    contains(TRANSFER, "pub async fn transfer_ownership(", "transfer handler ships");
    contains(
        TRANSFER,
        "DELETE FROM resource_permissions",
        "old owner ACL row is removed",
    );
    contains(
        TRANSFER,
        "INSERT INTO resource_permissions",
        "new owner ACL row is inserted",
    );
    contains(TRANSFER, "record_activity(", "activity audit call ships");
    contains(TRANSFER, "\"transfer\"", "transfer activity verb ships");
    contains(
        BOOK_SECURITY,
        "revoke and ownership transfer are owner-only",
        "book discloses the owner-only transfer",
    );
    contains(
        BOOK_SECURITY,
        "Share, revoke, transfer, comment and version events are appended",
        "book discloses that transfer is an audit event",
    );
    contains(
        STORAGE_CORE,
        "pub fn get_user_docs_path(user_identifier: &str) -> String {",
        "docs namespace helper ships",
    );
    contains(
        STORAGE_CORE,
        "format!(\"users/{}/docs\", sanitize_owner(user_identifier))",
        "document keys are the owner namespace",
    );
    contains(
        STORAGE_DRIVE,
        "let base_path = get_user_docs_path(user_identifier);",
        "document writes resolve through that namespace",
    );

    let transfer_src = read(TRANSFER);
    let start = find_index(
        &transfer_src,
        "pub async fn transfer_ownership(",
        "transfer handler",
    );
    let handler = &transfer_src[start..];
    assert!(
        handler.contains("DELETE FROM resource_permissions")
            && handler.contains("INSERT INTO resource_permissions")
            && handler.contains("record_activity(")
            && handler.contains("\"transfer\""),
        "non-vacuity: transfer span must still update the ACL and audit row"
    );

    absent(
        handler,
        &[
            "get_user_docs_path",
            "save_document_to_drive",
            "load_document_from_drive",
            "put_object",
            "copy_object",
            "copyObjects",
            "copyObject",
            "namespace",
            "migrate",
            "meta.json",
            ".html",
            "docx",
        ],
        "document-byte migration in the transfer handler",
    );

    let scan = scan_sources(
        &[COLLAB_DIR],
        &[".rs"],
        &[
            "get_user_docs_path",
            "save_document_to_drive",
            "load_document_from_drive",
            "put_object",
            "copy_object",
            "migrate_document",
            "transfer_document",
            "document_namespace",
            "copy_documents",
        ],
        SKIP_DIRS,
    );
    assert_scan_absent(&scan, "a collab-route document migration path", 5, 20000);
}

#[test]
fn no_browser_reachable_second_real_user_in_local_dev() {
    contains(
        LOGIN,
        "pub(crate) async fn handle_login(",
        "cloud login handler ships",
    );
    contains(LOGIN, "/v2/sessions", "Zitadel v2 password verification ships");
    contains(
        LOGIN,
        "dev-only bootstrap admin (admin-credentials.json, present only in dev)",
        "single dev-admin fallback ships",
    );
    contains(
        LOGIN,
        "lookup_admin_credentials_user_id(&body.email, &body.password)",
        "dev login consults the one bootstrap credential",
    );
    contains(
        LOGIN_HELPERS,
        "pub(crate) fn credentials_authorize(",
        "single-credential authorization predicate ships",
    );
    contains(
        LOGIN_HELPERS,
        "cred_email.eq_ignore_ascii_case(email)",
        "predicate matches the one email in that file",
    );
    contains(
        LOGIN_HELPERS,
        "password_hash",
        "predicate verifies that file's hash",
    );
    contains(
        LOGIN_UI,
        "admin@localhost",
        "dev login page hardcodes the admin identity",
    );
    contains(
        LOGIN_UI,
        "password:'dev'",
        "dev login page hardcodes the dev password",
    );
    contains(
        COMMAND_CATALOG,
        "cmd(\"settings\", \"admin.users.list\", \"List users\", \"List organization users, roles and groups.\", &[], None, true),",
        "user-list verb is catalogued admin_only=true",
    );
    contains(
        PREFIX_MAP,
        "(\"/api/directory\", \"settings\")",
        "directory routes map to the settings app",
    );
    contains(
        PREFIX_MAP,
        "(\"/api/users\", \"settings\")",
        "user routes map to the settings app",
    );
    contains(
        RBAC_PUBLIC,
        "matching route permission found\" (403) even for a valid credential",
        "RBAC default-deny 403 is shipped",
    );

    let predicate = between(
        LOGIN_HELPERS,
        "pub(crate) fn credentials_authorize(",
        "pub(crate) fn lookup_admin_credentials_user_id(",
    );
    assert!(
        predicate.contains("cred_email.eq_ignore_ascii_case(email)"),
        "non-vacuity: predicate span must still pin one credential"
    );
    absent(
        &predicate,
        &[
            "list_users",
            "directory/users",
            "users/list",
            "dev_login",
            "dev-login",
            "login_as",
            "login-as",
            "impersonat",
            "switch_user",
            "user_picker",
            "selectUser",
        ],
        "second-user discovery/auth in the dev credential predicate",
    );

    let ui = read(LOGIN_UI);
    absent(
        &ui,
        &[
            "user-picker",
            "userPicker",
            "login-as",
            "loginAs",
            "dev-login",
            "switch-user",
            "selectUser",
            "list_users",
            "/api/directory/users",
        ],
        "second-user controls in the dev login page",
    );

    let scan = scan_sources(
        DEV_LOGIN_DIRS,
        &[".rs", ".js", ".html"],
        &[
            "dev_login",
            "dev-login",
            "login_as",
            "login-as",
            "impersonat",
            "switch_user",
            "switch-user",
            "user_picker",
            "user-picker",
            "selectUser",
            "list_users",
            "directory/users",
        ],
        SKIP_DIRS,
    );
    assert_scan_absent(
        &scan,
        "a browser-reachable second-user dev login path",
        10,
        20000,
    );
}
