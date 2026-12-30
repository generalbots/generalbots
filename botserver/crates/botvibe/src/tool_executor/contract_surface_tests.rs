//! Cross-surface contract for #4458: Vibe discovery, Chat tool definitions
//! and #4337 MCP publish the same command schemas, names and injected context
//! for the #4334 command matrix.

use crate::agent_loop::{AgentLoop, ExtractedToolCall};
use crate::api::test_support::{mcp_rpc, rpc_request, test_harness, test_user, TestHarness};
use crate::prompt_manager::VibePromptManager;
use crate::tool_executor::{ToolDescriptor, ToolFuture, ToolHandler, ToolRegistry};
use crate::types::{
    VibeContext, VibeRun, VibeRunConfig, VibeState, VibeToolResult, VibeUseCase,
};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
struct Matrix {
    project_name: String,
    project_id: String,
    commands: Vec<MatrixCase>,
}

#[derive(Debug, Deserialize)]
struct MatrixCase {
    name: String,
    wire: String,
    arguments: Value,
}

fn matrix() -> Matrix {
    serde_json::from_str(include_str!(
        "../../tests/fixtures/command_matrix_fixture/command_matrix.json"
    ))
    .expect("command_matrix_fixture command matrix fixture must parse")
}

async fn mcp_list(
    harness: &TestHarness,
    user: &AuthenticatedUser,
    use_case: &str,
) -> Vec<Value> {
    let mut cursor: Option<String> = None;
    let mut entries = Vec::new();
    for page in 0..20 {
        let mut params = json!({"useCase": use_case});
        if let Some(next) = cursor.as_deref() {
            params["cursor"] = json!(next);
        }
        let payload = rpc_request(
            json!(format!("list-{use_case}-{page}")),
            "tools/list",
            params,
        );
        let (status, response) = mcp_rpc(harness, user, Default::default(), payload).await;
        assert_eq!(status.as_u16(), 200, "tools/list status for {use_case}");
        let response = response.expect("tools/list response");
        let tools = response["result"]["tools"]
            .as_array()
            .expect("tools array")
            .clone();
        entries.extend(tools);
        match response["result"]["nextCursor"].as_str() {
            Some(next) if !next.is_empty() => cursor = Some(next.to_string()),
            _ => return entries,
        }
    }
    panic!("tools/list pagination did not terminate for {use_case}");
}

fn descriptors_by_name(descriptors: &[ToolDescriptor]) -> std::collections::HashMap<String, ToolDescriptor> {
    descriptors
        .iter()
        .map(|descriptor| (descriptor.schema.name.clone(), descriptor.clone()))
        .collect()
}

#[tokio::test]
async fn discovery_chat_and_mcp_agree_on_names_schemas_and_use_cases() {
    let matrix = matrix();
    let harness = test_harness();
    let user = test_user();
    let agent = AgentLoop::new(
        Arc::new(VibePromptManager::new()),
        harness.executor.clone(),
        harness.telemetry.clone(),
        harness.state.clone(),
    );
    let registry = Arc::new(ToolRegistry::new());

    for use_case in [
        VibeUseCase::SoftwareDevelopment,
        VibeUseCase::CustomerSupport,
        VibeUseCase::FinancialAnalysis,
    ] {
        let param = match use_case {
            VibeUseCase::SoftwareDevelopment => "software_development",
            VibeUseCase::CustomerSupport => "customer_support",
            VibeUseCase::FinancialAnalysis => "financial_analysis",
        };
        let discovery = descriptors_by_name(&registry.list_tools_for_use_case(use_case).await);
        let chat: Vec<Value> = agent.tool_schemas_for(use_case, None).await;
        let chat_by_wire: std::collections::HashMap<String, Value> = chat
            .iter()
            .filter_map(|definition| {
                let name = definition["function"]["name"].as_str()?.to_string();
                Some((name, definition["function"].clone()))
            })
            .collect();
        assert_eq!(
            chat_by_wire.len(),
            discovery.len(),
            "Chat definitions cover the live registry for {param}"
        );
        for (name, descriptor) in &discovery {
            let wire = crate::agent_loop::sanitize_tool_name_for_llm(name);
            let definition = chat_by_wire
                .get(&wire)
                .unwrap_or_else(|| panic!("Chat definition missing {wire} for {param}"));
            assert_eq!(definition["description"], descriptor.schema.description.as_str());
            assert_eq!(definition["parameters"], descriptor.schema.parameters);
        }

        let mcp_entries = mcp_list(&harness, &user, param).await;
        let mcp_by_wire: std::collections::HashMap<String, Value> = mcp_entries
            .iter()
            .filter_map(|entry| {
                let name = entry["name"].as_str()?.to_string();
                Some((name, entry.clone()))
            })
            .collect();
        let direct_discovery: std::collections::HashMap<String, ToolDescriptor> = discovery
            .iter()
            .filter(|(name, _)| !matches!(name.as_str(), "shell/run" | "test/run"))
            .map(|(name, descriptor)| (name.clone(), descriptor.clone()))
            .collect();
        assert_eq!(
            mcp_by_wire.len(),
            direct_discovery.len(),
            "MCP discovery matches direct-callable registry for {param}"
        );
        for (name, descriptor) in &direct_discovery {
            let wire = crate::agent_loop::sanitize_tool_name_for_llm(name);
            let entry = mcp_by_wire
                .get(&wire)
                .unwrap_or_else(|| panic!("MCP entry missing {wire} for {param}"));
            assert_eq!(
                entry["_meta"]["vibe/toolName"],
                json!(name),
                "MCP restores the original name for {name}"
            );
            assert_eq!(
                crate::agent_loop::restore_tool_name_from_llm(&wire),
                *name,
                "wire name round-trips for {name}"
            );
            assert_eq!(entry["description"], descriptor.schema.description.as_str());
            assert_eq!(entry["inputSchema"], descriptor.schema.parameters);
            let mutating = crate::permissions::is_mutating_tool(name)
                || descriptor.schema.requires_approval;
            assert_eq!(entry["_meta"]["vibe/mutating"], json!(mutating));
            assert_eq!(entry["annotations"]["readOnlyHint"], json!(!mutating));
            assert_eq!(entry["annotations"]["destructiveHint"], json!(mutating));
        }
        assert!(!mcp_by_wire.contains_key("shell__run"));
        assert!(!mcp_by_wire.contains_key("test__run"));
    }

    for case in &matrix.commands {
        let descriptor = registry
            .get_descriptor(&case.name)
            .await
            .unwrap_or_else(|| panic!("missing command {}", case.name));
        assert_eq!(
            crate::agent_loop::sanitize_tool_name_for_llm(&case.name),
            case.wire
        );
        assert_eq!(
            descriptor.schema.allowed_use_cases,
            vec![VibeUseCase::SoftwareDevelopment]
        );
        assert_eq!(
            descriptor.schema.parameters["additionalProperties"],
            json!(false),
            "{} keeps strict schema", case.name
        );
    }
}

