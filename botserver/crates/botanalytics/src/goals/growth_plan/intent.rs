//! Interprets growth, detail, read-only and cancellation prompts (#4294).
//!
//! Portuguese and English wording both map to the same typed request. The
//! parser never invents revenue, departments or employees: what is absent stays
//! an unresolved input for the draft.

use super::money::{format_percent, parse_percent};
use super::types::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedPrompt {
    pub kind: RequestKind,
    pub language: String,
    pub read_only: bool,
    pub metric: Option<String>,
    pub relative_change_percent: Option<String>,
    pub detail_unit: Option<String>,
    pub scenario: Option<String>,
    pub target_period: Option<String>,
    pub comparison_period: Option<String>,
    pub cancellation: bool,
}

fn is_portuguese(lowered: &str) -> bool {
    ["aumente", "aumentar", "faturamento", "meta", "quanto", "detalhe", "apenas",
     "departamento", "tarefas", "projetos", "refaça", "sem novas", "trimestre", "ano"]
        .iter()
        .any(|word| lowered.contains(word))
}

fn first_percent(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    for index in 0..chars.len() {
        if chars[index] != '%' {
            continue;
        }
        let mut start = index;
        while start > 0 {
            let previous = chars[start - 1];
            if previous.is_ascii_digit() || matches!(previous, ',' | '.' | '-' | '+') {
                start -= 1;
            } else {
                break;
            }
        }
        if start == index {
            continue;
        }
        let raw: String = chars[start..index].iter().collect();
        if let Ok(parsed) = parse_percent(&raw) {
            return Some(format_percent(&parsed));
        }
    }
    None
}

/// Finds "detalhe apenas Marketing" / "detail only Marketing" / "only Sales".
pub fn extract_detail_unit(text: &str) -> Option<String> {
    let lowered = text.to_lowercase();
    let markers = [
        "detalhe apenas ",
        "detalhar apenas ",
        "detalhe só ",
        "detalhe so ",
        "apenas ",
        "detail only ",
        "only ",
        "foco em ",
        "focus on ",
        "somente ",
    ];
    for marker in markers {
        if let Some(position) = lowered.find(marker) {
            let tail = &text[position + marker.len()..];
            let candidate = tail
                .split(|character: char| {
                    matches!(character, ',' | ';' | '.' | '?' | '!' | '\n' | '\r')
                })
                .next()
                .unwrap_or("")
                .trim();
            let words: Vec<&str> = candidate.split_whitespace().collect();
            if words.len() <= 4 && !candidate.is_empty() {
                let unit = candidate.trim_matches('"').trim();
                if unit.chars().count() >= 2 {
                    return Some(unit.to_string());
                }
            }
        }
    }
    None
}

pub fn extract_scenario(text: &str) -> Option<String> {
    let lowered = text.to_lowercase();
    if lowered.contains("sem novas contrata") || lowered.contains("sem contrat")
        || lowered.contains("without new hire") || lowered.contains("no new hire")
        || lowered.contains("without hiring")
    {
        return Some("without_new_hires".to_string());
    }
    if lowered.contains("sem aumentar custo") || lowered.contains("without extra cost") {
        return Some("without_extra_cost".to_string());
    }
    None
}

fn extract_period(text: &str, lowered: &str) -> (Option<String>, Option<String>) {
    let year = text
        .split(|character: char| !character.is_ascii_digit())
        .find(|part| part.len() == 4 && part.starts_with("20"));
    if lowered.contains("próximo ano") || lowered.contains("proximo ano") || lowered.contains("next year") {
        let target = year.map(|value| format!("annual-{value}"));
        return (target.clone(), target);
    }
    if lowered.contains("ano") || lowered.contains("annual") || lowered.contains("full year") {
        let target = year.map(|value| format!("annual-{value}"));
        return (target, None);
    }
    if lowered.contains("trimestre") || lowered.contains("quarter") {
        let target = year.map(|value| format!("annual-{value}"));
        return (target, None);
    }
    (None, None)
}

fn extract_metric(text: &str, lowered: &str) -> Option<String> {
    if lowered.contains("pipeline") || lowered.contains("funil") || lowered.contains("booking") {
        return Some("pipeline".to_string());
    }
    if lowered.contains("caixa") || lowered.contains("cash") || lowered.contains("recebido") {
        return Some("collected_cash".to_string());
    }
    if lowered.contains("receita reconhecida") || lowered.contains("recognized revenue")
        || lowered.contains("competência") || lowered.contains("accrual")
    {
        return Some("recognized_revenue".to_string());
    }
    if lowered.contains("faturamento") || lowered.contains("invoiced") || lowered.contains("revenue")
        || lowered.contains("faturamento") || lowered.contains("sales") || lowered.contains("vendas")
    {
        return Some("net_invoiced_revenue".to_string());
    }
    None
}

