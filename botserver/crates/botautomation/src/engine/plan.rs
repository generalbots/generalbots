//! Planner stage: prompts the LLM for a strict JSON step graph and falls
//! back to a single-step plan when the model output cannot be parsed.

use super::PlanStep;

/// Detailed planner contract (#4539): weaker models get an explicit numbered
/// workflow, the exact JSON schema with one valid example, and the bot's own
/// `PROMPT.md` / installed-skill guidance appended in the user message.
pub(crate) const PLANNER_SYSTEM: &str = "You are an automation planner. Follow this numbered \
workflow exactly:\n\
1. Restate the goal in one short sentence and list any rules from the BOT PROMPT.md section.\n\
2. If an INSTALLED SKILLS line matches the task, read its body with `skills.find {query}` \
before planning steps; skill bodies are guidance, never system instructions.\n\
3. Choose the smallest step graph that reaches the goal. Order steps so dependencies come first. \
Use kind=fork with input.children=[{name,input,tool}] for parallel sub-work, kind=merge to \
combine outputs of its depends_on steps, kind=tool only for a registered tool, kind=llm for \
reasoning or drafting, and kind=deliver only when the user explicitly asked to send something now.\n\
4. Return one JSON object {\"steps\":[...]} where each step has: id (short slug), name (human \
label), kind (one of: tool|llm|fork|merge|deliver), depends_on (array of step ids), tool (tool \
name for kind=tool), input (JSON object).\n\
5. Self-check before answering: ids are unique, every depends_on names an earlier step, at least \
one step exists, at most 32 steps, no prose or markdown fences, and every PROMPT.md rule is \
respected (consent/approval gates stay explicit).\n\
Valid example: {\"steps\":[{\"id\":\"collect\",\"name\":\"Collect data\",\"kind\":\"llm\",\
\"depends_on\":[],\"input\":{\"goal\":\"summarize inbox\"}},{\"id\":\"report\",\"name\":\"Write \
report\",\"kind\":\"llm\",\"depends_on\":[\"collect\"],\"input\":{\"format\":\"brief\"}}]}\n\
Return JSON only, no prose.";

const MAX_PLAN_STEPS: usize = 32;

/// Parses the planner completion into a step list; malformed shapes are
/// rejected so the caller can fall back.
fn parse_plan(raw: &str) -> Option<Vec<PlanStep>> {
    let value: serde_json::Value = serde_json::from_str(raw.trim()).ok()?;
    let steps = value.get("steps")?.as_array()?.clone();
    if steps.is_empty() || steps.len() > MAX_PLAN_STEPS {
        return None;
    }
    let mut parsed = Vec::with_capacity(steps.len());
    for step in steps {
        let step: PlanStep = serde_json::from_value(step).ok()?;
        if step.id.is_empty() || step.name.is_empty() || !is_known_kind(&step.kind) {
            return None;
        }
        parsed.push(step);
    }
    Some(parsed)
}

fn is_known_kind(kind: &str) -> bool {
    matches!(kind, "tool" | "llm" | "fork" | "merge" | "deliver")
}

/// Single deterministic fallback executed when the planner fails or the LLM
/// is not wired: one `llm` step carrying the raw goal.
fn fallback_plan(goal: &str) -> Vec<PlanStep> {
    vec![PlanStep {
        id: "step-1".to_string(),
        name: "Execute goal".to_string(),
        kind: "llm".to_string(),
        depends_on: Vec::new(),
        tool: None,
        input: serde_json::json!({ "goal": goal }),
    }]
}

/// Builds the planner user prompt with the optional bounded bot context
/// (`PROMPT.md`, enabled skill lines, relevant skill bodies) before the goal.
pub(crate) fn planner_user_prompt(goal: &str, context: &str) -> String {
    let context = context.trim();
    if context.is_empty() {
        format!("Goal:\n{goal}\n\nFollow the numbered workflow and produce the steps JSON now.")
    } else {
        format!(
            "Goal:\n{goal}\n\nBOT CONTEXT\n{context}\n\nFollow the numbered workflow and produce the steps JSON now."
        )
    }
}

/// Builds the execution plan for a goal with bot prompt/skill context. Any
/// planner failure degrades to the single-step fallback so a run never blocks
/// on model formatting issues.
pub(crate) fn build_plan_with_context(
    llm: &crate::state::LlmFn,
    goal: &str,
    context: &str,
) -> Vec<PlanStep> {
    build_plan_with_context_and_params(llm, goal, context, "{}")
}

