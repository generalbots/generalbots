//! Tests for integration_tools/evaluation_core.rs.

use super::*;
use crate::test_util::temp_dir;
use serde_json::json;

struct FakeClient {
    replies: Vec<Completion>,
}

impl AnthropicClient for FakeClient {
    fn create_message(
        &mut self,
        _model: &str,
        _max_tokens: u32,
        _system: &str,
        _messages: &[Value],
        _tools: &[Value],
    ) -> Result<Completion, String> {
        if self.replies.is_empty() {
            return Err("no reply".to_string());
        }
        Ok(self.replies.remove(0))
    }
}

struct FakeConnection;

impl McpConnection for FakeConnection {
    fn list_tools(&self) -> Result<Vec<McpTool>, String> {
        Ok(vec![McpTool {
            name: "echo".to_string(),
            description: Some("echoes".to_string()),
            input_schema: json!({"type": "object"}),
        }])
    }

    fn call_tool(&self, _tool_name: &str, arguments: Value) -> Result<Value, String> {
        Ok(json!({"echo": arguments}))
    }
}

fn two_replies() -> Vec<Completion> {
    vec![
        Completion {
            content: vec![ContentBlock::ToolUse {
                id: "call-1".to_string(),
                name: "echo".to_string(),
                input: json!({"q": "hi"}),
            }],
            stop_reason: Some("tool_use".to_string()),
        },
        Completion {
            content: vec![ContentBlock::Text(
                "<summary>did it</summary><feedback>good</feedback><response>42</response>"
                    .to_string(),
            )],
            stop_reason: Some("end_turn".to_string()),
        },
    ]
}

#[test]
fn extracts_last_xml_tag_content_with_dotall() {
    let text = "<response>first</response>\n<response>  second\nline  </response>";
    assert_eq!(
        extract_xml_content(text, "response"),
        Some("second\nline".to_string())
    );
    assert_eq!(extract_xml_content(text, "missing"), None);
}

#[test]
fn parses_headers_and_env_with_warnings() {
    let headers = parse_headers(&[
        "Authorization: Bearer token".to_string(),
        " malformed ".to_string(),
        "X-Test: a:b".to_string(),
    ]);
    assert_eq!(
        headers.get("Authorization"),
        Some(&"Bearer token".to_string())
    );
    assert_eq!(headers.get("X-Test"), Some(&"a:b".to_string()));
    assert!(!headers.contains_key("malformed"));
    let env = parse_env_vars(&[
        "KEY = value ".to_string(),
        "NO_EQUALS".to_string(),
        "MULTI=a=b".to_string(),
    ]);
    assert_eq!(env.get("KEY"), Some(&"value".to_string()));
    assert_eq!(env.get("MULTI"), Some(&"a=b".to_string()));
    assert!(!env.contains_key("NO_EQUALS"));
}

#[test]
fn parses_evaluation_xml_pairs() -> Result<(), String> {
    let directory = temp_dir("evaluation_xml")?;
    let path = directory.join("eval.xml");
    let xml = "<evaluation><qa_pair><question> What is 2+2? </question><answer>4 &amp; 5</answer></qa_pair><qa_pair><question>Only Q</question></qa_pair></evaluation>";
    fs::write(&path, xml).map_err(|error| error.to_string())?;
    let pairs = parse_evaluation_file(&path);
    assert_eq!(pairs.len(), 1);
    assert_eq!(
        pairs.first().map(|pair| pair.question.as_str()),
        Some("What is 2+2?")
    );
    assert_eq!(
        pairs.first().map(|pair| pair.answer.as_str()),
        Some("4 & 5")
    );
    let missing = parse_evaluation_file(&directory.join("missing.xml"));
    assert!(missing.is_empty());
    let _ = fs::remove_dir_all(&directory);
    Ok(())
}

#[test]
fn agent_loop_runs_tool_then_formats_report() -> Result<(), String> {
    let connection = FakeConnection;
    let tools = connection.list_tools()?;
    let qa = QaPair {
        question: "Meaning?".to_string(),
        answer: "42".to_string(),
    };
    let mut client = FakeClient {
        replies: two_replies(),
    };
    let result = evaluate_single_task(&mut client, "model", &qa, &tools, &connection, 0)?;
    assert_eq!(result.score, 1);
    assert_eq!(result.num_tool_calls, 1);
    assert_eq!(result.actual.as_deref(), Some("42"));
    assert_eq!(result.summary.as_deref(), Some("did it"));
    assert_eq!(result.feedback.as_deref(), Some("good"));
    let directory = temp_dir("evaluation_report")?;
    let path = directory.join("eval.xml");
    let xml = "<evaluation><qa_pair><question>Meaning?</question><answer>42</answer></qa_pair></evaluation>";
    fs::write(&path, xml).map_err(|error| error.to_string())?;
    let mut report_client = FakeClient {
        replies: two_replies(),
    };
    let report = run_evaluation_with_client(&path, &connection, &mut report_client, "model")?;
    assert!(report.starts_with("\n# Evaluation Report\n\n## Summary\n\n"));
    assert!(report.contains("- **Accuracy**: 1/1 (100.0%)"));
    assert!(report.contains("- **Average Tool Calls per Task**: 1.00"));
    assert!(report.contains("- **Total Tool Calls**: 1"));
    assert!(report.contains("### Task 1"));
    assert!(report.contains("**Actual Answer**: `42`"));
    assert!(report.contains("**Correct**: ✅"));
    assert!(report.contains("**Summary**\ndid it"));
    assert!(report.contains("**Feedback**\ngood"));
    let _ = fs::remove_dir_all(&directory);
    Ok(())
}

#[test]
fn tool_result_string_matches_python_str() {
    assert_eq!(tool_result_to_string(&json!("text")), "text");
    assert_eq!(tool_result_to_string(&json!(null)), "None");
    assert_eq!(tool_result_to_string(&json!(true)), "True");
    assert_eq!(tool_result_to_string(&json!(false)), "False");
    assert_eq!(tool_result_to_string(&json!(12)), "12");
    assert_eq!(tool_result_to_string(&json!([1, 2])), "[1,2]");
}
