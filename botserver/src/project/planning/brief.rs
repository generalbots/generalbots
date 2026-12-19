//! #4287 — deterministic plain-language intake for the Project planning flow.
//! Extracts scope, horizon, headcount ceiling, dates, calendar/site, roster and
//! budget while keeping every parsed value editable in the draft.

use chrono::{Datelike, NaiveDate};
use uuid::Uuid;

use super::types::{LevelRequest, PlannerQuestion, PlanningInputs};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BriefOperation {
    CreateOrUpdateDraft,
    ReadOnlyQuestion,
    AllocateRoster,
    LevelResources,
    SimulateEarlier { months: i32 },
    RefineScope { scope: String },
}

#[derive(Debug, Clone)]
pub struct BriefAnalysis {
    pub operation: BriefOperation,
    pub inputs: PlanningInputs,
    pub name: String,
    pub normalized: String,
    pub explicit_start: bool,
    pub explicit_headcount: bool,
    pub explicit_horizon: bool,
}

fn normalize(text: &str) -> String {
    let mut out = text.to_lowercase();
    for (from, to) in [
        ("á", "a"),
        ("à", "a"),
        ("ã", "a"),
        ("â", "a"),
        ("é", "e"),
        ("ê", "e"),
        ("í", "i"),
        ("ó", "o"),
        ("ô", "o"),
        ("õ", "o"),
        ("ú", "u"),
        ("ç", "c"),
    ] {
        out = out.replace(from, to);
    }
    out
}

fn number_before(text: &str, markers: &[&str]) -> Option<u32> {
    let mut best: Option<(usize, u32)> = None;
    for marker in markers {
        let mut search = text;
        while let Some(pos) = search.find(marker) {
            let absolute = text.len() - search.len() + pos;
            let prefix = text[..absolute].trim_end();
            let digits: String = prefix
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            if let Ok(value) = digits.parse::<u32>() {
                if best.map_or(true, |(index, _)| absolute > index) {
                    best = Some((absolute, value));
                }
            }
            search = &search[pos + marker.len()..];
        }
    }
    best.map(|(_, value)| value)
}

fn number_after(text: &str, markers: &[&str]) -> Option<u32> {
    for marker in markers {
        if let Some(pos) = text.find(marker) {
            let rest = text[pos + marker.len()..].trim_start();
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(value) = digits.parse::<u32>() {
                return Some(value);
            }
        }
    }
    None
}

fn extract_months(norm: &str) -> Option<u32> {
    if let Some(v) = number_before(norm, &["meses", "mes", "months", "month"]) {
        return Some(v);
    }
    if let Some(v) = number_before(norm, &["anos", "ano", "years", "year"]) {
        return Some(v.saturating_mul(12));
    }
    for (word, value) in [
        ("trinta e seis", 36),
        ("thirty-six", 36),
        ("thirty six", 36),
        ("dezoito", 18),
        ("eighteen", 18),
        ("doze", 12),
        ("twelve", 12),
        ("seis", 6),
        ("six", 6),
        ("tres", 3),
        ("three", 3),
        ("dois", 2),
        ("two", 2),
        ("um ano", 12),
        ("one year", 12),
    ] {
        if norm.contains(word)
            && (word.contains("ano") || norm.contains("mes") || norm.contains("month") || norm.contains("year"))
        {
            return Some(value);
        }
    }
    None
}

fn extract_headcount(norm: &str) -> Option<u32> {
    number_before(
        norm,
        &[
            "engenheiros",
            "engenheiro",
            "engineers",
            "engineer",
            "pessoas",
            "people",
            "funcionarios",
            "employees",
            "colaboradores",
            "equipe de",
            "team of",
            "headcount",
            "teto de",
            "ceiling of",
        ],
    )
    .or_else(|| number_after(norm, &["equipe de ", "team of ", "headcount de ", "teto de "]))
}

fn date_at(text: &str, index: usize) -> Option<NaiveDate> {
    let candidate = text.get(index..index.saturating_add(10))?;
    if let Ok(date) = NaiveDate::parse_from_str(candidate, "%Y-%m-%d") {
        return Some(date);
    }
    if candidate.as_bytes().get(2) == Some(&b'/')
        && candidate.as_bytes().get(5) == Some(&b'/')
    {
        if let Ok(date) = NaiveDate::parse_from_str(candidate, "%d/%m/%Y") {
            return Some(date);
        }
    }
    None
}

fn context_before(text: &str, index: usize) -> String {
    let prefix = text.get(..index).unwrap_or("");
    let chars: Vec<char> = prefix.chars().collect();
    let start = chars.len().saturating_sub(48);
    chars[start..].iter().collect::<String>().to_lowercase()
}

