//! Statement of Applicability and risk-register exports.
//!
//! Read-only, branch-scoped endpoints that turn the stored control catalog,
//! approved evidence and risk register into the two ISO 27001 artefacts:
//!
//! * `GET /api/compliance/frameworks/:id/soa` — JSON Statement of Applicability
//! * `GET /api/compliance/frameworks/:id/soa.csv` — audit-ready CSV
//! * `GET /api/compliance/risks/register` — normalized risk register + defects
//!
//! The mapping itself is pure and lives in [`crate::assurance`]; these handlers
//! only load rows and serialize the result.

use std::collections::HashMap;

use crate::assurance::{
    statement_of_applicability, AssurancePolicy, ControlRecord, EvidenceItem, RiskLifecycle,
    RiskRecord, RiskRegister, TreatmentStrategy,
};
use crate::schema::{compliance_risk_assessments, compliance_risks};
use crate::storage::DbRisk;

use super::*;

/// `GET /api/compliance/frameworks/:framework_id/soa`
pub async fn handle_get_soa(
    State(pool): State<Arc<crate::DbPool>>,
    headers: HeaderMap,
    Path(framework_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, ComplianceError> {
    let statement = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| ComplianceError::Database(e.to_string()))?;
        let branch_id = crate::branch_scope::resolve_branch(&headers, &pool);
        let (framework, controls, evidence, risks) =
            load_scope(&mut conn, branch_id, framework_id)?;
        let control_records = control_records(&controls, &evidence);
        Ok::<_, ComplianceError>(statement_of_applicability(
            &format!("{} v{}", framework.name, framework.version),
            "",
            &control_records,
            &risks,
            Utc::now(),
            &AssurancePolicy::default(),
        ))
    })
    .await
    .map_err(|e| ComplianceError::Internal(e.to_string()))??;

    let value = serde_json::to_value(&statement)
        .map_err(|e| ComplianceError::Internal(e.to_string()))?;
    Ok(Json(value))
}

/// `GET /api/compliance/frameworks/:framework_id/soa.csv`
pub async fn handle_export_soa_csv(
    State(pool): State<Arc<crate::DbPool>>,
    headers: HeaderMap,
    Path(framework_id): Path<Uuid>,
) -> Result<axum::response::Response, ComplianceError> {
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| ComplianceError::Database(e.to_string()))?;
        let branch_id = crate::branch_scope::resolve_branch(&headers, &pool);
        let (framework, controls, evidence, risks) =
            load_scope(&mut conn, branch_id, framework_id)?;
        let control_records = control_records(&controls, &evidence);
        let statement = statement_of_applicability(
            &format!("{} v{}", framework.name, framework.version),
            "",
            &control_records,
            &risks,
            Utc::now(),
            &AssurancePolicy::default(),
        );

        let mut csv = String::new();
        csv.push_str("Statement of Applicability,");
        csv.push_str(&csv_escape(&statement.framework));
        csv.push('\n');
        csv.push_str("Generated at,");
        csv.push_str(&csv_escape(&statement.generated_at.to_rfc3339()));
        csv.push('\n');
        csv.push('\n');
        csv.push_str(
            "control_id,title,category,mandatory,applicability,justification,implementation_status,documented,tested,operating,assurance_stage,linked_risks,evidence_gaps\n",
        );
        for entry in &statement.entries {
            let gaps = entry.gaps.join("; ");
            let linked: Vec<&str> = entry
                .linked_risks
                .iter()
                .map(|risk| risk.id.as_str())
                .collect();
            csv.push_str(&format!(
                "{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
                csv_escape(&entry.control_id),
                csv_escape(&entry.title),
                csv_escape(entry.category.as_deref().unwrap_or("")),
                entry.mandatory,
                entry.applicability.as_str(),
                csv_escape(&entry.justification),
                csv_escape(&entry.implementation_status),
                entry.assurance.documented,
                entry.assurance.tested,
                entry.assurance.operating,
                entry.assurance.stage.label(),
                csv_escape(&linked.join("; ")),
                csv_escape(&gaps),
            ));
        }
        csv.push('\n');
        csv.push_str(&format!("Total controls,{}\n", statement.summary.total_controls));
        csv.push_str(&format!("Applicable,{}\n", statement.summary.applicable));
        csv.push_str(&format!(
            "Not applicable,{}\n",
            statement.summary.not_applicable
        ));
        csv.push_str(&format!("Undetermined,{}\n", statement.summary.undetermined));
        csv.push_str(&format!("Documented,{}\n", statement.summary.documented));
        csv.push_str(&format!("Tested,{}\n", statement.summary.tested));
        csv.push_str(&format!("Operating,{}\n", statement.summary.operating));
        csv.push_str(&format!(
            "Operating coverage,{:.2}%\n",
            statement.summary.operating_coverage_percent
        ));

        let slug: String = framework
            .framework_key
            .chars()
            .map(|ch| if ch.is_ascii_alphanumeric() || ch == '-' { ch } else { '_' })
            .collect();
        let fname = format!("soa-{slug}-{}.csv", framework.version);
        let headers = [
            (
                axum::http::header::CONTENT_TYPE,
                "text/csv; charset=utf-8".to_string(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{fname}\""),
            ),
        ];
        Ok::<_, ComplianceError>((headers, csv))
    })
    .await
    .map_err(|e| ComplianceError::Internal(e.to_string()))??;

    Ok(result.into_response())
}

