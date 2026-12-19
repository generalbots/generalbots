#[derive(Clone, Debug)]
pub struct CaseRow {
    pub id: String,
    pub kind: String,
    pub status: String,
    pub created_at_ms: i64,
    pub documents: Vec<String>,
    pub reasons: Vec<String>,
    pub risk_score: Option<f64>,
    pub risk_level: Option<String>,
}

#[derive(Clone, Debug)]
pub struct CheckItem {
    pub key: String,
    pub label: String,
    pub hint: String,
    pub state: &'static str,
}

#[derive(Clone, Debug)]
pub struct EvidenceItem {
    pub reference: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct EvidenceView {
    pub allowed: bool,
    pub count: usize,
    pub items: Vec<EvidenceItem>,
}

const DECIDE_ROLES: [&str; 6] = ["admin", "owner", "superadmin", "compliance", "reviewer", "kyc"];

pub fn is_terminal(row: &CaseRow) -> bool {
    matches!(row.status.as_str(), "approved" | "rejected" | "expired")
}

pub fn status_key(status: &str) -> &'static str {
    match status.to_lowercase().as_str() {
        "approved" => "verified",
        "rejected" | "expired" => "failed",
        _ => "pending",
    }
}

pub fn age_bucket(created_at_ms: i64, now_ms: i64) -> &'static str {
    let hours = (now_ms - created_at_ms) as f64 / 3_600_000.0;
    if !hours.is_finite() || hours < 24.0 {
        return "new";
    }
    if hours <= 72.0 {
        return "day";
    }
    if hours <= 168.0 {
        return "week";
    }
    "old"
}

pub fn group_case(row: &CaseRow, now_ms: i64) -> String {
    format!(
        "{}:{}",
        status_key(&row.status),
        age_bucket(row.created_at_ms, now_ms)
    )
}

pub fn decide_role_allowed(role: &str) -> bool {
    DECIDE_ROLES.contains(&role.to_lowercase().as_str())
}

fn step_state(row: &CaseRow) -> &'static str {
    match row.status.to_lowercase().as_str() {
        "approved" => "verified",
        "expired" => "expired",
        "rejected" => "failed",
        _ => "pending",
    }
}

pub fn state_label(state: &str) -> &'static str {
    match state {
        "verified" => "Verified step",
        "expired" => "Expired document",
        "missing" => "Missing document",
        "failed" => "Failed check",
        "attention" => "Needs attention",
        _ => "Pending review",
    }
}

pub fn state_mark(state: &str) -> &'static str {
    if state == "verified" {
        "✓"
    } else if state == "pending" {
        "·"
    } else {
        "!"
    }
}

fn identity_check(row: &CaseRow) -> CheckItem {
    let missing = row
        .reasons
        .iter()
        .any(|reason| reason == "missing-legal-name" || reason == "missing-tax-id");
    CheckItem {
        key: "identity".into(),
        label: "Identity profile".into(),
        hint: if missing {
            "Confirm the legal name and tax id match the evidence.".into()
        } else {
            "The profile carries a legal name and tax id.".into()
        },
        state: if missing { "attention" } else { "verified" },
    }
}

fn document_checks(row: &CaseRow, show_evidence: bool) -> Vec<CheckItem> {
    let docs: Vec<&String> = row
        .documents
        .iter()
        .filter(|name| !name.trim().is_empty())
        .collect();
    if docs.is_empty() {
        return vec![CheckItem {
            key: "documents".into(),
            label: "Document evidence".into(),
            hint: "No identity document is on file. Request one before approving.".into(),
            state: "missing",
        }];
    }
    docs.iter()
        .enumerate()
        .map(|(index, name)| CheckItem {
            key: format!("document-{}", index + 1),
            label: if show_evidence {
                (*name).clone()
            } else {
                format!("Evidence item {}", index + 1)
            },
            hint: if show_evidence {
                "Confirm every document belongs to this customer and is still valid.".into()
            } else {
                "Evidence is restricted for your role; confirm the checklist item without opening it.".into()
            },
            state: step_state(row),
        })
        .collect()
}

fn risk_checks(row: &CaseRow) -> Vec<CheckItem> {
    if row.reasons.is_empty() {
        return vec![CheckItem {
            key: "risk".into(),
            label: "Risk signals".into(),
            hint: "No risk signals were raised.".into(),
            state: "verified",
        }];
    }
    row.reasons
        .iter()
        .enumerate()
        .map(|(index, code)| CheckItem {
            key: format!("risk-{}", index + 1),
            label: code.clone(),
            hint: "Review each risk signal and decide whether it is acceptable.".into(),
            state: "attention",
        })
        .collect()
}

fn decision_check(row: &CaseRow) -> CheckItem {
    let terminal = is_terminal(row);
    CheckItem {
        key: "decision".into(),
        label: "Decision readiness".into(),
        hint: if terminal {
            "This case is already closed.".into()
        } else {
            "Approve only when the evidence supports the identity; reject with a reason.".into()
        },
        state: if terminal { "verified" } else { "pending" },
    }
}

fn liveness_check(row: &CaseRow) -> Option<CheckItem> {
    let status = row.status.to_lowercase();
    if status == "liveness_required" {
        return Some(CheckItem {
            key: "liveness".into(),
            label: "Liveness challenge".into(),
            hint: "The applicant must complete the liveness challenge before approval.".into(),
            state: "attention",
        });
    }
    if status == "approved" {
        return Some(CheckItem {
            key: "liveness".into(),
            label: "Liveness challenge".into(),
            hint: "Liveness was accepted for this case or was not required.".into(),
            state: "verified",
        });
    }
    None
}

pub fn checks_for(row: &CaseRow, show_evidence: bool) -> Vec<CheckItem> {
    let mut items = vec![identity_check(row)];
    items.extend(document_checks(row, show_evidence));
    items.extend(risk_checks(row));
    if let Some(liveness) = liveness_check(row) {
        items.push(liveness);
    }
    items.push(decision_check(row));
    items
}

pub fn evidence_for(row: &CaseRow, visible: bool) -> EvidenceView {
    let docs: Vec<&String> = row
        .documents
        .iter()
        .filter(|name| !name.trim().is_empty())
        .collect();
    EvidenceView {
        allowed: visible,
        count: docs.len(),
        items: if visible {
            docs.iter()
                .enumerate()
                .map(|(index, name)| EvidenceItem {
                    reference: format!("restricted://kyc/case/{}/{}", row.id, index + 1),
                    name: (*name).clone(),
                })
                .collect()
        } else {
            Vec::new()
        },
    }
}

pub fn risk_summary(row: &CaseRow) -> String {
    if row.risk_score.is_none() && row.risk_level.is_none() {
        return String::new();
    }
    let level = row.risk_level.clone().unwrap_or_default().to_lowercase();
    let score = row
        .risk_score
        .map(|value| {
            if value.fract() == 0.0 {
                format!("{value:.0}")
            } else {
                format!("{value}")
            }
        })
        .unwrap_or_else(|| "—".into());
    if level.is_empty() {
        format!("Risk score: {score}")
    } else {
        format!("Risk score: {score} · {level}")
    }
}
