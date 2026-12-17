//! `tool_executor::registry` — split per #1443 (AGENTS.md 450-line rule).

use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSchema {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
    pub requires_approval: bool,
    pub allowed_use_cases: Vec<VibeUseCase>,
    #[serde(default)]
    pub source: ToolSource,
}

impl ToolSchema {
    pub fn new(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            parameters: serde_json::json!({"type": "object", "properties": {}}),
            requires_approval: false,
            allowed_use_cases: Vec::new(),
            source: ToolSource::Local,
        }
    }

    #[must_use]
    pub fn with_parameters(mut self, params: serde_json::Value) -> Self {
        self.parameters = params;
        self
    }

    #[must_use]
    pub fn with_approval(mut self) -> Self {
        self.requires_approval = true;
        self
    }

    #[must_use]
    pub fn with_use_cases(mut self, cases: Vec<VibeUseCase>) -> Self {
        self.allowed_use_cases = cases;
        self
    }

    #[must_use]
    pub fn with_source(mut self, source: ToolSource) -> Self {
        self.source = source;
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDescriptor {
    pub schema: ToolSchema,
    pub category: ToolCategory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCategory {
    Autotask,
    Deployment,
    Xrm,
    Sources,
    File,
    Analysis,
    /// #1486 — code intelligence over the project's pre-built code graph
    /// (CodeGraph): symbol lookup, call paths and blast radius.
    Code,
    /// #4345 — tools discovered from an enabled external MCP server.
    Mcp,
}

/// Where a tool comes from. Local tools live in the built-in Vibe registry;
/// external tools are scoped to the selected project's linked bot and are
/// never allowed to overwrite a local command (#4345).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToolSource {
    #[default]
    Local,
    Mcp {
        server: String,
        tool: String,
    },
}

pub type ToolFuture = std::pin::Pin<Box<dyn std::future::Future<Output = VibeToolResult> + Send>>;

pub struct ToolRegistry {
    pub(crate) tools: RwLock<HashMap<String, RegisteredTool>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        let mut tools = HashMap::new();
        Self::register_builtin_tools(&mut tools);
        Self::register_harness_tools(&mut tools);
        Self {
            tools: RwLock::new(tools),
        }
    }

    /// #747 — real harness tools: file/shell/git/logs/test operating on the
    /// project workspace, all sandboxed.
    pub(crate) fn register_harness_tools(tools: &mut HashMap<String, RegisteredTool>) {
        use crate::harness;

        let set_title_schema = ToolSchema::new(
            "file/set-title",
            "Set the HTML document title in a project workspace",
        )
        .with_parameters(serde_json::json!({
            "type": "object",
            "properties": {
                "project": {"type": "string", "minLength": 1, "description": "Vibe project id (name)"},
                "title": {"type": "string", "minLength": 1, "description": "New browser document title"}
            },
            "required": ["project", "title"]
        }))
        .with_approval()
        .with_use_cases(vec![VibeUseCase::SoftwareDevelopment]);
        tools.insert(
            "file/set-title".to_string(),
            RegisteredTool {
                descriptor: ToolDescriptor {
                    schema: set_title_schema,
                    category: ToolCategory::File,
                },
                handler: harness::file_tools::file_set_title(),
            },
        );

        let entries: Vec<(String, String, bool, ToolHandler)> = vec![
            (
                "file/read".into(),
                "Read a file from the project workspace".into(),
                false,
                harness::file_tools::file_read(),
            ),
            (
                "file/write".into(),
                "Write complete file content into the project workspace; path must be a real project-relative file name".into(),
                true,
                harness::file_tools::file_write(),
            ),
            (
                "file/replace".into(),
                "Replace exact text in an existing project file; use this for focused edits instead of rewriting the whole file".into(),
                true,
                harness::file_tools::file_replace(),
            ),
            (
                "file/list".into(),
                "List files in the project workspace".into(),
                false,
                harness::file_tools::file_list(),
            ),
            (
                "file/delete".into(),
                "Delete a file from the project workspace".into(),
                true,
                harness::file_tools::file_delete(),
            ),
            (
                "file/exists".into(),
                "Check whether a workspace path exists".into(),
                false,
                harness::file_tools::file_exists(),
            ),
            (
                "shell/run".into(),
                "Run an allowlisted command inside the project workspace".into(),
                true,
                harness::run_tools::run_command(),
            ),
            (
                "git/status".into(),
                "Show git status of the project workspace".into(),
                false,
                harness::git_tools::git_status(),
            ),
            (
                "git/log".into(),
                "Show recent commits of the project".into(),
                false,
                harness::git_tools::git_log_tool(),
            ),
            (
                "git/diff".into(),
                "Show the working tree diff of the project".into(),
                false,
                harness::git_tools::git_diff_tool(),
            ),
            (
                "git/commit".into(),
                "Stage all changes and commit in the project".into(),
                true,
                harness::git_tools::git_commit_tool(),
            ),
            (
                "git/init".into(),
                "Initialize a local Git repository in the project workspace".into(),
                true,
                harness::git_tools::git_init_tool(),
            ),
            (
                "git/snapshot-previous".into(),
                "Snapshot the currently deployed commit into a release/prev-<ts> branch before publishing (rollback point)".into(),
                true,
                harness::git_tools::git_snapshot_previous_tool(),
            ),
            (
                "logs/read".into(),
                "Read the tail of a project log file".into(),
                false,
                harness::log_tools::logs_read(),
            ),
            (
                "logs/list".into(),
                "List available project log files".into(),
                false,
                harness::log_tools::logs_list(),
            ),
            (
                "test/run".into(),
                "Run the project test suite".into(),
                true,
                harness::test_tools::test_run(),
            ),
            (
                "test/list".into(),
                "Detect the test frameworks present in the project".into(),
                false,
                harness::test_tools::test_list(),
            ),
        ];

        for (name, description, requires_approval, handler) in entries {
            let tool_schema = ToolSchema::new(name.clone(), description)
                .with_parameters(harness_parameters(&name))
                .with_approval_if(requires_approval)
                .with_use_cases(vec![VibeUseCase::SoftwareDevelopment]);
            tools.insert(
                name,
                RegisteredTool {
                    descriptor: ToolDescriptor {
                        schema: tool_schema,
                        category: ToolCategory::File,
                    },
                    handler,
                },
            );
        }
    }

    pub async fn get_descriptor(&self, name: &str) -> Option<ToolDescriptor> {
        let tools = self.tools.read().await;
        tools.get(name).map(|t| t.descriptor.clone())
    }

    pub async fn list_tools(&self) -> Vec<ToolDescriptor> {
        let tools = self.tools.read().await;
        tools.values().map(|t| t.descriptor.clone()).collect()
    }

    pub async fn list_tools_for_use_case(&self, use_case: VibeUseCase) -> Vec<ToolDescriptor> {
        let tools = self.tools.read().await;
        tools
            .values()
            .filter(|t| {
                t.descriptor.schema.allowed_use_cases.is_empty()
                    || t.descriptor.schema.allowed_use_cases.contains(&use_case)
            })
            .map(|t| t.descriptor.clone())
            .collect()
    }

    pub async fn validate_arguments(
        &self,
        tool_name: &str,
        arguments: &serde_json::Value,
    ) -> Result<(), String> {
        let tools = self.tools.read().await;
        let tool = tools
            .get(tool_name)
            .ok_or_else(|| format!("Ferramenta '{tool_name}' não encontrada"))?;

        let strict = tool.descriptor.schema.parameters["additionalProperties"].as_bool() == Some(false);
        if strict && !arguments.is_object() {
            return Err("Argument 'arguments' must be an object".to_string());
        }
        if tool
            .descriptor
            .schema
            .parameters
            .get("properties")
            .is_none()
        {
            return Ok(());
        }

        if let Some(props) = tool
            .descriptor
            .schema
            .parameters
            .get("properties")
            .and_then(|p| p.as_object())
        {
            let empty_map = serde_json::Map::new();
            let args_map = arguments.as_object().unwrap_or(&empty_map);
            if let Some(required) = tool
                .descriptor
                .schema
                .parameters
                .get("required")
                .and_then(|r| r.as_array())
            {
                for req in required {
                    let key = req.as_str().unwrap_or("");
                    let Some(value) = args_map.get(key) else {
                        return Err(format!("Parâmetro obrigatório ausente: '{key}'"));
                    };
                    if value.is_null() {
                        return Err(format!("Required argument '{key}' cannot be null"));
                    }
                }
            }
            for key in args_map.keys() {
                if !props.contains_key(key) {
                    return Err(format!("Parâmetro desconhecido: '{key}'"));
                }
            }
            for (key, value) in args_map {
                let Some(spec) = props.get(key) else {
                    continue;
                };
                if strict {
                    validate_schema_value(key, value, spec)?;
                }
                if spec.get("type").and_then(|value| value.as_str()) == Some("string") {
                    let Some(text) = value.as_str() else {
                        return Err(format!("Argument '{key}' must be a string"));
                    };
                    let min_length = spec
                        .get("minLength")
                        .and_then(|value| value.as_u64())
                        .unwrap_or(0) as usize;
                    if text.trim().chars().count() < min_length {
                        return Err(format!("Argument '{key}' must not be empty"));
                    }
                    if key == "path" && matches!(text.trim(), "..." | "…") {
                        return Err(
                            "Argument 'path' must name a real project-relative file".to_string()
                        );
                    }
                }
            }
        }

        Ok(())
    }
}