/// `GET /api/compliance/risks/register`
///
/// Returns every risk row for the caller's branch in the portable register
/// shape, plus the validation defects an auditor would raise before the SoA is
/// issued.
pub async fn handle_get_risk_register(
    State(pool): State<Arc<crate::DbPool>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ComplianceError> {
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| ComplianceError::Database(e.to_string()))?;
        let branch_id = crate::branch_scope::resolve_branch(&headers, &pool);
        let risks = load_risks(&mut conn, branch_id)?;
        let register = RiskRegister {
            organization: branch_id.to_string(),
            framework: "ISO/IEC 27001:2022".to_string(),
            risks,
        };
        let defects = register.validate();
        let mut value = serde_json::to_value(&register)
            .map_err(|e| ComplianceError::Internal(e.to_string()))?;
        value["defects"] = serde_json::json!(defects);
        Ok::<_, ComplianceError>(value)
    })
    .await
    .map_err(|e| ComplianceError::Internal(e.to_string()))??;

    Ok(Json(result))
}

fn load_scope(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    framework_id: Uuid,
) -> Result<
    (
        DbComplianceFramework,
        Vec<DbComplianceControl>,
        Vec<DbComplianceControlEvidence>,
        Vec<RiskRecord>,
    ),
    ComplianceError,
> {
    let framework: DbComplianceFramework = super::scope::scoped_framework(framework_id, branch_id)
        .first(conn)
        .map_err(|_| ComplianceError::NotFound("Framework not found".to_string()))?;

    let controls: Vec<DbComplianceControl> = compliance_controls::table
        .filter(compliance_controls::framework_id.eq(framework_id))
        .filter(compliance_controls::branch_id.eq(branch_id))
        .order(compliance_controls::control_id.asc())
        .load(conn)
        .map_err(|e| ComplianceError::Database(e.to_string()))?;

    let control_ids: Vec<Uuid> = controls.iter().map(|control| control.id).collect();
    let evidence: Vec<DbComplianceControlEvidence> = if control_ids.is_empty() {
        Vec::new()
    } else {
        compliance_control_evidence::table
            .filter(compliance_control_evidence::control_id.eq_any(&control_ids))
            .filter(compliance_control_evidence::branch_id.eq(branch_id))
            .load(conn)
            .map_err(|e| ComplianceError::Database(e.to_string()))?
    };

    let risks = load_risks(conn, branch_id)?;

    Ok((framework, controls, evidence, risks))
}

