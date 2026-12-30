//! Offline source-contract check for #4458: registry validation, handler
//! capture fixtures and the discovery/Chat/#4337 schema comparison tests.
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

#[test]
fn schema_contract_and_handler_fixtures_cover_the_command_matrix() {
    let fixture = repo_file("botserver/crates/botvibe/tests/fixtures/command_matrix_fixture/command_matrix.json");
    let matrix: serde_json::Value =
        serde_json::from_str(&fixture).expect("command matrix fixture is valid JSON");
    let commands = matrix["commands"].as_array().expect("commands array");
    assert_eq!(commands.len(), 19, "all #4334 harness commands plus deploy_app");
    for case in commands {
        let name = case["name"].as_str().expect("command name");
        let wire = case["wire"].as_str().expect("wire name");
        assert!(!name.is_empty() && !wire.is_empty(), "command names are present");
        assert!(
            case["arguments"].is_object(),
            "{name} has captured fixture arguments"
        );
        assert!(
            case["required"].is_array(),
            "{name} declares required arguments"
        );
    }
    let registry = repo_file("botserver/crates/botvibe/src/tool_executor/registry.rs");
    for needle in [
        "harness_parameters(&name)",
        "validate_schema_value(key, value, spec)?;",
        "Argument 'arguments' must be an object",
    ] {
        assert!(registry.contains(needle), "registry.rs missing {needle:?}");
    }
    let registry_schema =
        repo_file("botserver/crates/botvibe/src/tool_executor/registry_schema.rs");
    for needle in [
        "pub(super) fn harness_parameters",
        "pub(super) fn validate_schema_value(",
        "Argument '{key}' must be a number",
        "Argument '{key}' must be an object",
        "Argument '{key}' must contain only integers",
    ] {
        assert!(
            registry_schema.contains(needle),
            "registry_schema.rs missing {needle:?}"
        );
    }
    let tests = repo_file("botserver/crates/botvibe/src/tool_executor/contract_handler_tests.rs");
    let workspace = repo_file("botserver/crates/botvibe/src/tool_executor/contract_workspace_tests.rs");
    let git_tests = repo_file("botserver/crates/botvibe/src/tool_executor/contract_git_tests.rs");
    let surfaces = repo_file("botserver/crates/botvibe/src/tool_executor/contract_surface_tests.rs");
    let scope_tests = repo_file("botserver/crates/botvibe/src/tool_executor/contract_scope_tests.rs");
    for (source, label, needles) in [
        (
            &tests,
            "contract_handler_tests.rs",
            vec![
                "fixture_covers_live_registry_and_rejects_missing_wrong_unknown_and_conflicting_args",
                "use_case_matrix_and_restricted_paths_are_enforced_from_the_registry",
            ],
        ),
        (
            &workspace,
            "contract_workspace_tests.rs",
            vec![
                "harness_handlers_observe_supported_arguments_in_isolated_workspace",
                "deploy_app_rejects_inline_files_and_unknown_types_before_dispatch",
                "logs/read",
            ],
        ),
        (
            &git_tests,
            "contract_git_tests.rs",
            vec![
                "git_handlers_observe_cached_diff_limit_status_and_snapshot",
                "git/snapshot-previous",
            ],
        ),
        (
            &surfaces,
            "contract_surface_tests.rs",
            vec![
                "discovery_chat_and_mcp_agree_on_names_schemas_and_use_cases",
                "chat_context_injection_matches_mcp_contract_for_the_command_matrix",
                "wrong_use_case_and_restricted_runtime_requirements_match_across_chat_and_mcp",
                "mcp_rpc",
                "tool_schemas_for",
            ],
        ),
        (
            &scope_tests,
            "contract_scope_tests.rs",
            vec![
                "isolated_project_branch_roles_enforce_mcp_scope_and_context_injection",
                "seed_scoped_project",
                "seed_project_role",
                "project developer access",
                "spoofed project argument must not be used for the write",
            ],
        ),
    ] {
        for needle in needles {
            assert!(source.contains(needle), "{label} missing {needle:?}");
        }
    }
    let mod_rs = repo_file("botserver/crates/botvibe/src/tool_executor/mod.rs");
    for module in [
        "mod contract_test_support;",
        "mod contract_handler_tests;",
        "mod contract_workspace_tests;",
        "mod contract_git_tests;",
        "mod contract_surface_tests;",
        "mod contract_scope_tests;",
    ] {
        assert!(mod_rs.contains(module), "tool_executor/mod.rs missing {module}");
    }
    let mcp_support = repo_file("botserver/crates/botvibe/src/api/mcp_support.rs");
    for needle in [
        "register_test_project_in_branch",
        "fn role_allows(",
        "test_project_role",
        "resolve_role(user.user_id, project.id)",
    ] {
        assert!(
            mcp_support.contains(needle),
            "mcp_support.rs missing {needle:?}"
        );
    }
    let ci = repo_file(".github/workflows/ci.yml");
    assert!(
        ci.contains("- botvibe") && ci.contains("cargo test -p botvibe --lib"),
        "CI must execute the botvibe library tests that cover the #4458 contract matrix"
    );
}

#[test]
fn deploy_inline_files_are_rejected_before_router_and_surfaces_share_schemas() {
    let executor = repo_file("botserver/crates/botvibe/src/tool_executor/executor.rs");
    let files_guard = executor
        .find("deploy_app does not accept inline files")
        .expect("deploy_app inline files guard");
    let router = executor
        .find("DeploymentRouter::new")
        .expect("deployment router construction");
    let deploy_call = executor
        .find(".deploy(config, generated_app)")
        .expect("deployment router call");
    assert!(
        files_guard < router && router < deploy_call,
        "inline files are rejected before the deployment router is built"
    );
    let mcp = repo_file("botserver/crates/botvibe/src/api/mcp.rs");
    for needle in [
        "sanitize_tool_name_for_llm(&descriptor.schema.name)",
        "\"inputSchema\": input_schema",
        "\"vibe/toolName\": descriptor.schema.name",
        "list_tools_for_use_case_scoped",
        "validate_arguments_scoped",
        "execute_scoped",
        "props.contains_key(\"project\")",
        "props.contains_key(\"project_id\")",
        "direct_call_available(&original_name)",
    ] {
        assert!(mcp.contains(needle), "mcp.rs missing {needle:?}");
    }
    let chat = repo_file("botserver/crates/botvibe/src/agent_loop/llm_request.rs");
    for needle in [
        "sanitize_tool_name_for_llm(&t.schema.name)",
        "\"parameters\": t.schema.parameters",
        "list_tools_for_use_case_scoped",
    ] {
        assert!(chat.contains(needle), "llm_request.rs missing {needle:?}");
    }
    let pipeline = repo_file("botserver/crates/botvibe/src/pipeline/runner.rs");
    for needle in [
        "\"project\": project_name.unwrap_or(\"\")",
        "\"project_id\": project_id.unwrap_or(\"\")",
        "CommitPush =>",
        "\"message\": format!(\"Deploy {} via deploy pipeline\"",
    ] {
        assert!(pipeline.contains(needle), "runner.rs missing {needle:?}");
    }
}
