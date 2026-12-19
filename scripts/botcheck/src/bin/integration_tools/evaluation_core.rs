//! Core offline logic from botskills/integration/mcp-builder/scripts/evaluation.py.

use crate::prompts::EVALUATION_PROMPT;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QaPair {
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct McpTool {
    pub name: String,
    pub description: Option<String>,
    pub input_schema: Value,
}

impl McpTool {
    pub fn to_json(&self) -> Value {
        let description = match &self.description {
            Some(text) => Value::String(text.clone()),
            None => Value::Null,
        };
        json!({"name": &self.name, "description": description, "input_schema": &self.input_schema})
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ContentBlock {
    Text(String),
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
}

impl ContentBlock {
    pub fn to_json(&self) -> Value {
        match self {
            Self::Text(text) => json!({"type": "text", "text": text}),
            Self::ToolUse { id, name, input } => {
                json!({"type": "tool_use", "id": id, "name": name, "input": input})
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Completion {
    pub content: Vec<ContentBlock>,
    pub stop_reason: Option<String>,
}

pub trait AnthropicClient {
    fn create_message(
        &mut self,
        model: &str,
        max_tokens: u32,
        system: &str,
        messages: &[Value],
        tools: &[Value],
    ) -> Result<Completion, String>;
}

pub trait McpConnection {
    fn list_tools(&self) -> Result<Vec<McpTool>, String>;
    fn call_tool(&self, tool_name: &str, arguments: Value) -> Result<Value, String>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolMetrics {
    pub count: usize,
    pub durations: Vec<f64>,
}

impl ToolMetrics {
    pub fn to_json(&self) -> Value {
        json!({"count": self.count, "durations": self.durations})
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EvaluationResult {
    pub question: String,
    pub expected: String,
    pub actual: Option<String>,
    pub score: i64,
    pub total_duration: f64,
    pub tool_calls: BTreeMap<String, ToolMetrics>,
    pub num_tool_calls: usize,
    pub summary: Option<String>,
    pub feedback: Option<String>,
}

fn decode_numeric_entities(text: &str) -> String {
    match Regex::new(r"&#(x?[0-9A-Fa-f]+);") {
        Ok(pattern) => pattern
            .replace_all(text, |captures: &regex::Captures<'_>| {
                let body = captures.get(1).map(|m| m.as_str()).unwrap_or("");
                let parsed = if let Some(hex) = body.strip_prefix('x') {
                    u32::from_str_radix(hex, 16).ok()
                } else {
                    body.parse::<u32>().ok()
                };
                match parsed.and_then(char::from_u32) {
                    Some(ch) => ch.to_string(),
                    None => captures
                        .get(0)
                        .map(|m| m.as_str().to_string())
                        .unwrap_or_default(),
                }
            })
            .into_owned(),
        Err(_) => text.to_string(),
    }
}

fn xml_unescape(text: &str) -> String {
    let replaced = text
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'");
    let numeric = decode_numeric_entities(&replaced);
    numeric.replace("&amp;", "&")
}

fn first_xml_text(xml: &str, tag: &str) -> Option<String> {
    let pattern = format!(r"(?s)<{tag}(?:\s[^>]*)?>(.*?)</{tag}\s*>");
    let regex = Regex::new(&pattern).ok()?;
    let captures = regex.captures(xml)?;
    let raw = captures.get(1).map(|m| m.as_str()).unwrap_or("");
    Some(xml_unescape(raw))
}

/// Port of `parse_evaluation_file`: extract `<qa_pair><question>/<answer>` pairs.
pub fn parse_evaluation_file(file_path: &Path) -> Vec<QaPair> {
    let text = match fs::read_to_string(file_path) {
        Ok(value) => value,
        Err(error) => {
            println!("Error parsing evaluation file {}: {error}", file_path.display());
            return Vec::new();
        }
    };
    let pair_pattern = match Regex::new(r"(?s)<qa_pair(?:\s[^>]*)?>(.*?)</qa_pair\s*>") {
        Ok(value) => value,
        Err(error) => {
            println!("Error parsing evaluation file {}: {error}", file_path.display());
            return Vec::new();
        }
    };
    let mut evaluations = Vec::new();
    for captures in pair_pattern.captures_iter(&text) {
        let body = captures.get(1).map(|m| m.as_str()).unwrap_or("");
        let question = first_xml_text(body, "question");
        let answer = first_xml_text(body, "answer");
        if let (Some(question), Some(answer)) = (question, answer) {
            evaluations.push(QaPair {
                question: question.trim().to_string(),
                answer: answer.trim().to_string(),
            });
        }
    }
    evaluations
}

/// Port of `extract_xml_content`: last match stripped, or None.
pub fn extract_xml_content(text: &str, tag: &str) -> Option<String> {
    let pattern = format!("(?s)<{tag}>(.*?)</{tag}>");
    let regex = Regex::new(&pattern).ok()?;
    let last = regex
        .captures_iter(text)
        .last()
        .and_then(|captures| {
            captures
                .get(1)
                .map(|matched| matched.as_str().trim().to_string())
        });
    last
}

fn tool_result_to_string(value: &Value) -> String {
    match value {
        Value::Object(_) | Value::Array(_) => match serde_json::to_string(value) {
            Ok(rendered) => rendered,
            Err(error) => error.to_string(),
        },
        Value::String(text) => text.clone(),
        Value::Null => "None".to_string(),
        Value::Bool(flag) => {
            if *flag {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        Value::Number(number) => number.to_string(),
    }
}

fn assistant_content_json(content: &[ContentBlock]) -> Value {
    Value::Array(content.iter().map(ContentBlock::to_json).collect())
}

/// Port of `agent_loop`. Connection errors become tool_result text, matching
/// the Python exception path (without Python's traceback text).
pub fn agent_loop(
    client: &mut dyn AnthropicClient,
    model: &str,
    question: &str,
    tools: &[McpTool],
    connection: &dyn McpConnection,
) -> Result<(Option<String>, BTreeMap<String, ToolMetrics>), String> {
    let mut messages = vec![json!({"role": "user", "content": question})];
    let tool_payloads: Vec<Value> = tools.iter().map(McpTool::to_json).collect();
    let mut response = client.create_message(
        model,
        4096,
        EVALUATION_PROMPT,
        &messages,
        &tool_payloads,
    )?;
    messages.push(json!({
        "role": "assistant",
        "content": assistant_content_json(&response.content),
    }));
    let mut tool_metrics: BTreeMap<String, ToolMetrics> = BTreeMap::new();
    while response.stop_reason.as_deref() == Some("tool_use") {
        let found = response.content.iter().find_map(|block| match block {
            ContentBlock::ToolUse { id, name, input } => {
                Some((id.clone(), name.clone(), input.clone()))
            }
            ContentBlock::Text(_) => None,
        });
        let (tool_id, tool_name, tool_input) = match found {
            Some(values) => values,
            None => return Err("no tool_use block in tool_use response".to_string()),
        };
        let tool_start = Instant::now();
        let tool_response = match connection.call_tool(&tool_name, tool_input) {
            Ok(value) => tool_result_to_string(&value),
            Err(error) => format!("Error executing tool {tool_name}: {error}\n"),
        };
        let tool_duration = tool_start.elapsed().as_secs_f64();
        let metrics = tool_metrics.entry(tool_name).or_insert_with(|| ToolMetrics {
            count: 0,
            durations: Vec::new(),
        });
        metrics.count += 1;
        metrics.durations.push(tool_duration);
        messages.push(json!({
            "role": "user",
            "content": [{
                "type": "tool_result",
                "tool_use_id": tool_id,
                "content": tool_response,
            }],
        }));
        response = client.create_message(
            model,
            4096,
            EVALUATION_PROMPT,
            &messages,
            &tool_payloads,
        )?;
        messages.push(json!({
            "role": "assistant",
            "content": assistant_content_json(&response.content),
        }));
    }
    let response_text = response.content.iter().find_map(|block| match block {
        ContentBlock::Text(text) => Some(text.clone()),
        ContentBlock::ToolUse { .. } => None,
    });
    Ok((response_text, tool_metrics))
}

/// Port of `evaluate_single_task`.
pub fn evaluate_single_task(
    client: &mut dyn AnthropicClient,
    model: &str,
    qa_pair: &QaPair,
    tools: &[McpTool],
    connection: &dyn McpConnection,
    task_index: usize,
) -> Result<EvaluationResult, String> {
    let start_time = Instant::now();
    println!(
        "Task {}: Running task with question: {}",
        task_index + 1,
        qa_pair.question
    );
    let (response, tool_metrics) =
        agent_loop(client, model, &qa_pair.question, tools, connection)?;
    let response_text = response.as_deref().unwrap_or("");
    let response_value = extract_xml_content(response_text, "response");
    let summary = extract_xml_content(response_text, "summary");
    let feedback = extract_xml_content(response_text, "feedback");
    let duration_seconds = start_time.elapsed().as_secs_f64();
    let score = match &response_value {
        Some(value) if !value.is_empty() && value == &qa_pair.answer => 1,
        _ => 0,
    };
    let num_tool_calls: usize = tool_metrics.values().map(|metrics| metrics.durations.len()).sum();
    Ok(EvaluationResult {
        question: qa_pair.question.clone(),
        expected: qa_pair.answer.clone(),
        actual: response_value,
        score,
        total_duration: duration_seconds,
        tool_calls: tool_metrics,
        num_tool_calls,
        summary,
        feedback,
    })
}

fn or_na(value: Option<&String>) -> &str {
    match value {
        Some(text) if !text.is_empty() => text.as_str(),
        _ => "N/A",
    }
}

/// Port of `run_evaluation` with an injected client (testable equivalent).
pub fn run_evaluation_with_client(
    eval_path: &Path,
    connection: &dyn McpConnection,
    client: &mut dyn AnthropicClient,
    model: &str,
) -> Result<String, String> {
    println!("🚀 Starting Evaluation");
    let tools = connection.list_tools()?;
    println!("📋 Loaded {} tools from MCP server", tools.len());
    let qa_pairs = parse_evaluation_file(eval_path);
    println!("📋 Loaded {} evaluation tasks", qa_pairs.len());
    let mut results = Vec::new();
    for (index, qa_pair) in qa_pairs.iter().enumerate() {
        println!("Processing task {}/{}", index + 1, qa_pairs.len());
        results.push(evaluate_single_task(
            client,
            model,
            qa_pair,
            &tools,
            connection,
            index,
        )?);
    }
    let total = results.len();
    let correct: i64 = results.iter().map(|result| result.score).sum();
    let accuracy = if total == 0 {
        0.0
    } else {
        (correct as f64 / total as f64) * 100.0
    };
    let average_duration_s = if total == 0 {
        0.0
    } else {
        results.iter().map(|result| result.total_duration).sum::<f64>() / total as f64
    };
    let total_tool_calls: usize = results.iter().map(|result| result.num_tool_calls).sum();
    let average_tool_calls = if total == 0 {
        0.0
    } else {
        total_tool_calls as f64 / total as f64
    };
    let mut report = format!(
        "\n# Evaluation Report\n\n## Summary\n\n- **Accuracy**: {correct}/{total} ({accuracy:.1}%)\n- **Average Task Duration**: {average_duration_s:.2}s\n- **Average Tool Calls per Task**: {average_tool_calls:.2}\n- **Total Tool Calls**: {total_tool_calls}\n\n---\n"
    );
    for (index, (qa_pair, result)) in qa_pairs.iter().zip(results.iter()).enumerate() {
        let tool_calls = match serde_json::to_string_pretty(&result.tool_calls.iter().map(|(name, metrics)| (name.as_str(), metrics.to_json())).collect::<BTreeMap<_, _>>()) {
            Ok(rendered) => rendered,
            Err(error) => error.to_string(),
        };
        let actual = match &result.actual {
            Some(text) if !text.is_empty() => text.as_str(),
            _ => "N/A",
        };
        let correct_indicator = if result.score != 0 { "✅" } else { "❌" };
        report.push_str(&format!(
            "\n### Task {}\n\n**Question**: {}\n**Ground Truth Answer**: `{}`\n**Actual Answer**: `{}`\n**Correct**: {}\n**Duration**: {:.2}s\n**Tool Calls**: {}\n\n**Summary**\n{}\n\n**Feedback**\n{}\n\n---\n",
            index + 1,
            qa_pair.question,
            qa_pair.answer,
            actual,
            correct_indicator,
            result.total_duration,
            tool_calls,
            or_na(result.summary.as_ref()),
            or_na(result.feedback.as_ref()),
        ));
    }
    Ok(report)
}

/// Port of `parse_headers`: "Key: Value" -> dictionary, malformed warns.
pub fn parse_headers(header_list: &[String]) -> BTreeMap<String, String> {
    let mut headers = BTreeMap::new();
    for header in header_list {
        if let Some((key, value)) = header.split_once(':') {
            headers.insert(key.trim().to_string(), value.trim().to_string());
        } else {
            println!("Warning: Ignoring malformed header: {header}");
        }
    }
    headers
}

/// Port of `parse_env_vars`: "KEY=VALUE" -> dictionary, malformed warns.
pub fn parse_env_vars(env_list: &[String]) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    for env_var in env_list {
        if let Some((key, value)) = env_var.split_once('=') {
            env.insert(key.trim().to_string(), value.trim().to_string());
        } else {
            println!("Warning: Ignoring malformed environment variable: {env_var}");
        }
    }
    env
}
#[cfg(test)]
#[path = "evaluation_tests.rs"]
mod tests;
