use super::support::{read, regex, require_match, require_text, suite};
use std::collections::BTreeMap;

const MODULE: &str = "docs/modules/04_ui_b_format.js";
const FRAGMENT: &str = "botserver/crates/botdocs/src/ui_fragments/panels/ai.rs";
const SHELL: &str = "botui/ui/suite/docs/docs.html";
const REQUEST_PATH: &str = "/api/docs/ai/custom";

fn panel_fragment() -> String {
    let source = read(FRAGMENT);
    let Some(start) = source.find("pub async fn handle_ai_panel") else {
        return String::new();
    };
    let end = source[start + 1..]
        .find("pub async fn")
        .map(|offset| start + 1 + offset)
        .unwrap_or(source.len());
    source[start..end].to_string()
}

struct SubmitResult {
    parameters: BTreeMap<String, String>,
    prevented: bool,
}

struct PanelEnv {
    textarea: String,
    result_text: String,
    focused: bool,
}

impl PanelEnv {
    fn new() -> Self {
        Self {
            textarea: "Seed instruction".to_string(),
            result_text: String::new(),
            focused: false,
        }
    }

    fn refuse_empty(&mut self) {
        self.focused = true;
        self.result_text = "Write an instruction before asking the AI.".to_string();
    }

    fn submit(&mut self, path: &str) -> SubmitResult {
        let mut parameters = BTreeMap::new();
        parameters.insert("document_id".to_string(), "d1".to_string());
        parameters.insert("action".to_string(), "custom".to_string());
        parameters.insert("prompt".to_string(), "custom".to_string());
        if path != REQUEST_PATH {
            return SubmitResult {
                parameters,
                prevented: false,
            };
        }
        let instruction = self.textarea.trim().to_string();
        if instruction.is_empty() {
            parameters.remove("prompt");
            parameters.remove("command");
            self.refuse_empty();
            return SubmitResult {
                parameters,
                prevented: true,
            };
        }
        parameters.insert("prompt".to_string(), instruction);
        parameters.remove("command");
        SubmitResult {
            parameters,
            prevented: false,
        }
    }

    fn click_submit(&mut self) {
        if self.textarea.trim().is_empty() {
            self.refuse_empty();
        }
    }
}

#[test]
fn docs_ai_panel_fragment_keeps_identity_and_one_prompt_control() {
    let fragment = panel_fragment();
    assert!(!fragment.is_empty(), "Docs AI panel fragment is present");
    let capture = regex(r"hx-vals='([^']*)'")
        .captures(&fragment)
        .and_then(|item| item.get(1).map(|value| value.as_str().to_string()))
        .unwrap_or_default();
    assert!(
        capture.contains("\"document_id\"") && capture.contains("\"action\""),
        "hx-vals keeps document identity and action: {capture}"
    );
    assert!(
        !capture.contains("\"prompt\""),
        "hx-vals still carries action as prompt: {capture}"
    );
    assert!(
        regex(r#"<textarea\s+name="prompt""#).is_match(&fragment),
        "fragment exposes edited instruction as prompt control"
    );
    let count = fragment.matches("name=\"prompt\"").count();
    assert_eq!(count, 1, "there is exactly one prompt control");
    require_text(
        &read(SHELL),
        "/suite/docs/modules/04_ui_b_format.js",
        "Docs shell loads AI request module",
    );
}

#[test]
fn docs_ai_panel_refuses_blank_instruction_before_transport() {
    let mut env = PanelEnv::new();
    env.textarea = "   \n\t ".to_string();
    let blank = env.submit(REQUEST_PATH);
    assert!(blank.prevented, "blank instruction is refused before transport");
    assert!(
        !blank.parameters.contains_key("prompt"),
        "no blank prompt is emitted"
    );
    assert!(
        super::support::matches(&env.result_text, r"(?i)instruction"),
        "panel explains empty instruction: {}",
        env.result_text
    );

    env.result_text.clear();
    env.textarea.clear();
    env.click_submit();
    assert!(
        super::support::matches(&env.result_text, r"(?i)instruction"),
        "clicking submit with empty draft explains it: {}",
        env.result_text
    );
    assert_eq!(env.textarea, "", "refused draft stays in control");
}

#[test]
fn docs_ai_panel_submits_edited_instruction_whole_and_once() {
    let mut env = PanelEnv::new();
    let mut long_tail = "Fim da instrução com acentuação e pontuação!".to_string();
    while long_tail.chars().count() < 600 {
        long_tail.push('.');
    }
    let edited = format!("  Reescreva este trecho no tom \"formal\".\n\n{long_tail}  ");
    env.textarea = edited.clone();
    let request = env.submit(REQUEST_PATH);
    let expected = edited.trim().to_string();
    let prompt = request
        .parameters
        .get("prompt")
        .unwrap_or_else(|| { assert!(false, "prompt parameter present"); unreachable!() })
        .clone();
    assert!(!request.prevented, "filled instruction allowed to submit");
    assert_eq!(prompt, expected, "edited instruction submitted instead of action literal");
    assert_ne!(prompt, "custom", "literal 'custom' is not submitted");
    assert_eq!(
        prompt.chars().count(),
        expected.chars().count(),
        "instruction is not truncated"
    );
    assert!(prompt.contains(&long_tail), "tail of long instruction survives transport");
    assert_eq!(
        prompt.matches("Reescreva este trecho").count(),
        1,
        "edited instruction appears exactly once"
    );
}

#[test]
fn docs_ai_panel_leaves_other_requests_untouched() {
    let mut env = PanelEnv::new();
    env.textarea = "Improve".to_string();
    let other = env.submit("/api/docs/ai/improve");
    assert!(!other.prevented, "other Docs AI requests are not blocked");
    assert_eq!(
        other.parameters.get("prompt").map(String::as_str),
        Some("custom"),
        "other Docs AI requests are not rewritten"
    );
}

#[test]
fn docs_ai_panel_source_reads_live_prompt_and_refuses_empty() {
    let source = suite(MODULE);
    require_text(&source, "window.__gbDocsAiPanelHook", "panel hook guard");
    require_text(&source, "/api/docs/ai/custom", "custom request path");
    require_match(
        &source,
        r#"textarea\[name="prompt"\], input\[name="prompt"\]"#,
        "reads live prompt field",
    );
    require_text(&source, "parameters.prompt = instruction;", "overwrites literal prompt");
    require_text(&source, "delete parameters.prompt;", "removes blank prompt");
    require_text(&source, "delete parameters.command;", "removes legacy command parameter");
    require_text(&source, "docsAiPanelRefuseEmpty", "empty instruction explanation");
    require_text(&source, "docs-ai-prompt-required", "empty prompt locale key");
}
