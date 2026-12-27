//! #4732 — reviewed A/B holdout plan validation for campaign publishing.

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde_json::Value;
use uuid::Uuid;

use crate::campaigns::XrmCampaign;
use crate::publish_support::RecipientRow;
use crate::schema::marketing_recipients;

pub use super::experiment_alloc::{
    assign_ids, definition_json, fnv1a_hex, roster_hash, variant_content,
    version_for_definition, ExperimentAssignment, ExperimentCounts, ExperimentGroup,
    ExperimentWeights,
};

#[derive(Debug, Clone, PartialEq)]
pub struct ExperimentPlan {
    pub version: String,
    pub weights: ExperimentWeights,
    pub roster_hash: Option<String>,
    pub variant_b_subject: Option<String>,
    pub variant_b_body: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExperimentError {
    stale: bool,
    message: String,
}

impl ExperimentError {
    fn stale(message: impl Into<String>) -> Self {
        Self {
            stale: true,
            message: message.into(),
        }
    }

    fn invalid(message: impl Into<String>) -> Self {
        Self {
            stale: false,
            message: message.into(),
        }
    }

    pub fn http_error(&self) -> (StatusCode, String) {
        let status = if self.stale {
            StatusCode::CONFLICT
        } else {
            StatusCode::BAD_REQUEST
        };
        (status, self.message.clone())
    }
}

fn parse_weights(value: Option<&Value>) -> Option<ExperimentWeights> {
    let value = value?;
    let weights = ExperimentWeights {
        a: value.get("a").and_then(Value::as_f64)?,
        b: value.get("b").and_then(Value::as_f64)?,
        holdout: value.get("holdout").and_then(Value::as_f64)?,
    };
    weights.validate().then_some(weights)
}

pub fn plan_from_metrics(metrics: &Value) -> Result<Option<ExperimentPlan>, ExperimentError> {
    let Some(experiment) = metrics.get("experiment") else {
        return Ok(None);
    };
    if !experiment
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Ok(None);
    }
    let version = experiment
        .get("version")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ExperimentError::stale("experiment plan version is missing"))?
        .to_string();
    let reviewed = experiment
        .get("reviewed_version")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if reviewed != Some(version.as_str()) {
        return Err(ExperimentError::stale(
            "experiment plan changed since it was reviewed; refresh and save before publishing",
        ));
    }
    let roster_hash = experiment
        .get("roster_hash")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(String::from);
    let weights = parse_weights(experiment.get("weights")).ok_or_else(|| {
        ExperimentError::invalid(
            "experiment weights must add up to 100 with all three groups above zero",
        )
    })?;
    let variant_b = experiment.get("variant_b");
    let variant_b_subject = variant_b
        .and_then(|value| value.get("subject"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(String::from);
    let variant_b_body = variant_b
        .and_then(|value| value.get("body"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(String::from);
    if variant_b_subject.is_none() && variant_b_body.is_none() {
        return Err(ExperimentError::invalid(
            "experiment variant B content is required before publishing",
        ));
    }
    Ok(Some(ExperimentPlan {
        version,
        weights,
        roster_hash,
        variant_b_subject,
        variant_b_body,
    }))
}

impl ExperimentPlan {
    pub fn ensure_list(&self, metrics: &Value, list_id: Uuid) -> Result<(), ExperimentError> {
        let saved = metrics
            .get("list_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if let Some(saved) = saved {
            let saved_id = Uuid::parse_str(saved).ok();
            if saved_id != Some(list_id) {
                return Err(ExperimentError::stale(
                    "this A/B plan belongs to another audience list; select the saved list before publishing",
                ));
            }
        }
        Ok(())
    }
}

fn eligible_ids(contacts: &[RecipientRow]) -> Vec<Uuid> {
    contacts
        .iter()
        .filter(|row| row.4 != Some(false))
        .map(|row| row.0)
        .collect()
}

pub fn bind(
    plan: Option<&ExperimentPlan>,
    contacts: &[RecipientRow],
) -> Result<Option<ExperimentAssignment>, ExperimentError> {
    let Some(plan) = plan else {
        return Ok(None);
    };
    let ids = eligible_ids(contacts);
    if let Some(expected) = plan.roster_hash.as_deref() {
        if roster_hash(&ids) != expected {
            return Err(ExperimentError::stale(
                "the eligible set changed since the A/B plan was reviewed; refresh the preview and save before publishing",
            ));
        }
    }
    let (groups, counts) = assign_ids(&plan.version, plan.weights, &ids);
    Ok(Some(ExperimentAssignment {
        version: plan.version.clone(),
        groups,
        counts,
        variant_b_subject: plan.variant_b_subject.clone(),
        variant_b_body: plan.variant_b_body.clone(),
    }))
}

pub fn prepare(
    metrics: &Value,
    list_id: Uuid,
) -> Result<Option<ExperimentPlan>, ExperimentError> {
    let plan = plan_from_metrics(metrics)?;
    if let Some(plan) = plan.as_ref() {
        plan.ensure_list(metrics, list_id)?;
    }
    Ok(plan)
}

/// Records a holdout recipient without queueing a message. Returns `true` when
/// the contact is in the holdout and the publish loop must skip it.
pub fn queue_holdout(
    conn: &mut diesel::PgConnection,
    assignment: Option<&ExperimentAssignment>,
    campaign: &XrmCampaign,
    list_id: Uuid,
    contact_id: Uuid,
    email: &str,
    name: Option<&str>,
    now: DateTime<Utc>,
) -> Result<bool, diesel::result::Error> {
    if assignment.and_then(|value| value.group(contact_id)) != Some(ExperimentGroup::Holdout) {
        return Ok(false);
    }
    diesel::insert_into(marketing_recipients::table)
        .values((
            marketing_recipients::id.eq(Uuid::new_v4()),
            marketing_recipients::branch_id.eq(campaign.branch_id),
            marketing_recipients::campaign_id.eq(campaign.id),
            marketing_recipients::list_id.eq(list_id),
            marketing_recipients::contact_id.eq(contact_id),
            marketing_recipients::email.eq(email.to_string()),
            marketing_recipients::name.eq(name.map(String::from)),
            marketing_recipients::status.eq("skipped"),
            marketing_recipients::error_message.eq(Some("experiment_holdout".to_string())),
            marketing_recipients::created_at.eq(now),
        ))
        .execute(conn)?;
    crate::publish_support::record_skip_event(
        conn,
        campaign.branch_id,
        campaign.id,
        "experiment",
        Some(email),
        "holdout",
    );
    Ok(true)
}

pub fn attach_summary(response: &mut Value, assignment: Option<&ExperimentAssignment>) {
    if let (Some(object), Some(assignment)) = (response.as_object_mut(), assignment) {
        object.insert("experiment".to_string(), assignment.summary());
    }
}