pub fn classify_prompt(text: &str) -> ParsedPrompt {
    let original = text.trim();
    let lowered = original.to_lowercase();
    let language = if is_portuguese(&lowered) {
        "pt-BR".to_string()
    } else {
        "en".to_string()
    };
    let metric = extract_metric(original, &lowered);
    let (target_period, comparison_period) = extract_period(original, &lowered);
    let percent = first_percent(original);
    let detail_unit = extract_detail_unit(original);
    let scenario = extract_scenario(original);
    let cancellation = lowered.contains("cancelar") || lowered.contains("cancele")
        || lowered.contains("cancel") || lowered == "não" || lowered == "nao" || lowered == "no";
    let read_only_question = lowered.contains("quanto faturamos")
        || lowered.contains("quanto faturou")
        || lowered.contains("how much did we bill")
        || lowered.contains("how much revenue did we")
        || lowered.contains("qual o faturamento")
        || lowered.contains("what was our revenue")
        || lowered.contains("what is our revenue")
        || lowered.contains("quanto de faturamento")
        || (lowered.ends_with('?') && percent.is_none() && extract_metric(original, &lowered).is_some());
    let growth_verb = lowered.contains("aument") || lowered.contains("cresc")
        || lowered.contains("increase") || lowered.contains("grow")
        || lowered.contains("raise") || lowered.contains("dobrar") || lowered.contains("double");
    let plan_verb = lowered.contains("desdobre") || lowered.contains("desdobrar")
        || lowered.contains("meta") || lowered.contains("projetos") || lowered.contains("tarefas")
        || lowered.contains("plano") || lowered.contains("plan") || lowered.contains("break down")
        || lowered.contains("assign") || lowered.contains("distribua");
    let kind = if cancellation {
        RequestKind::Cancel
    } else if detail_unit.is_some() && (lowered.contains("detalhe") || lowered.contains("detail") || lowered.contains("only") || lowered.contains("apenas") || lowered.contains("foco")) && percent.is_none() && !growth_verb {
        RequestKind::DetailOnly
    } else if read_only_question && percent.is_none() {
        RequestKind::ReadOnlyRevenueQuery
    } else if percent.is_some() && (growth_verb || plan_verb || metric.is_some()) {
        RequestKind::GrowthPlan
    } else if (lowered.contains("objetivo") || lowered.contains("objective")) && percent.is_none() {
        RequestKind::SingleObjective
    } else if percent.is_some() {
        RequestKind::GrowthPlan
    } else if read_only_question || lowered.starts_with("quanto ") {
        RequestKind::ReadOnlyRevenueQuery
    } else {
        RequestKind::SingleObjective
    };
    ParsedPrompt {
        kind,
        language,
        read_only: matches!(
            kind,
            RequestKind::ReadOnlyRevenueQuery | RequestKind::DetailOnly | RequestKind::Cancel
        ),
        metric,
        relative_change_percent: percent,
        detail_unit,
        scenario,
        target_period,
        comparison_period,
        cancellation,
    }
}

pub fn interpret_request(
    request: &GrowthPlanDraftRequest,
    period_hint: Option<&str>,
) -> IntentInterpretation {
    let parsed = classify_prompt(&request.intent);
    let explicit_period = request
        .period
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or(period_hint)
        .map(str::to_string);
    let target_period = explicit_period
        .clone()
        .or_else(|| parsed.target_period.clone())
        .or_else(|| request.revenue.as_ref().and_then(|r| r.period.clone()));
    let comparison_period = request
        .revenue
        .as_ref()
        .and_then(|r| r.comparison_period.clone())
        .or_else(|| parsed.comparison_period.clone());
    let relative_change = parsed.relative_change_percent.clone();
    let detail_unit = request
        .detail_unit
        .clone()
        .or_else(|| parsed.detail_unit.clone())
        .map(|unit| unit.trim().to_string())
        .filter(|unit| !unit.is_empty());
    let scenario = request
        .scenario
        .clone()
        .or_else(|| parsed.scenario.clone());
    let scope = detail_unit
        .as_ref()
        .map(|unit| format!("unit:{unit}"))
        .unwrap_or_else(|| "company".to_string());

    let mut unresolved = Vec::new();
    if target_period.is_none()
        && matches!(parsed.kind, RequestKind::GrowthPlan | RequestKind::SingleObjective)
    {
        unresolved.push(UnresolvedInput {
            field: "target_period".to_string(),
            reason: "period_ambiguous".to_string(),
            material: true,
            question: "Which comparison year and target period should the plan compare?"
                .to_string(),
            provisional_allowed: true,
        });
    }
    if comparison_period.is_none() && matches!(parsed.kind, RequestKind::GrowthPlan) {
        unresolved.push(UnresolvedInput {
            field: "comparison_period".to_string(),
            reason: "comparison_period_ambiguous".to_string(),
            material: false,
            question: "Is the base the prior-year same period or an annualized run rate?"
                .to_string(),
            provisional_allowed: true,
        });
    }
    if parsed.metric.is_none() && matches!(parsed.kind, RequestKind::GrowthPlan) {
        unresolved.push(UnresolvedInput {
            field: "metric".to_string(),
            reason: "metric_ambiguous".to_string(),
            material: true,
            question: "Should this use net invoiced revenue, recognized revenue, collected cash or pipeline?"
                .to_string(),
            provisional_allowed: true,
        });
    }

    IntentInterpretation {
        kind: parsed.kind.clone(),
        original_intent: request.intent.trim().to_string(),
        metric: parsed
            .metric
            .clone()
            .unwrap_or_else(|| "net_invoiced_revenue".to_string()),
        relative_change_percent: relative_change,
        comparison_period,
        target_period,
        organizational_scope: scope,
        detail_unit: detail_unit.clone(),
        scenario,
        language: parsed.language,
        read_only: parsed.read_only,
        unresolved_inputs: unresolved,
    }
}

pub fn format_intent_summary(intent: &IntentInterpretation) -> String {
    format!(
        "metric={} change={}% comparison={} target={} scope={} period={} provisional={}",
        intent.metric,
        intent
            .relative_change_percent
            .clone()
            .unwrap_or_else(|| "missing".to_string()),
        intent
            .comparison_period
            .clone()
            .unwrap_or_else(|| "missing".to_string()),
        intent
            .target_period
            .clone()
            .unwrap_or_else(|| "missing".to_string()),
        intent.organizational_scope,
        intent
            .target_period
            .clone()
            .unwrap_or_else(|| "missing".to_string()),
        !intent.unresolved_inputs.is_empty()
    )
}