fn load_risks(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> Result<Vec<RiskRecord>, ComplianceError> {
    let assessment_ids: Vec<Uuid> = compliance_risk_assessments::table
        .filter(compliance_risk_assessments::branch_id.eq(branch_id))
        .select(compliance_risk_assessments::id)
        .load(conn)
        .map_err(|e| ComplianceError::Database(e.to_string()))?;

    if assessment_ids.is_empty() {
        return Ok(Vec::new());
    }

    let rows: Vec<DbRisk> = compliance_risks::table
        .filter(compliance_risks::assessment_id.eq_any(&assessment_ids))
        .order(compliance_risks::created_at.asc())
        .load(conn)
        .map_err(|e| ComplianceError::Database(e.to_string()))?;

    Ok(rows.into_iter().map(risk_from_db).collect())
}

fn control_records(
    controls: &[DbComplianceControl],
    evidence: &[DbComplianceControlEvidence],
) -> Vec<ControlRecord> {
    let mut by_control: HashMap<Uuid, Vec<EvidenceItem>> = HashMap::new();
    for item in evidence {
        by_control
            .entry(item.control_id)
            .or_default()
            .push(EvidenceItem {
                evidence_type: item.evidence_type.clone(),
                status: item.status.clone(),
                approved_at: item.approved_at,
                created_at: item.created_at,
            });
    }

    controls
        .iter()
        .map(|control| ControlRecord {
            control_id: control.control_id.clone(),
            title: control.title.clone(),
            description: control.description.clone(),
            category: control.category.clone(),
            mandatory: control.is_mandatory,
            status: control.status.clone(),
            evidence: by_control.remove(&control.id).unwrap_or_default(),
        })
        .collect()
}

fn risk_from_db(row: DbRisk) -> RiskRecord {
    let treatment = match TreatmentStrategy::from_key(&row.treatment_strategy) {
        Some(value) => value,
        None => {
            log::warn!(
                "risk {} has unknown treatment '{}'; defaulting to mitigate",
                row.id,
                row.treatment_strategy
            );
            TreatmentStrategy::Mitigate
        }
    };
    let lifecycle = match RiskLifecycle::from_key(&row.status) {
        Some(value) => value,
        None => {
            log::warn!(
                "risk {} has unknown status '{}'; defaulting to open",
                row.id,
                row.status
            );
            RiskLifecycle::Open
        }
    };
    RiskRecord {
        id: row.id.to_string(),
        title: row.title,
        description: row.description,
        category: row.category,
        likelihood_score: clamp_score(row.likelihood_score),
        impact_score: clamp_score(row.impact_score),
        risk_score: None,
        treatment,
        lifecycle,
        owner: row.owner_id.map(|id| id.to_string()),
        due_date: row.due_date,
        current_controls: control_ids_from_json(&row.current_controls),
    }
}

fn control_ids_from_json(value: &serde_json::Value) -> Vec<String> {
    match value {
        serde_json::Value::Array(items) => items.iter().filter_map(control_id_from_value).collect(),
        other => control_id_from_value(other).into_iter().collect(),
    }
}

fn control_id_from_value(value: &serde_json::Value) -> Option<String> {
    let text = match value {
        serde_json::Value::String(text) => text.as_str(),
        serde_json::Value::Object(map) => map
            .get("control_id")
            .or_else(|| map.get("id"))
            .and_then(serde_json::Value::as_str)?,
        _ => return None,
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn clamp_score(value: i32) -> u8 {
    value.clamp(1, 5) as u8
}

fn csv_escape(value: &str) -> String {
    let needs_quotes = value
        .chars()
        .any(|ch| matches!(ch, ',' | '"' | '\n' | '\r'));
    if needs_quotes {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

#[cfg(test)]
#[path = "soa_tests.rs"]
mod tests;