fn extract_start_and_finish(norm: &str) -> (Option<NaiveDate>, Option<NaiveDate>) {
    let mut start = None;
    let mut finish = None;
    for (index, _) in norm.char_indices() {
        let Some(date) = date_at(norm, index) else {
            continue;
        };
        let before = context_before(norm, index);
        let finish_marker = [
            "termina", "terminam", "fim", "finish", "entrega", "deadline", "prazo",
            "target", "until", "ate ", "conclusao", "delivery",
        ]
        .iter()
        .any(|marker| before.contains(marker));
        let start_marker = ["inicio", "inicia", "comeca", "start", "a partir"]
            .iter()
            .any(|marker| before.contains(marker));
        if finish_marker && !start_marker {
            if finish.is_none() {
                finish = Some(date);
            }
        } else if start.is_none() {
            start = Some(date);
        }
    }
    (start, finish)
}

fn extract_dates(norm: &str) -> Vec<NaiveDate> {
    let bytes = norm.as_bytes();
    let mut dates = Vec::new();
    for i in 0..bytes.len() {
        if !norm.is_char_boundary(i) {
            continue;
        }
        let rest = &norm[i..];
        if rest.len() >= 10 {
            let candidate = &rest[..10];
            let parsed = NaiveDate::parse_from_str(candidate, "%Y-%m-%d")
                .or_else(|_| NaiveDate::parse_from_str(candidate, "%d/%m/%Y"));
            if let Ok(date) = parsed {
                if dates.last() != Some(&date) {
                    dates.push(date);
                }
            }
        }
    }
    dates
}

pub fn level_request_from_text(text: &str) -> LevelRequest {
    let norm = normalize(text);
    let dates = extract_dates(&norm);
    let mut request = LevelRequest {
        scope: Some("project".to_string()),
        ..LevelRequest::default()
    };
    if let Some(start) = dates.first().copied() {
        request.interval_start = Some(start);
        request.scope = Some("interval".to_string());
    }
    if let Some(end) = dates.get(1).copied() {
        request.interval_end = Some(end);
    }
    if norm.contains("pacote") || norm.contains("package") {
        for token in norm.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
            let candidate = token.trim_matches(|c: char| !(c.is_ascii_hexdigit() || c == '-'));
            if candidate.len() == 36 {
                if let Ok(id) = Uuid::parse_str(candidate) {
                    request.package_id = Some(id);
                    request.scope = Some("package".to_string());
                    break;
                }
            }
        }
    }
    if norm.contains("sem hora extra")
        || norm.contains("sem horas extras")
        || norm.contains("no overtime")
        || norm.contains("without overtime")
    {
        request.allow_overtime = Some(false);
    } else if norm.contains("permitir hora extra")
        || norm.contains("com hora extra")
        || norm.contains("allow overtime")
    {
        request.allow_overtime = Some(true);
    }
    if norm.contains("sem remanejar")
        || norm.contains("sem realocar")
        || norm.contains("sem trocar")
        || norm.contains("no reassign")
        || norm.contains("no reassignment")
    {
        request.allow_reassignment = Some(false);
    } else if norm.contains("remanejar")
        || norm.contains("realocar")
        || norm.contains("reassign")
    {
        request.allow_reassignment = Some(true);
    }
    if norm.contains("sem dividir")
        || norm.contains("sem fragmentar")
        || norm.contains("sem partir")
        || norm.contains("no split")
        || norm.contains("no splitting")
    {
        request.allow_splitting = Some(false);
    } else if norm.contains("dividir tarefa")
        || norm.contains("fragmentar")
        || norm.contains("split task")
        || norm.contains("allow split")
        || norm.contains("allow splitting")
    {
        request.allow_splitting = Some(true);
    }
    if norm.contains("sem atrasar")
        || norm.contains("preservar prazo")
        || norm.contains("preserve deadline")
        || norm.contains("sem alterar prazo")
    {
        request.preserve_deadlines = Some(true);
    } else if norm.contains("pode atrasar")
        || norm.contains("may delay")
        || norm.contains("relax deadline")
    {
        request.preserve_deadlines = Some(false);
    }
    request
}

fn parse_amount(norm: &str) -> Option<f64> {
    let currency_pos = norm
        .find("r$")
        .or_else(|| norm.find('$'))
        .or_else(|| norm.find("usd"))
        .or_else(|| norm.find("eur"));
    let pos = currency_pos?;
    let rest = &norm[pos..];
    let digits_start = rest.find(|c: char| c.is_ascii_digit())?;
    let tail = &rest[digits_start..];
    let mut number = String::new();
    let mut suffix = String::new();
    for ch in tail.chars() {
        if ch.is_ascii_digit() || ch == '.' || ch == ',' {
            number.push(if ch == ',' { '.' } else { ch });
        } else if ch.is_whitespace() {
            continue;
        } else {
            suffix.push(ch);
            if suffix.len() >= 4 {
                break;
            }
        }
    }
    // Handle thousands separators such as 1.000.000.
    let cleaned = if number.matches('.').count() > 1 {
        number.replace('.', "")
    } else {
        number
    };
    let value = cleaned.parse::<f64>().ok()?;
    if suffix.starts_with('m') || suffix.starts_with("mil") {
        Some(value * 1_000_000.0)
    } else if suffix.starts_with('k') || suffix.starts_with("milhao") {
        Some(value * 1_000.0)
    } else {
        Some(value)
    }
}

