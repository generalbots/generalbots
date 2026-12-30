use super::*;
use super::super::common::{find_root, read_repo};

#[test]
fn residuals_are_reported_not_asserted() {
    let root = find_root();
    let handlers = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/handlers.rs",
    );
    let workflow = read_repo(&root, "botui/ui/suite/plugins/plugins-workflow.js");
    let call_tests =
        read_repo(&root, "botserver/crates/botbasic_system/src/keywords/plugin_call_tests.rs");
    let rbac_ui =
        read_repo(&root, "botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/ui.rs");
    let mut residuals = Vec::new();
    if !handlers.to_lowercase().contains("reload") && !workflow.to_lowercase().contains("reload") {
        residuals.push("no reload route/action");
    }
    if !regex_matches(r"StatusCode|IntoResponse with status|status\(StatusCode", &handlers) {
        residuals.push("denied uploads may return HTTP 200");
    }
    if !call_tests.contains("impl PluginTransport for StubTransport") {
        residuals.push("no end-to-end runtime-adoption test executes PLUGIN_CALL");
    }
    if !rbac_ui.contains("with_roles(vec![\"Admin\".into(), \"SuperAdmin\".into()])") {
        residuals.push("the plugin API is auth-only, not administrator-only");
    }
    for residual in residuals {
        eprintln!("RESIDUAL: {residual}");
    }
}