fn captured_handler() -> (ToolHandler, Arc<std::sync::Mutex<Value>>) {
    let captured = Arc::new(std::sync::Mutex::new(Value::Null));
    let slot = captured.clone();
    let handler: ToolHandler = Arc::new(
        move |args: Value, _state: &dyn VibeState| -> ToolFuture {
            let slot = slot.clone();
            Box::pin(async move {
                if let Ok(mut guard) = slot.lock() {
                    *guard = args;
                }
                VibeToolResult {
                    success: true,
                    data: json!({"ok": true}),
                    error: None,
                    latency_ms: 0,
                }
            })
        },
    );
    (handler, captured)
}

fn run_with_context(matrix: &Matrix, use_case: VibeUseCase) -> VibeRun {
    let config = VibeRunConfig {
        use_case,
        project_id: Some(matrix.project_id.clone()),
        project_name: Some(matrix.project_name.clone()),
        ..VibeRunConfig::default()
    };
    VibeRun::new(
        Uuid::nil(),
        Uuid::nil(),
        Uuid::nil(),
        "fixture intent".to_string(),
        config,
    )
}

#[tokio::test]
async fn chat_context_injection_matches_mcp_contract_for_the_command_matrix() {
    let matrix = matrix();
    let harness = test_harness();
    for case in &matrix.commands {
        let descriptor = harness
            .registry
            .get_descriptor(&case.name)
            .await
            .unwrap_or_else(|| panic!("missing command {}", case.name));
        let (handler, captured) = captured_handler();
        harness.registry.register(descriptor.clone(), handler).await;
        let agent = AgentLoop::new(
            Arc::new(VibePromptManager::new()),
            harness.executor.clone(),
            harness.telemetry.clone(),
            harness.state.clone(),
        );
        let mut run = run_with_context(&matrix, VibeUseCase::SoftwareDevelopment);
        let mut context = VibeContext::new(run.run_id);
        let mut raw = case.arguments.clone();
        let harness_command = case.name != "deploy_app";
        if harness_command {
            raw["project"] = json!("spoofed-project");
        }
        let extracted = ExtractedToolCall {
            tool_name: case.name.clone(),
            arguments: raw,
        };
        let _ = agent
            .process_tool_call(&mut run, &mut context, &extracted, 1, 10)
            .await;
        let forwarded = captured
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or(Value::Null);
        let mut expected = case.arguments.clone();
        if harness_command {
            expected["project"] = json!(matrix.project_name);
        }
        assert_eq!(
            forwarded, expected,
            "Chat context injection for {} matches the MCP schema injection contract",
            case.name
        );
        if harness_command {
            assert!(
                descriptor.schema.parameters["properties"]["project"].is_object(),
                "{} exposes the project context property",
                case.name
            );
        }
    }

    let publish = harness
        .registry
        .get_descriptor("publish/project")
        .await
        .expect("publish/project registered");
    let (handler, captured) = captured_handler();
    harness.registry.register(publish, handler).await;
    let agent = AgentLoop::new(
        Arc::new(VibePromptManager::new()),
        harness.executor.clone(),
        harness.telemetry.clone(),
        harness.state.clone(),
    );
    let mut run = run_with_context(&matrix, VibeUseCase::SoftwareDevelopment);
    let mut context = VibeContext::new(run.run_id);
    let extracted = ExtractedToolCall {
        tool_name: "publish/project".to_string(),
        arguments: json!({"project_id": "spoofed-project-id", "env": "development"}),
    };
    let _ = agent
        .process_tool_call(&mut run, &mut context, &extracted, 1, 10)
        .await;
    let forwarded = captured
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or(Value::Null);
    assert_eq!(forwarded["project_id"], json!(matrix.project_id));
    assert_eq!(forwarded["env"], json!("development"));
}

