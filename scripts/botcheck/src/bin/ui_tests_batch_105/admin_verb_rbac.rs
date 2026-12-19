use super::support::{
    between, count_matches, find_index, ordered, read, require_file, require_text,
};

const AUTH: &str = "botserver/src/core/bot/api_catalog/command_auth.rs";
const EXEC: &str = "botserver/src/core/bot/api_catalog/execute_command.rs";
const VERB_ENDPOINTS: &str = "botserver/src/apps/commands/verb_endpoints/mod.rs";
const OFFICE: &str = "botserver/src/apps/commands/app_commands_extra/table/office_review_ops.rs";

const DERIVE: &str = "#[derive(Debug, Clone, Copy, PartialEq, Eq)]";
const AUTH_FN: &str = "pub(super) fn authorize_admin_command(";
const ROLE_FN: &str = "pub(super) fn resolve_gated_role(";
const TESTS_MARK: &str = "#[cfg(test)]";
const EXEC_FN: &str = "pub async fn execute_command(";
const REVERSE_FN: &str =
    "pub fn admin_only_verb_binding(method: &str, path: &str) -> bool {";

#[test]
fn typed_command_auth_error_uses_fixed_messages_and_fails_closed() {
    let type_span = between(
        AUTH,
        DERIVE,
        "impl From<CommandAuthError> for String {",
    );
    ordered(
        &type_span,
        &[
            "pub(super) enum CommandAuthError {",
            "    AdminRequired,",
            "    RoleUnresolved,",
            "impl CommandAuthError {",
            "    pub(super) fn sanitized_message(self) -> &'static str {",
            r#"            Self::AdminRequired => "command denied: admin role required","#,
            r#"            Self::RoleUnresolved => "command denied: caller role could not be resolved","#,
        ],
        "typed error variants and their fixed sanitized messages",
    );

    let conversion = between(
        AUTH,
        "impl From<CommandAuthError> for String {",
        "/// Pure decision table",
    );
    ordered(
        &conversion,
        &[
            "    fn from(error: CommandAuthError) -> Self {",
            "        error.sanitized_message().to_string()",
        ],
        "error converts only through the fixed message",
    );

    let decision = between(
        AUTH,
        AUTH_FN,
        "/// True when the catalog marks the named verb admin-only.",
    );
    require_text(
        &decision,
        ") -> Result<(), CommandAuthError> {",
        "the gate returns the typed error, not a raw String",
    );
    ordered(
        &decision,
        &[
            "    if !admin_only {",
            "        return Ok(());",
            "    match role {",
            "        Some(crate::security::user_role::ROLE_ADMIN) => Ok(()),",
            "        Some(_) => Err(CommandAuthError::AdminRequired),",
            "        None => Err(CommandAuthError::RoleUnresolved),",
        ],
        "fail-closed admin decision table",
    );

    let resolve = between(AUTH, ROLE_FN, TESTS_MARK);
    ordered(
        &resolve,
        &[
            "    state.conn.get().ok()?;",
            "    let org_id = bot_org(state, bot_id);",
            "    let role = resolve_user_role_for_bot(&state.conn, user_id, bot_id, org_id);",
            "    (!role.is_empty()).then_some(role)",
        ],
        "a pool failure leaves the gated role unresolved",
    );
    assert_eq!(
        count_matches(&resolve, "resolve_user_role_for_bot("),
        1,
        "role resolution must call the shared tenant resolver exactly once"
    );
}

#[test]
fn catalog_verb_gate_and_api_exec_route_gate_both_deny_before_execution() {
    let src = read(EXEC);
    require_text(
        &src,
        "use super::command_auth::{authorize_admin_command, authorize_catalog_command, resolve_gated_role};",
        "executor imports the typed gate helpers",
    );
    let exec_start = find_index(&src, EXEC_FN, "trusted executor");
    let exec_tail = match src.get(exec_start..) {
        Some(part) => part,
        None => "",
    };
    let dispatch_offset = find_index(exec_tail, "    match name {", "handler dispatch");
    let dispatch = exec_start + dispatch_offset;
    let before_dispatch = match src.get(exec_start..dispatch) {
        Some(part) => part,
        None => "",
    };

    ordered(
        before_dispatch,
        &[
            "    if let Err(error) = authorize_catalog_command(state, user_id, bot_uuid, name) {",
            r#"        botlog::safe_info!("command '{name}' denied: {}", error.sanitized_message());"#,
            "        return Err(error.into());",
            "    let obj = match params {",
        ],
        "catalog verb gate runs before handler dispatch",
    );
    assert_eq!(
        count_matches(before_dispatch, "authorize_catalog_command("),
        1,
        "the catalog gate must call authorize_catalog_command exactly once before dispatch"
    );

    let api_exec = between(
        EXEC,
        r#"        "api.exec" => {"#,
        r#"        "xrm.people.list" | "people.list" =>"#,
    );
    ordered(
        &api_exec,
        &[
            "            if crate::apps::commands::admin_only_verb_binding(&method, &path) {",
            "                let role = resolve_gated_role(state, user_id, bot_uuid);",
            "                if let Err(error) = authorize_admin_command(role.as_deref(), true) {",
            "                    return Err(error.into());",
            "            if platform_route_admin(&method, &path) == Some(true) {",
            "            crate::core::bot::api_exec::exec_endpoint_trusted(",
        ],
        "api.exec route gate denies before the HTTP loopback",
    );
    let platform_at = find_index(
        &api_exec,
        "            if platform_route_admin(&method, &path) == Some(true) {",
        "api.exec platform route gate",
    );
    let platform_tail = match api_exec.get(platform_at..) {
        Some(part) => part,
        None => "",
    };
    ordered(
        &platform_tail,
        &[
            "            if platform_route_admin(&method, &path) == Some(true) {",
            "                let role = resolve_gated_role(state, user_id, bot_uuid);",
            "                if let Err(error) = authorize_admin_command(role.as_deref(), true) {",
            "                    return Err(error.into());",
            "            crate::core::bot::api_exec::exec_endpoint_trusted(",
        ],
        "api.exec platform catalog gate denies before the HTTP loopback",
    );
    assert_eq!(
        count_matches(&api_exec, "authorize_admin_command("),
        2,
        "the api.exec gate must authorize both the catalog and platform admin routes"
    );

    let reverse = between(
        VERB_ENDPOINTS,
        REVERSE_FN,
        "/// Compares a filled path with a bind template.",
    );
    ordered(
        &reverse,
        &[
            "    table::all().iter().any(|binding| {",
            "        binding.method.eq_ignore_ascii_case(method)",
            "            && path_matches_template(path, binding.path)",
            "            && crate::apps::commands::command_by_name(binding.verb)",
            "                .is_some_and(|command| command.admin_only)",
        ],
        "reverse lookup keys on the catalog admin_only flag",
    );
}