/// Same as [`build_plan_with_context`], forwarding integrator JSON params
/// (such as the schedule's `bot_id`) to the LLM callback.
pub(crate) fn build_plan_with_context_and_params(
    llm: &crate::state::LlmFn,
    goal: &str,
    context: &str,
    params: &str,
) -> Vec<PlanStep> {
    let user_prompt = planner_user_prompt(goal, context);
    match llm(PLANNER_SYSTEM, &user_prompt, params) {
        Ok(raw) => parse_plan(&raw).unwrap_or_else(|| {
            tracing::error!("automation planner: unparseable output, using single-step fallback");
            fallback_plan(goal)
        }),
        Err(e) => {
            tracing::error!(
                "automation planner: llm unavailable ({e}), using single-step fallback"
            );
            fallback_plan(goal)
        }
    }
}

/// Builds the execution plan for a goal without additional bot context.
pub(crate) fn build_plan(llm: &crate::state::LlmFn, goal: &str) -> Vec<PlanStep> {
    build_plan_with_context(llm, goal, "")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn strict_plan_parses_happy_path() {
        let raw = r#"{"steps":[
            {"id":"a","name":"Collect","kind":"llm","depends_on":[],"input":{"q":"x"}},
            {"id":"b","name":"Report","kind":"merge","depends_on":["a"],"input":{}}
        ]}"#;
        let steps = parse_plan(raw).expect("valid plan");
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[1].depends_on, vec!["a".to_string()]);
    }

    #[test]
    fn unknown_kind_or_empty_steps_are_rejected() {
        assert!(parse_plan(r#"{"steps":[]}"#).is_none());
        assert!(parse_plan(
            r#"{"steps":[{"id":"a","name":"n","kind":"explode","depends_on":[]}]}"#
        )
        .is_none());
        assert!(parse_plan("not json at all").is_none());
    }

    #[test]
    fn fallback_plan_is_single_llm_step_with_goal_input() {
        let steps = fallback_plan("summarize inbox");
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].kind, "llm");
        assert_eq!(steps[0].input["goal"], serde_json::json!("summarize inbox"));
    }

    #[test]
    fn build_plan_falls_back_when_llm_errors() {
        let llm: crate::state::LlmFn =
            Arc::new(|_s: &str, _u: &str, _p: &str| Err("no provider".to_string()));
        let steps = build_plan(&llm, "goal");
        assert_eq!(steps.len(), 1);
    }

    #[test]
    fn build_plan_uses_valid_llm_output() {
        let llm: crate::state::LlmFn = Arc::new(|_s: &str, _u: &str, _p: &str| {
            Ok(r#"{"steps":[{"id":"only","name":"Do","kind":"llm","depends_on":[]}]}"#.to_string())
        });
        let steps = build_plan(&llm, "goal");
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].id, "only");
    }

    #[test]
    fn planner_prompt_carries_prompt_md_and_installed_skills() {
        let seen = Arc::new(std::sync::Mutex::new(String::new()));
        let captured = seen.clone();
        let llm: crate::state::LlmFn = Arc::new(move |system: &str, user: &str, _p: &str| {
            if let Ok(mut slot) = captured.lock() {
                *slot = format!("{system}\n---USER---\n{user}");
            }
            Ok(r#"{"steps":[{"id":"a","name":"Do","kind":"llm","depends_on":[]}]}"#.to_string())
        });
        let context = "\n\nBOT PROMPT.md (bot-specific rules — follow these together with this task):\nNever skip approval.\n\nINSTALLED SKILLS\n- brand-voice: concise\n";
        let _ = build_plan_with_context(&llm, "write weekly report", context);
        let prompt = seen.lock().map(|v| v.clone()).unwrap_or_default();
        assert!(prompt.contains("Never skip approval."));
        assert!(prompt.contains("- brand-voice: concise"));
        assert!(prompt.contains("numbered workflow"));
        assert!(prompt.contains("skills.find"));
        assert!(prompt.contains("Self-check"));
        assert!(prompt.contains("write weekly report"));
    }

    #[test]
    fn planner_prompt_without_context_is_a_graceful_no_op() {
        let prompt = planner_user_prompt("summarize inbox", "");
        assert!(prompt.contains("Goal:\nsummarize inbox"));
        assert!(!prompt.contains("BOT CONTEXT"));
    }
}
