//! Offline registry-matrix contract for #4458: all #4334 harness commands
//! and deploy_app have generated schemas validated by the same rules.

use super::contract_test_support::{wrong_value, MockState};
use crate::agent_loop::{restore_tool_name_from_llm, sanitize_tool_name_for_llm};
use crate::permissions::is_mutating_tool;
use crate::tool_executor::{
    ToolCategory, ToolDescriptor, ToolRegistry, VibeToolExecutor,
};
use crate::types::{VibeToolCall, VibeUseCase};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
struct CommandMatrix {
    project_name: String,
    project_id: String,
    commands: Vec<CommandCase>,
}

#[derive(Debug, Deserialize)]
struct CommandCase {
    name: String,
    wire: String,
    requires_approval: bool,
    direct_mcp: bool,
    mutating: bool,
    required: Vec<String>,
    arguments: Value,
}

fn matrix() -> CommandMatrix {
    serde_json::from_str(include_str!(
        "../../tests/fixtures/command_matrix_fixture/command_matrix.json"
    ))
    .expect("command_matrix_fixture command matrix fixture must parse")
}


#[tokio::test]
async fn fixture_covers_live_registry_and_rejects_missing_wrong_unknown_and_conflicting_args() {
    let matrix = matrix();
    let registry = ToolRegistry::new();
    let tools = registry.list_tools().await;
    let by_name: HashMap<String, ToolDescriptor> = tools
        .iter()
        .map(|descriptor| (descriptor.schema.name.clone(), descriptor.clone()))
        .collect();
    let harness_count = tools
        .iter()
        .filter(|descriptor| descriptor.category == ToolCategory::File)
        .count();
    assert_eq!(harness_count, 18, "all registered harness commands are covered");

    for case in &matrix.commands {
        let descriptor = by_name
            .get(&case.name)
            .unwrap_or_else(|| panic!("fixture command {} is not registered", case.name));
        assert_eq!(sanitize_tool_name_for_llm(&case.name), case.wire);
        assert_eq!(restore_tool_name_from_llm(&case.wire), case.name);
        assert_eq!(
            descriptor.schema.requires_approval,
            case.requires_approval,
            "{} approval flag",
            case.name
        );
        assert_eq!(
            is_mutating_tool(&case.name),
            case.mutating,
            "{} mutation classification",
            case.name
        );
        assert_eq!(
            case.direct_mcp,
            !matches!(case.name.as_str(), "shell/run" | "test/run"),
            "{} direct MCP availability",
            case.name
        );
        assert_eq!(
            descriptor.schema.allowed_use_cases,
            vec![VibeUseCase::SoftwareDevelopment],
            "{} use case",
            case.name
        );
        let params = &descriptor.schema.parameters;
        assert_eq!(params["type"], json!("object"), "{}", case.name);
        assert_eq!(params["additionalProperties"], json!(false), "{}", case.name);
        let properties = params["properties"]
            .as_object()
            .unwrap_or_else(|| panic!("{} schema properties", case.name));
        let required: Vec<&str> = params["required"]
            .as_array()
            .unwrap_or_else(|| panic!("{} required", case.name))
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let expected_required: Vec<&str> = case.required.iter().map(String::as_str).collect();
        assert_eq!(required, expected_required, "{} required keys", case.name);
        for (key, spec) in properties {
            assert!(
                spec.get("type").and_then(Value::as_str).is_some(),
                "{} property {key} declares a type",
                case.name
            );
            assert!(
                !spec
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .is_empty(),
                "{} property {key} has a description",
                case.name
            );
            assert!(
                !spec.is_null(),
                "{} property {key} has a schema",
                case.name
            );
        }

        registry
            .validate_arguments(&case.name, &case.arguments)
            .await
            .unwrap_or_else(|error| panic!("{} valid fixture rejected: {error}", case.name));
        assert!(
            registry
                .validate_arguments(&case.name, &json!("not-an-object"))
                .await
                .is_err(),
            "{} rejects non-object arguments",
            case.name
        );

        let mut unknown = case.arguments.clone();
        unknown["unexpected_argument"] = json!(true);
        assert!(
            registry.validate_arguments(&case.name, &unknown).await.is_err(),
            "{} rejects unknown arguments",
            case.name
        );

        for key in &case.required {
            let mut missing = case.arguments.as_object().cloned().unwrap_or_default();
            missing.remove(key);
            let error = registry
                .validate_arguments(&case.name, &Value::Object(missing))
                .await
                .expect_err("missing required argument must be rejected");
            assert!(
                error.contains(key),
                "{} missing {key} error names the key: {error}",
                case.name
            );
        }

        for (key, spec) in properties {
            let mut wrong = case.arguments.clone();
            wrong[key.as_str()] = wrong_value(spec);
            let error = registry
                .validate_arguments(&case.name, &wrong)
                .await
                .expect_err("wrong argument type must be rejected");
            assert!(
                !error.is_empty(),
                "{} wrong type for {key} reports an explicit error",
                case.name
            );
            if let Some(minimum) = spec.get("minimum").and_then(Value::as_i64) {
                let mut below = case.arguments.clone();
                below[key.as_str()] = json!(minimum - 1);
                assert!(
                    registry.validate_arguments(&case.name, &below).await.is_err(),
                    "{} {key} below minimum is rejected",
                    case.name
                );
            }
            if let Some(maximum) = spec.get("maximum").and_then(Value::as_i64) {
                let mut above = case.arguments.clone();
                above[key.as_str()] = json!(maximum + 1);
                assert!(
                    registry.validate_arguments(&case.name, &above).await.is_err(),
                    "{} {key} above maximum is rejected",
                    case.name
                );
            }
        }
    }

    for (tool, arguments) in [
        ("git/diff", json!({"project":"fixture","cached":"true"})),
        (
            "git/init",
            json!({"project":"fixture","clone_url":"https://example.invalid/repo.git"}),
        ),
        (
            "logs/read",
            json!({"project":"fixture","path":"logs/app.log","limit":2}),
        ),
        (
            "logs/read",
            json!({"project":"fixture","path":"logs/app.log","lines":2,"limit":2}),
        ),
        (
            "logs/read",
            json!({"project":"fixture","path":"logs/app.log","lines":2001}),
        ),
        (
            "deploy_app",
            json!({
                "app_name":"fixture-app",
                "org":"fixture-org",
                "project_type":"site",
                "files":{"index.html":"MARKER"}
            }),
        ),
        (
            "deploy_app",
            json!({"app_name":"fixture-app","org":"fixture-org","project_type":"plugin"}),
        ),
        (
            "deploy_app",
            json!({
                "app_name":"fixture-app",
                "org":"fixture-org",
                "project_type":"site",
                "environment":"qa"
            }),
        ),
        ("test/run", json!({"project":"fixture","args":["--version"]})),
        ("shell/run", json!({"project":"fixture","args":["-1"]})),
        ("file/list", json!({"project":"fixture","path":4})),
    ] {
        assert!(
            registry.validate_arguments(tool, &arguments).await.is_err(),
            "conflicting/invalid arguments for {tool} must be rejected"
        );
    }
}