#[test]
fn seven_targeted_rbac_tests_exist_and_cover_every_admin_only_binding() {
    require_file(AUTH, TESTS_MARK, "command_auth test module is compiled in");
    require_file(
        VERB_ENDPOINTS,
        TESTS_MARK,
        "reverse-lookup test module is compiled in",
    );
    require_file(
        VERB_ENDPOINTS,
        "mod admin_binding_tests {",
        "admin binding test module exists",
    );

    let auth_src = read(AUTH);
    let endpoints_src = read(VERB_ENDPOINTS);
    let cases: &[(&str, &str, &[&str])] = &[
        (
            AUTH,
            "    fn admin_allowed_non_admin_denied() {",
            &[
                "authorize_admin_command(Some(ROLE_ADMIN), true), Ok(())",
                "Err(CommandAuthError::AdminRequired)",
            ],
        ),
        (
            AUTH,
            "    fn unresolved_role_denied_and_plain_verbs_open() {",
            &[
                "authorize_admin_command(None, true),",
                "Err(CommandAuthError::RoleUnresolved)",
                "CommandAuthError::AdminRequired.sanitized_message(),",
            ],
        ),
        (
            AUTH,
            "    fn state_changing_commands_require_admin() {",
            &[
                r#"assert!(requires_admin(name), "{name} is not gated for admin");"#,
                r#"assert!(!requires_admin("database.tables.list"));"#,
            ],
        ),
        (
            AUTH,
            "    fn every_database_verb_is_admin_only() {",
            &[
                "database_verbs::declared_verbs()",
                r#""database verb {name} needs admin_only""#,
            ],
        ),
        (
            VERB_ENDPOINTS,
            "    fn admin_only_verbs_match_their_bound_routes() {",
            &[
                r#""/api/docs/track-changes/accept-reject-all""#,
                r#""/api/sheet/worksheets/delete""#,
            ],
        ),
        (
            VERB_ENDPOINTS,
            "    fn other_routes_and_methods_are_not_admin_only() {",
            &[
                r#""/api/docs/comment/reply""#,
                "assert!(!admin_only_verb_binding(",
            ],
        ),
        (
            VERB_ENDPOINTS,
            "    fn every_admin_only_binding_is_denied_on_its_own_route() {",
            &[
                "let mut gated = 0usize;",
                "for binding in table::all() {",
                "admin_only_verb_binding(binding.method, binding.path),",
                "gated += 1;",
                r#"assert!(gated > 0, "no admin-only verb bindings found");"#,
            ],
        ),
    ];
    assert_eq!(cases.len(), 7, "the RBAC fix must keep all seven targeted tests");

    let mut last: Option<usize> = None;
    for case in cases {
        let file = case.0;
        let entry = case.1;
        let marks = case.2;
        let src = if file == AUTH {
            &auth_src
        } else {
            &endpoints_src
        };
        let at = find_index(src, entry, "targeted RBAC test");
        if file == AUTH {
            if let Some(previous) = last {
                assert!(
                    at > previous,
                    "targeted test order broken at <{entry}>"
                );
            }
            last = Some(at);
        }
        let end = at.saturating_add(1400).min(src.len());
        let body = match src.get(at..end) {
            Some(part) => part,
            None => "",
        };
        for marker in marks {
            require_text(
                body,
                *marker,
                &format!("<{entry}> must assert <{marker}>"),
            );
        }
    }

    let loop_span = between(
        VERB_ENDPOINTS,
        "    fn every_admin_only_binding_is_denied_on_its_own_route() {",
        "/// Docs exposes one route per export format;",
    );
    ordered(
        &loop_span,
        &[
            "        let mut gated = 0usize;",
            "        for binding in table::all() {",
            "            if crate::apps::commands::command_by_name(binding.verb)",
            "                .is_some_and(|command| command.admin_only)",
            "                assert!(",
            "                    admin_only_verb_binding(binding.method, binding.path),",
            "                gated += 1;",
            r#"        assert!(gated > 0, "no admin-only verb bindings found");"#,
        ],
        "every admin-only binding is checked and the loop cannot be empty",
    );

    for verb in ["docs.track_changes.accept_all", "sheet.worksheets.delete"] {
        let marker = format!("\"{verb}\",");
        let block = between(OFFICE, &marker, "    cmd(");
        ordered(
            &block,
            &["        None,", "        true,"],
            &format!("{verb} must still be declared admin_only"),
        );
    }
}
