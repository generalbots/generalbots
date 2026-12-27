use crate::rules;
use crate::scoring;
use crate::types::*;
use diesel::prelude::*;
use uuid::Uuid;

pub use botlib::db_pool::DbPool;

#[derive(Clone)]
pub struct FraudEngine {
    pub pool: DbPool,
}

/// Failure modes of an assessment. Storage errors are reported instead of
/// degrading to an invented "allow" decision.
#[derive(Debug)]
pub enum FraudEngineError {
    Unavailable,
    Database(diesel::result::Error),
}

impl From<diesel::result::Error> for FraudEngineError {
    fn from(err: diesel::result::Error) -> Self {
        Self::Database(err)
    }
}

/// The assessment outcome to persist as a fraud event.
struct FraudEventLog<'a> {
    conn: &'a mut PgConnection,
    branch: Uuid,
    request: &'a FraudAssessmentRequest,
    risk_score: i32,
    risk_level: &'a str,
    triggered: &'a [String],
    action_taken: &'a str,
}

impl FraudEngine {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }

    pub async fn assess(
        &self,
        branch: Uuid,
        request: &FraudAssessmentRequest,
    ) -> Result<FraudAssessmentResult, FraudEngineError> {
        let mut conn = self.pool.get().map_err(|_| FraudEngineError::Unavailable)?;

        let mut triggered = Vec::new();
        let mut rule_scores = Vec::new();
        let mut rule_actions = Vec::new();

        // 1. Load active rules scoped to the caller's branch.
        let rules = rules::load_active_rules(&mut conn, branch)?;

        // 2. Evaluate rules and keep their explicit actions.
        for rule in &rules {
            if rules::evaluate_rule(rule, request) {
                rule_scores.push(scoring::rule_score(&rule.severity));
                rule_actions.push(rule.action.clone());
                triggered.push(rule.name.clone());
            }
        }
        let rule_block = rule_actions.iter().any(|action| action == "block");

        // 3. Check blocklist.
        let blocklisted = self.check_blocklist(&mut conn, branch, request)?;
        if blocklisted {
            triggered.push("blocklist_match".into());
        }

        // 4. Check velocity.
        let velocity = self.check_velocity(&mut conn, branch, request)?;
        if velocity {
            triggered.push("velocity_threshold".into());
        }

        // 5. Clamp score, classify and apply explicit rule actions.
        let blocked = blocklisted || rule_block;
        let risk_score = scoring::accumulate(&rule_scores, blocked, velocity);
        let (risk_level, action_taken) = scoring::classify(risk_score, blocked);
        let (risk_level, action_taken) =
            scoring::apply_rule_actions(risk_level, action_taken, &rule_actions);

        // 6. Persist event and velocity counters.
        Self::log_event(FraudEventLog {
            conn: &mut conn,
            branch,
            request,
            risk_score,
            risk_level: &risk_level,
            triggered: &triggered,
            action_taken: &action_taken,
        })?;

        Ok(FraudAssessmentResult {
            risk_score,
            risk_level,
            action_taken,
            triggered_rules: triggered,
            ml_score: None,
        })
    }

    fn check_blocklist(
        &self,
        conn: &mut PgConnection,
        branch: Uuid,
        request: &FraudAssessmentRequest,
    ) -> Result<bool, diesel::result::Error> {
        let details = &request.details;
        let checks = ["ip", "email", "phone", "cpf", "cnpj", "card_bin", "device"];

        for check in &checks {
            if let Some(val) = details.get(check).and_then(|v| v.as_str()) {
                let trimmed = val.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let exists = diesel::sql_query(
                    "SELECT COUNT(*) AS cnt FROM fraud_blocklist \
                     WHERE branch_id = $1 AND block_type = $2 AND LOWER(block_value) = LOWER($3) \
                     AND (expires_at IS NULL OR expires_at > NOW())",
                )
                .bind::<diesel::sql_types::Uuid, _>(branch)
                .bind::<diesel::sql_types::Text, _>(check)
                .bind::<diesel::sql_types::Text, _>(trimmed)
                .get_result::<BlocklistCount>(conn)
                .map(|r| r.cnt > 0)?;

                if exists {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn check_velocity(
        &self,
        conn: &mut PgConnection,
        branch: Uuid,
        request: &FraudAssessmentRequest,
    ) -> Result<bool, diesel::result::Error> {
        let ip = request.details.get("ip").and_then(|v| v.as_str());
        let email = request.details.get("email").and_then(|v| v.as_str());
        let checks = [("ip", ip), ("email", email)];

        for (id_type, id_val) in checks {
            if let Some(raw) = id_val {
                let val = raw.trim();
                if val.is_empty() {
                    continue;
                }
                let result = diesel::sql_query(
                    "SELECT COUNT(*) AS cnt FROM fraud_velocity \
                     WHERE branch_id = $1 AND identifier_type = $2 AND identifier = $3 \
                     AND event_type = $4 \
                     AND window_start > NOW() - INTERVAL '1 hour'",
                )
                .bind::<diesel::sql_types::Uuid, _>(branch)
                .bind::<diesel::sql_types::Text, _>(id_type)
                .bind::<diesel::sql_types::Text, _>(val)
                .bind::<diesel::sql_types::Text, _>(&request.event_type)
                .get_result::<BlocklistCount>(conn)
                .map(|r| r.cnt > 10)?;

                if result {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn log_event(event: FraudEventLog<'_>) -> Result<(), diesel::result::Error> {
        let FraudEventLog {
            conn,
            branch,
            request,
            risk_score,
            risk_level,
            triggered,
            action_taken,
        } = event;
        let id = Uuid::new_v4();
        let rules_json: serde_json::Value = serde_json::to_value(triggered).unwrap_or_else(|e| {
            log::warn!("Failed to serialize triggered fraud rules: {e}");
            serde_json::Value::Null
        });
        diesel::sql_query(
            "INSERT INTO fraud_events (id, bot_id, branch_id, event_type, entity_type, entity_id, \
             risk_score, risk_level, triggered_rules, action_taken, details) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind::<diesel::sql_types::Uuid, _>(&id)
        .bind::<diesel::sql_types::Uuid, _>(Uuid::nil())
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Text, _>(&request.event_type)
        .bind::<diesel::sql_types::Text, _>(&request.entity_type)
        .bind::<diesel::sql_types::Uuid, _>(&request.entity_id)
        .bind::<diesel::sql_types::Integer, _>(&risk_score)
        .bind::<diesel::sql_types::Text, _>(risk_level)
        .bind::<diesel::sql_types::Jsonb, _>(&rules_json)
        .bind::<diesel::sql_types::Text, _>(action_taken)
        .bind::<diesel::sql_types::Jsonb, _>(&request.details)
        .execute(conn)?;

        let identifiers = [
            ("ip", request.details.get("ip").and_then(|v| v.as_str())),
            ("email", request.details.get("email").and_then(|v| v.as_str())),
        ];
        for (identifier_type, raw) in identifiers {
            if let Some(value) = raw.map(str::trim).filter(|value| !value.is_empty()) {
                diesel::sql_query(
                    "INSERT INTO fraud_velocity (id, bot_id, branch_id, identifier, identifier_type, event_type) \
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
                .bind::<diesel::sql_types::Uuid, _>(Uuid::nil())
                .bind::<diesel::sql_types::Uuid, _>(branch)
                .bind::<diesel::sql_types::Text, _>(value)
                .bind::<diesel::sql_types::Text, _>(identifier_type)
                .bind::<diesel::sql_types::Text, _>(&request.event_type)
                .execute(conn)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod assessment_failure_tests {
    use super::unavailable_assessment;

    #[test]
    fn unavailable_assessment_never_reports_allow() {
        let result = unavailable_assessment();
        assert_eq!(result.risk_level, "unknown");
        assert_eq!(result.action_taken, "review");
        assert!(result.triggered_rules.is_empty());
    }
}

#[derive(diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct BlocklistCount {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    cnt: i64,
}