#[tokio::test]
async fn wrong_use_case_and_restricted_runtime_requirements_match_across_chat_and_mcp() {
    let matrix = matrix();
    let harness = test_harness();
    let user = test_user();

    // MCP use-case enforcement: development command is unavailable for finance.
    let (status, response) = mcp_rpc(
        &harness,
        &user,
        Default::default(),
        rpc_request(
            json!("finance-diff"),
            "tools/call",
            json!({
                "name": "git__diff",
                "arguments": {"cached": false},
                "useCase": "financial_analysis"
            }),
        ),
    )
    .await;
    assert_eq!(status.as_u16(), 200);
    let response = response.expect("MCP unavailable response");
    assert_eq!(response["id"], json!("finance-diff"));
    assert_eq!(response["error"]["code"], json!(-32602));
    assert!(response["error"]["message"]
        .as_str()
        .unwrap_or("")
        .contains("not available for use case financial_analysis"));

    // Chat use-case enforcement for the same command never invokes the handler.
    let descriptor = harness
        .registry
        .get_descriptor("git/diff")
        .await
        .expect("git/diff registered");
    let (handler, captured) = captured_handler();
    harness.registry.register(descriptor, handler).await;
    let agent = AgentLoop::new(
        Arc::new(VibePromptManager::new()),
        harness.executor.clone(),
        harness.telemetry.clone(),
        harness.state.clone(),
    );
    let mut run = run_with_context(&matrix, VibeUseCase::FinancialAnalysis);
    let mut context = VibeContext::new(run.run_id);
    let extracted = ExtractedToolCall {
        tool_name: "git/diff".to_string(),
        arguments: json!({"project": "fixture", "cached": false}),
    };
    let _ = agent
        .process_tool_call(&mut run, &mut context, &extracted, 1, 10)
        .await;
    let untouched = captured
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_else(|e| e.into_inner().clone());
    assert_eq!(untouched, Value::Null);
    let recorded = run.tool_calls.last().expect("failed tool call recorded");
    assert!(recorded
        .recorded_failure()
        .unwrap_or_default()
        .contains("não disponível"));

    // MCP runtime requirement: VM-only shell/test commands are refused, never
    // dispatched as direct host execution.
    for (tool, arguments) in [
        ("shell__run", json!({"command":"ls"})),
        ("test__run", json!({"command":"ls"})),
    ] {
        let (status, response) = mcp_rpc(
            &harness,
            &user,
            Default::default(),
            rpc_request(
                json!(format!("restricted-{tool}")),
                "tools/call",
                json!({"name": tool, "arguments": arguments}),
            ),
        )
        .await;
        assert_eq!(status.as_u16(), 200);
        let response = response.expect("restricted MCP response");
        assert_eq!(response["error"]["code"], json!(-32602));
        assert!(response["error"]["message"]
            .as_str()
            .unwrap_or("")
            .contains("requires an authorized project VM run"));
    }

    // Project/branch/RBAC and scoped dispatch stay wired in the #4337 surface.
    let mcp = include_str!("../api/mcp.rs");
    let support = include_str!("../api/mcp_support.rs");
    for needle in [
        "authorize_project_mutation",
        "resolve_project_for_mcp",
        "list_tools_for_use_case_scoped",
        "validate_arguments_scoped",
        "execute_scoped",
    ] {
        assert!(mcp.contains(needle), "mcp.rs missing {needle}");
    }
    for needle in [
        "ProjectRole::Viewer",
        "ProjectRole::Developer",
        "is_mutating_tool",
        "project not found or not accessible",
        "project_rbac",
    ] {
        assert!(support.contains(needle), "mcp_support.rs missing {needle}");
    }
    assert!(
        mcp.contains("props.contains_key(\"project\")")
            && mcp.contains("props.contains_key(\"project_id\")"),
        "MCP context injection targets schema-declared project fields"
    );
    assert!(
        crate::vm_lifecycle::VmLifecycle::project_slug(&matrix.project_name)
            == matrix.project_name,
        "fixture project context already uses the canonical workspace slug"
    );
}
