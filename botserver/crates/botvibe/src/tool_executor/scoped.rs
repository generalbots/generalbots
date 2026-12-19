//! Project-scoped execution surface for external MCP tools (#4345).

use super::*;
use crate::types::DbPool;

impl VibeToolExecutor {
    /// Local tools plus remote MCP tools scoped to the selected project's
    /// linked bot. The global registry is never modified.
    pub async fn list_tools_scoped(
        &self,
        pool: &DbPool,
        project_id: Option<&str>,
    ) -> Vec<ToolDescriptor> {
        let mut tools = self.registry.list_tools().await;
        let local = tools.clone();
        let remote = crate::mcp_bridge::remote_tools_for_project(pool, project_id, &local).await;
        tools.extend(remote.into_iter().map(|tool| tool.descriptor));
        tools.sort_by(|left, right| left.schema.name.cmp(&right.schema.name));
        tools
    }

    pub async fn list_tools_for_use_case_scoped(
        &self,
        pool: &DbPool,
        project_id: Option<&str>,
        use_case: VibeUseCase,
    ) -> Vec<ToolDescriptor> {
        self.list_tools_scoped(pool, project_id)
            .await
            .into_iter()
            .filter(|descriptor| {
                descriptor.schema.allowed_use_cases.is_empty()
                    || descriptor.schema.allowed_use_cases.contains(&use_case)
            })
            .collect()
    }

    pub async fn validate_arguments_scoped(
        &self,
        tool_name: &str,
        arguments: &serde_json::Value,
        pool: &DbPool,
        project_id: Option<&str>,
    ) -> Result<(), String> {
        if crate::mcp_bridge::is_remote_tool_name(tool_name) {
            let local = self.registry.list_tools().await;
            let remote =
                crate::mcp_bridge::find_remote_tool(pool, project_id, tool_name, &local).await;
            return match remote {
                Some(tool) => tool.validate_arguments(arguments),
                None => Err(format!(
                    "External MCP tool '{tool_name}' is no longer available for the selected project"
                )),
            };
        }
        self.registry.validate_arguments(tool_name, arguments).await
    }

    /// Executes a tool inside a project scope. Remote MCP tools never enter
    /// the shared registry, so a project switch or server disable immediately
    /// prevents a stale call from reaching the remote server.
    pub async fn execute_scoped(
        &self,
        tool_call: &mut VibeToolCall,
        use_case: VibeUseCase,
        state: &dyn VibeState,
        project_id: Option<&str>,
    ) -> Result<(), String> {
        if crate::mcp_bridge::is_remote_tool_name(&tool_call.tool_name) {
            let local = self.registry.list_tools().await;
            if let Some(tool) = crate::mcp_bridge::find_remote_tool(
                state.db_pool(),
                project_id,
                &tool_call.tool_name,
                &local,
            )
            .await
            {
                if !tool.descriptor.schema.allowed_use_cases.is_empty()
                    && !tool.descriptor.schema.allowed_use_cases.contains(&use_case)
                {
                    return Err(format!(
                        "Tool '{}' is not available for use case {use_case}",
                        tool_call.tool_name
                    ));
                }
                let started = std::time::Instant::now();
                let result = crate::mcp_bridge::execute_remote_tool(
                    state.db_pool(),
                    project_id,
                    &tool_call.tool_name,
                    tool_call.arguments.clone(),
                    &local,
                    tool_call.approved,
                )
                .await;
                let latency = started.elapsed().as_millis() as u64;
                tool_call.result = Some(VibeToolResult {
                    latency_ms: latency,
                    ..result
                });
                return Ok(());
            }
            let message = format!(
                "External MCP tool '{}' is no longer available for the selected project (disabled, removed, or discovery failed)",
                tool_call.tool_name
            );
            tool_call.result = Some(VibeToolResult {
                success: false,
                data: serde_json::Value::Null,
                error: Some(message),
                latency_ms: 0,
            });
            return Ok(());
        }
        self.execute(tool_call, use_case, state).await
    }
}