fn harness_parameters(name: &str) -> serde_json::Value {
    use serde_json::json;

    let path = json!({ "type": "string", "minLength": 1, "description": "Project-relative file path" });
    let mut properties = serde_json::Map::new();
    properties.insert("project".to_string(), json!({
        "type": "string", "minLength": 1, "description": "Vibe project workspace name"
    }));
    let mut required = vec!["project"];
    let mut add = |key: &'static str, spec, is_required| {
        properties.insert(key.to_string(), spec);
        if is_required {
            required.push(key);
        }
    };
    match name {
        "file/read" | "file/delete" | "file/exists" => add("path", path, true),
        "file/write" => {
            add("path", path, true);
            add("content", json!({"type":"string","description":"Complete replacement file content"}), true);
        }
        "file/replace" => {
            add("path", path, true);
            add("old", json!({"type":"string","minLength":1,"description":"Exact text to replace"}), true);
            add("new", json!({"type":"string","description":"Replacement text; may be empty"}), true);
            add("all", json!({"type":"boolean","default":false,"description":"Replace every occurrence"}), false);
        }
        "file/list" => add("path", json!({"type":"string","default":"","description":"Project-relative directory; empty means the workspace root"}), false),
        "shell/run" | "test/run" => {
            let is_shell = name == "shell/run";
            let default_timeout = if is_shell { 30 } else { 300 };
            add("command", json!({"type":"string","description":"Allowlisted program; test/run can auto-detect the suite when omitted"}), is_shell);
            add("args", json!({"type":"array","items":{"type":"string"},"description":"Arguments for the explicit program"}), false);
            add("timeout_secs", json!({"type":"integer","minimum":1,"maximum":300,"default":default_timeout}), false);
        }
        "git/log" => add("limit", json!({"type":"integer","minimum":1,"maximum":100,"default":20,"description":"Maximum number of commits"}), false),
        "git/diff" => add("cached", json!({"type":"boolean","default":false,"description":"Show staged changes"}), false),
        "git/commit" => add("message", json!({"type":"string","minLength":1,"description":"Commit message"}), true),
        "logs/read" => {
            add("path", path, true);
            add("lines", json!({"type":"integer","minimum":1,"maximum":2000,"default":200,"description":"Maximum number of lines from the end of the log"}), false);
        }
        _ => {}
    }
    json!({"type":"object", "additionalProperties":false, "properties":properties, "required":required})
}

