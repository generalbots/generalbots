//! Prompt shaping and the token budget of the AI suggestion endpoint (#3252).
//!
//! The prompt is deterministic and bounded, so a hostile or verbose caller
//! cannot blow the model budget:
//!
//! | budget | value | why |
//! |--------|-------|-----|
//! | `MAX_INTENT_CHARS` | 500 | the free-text focus is a sentence, not a document |
//! | `MAX_CONTEXT_CHARS` | 2400 | the existing-objectives summary is a hint, not a report |
//! | `MAX_PROMPT_CHARS` | 3200 | hard cap of the whole user message |
//! | `MAX_OUTPUT_TOKENS` | 3600 | up to 12 department objectives plus key results and a reasoning pass |
//!
//! The summary lists titles only — no owner emails, no metric SQL, no drive
//! paths — so the prompt never carries tenant secrets. The org/branch ids are
//! opaque UUIDs; they tell the model the scope without naming people.

use super::context::ExistingGoals;
use super::provider::Prompt;

/// Longest intent text that reaches the prompt.
pub(crate) const MAX_INTENT_CHARS: usize = 500;
/// Longest existing-objectives summary that reaches the prompt.
pub(crate) const MAX_CONTEXT_CHARS: usize = 2_400;
/// Hard cap of the whole user message.
pub(crate) const MAX_PROMPT_CHARS: usize = 3_200;
/// Completion budget requested from the provider.
///
/// Reasoning models (e.g. `nvidia/nemotron-3.5-lightning` behind
/// `ai-gateway.kilo.ai`) spend this budget on `reasoning_content` **before**
/// producing `content`; a 900-token cap ended the answer empty in production.
/// 3600 leaves room for the reasoning pass plus a bounded multi-department
/// JSON draft, still far below a document-sized budget.
pub(crate) const MAX_OUTPUT_TOKENS: u32 = 3600;
/// Key results the contract requires per objective.
pub(crate) const MIN_KEY_RESULTS: usize = 3;
/// Key results the contract accepts per objective.
pub(crate) const MAX_KEY_RESULTS: usize = 6;
/// Upper bound on suggestions in one answer (more than three departments are
/// supported, still bounded and validated before anything is returned).
pub(crate) const MAX_SUGGESTIONS: usize = 12;
/// Longest single title or description line in the summary.
const MAX_SUMMARY_LINE_CHARS: usize = 120;

/// The schema the model must answer with, exactly as the contract reads it.
const SCHEMA: &str = r#"{
  "suggestions": [
    {
      "objective": { "title": "string", "description": "string" },
      "key_results": [
        {
          "title": "string",
          "metric_type": "number | percentage | currency | boolean",
          "target": 0,
          "unit": "string",
          "weight": 1,
          "scoring_type": "linear | percentage | inverse | binary"
        }
      ],
      "rationale": "string"
    }
  ]
}"#;

/// Everything the prompt is built from.
pub(crate) struct PromptContext<'a> {
    pub org_id: uuid::Uuid,
    pub branch_id: uuid::Uuid,
    pub period: &'a str,
    pub role: Option<&'a str>,
    pub department: Option<&'a str>,
    pub intent: &'a str,
    pub existing: &'a ExistingGoals,
}

/// Truncates on a character boundary.
pub(crate) fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    text.chars().take(max_chars).collect()
}

/// Collapses whitespace so one record is always one prompt line.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn summary_line(prefix: &str, title: &str, suffix: &str) -> String {
    format!(
        "- {prefix}{}{suffix}",
        truncate(&one_line(title), MAX_SUMMARY_LINE_CHARS)
    )
}