fn detect_domain(norm: &str) -> (String, String) {
    if norm.contains("aviao") || norm.contains("aeronave") || norm.contains("aircraft") || norm.contains("aero") {
        ("aircraft".to_string(), "Desenvolvimento de aeronave comercial".to_string())
    } else if norm.contains("construcao") || norm.contains("construction") || norm.contains("obra") || norm.contains("edificio") || norm.contains("building") {
        ("construction".to_string(), "Projeto de construcao".to_string())
    } else if norm.contains("software") || norm.contains("aplicativo") || norm.contains("app") || norm.contains("sistema") || norm.contains("system") {
        ("software".to_string(), "Projeto de software".to_string())
    } else {
        ("generic".to_string(), "Novo cronograma".to_string())
    }
}

fn extract_scope(norm: &str) -> String {
    for marker in ["detalhe apenas a fase de ", "detalhe apenas ", "detail only the ", "detail only ", "expanda a fase de ", "expand the "] {
        if let Some(pos) = norm.find(marker) {
            let tail = &norm[pos + marker.len()..];
            let scope: String = tail
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == ' ' || *c == '_')
                .collect();
            let trimmed = scope.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    if norm.contains("integracao") || norm.contains("integration") {
        "integration".to_string()
    } else {
        "all".to_string()
    }
}

pub fn parse_brief(text: &str) -> BriefAnalysis {
    let normalized = normalize(text);
    let trimmed = text.trim();
    let (domain, default_name) = detect_domain(&normalized);
    let horizon_months = extract_months(&normalized);
    let headcount = extract_headcount(&normalized);
    let (start_date, target_finish) = extract_start_and_finish(&normalized);
    let budget = parse_amount(&normalized);
    let currency = if normalized.contains("r$") || normalized.contains("brl") {
        "BRL"
    } else if normalized.contains("eur") || normalized.contains('€') {
        "EUR"
    } else {
        "USD"
    }
    .to_string();

    let is_question = normalized.contains('?')
        || normalized.contains("quem esta sobrecarregado")
        || normalized.contains("who is overloaded")
        || normalized.contains("por que nao")
        || normalized.contains("why can't")
        || normalized.contains("why not")
        || normalized.contains("qual o caminho critico")
        || normalized.contains("what is the critical path")
        || normalized.contains("explique o atraso")
        || normalized.contains("explique porque")
        || normalized.contains("explicar o atraso")
        || normalized.contains("explain the delay")
        || normalized.contains("explain the project delay")
        || normalized.contains("explain project delay")
        || normalized.contains("explain a delay")
        || normalized.contains("explaining the delay")
        || normalized.contains("explain why")
        || normalized.contains("explain delay")
        || normalized.contains("explique o atraso do projeto")
        || normalized.contains("por que atras")
        || normalized.contains("why is the project delayed")
        || normalized.contains("why was the project delayed")
        || normalized.contains("what is blocking")
        || normalized.contains("compare the revised deadline")
        || normalized.contains("compare revised deadline")
        || normalized.contains("comparar o prazo revisado")
        || normalized.contains("compare o prazo revisado")
        || normalized.contains("comparar prazo")
        || normalized.contains("deadline comparison");
    let level_words = normalized.contains("resolva as sobrecargas")
        || normalized.contains("resolva sobrecargas")
        || normalized.contains("resolve the overloads")
        || normalized.contains("resolve overloads")
        || normalized.contains("nivelar")
        || normalized.contains("level resources")
        || normalized.contains("level the schedule")
        || normalized.contains("nivelamento");
    let earlier_words = normalized.contains("antecipe")
        || normalized.contains("antecipar")
        || normalized.contains("antecip")
        || normalized.contains("deliver earlier")
        || normalized.contains("finish earlier")
        || normalized.contains("simule");
    let scope_words = normalized.contains("detalhe apenas")
        || normalized.contains("detail only")
        || normalized.contains("expanda a fase")
        || normalized.contains("expand the");
    let allocate_words = normalized.contains("distribua")
        || normalized.contains("distribuir")
        || normalized.contains("aloque")
        || normalized.contains("alocar")
        || normalized.contains("alocacao")
        || normalized.contains("allocate")
        || normalized.contains("atribua")
        || normalized.contains("team allocation");

    let operation = if level_words {
        BriefOperation::LevelResources
    } else if earlier_words {
        let months = extract_months(&normalized).map(|m| m as i32).unwrap_or(3);
        BriefOperation::SimulateEarlier { months }
    } else if scope_words {
        BriefOperation::RefineScope { scope: extract_scope(&normalized) }
    } else if allocate_words {
        BriefOperation::AllocateRoster
    } else if is_question {
        BriefOperation::ReadOnlyQuestion
    } else {
        BriefOperation::CreateOrUpdateDraft
    };

    let language = if normalized.contains("meses")
        || normalized.contains("engenheiros")
        || normalized.contains("cronograma")
        || normalized.contains("antecipe")
        || normalized.contains("atraso")
        || normalized.contains("equipe")
    {
        "pt-BR".to_string()
    } else {
        "en".to_string()
    };

    let site_calendar = if normalized.contains("obra") || normalized.contains("site") || normalized.contains("turno") || normalized.contains("shutdown") || normalized.contains("parada") {
        Some("site".to_string())
    } else {
        None
    };

    let name = if trimmed.is_empty() {
        default_name
    } else {
        let short: String = trimmed.chars().take(80).collect();
        short
    };

    let inputs = PlanningInputs {
        domain,
        language,
        start_date,
        target_finish,
        horizon_months,
        headcount_ceiling: headcount,
        headcount_floor: 1,
        budget,
        currency,
        site_calendar,
        roster_supplied: false,
    };

    BriefAnalysis {
        operation,
        inputs,
        name,
        normalized,
        explicit_start: start_date.is_some(),
        explicit_headcount: headcount.is_some(),
        explicit_horizon: horizon_months.is_some(),
    }
}

pub fn missing_questions(inputs: &PlanningInputs) -> Vec<PlannerQuestion> {
    let mut out = Vec::new();
    if inputs.start_date.is_none() {
        out.push(PlannerQuestion {
            field: "start_date".to_string(),
            question: "Sem data de inicio definida: usar meses relativos a aprovacao (ou informe uma data).".to_string(),
            changes_outcome: true,
        });
    }
    if inputs.horizon_months.is_none() && inputs.target_finish.is_none() {
        out.push(PlannerQuestion {
            field: "horizon_months".to_string(),
            question: "Qual o prazo ou horizonte desejado em meses?".to_string(),
            changes_outcome: true,
        });
    }
    if inputs.headcount_ceiling.is_none() {
        out.push(PlannerQuestion {
            field: "headcount_ceiling".to_string(),
            question: "Qual o teto de pessoas disponivel? Sem isso o plano usa demanda por papel.".to_string(),
            changes_outcome: true,
        });
    }
    out
}

pub fn operation_name(operation: &BriefOperation) -> &'static str {
    match operation {
        BriefOperation::CreateOrUpdateDraft => "create_or_update_draft",
        BriefOperation::ReadOnlyQuestion => "read_only_question",
        BriefOperation::AllocateRoster => "allocate_roster",
        BriefOperation::LevelResources => "level_resources",
        BriefOperation::SimulateEarlier { .. } => "simulate_earlier",
        BriefOperation::RefineScope { .. } => "refine_scope",
    }
}