fn validate_schema_value(
    key: &str,
    value: &serde_json::Value,
    spec: &serde_json::Value,
) -> Result<(), String> {
    if let Some(values) = spec["enum"].as_array() {
        if !values.contains(value) {
            return Err(format!("Argument '{key}' is not an allowed value"));
        }
    }
    match spec["type"].as_str() {
        Some("boolean") if !value.is_boolean() => return Err(format!("Argument '{key}' must be a boolean")),
        Some("array") => {
            let items = value.as_array().ok_or_else(|| format!("Argument '{key}' must be an array"))?;
            if spec["items"]["type"] == "string" && items.iter().any(|item| !item.is_string()) {
                return Err(format!("Argument '{key}' must contain only strings"));
            }
        }
        Some("integer") => {
            let number = value.as_i64().ok_or_else(|| format!("Argument '{key}' must be an integer"))?;
            if spec["minimum"].as_i64().is_some_and(|minimum| number < minimum)
                || spec["maximum"].as_i64().is_some_and(|maximum| number > maximum)
            {
                return Err(format!("Argument '{key}' is outside the allowed range"));
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
#[path = "contract_tests.rs"]
mod contract_tests;

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

pub trait ToolSchemaExt {
    fn with_approval_if(self, needs_approval: bool) -> Self;
}

impl ToolSchemaExt for ToolSchema {
    fn with_approval_if(mut self, needs_approval: bool) -> Self {
        self.requires_approval = needs_approval;
        self
    }
}
