//! The seeded system library (#3253).
//!
//! Five templates cover the journeys the issue names — support SLA, sales
//! pipeline, retail sell-through — plus product delivery and retention. They
//! are ordinary rows with `is_system = true`, no creator, and are inserted once
//! per branch on the first read of the gallery. Being rows (not hardcoded
//! constants) means the apply endpoint can treat them exactly like a tenant
//! template, while the read-only rule keeps them immutable.

use super::templates_store::{count_system, insert_row};
use super::*;

fn label(
    title: &str,
    metric_type: MetricType,
    target: f64,
    unit: Option<&str>,
) -> KeyResultTemplate {
    KeyResultTemplate {
        title: title.to_string(),
        metric_type,
        suggested_target: Some(target),
        description: None,
        start_value: Some(0.0),
        unit: unit.map(str::to_string),
        weight: Some(1.0),
        scoring_type: Some(ScoringType::Linear),
    }
}

fn lower_is_better(
    title: &str,
    metric_type: MetricType,
    start: f64,
    target: f64,
    unit: Option<&str>,
) -> KeyResultTemplate {
    KeyResultTemplate {
        title: title.to_string(),
        metric_type,
        suggested_target: Some(target),
        description: None,
        start_value: Some(start),
        unit: unit.map(str::to_string),
        weight: Some(1.0),
        scoring_type: Some(ScoringType::Inverse),
    }
}

fn template(
    name: &str,
    description: &str,
    category: &str,
    period_kind: PeriodKind,
    tags: &[&str],
    objective: (&str, &str),
    key_results: Vec<KeyResultTemplate>,
) -> SaveTemplateRequest {
    SaveTemplateRequest {
        name: name.to_string(),
        description: Some(description.to_string()),
        category: Some(category.to_string()),
        period_kind: Some(period_kind),
        tags: tags.iter().map(|tag| tag.to_string()).collect(),
        objective: Some(ObjectiveTemplate {
            title: objective.0.to_string(),
            description: objective.1.to_string(),
        }),
        key_results,
    }
}

/// The five templates the sampler installs into every branch.
pub(crate) fn system_templates() -> Vec<SaveTemplateRequest> {
    vec![
        template(
            "Support SLA",
            "Meet the response and resolution promises the support desk makes.",
            "customer-success",
            PeriodKind::Quarter,
            &["support", "sla"],
            (
                "Meet the support SLA",
                "Keep first response, resolution and satisfaction inside the agreed service levels.",
            ),
            vec![
                label("First response within 2 hours", MetricType::Percentage, 95.0, Some("%")),
                label("Resolution within 24 hours", MetricType::Percentage, 90.0, Some("%")),
                label("Customer satisfaction", MetricType::Number, 4.5, Some("/5")),
            ],
        ),
        template(
            "Sales pipeline",
            "Grow qualified pipeline and the rate at which it converts.",
            "sales",
            PeriodKind::Quarter,
            &["sales", "pipeline"],
            (
                "Grow the sales pipeline",
                "Create enough qualified opportunity to hit the quarter's revenue plan.",
            ),
            vec![
                label("Qualified pipeline", MetricType::Currency, 500_000.0, Some("USD")),
                label("Win rate", MetricType::Percentage, 30.0, Some("%")),
                label("New logos", MetricType::Number, 12.0, Some("accounts")),
            ],
        ),
        template(
            "Retail sell-through",
            "Move seasonal stock while keeping cover days healthy.",
            "retail",
            PeriodKind::Month,
            &["retail", "inventory"],
            (
                "Improve retail sell-through",
                "Sell the seasonal buy through without running out of fast movers.",
            ),
            vec![
                label("Sell-through rate", MetricType::Percentage, 80.0, Some("%")),
                lower_is_better("Stock cover days", MetricType::Number, 60.0, 30.0, Some("days")),
            ],
        ),
        template(
            "Product delivery",
            "Ship the committed roadmap with fewer escaped defects.",
            "product",
            PeriodKind::Half,
            &["product", "delivery"],
            (
                "Deliver the product roadmap",
                "Land the committed scope on time and protect quality after release.",
            ),
            vec![
                label("On-time releases", MetricType::Percentage, 90.0, Some("%")),
                lower_is_better("Escaped defects", MetricType::Number, 12.0, 5.0, Some("defects")),
            ],
        ),
        template(
            "Customer retention",
            "Protect recurring revenue and keep churn inside plan.",
            "customer-success",
            PeriodKind::Annual,
            &["retention", "churn"],
            (
                "Retain the customer base",
                "Keep the accounts that already pay and stop avoidable churn.",
            ),
            vec![
                label("Gross retention", MetricType::Percentage, 92.0, Some("%")),
                lower_is_better("Churn rate", MetricType::Percentage, 12.0, 5.0, Some("%")),
            ],
        ),
    ]
}

/// Install the library once per branch. Idempotent: a branch that already has
/// seeded rows is left exactly as it is (no duplicates, no overwrites).
pub(crate) fn ensure_system_templates(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    bot_id: Uuid,
) -> Result<(), TemplateError> {
    if count_system(conn, org_id, branch_id)? > 0 {
        return Ok(());
    }
    let now = Utc::now();
    for request in system_templates() {
        let skeleton = match validate_save(&request) {
            Ok(skeleton) => skeleton,
            Err(error) => {
                log::error!("goals template sampler rejected a seed: {error:?}");
                continue;
            }
        };
        let (objective_template, key_result_templates) = encode_skeleton(&skeleton);
        let record = TemplateRecord {
            id: Uuid::new_v4(),
            org_id,
            bot_id,
            name: skeleton.name,
            description: skeleton.description,
            category: skeleton.category,
            objective_template,
            key_result_templates,
            is_system: true,
            usage_count: 0,
            created_by: None,
            created_at: now,
            updated_at: now,
            branch_id,
        };
        insert_row(conn, &record)?;
    }
    log::info!("goals template sampler: installed the system library for branch {branch_id}");
    Ok(())
}