/// Renders the branch summary inside [`MAX_CONTEXT_CHARS`].
pub(crate) fn summarize_existing(existing: &ExistingGoals) -> String {
    let mut lines: Vec<String> = Vec::new();
    if !existing.objectives.is_empty() {
        lines.push("Objectives already tracked in this workspace:".to_string());
        for objective in &existing.objectives {
            lines.push(summary_line(
                "",
                &objective.title,
                &format!(" [{} · {}]", objective.period, objective.status),
            ));
        }
    }
    if !existing.key_results.is_empty() {
        lines.push("Key results already measured:".to_string());
        for key_result in &existing.key_results {
            let unit = key_result.unit.as_deref().unwrap_or("");
            let suffix = format!(" → {} {}", key_result.target, unit)
                .trim_end()
                .to_string();
            lines.push(summary_line("", &key_result.title, &format!(" {suffix}")));
        }
    }
    if lines.is_empty() {
        return "No objectives or key results are tracked in this workspace yet.".to_string();
    }
    truncate(&lines.join("\n"), MAX_CONTEXT_CHARS)
}

/// Renders the optional role/department scope, if the caller sent one.
fn scope_line(context: &PromptContext<'_>) -> String {
    let mut parts = vec![
        format!("org={}", context.org_id),
        format!("branch={}", context.branch_id),
        format!("period={}", context.period),
    ];
    if let Some(role) = context.role.map(one_line).filter(|v| !v.is_empty()) {
        parts.push(format!("caller role={}", truncate(&role, 60)));
    }
    if let Some(department) = context.department.map(one_line).filter(|v| !v.is_empty()) {
        parts.push(format!("department={}", truncate(&department, 80)));
    }
    parts.join(" · ")
}

/// The system message: role, hard rules, nothing tenant-specific.
pub(crate) fn system_prompt() -> String {
    "You are an OKR (objectives and key results) assistant for a business \
     workspace. You propose measurable objectives, never prose essays. Answer \
     with ONE JSON object and nothing else: no markdown fence, no comment, no \
     trailing text. Use this exact schema:\n\n"
        .to_string()
        + SCHEMA
        + "\n\nRules:\n\
         - 1 to 12 objectives (one per accountable department when cascading); each has 3 to 6 key results.\n\
         - A key result is a metric with a numeric target, not a task.\n\
         - `percentage` and `currency` key results need a unit (\"%\", \"BRL\", \"USD\").\n\
         - `weight` is a positive relative weight (default 1).\n\
         - `scoring_type` is `linear` for growth, `inverse` for reduction, \
           `percentage` for ratios and `binary` for yes/no.\n\
         - Do not repeat an objective or key result already listed in the \
           workspace context.\n\
         - Never invent historical data; propose targets only.\n\
         - Write titles in the language of the user's request.\n"
}

/// The user message: scope, existing goals and the requested focus.
pub(crate) fn user_prompt(context: &PromptContext<'_>) -> String {
    let intent = truncate(&one_line(context.intent), MAX_INTENT_CHARS);
    let intent = if intent.is_empty() {
        "No specific focus was given; propose the highest-impact objectives for this period."
            .to_string()
    } else {
        intent
    };
    let body = format!(
        "Workspace: {}\n\n{}\n\nRequested focus:\n{}\n\nReturn the JSON object now.",
        scope_line(context),
        summarize_existing(context.existing),
        intent
    );
    truncate(&body, MAX_PROMPT_CHARS)
}

/// The complete prompt of one call.
pub(crate) fn build_prompt(context: &PromptContext<'_>) -> Prompt {
    Prompt {
        system: system_prompt(),
        user: user_prompt(context),
    }
}

/// The single repair retry: same schema, one explicit short instruction.
///
/// The rejected answer is deliberately not echoed back: it may contain tenant
/// data, and a reasoning model tends to reason about its own prose instead of
/// answering. The machine reason is enough for the prompt to be actionable.
pub(crate) fn repair_prompt(base: &Prompt, reason: &str) -> Prompt {
    Prompt {
        system: base.system.clone(),
        user: format!(
            "{}\n\n---\nReply with the JSON object only. No prose, no code fences.\n\
             The previous answer was rejected: {reason}",
            base.user
        ),
    }
}