pub fn parse_operation_name(value: &str) -> Result<BriefOperation, String> {
    let normalized = normalize(value.trim()).replace('-', "_").replace(' ', "_");
    match normalized.trim_matches('_') {
        "" => Err("operation is empty".to_string()),
        "create" | "create_draft" | "create_or_update" | "create_or_update_draft" | "draft"
        | "update" | "update_draft" => Ok(BriefOperation::CreateOrUpdateDraft),
        "question" | "ask" | "ask_question" | "read_only" | "read_only_question" => {
            Ok(BriefOperation::ReadOnlyQuestion)
        }
        "allocate" | "allocate_roster" | "allocate_team" | "roster" => {
            Ok(BriefOperation::AllocateRoster)
        }
        "level" | "level_resources" | "leveling" => Ok(BriefOperation::LevelResources),
        "simulate" | "simulate_earlier" | "compare_deadline" => Ok(BriefOperation::SimulateEarlier {
            months: 3,
        }),
        "refine_scope" | "scope" => Ok(BriefOperation::RefineScope {
            scope: "all".to_string(),
        }),
        other => Err(format!("unknown planning operation '{other}'")),
    }
}

pub fn default_relative_start() -> NaiveDate {
    let now = chrono::Utc::now().date_naive();
    NaiveDate::from_ymd_opt(now.year(), now.month(), 1).unwrap_or(now)
}