#[tokio::test]
async fn use_case_matrix_and_restricted_paths_are_enforced_from_the_registry() {
    let matrix = matrix();
    let registry = Arc::new(ToolRegistry::new());
    let executor = VibeToolExecutor::new(registry.clone());
    for case in &matrix.commands {
        for use_case in [VibeUseCase::CustomerSupport, VibeUseCase::FinancialAnalysis] {
            let listed = registry.list_tools_for_use_case(use_case).await;
            assert!(
                !listed
                    .iter()
                    .any(|descriptor| descriptor.schema.name == case.name),
                "{} must not be listed for {use_case}",
                case.name
            );
            let state = MockState::new();
            let mut call = VibeToolCall::new(
                Uuid::nil(),
                case.name.clone(),
                case.arguments.clone(),
                false,
            );
            let error = executor
                .execute(&mut call, use_case, &state)
                .await
                .expect_err("wrong use case must fail before the handler runs");
            assert!(
                error.contains("não disponível"),
                "{} use case error: {error}",
                case.name
            );
            assert!(call.result.is_none(), "{} handler must not run", case.name);
        }
    }
    assert!(
        !matrix.project_name.is_empty() && Uuid::parse_str(&matrix.project_id).is_ok(),
        "fixture project context is a valid workspace key and UUID"
    );
}

