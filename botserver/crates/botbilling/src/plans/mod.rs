use crate::{BillingError, LimitValue, PlanConfig, PlanPrice, UsageMetric};
use std::collections::HashMap;

pub struct PlanManager {
    plans: HashMap<String, PlanConfig>,
}

impl PlanManager {
    pub fn new(plans: HashMap<String, PlanConfig>) -> Self {
        Self { plans }
    }

    pub fn resolve_plan_key(&self, plan_id: &str) -> Option<&String> {
        if let Some((key, _)) = self.plans.get_key_value(plan_id) {
            return Some(key);
        }
        let canonical = canonical_plan_id(plan_id)?;
        self.plans.get_key_value(canonical).map(|(key, _)| key)
    }

    pub fn get_plan(&self, plan_id: &str) -> Option<&PlanConfig> {
        self.resolve_plan_key(plan_id)
            .and_then(|key| self.plans.get(key))
    }

    pub fn list_plans(&self) -> Vec<(&String, &PlanConfig)> {
        self.plans.iter().collect()
    }

    pub fn list_public_plans(&self) -> Vec<(&String, &PlanConfig)> {
        let active = ["free", "shared", "private-cloud"];
        self.plans
            .iter()
            .filter(|(id, _)| active.contains(&id.as_str()))
            .collect()
    }

    pub fn get_limit(&self, plan_id: &str, metric: UsageMetric) -> Option<LimitValue> {
        self.get_plan(plan_id).map(|plan| match metric {
            UsageMetric::Messages => plan.limits.messages_per_day,
            UsageMetric::StorageBytes => match plan.limits.storage_mb {
                LimitValue::Limited(mb) => LimitValue::Limited(mb * 1024 * 1024),
                LimitValue::Unlimited => LimitValue::Unlimited,
            },
            UsageMetric::ApiCalls => plan.limits.api_calls_per_day,
            UsageMetric::Bots => plan.limits.bots,
            UsageMetric::Users => plan.limits.users,
            UsageMetric::KbDocuments => plan.limits.kb_documents,
            UsageMetric::Apps => plan.limits.apps,
            UsageMetric::EmailsPerDay => plan.limits.emails_per_day,
            UsageMetric::BuildsPerDay => plan.limits.builds_per_day,
            UsageMetric::UploadsPerHour => plan.limits.uploads_per_hour,
        })
    }

    pub fn check_limit(
        &self,
        plan_id: &str,
        metric: UsageMetric,
        current_usage: u64,
    ) -> Result<LimitCheckResult, BillingError> {
        let limit = self
            .get_limit(plan_id, metric)
            .ok_or_else(|| BillingError::PlanNotFound(plan_id.to_string()))?;

        match limit {
            LimitValue::Unlimited => Ok(LimitCheckResult::Allowed {
                remaining: None,
                percentage_used: 0.0,
            }),
            LimitValue::Limited(max) => {
                if current_usage >= max {
                    Ok(LimitCheckResult::Exceeded {
                        limit: max,
                        current: current_usage,
                    })
                } else {
                    let remaining = max - current_usage;
                    let percentage = (current_usage as f64 / max as f64) * 100.0;
                    Ok(LimitCheckResult::Allowed {
                        remaining: Some(remaining),
                        percentage_used: percentage,
                    })
                }
            }
        }
    }

    const PLAN_ORDER: &[&str] = &["free", "shared", "private-cloud"];

    fn plan_order_index(plan_id: &str) -> Option<usize> {
        let canonical = canonical_plan_id(plan_id)?;
        Self::PLAN_ORDER.iter().position(|p| *p == canonical)
    }

    pub fn can_upgrade(&self, from_plan: &str, to_plan: &str) -> bool {
        let from_idx = Self::plan_order_index(from_plan);
        let to_idx = Self::plan_order_index(to_plan);

        match (from_idx, to_idx) {
            (Some(from), Some(to)) => to > from,
            _ => false,
        }
    }

    pub fn can_downgrade(&self, from_plan: &str, to_plan: &str) -> bool {
        let from_idx = Self::plan_order_index(from_plan);
        let to_idx = Self::plan_order_index(to_plan);

        match (from_idx, to_idx) {
            (Some(from), Some(to)) => to < from,
            _ => false,
        }
    }

    pub fn get_upgrade_options(&self, current_plan: &str) -> Vec<(&String, &PlanConfig)> {
        let current_idx = Self::plan_order_index(current_plan);

        match current_idx {
            Some(idx) => self
                .plans
                .iter()
                .filter(|(id, _)| {
                    Self::plan_order_index(id)
                        .map(|plan_idx| plan_idx > idx)
                        .unwrap_or(false)
                })
                .collect(),
            None => vec![],
        }
    }

    pub fn calculate_proration(
        &self,
        from_plan: &str,
        to_plan: &str,
        days_remaining: u32,
        days_in_period: u32,
    ) -> Option<ProrationType> {
        let from_config = self.get_plan(from_plan)?;
        let to_config = self.get_plan(to_plan)?;

        let from_price = match &from_config.price {
            PlanPrice::Fixed { amount, .. } => *amount,
            PlanPrice::Free => 0,
            PlanPrice::Custom => return None,
        };

        let to_price = match &to_config.price {
            PlanPrice::Fixed { amount, .. } => *amount,
            PlanPrice::Free => 0,
            PlanPrice::Custom => return None,
        };

        let daily_from = from_price as f64 / days_in_period as f64;
        let daily_to = to_price as f64 / days_in_period as f64;

        let remaining_value_from = daily_from * days_remaining as f64;
        let remaining_cost_to = daily_to * days_remaining as f64;

        let difference = remaining_cost_to - remaining_value_from;

        if difference > 0.0 {
            Some(ProrationType::ChargeNow(difference.ceil() as u64))
        } else if difference < 0.0 {
            Some(ProrationType::Credit((-difference).ceil() as u64))
        } else {
            Some(ProrationType::NoChange)
        }
    }

    pub fn validate_downgrade(
        &self,
        to_plan: &str,
        current_usage: &OrganizationUsage,
    ) -> DowngradeValidation {
        let plan = match self.get_plan(to_plan) {
            Some(p) => p,
            None => {
                return DowngradeValidation {
                    allowed: false,
                    blockers: vec![DowngradeBlocker::PlanNotFound],
                }
            }
        };

        let mut blockers = Vec::new();

        if let LimitValue::Limited(max) = plan.limits.bots {
            if current_usage.bots > max {
                blockers.push(DowngradeBlocker::TooManyBots {
                    current: current_usage.bots,
                    limit: max,
                });
            }
        }

        if let LimitValue::Limited(max) = plan.limits.users {
            if current_usage.users > max {
                blockers.push(DowngradeBlocker::TooManyUsers {
                    current: current_usage.users,
                    limit: max,
                });
            }
        }

        if let LimitValue::Limited(max) = plan.limits.storage_mb {
            let max_bytes = max * 1024 * 1024;
            if current_usage.storage_bytes > max_bytes {
                blockers.push(DowngradeBlocker::TooMuchStorage {
                    current_mb: current_usage.storage_bytes / 1024 / 1024,
                    limit_mb: max,
                });
            }
        }

        if let LimitValue::Limited(max) = plan.limits.apps {
            if current_usage.apps > max {
                blockers.push(DowngradeBlocker::TooManyApps {
                    current: current_usage.apps,
                    limit: max,
                });
            }
        }

        if let LimitValue::Limited(max) = plan.limits.kb_documents {
            if current_usage.kb_documents > max {
                blockers.push(DowngradeBlocker::TooManyKbDocuments {
                    current: current_usage.kb_documents,
                    limit: max,
                });
            }
        }

        // Workspaces share the bot/workspace allowance advertised by the plan
        // catalog (`default_product_config` has no separate workspace limit).
        if let LimitValue::Limited(max) = plan.limits.bots {
            if current_usage.workspaces > max {
                blockers.push(DowngradeBlocker::TooManyWorkspaces {
                    current: current_usage.workspaces,
                    limit: max,
                });
            }
        }

        DowngradeValidation {
            allowed: blockers.is_empty(),
            blockers,
        }
    }
}

mod types;
mod upgrade;
mod upgrade_flow;
mod upgrade_store;
pub use types::*;
pub use upgrade::*;
pub use upgrade_flow::*;
pub use upgrade_store::*;

impl PlanManager {
    pub fn compare_plans(&self, from_plan_id: &str, to_plan_id: &str) -> Option<PlanComparison> {
        let from_key = self.resolve_plan_key(from_plan_id)?;
        let to_key = self.resolve_plan_key(to_plan_id)?;
        let from = self.plans.get(from_key)?;
        let to = self.plans.get(to_key)?;

        let limit_changes = vec![
            Self::compare_limit(
                UsageMetric::Messages,
                from.limits.messages_per_day,
                to.limits.messages_per_day,
            ),
            Self::compare_limit(
                UsageMetric::StorageBytes,
                from.limits.storage_mb,
                to.limits.storage_mb,
            ),
            Self::compare_limit(UsageMetric::Bots, from.limits.bots, to.limits.bots),
            Self::compare_limit(UsageMetric::Users, from.limits.users, to.limits.users),
            Self::compare_limit(
                UsageMetric::ApiCalls,
                from.limits.api_calls_per_day,
                to.limits.api_calls_per_day,
            ),
            Self::compare_limit(UsageMetric::Apps, from.limits.apps, to.limits.apps),
            Self::compare_limit(
                UsageMetric::EmailsPerDay,
                from.limits.emails_per_day,
                to.limits.emails_per_day,
            ),
            Self::compare_limit(
                UsageMetric::BuildsPerDay,
                from.limits.builds_per_day,
                to.limits.builds_per_day,
            ),
            Self::compare_limit(
                UsageMetric::UploadsPerHour,
                from.limits.uploads_per_hour,
                to.limits.uploads_per_hour,
            ),
        ];

        let added: Vec<String> = to
            .features
            .iter()
            .filter(|f| !from.features.contains(f))
            .cloned()
            .collect();

        let removed: Vec<String> = from
            .features
            .iter()
            .filter(|f| !to.features.contains(f))
            .cloned()
            .collect();

        let price_change = Self::compare_price(&from.price, &to.price);

        Some(PlanComparison {
            from_plan: from_key.clone(),
            to_plan: to_key.clone(),
            limit_changes,
            feature_changes: FeatureChanges { added, removed },
            price_change,
        })
    }

    fn compare_limit(metric: UsageMetric, from: LimitValue, to: LimitValue) -> LimitChange {
        let direction = match (from, to) {
            (LimitValue::Unlimited, LimitValue::Limited(_)) => ChangeDirection::Decrease,
            (LimitValue::Limited(_), LimitValue::Unlimited) => ChangeDirection::Increase,
            (LimitValue::Limited(f), LimitValue::Limited(t)) => {
                if t > f {
                    ChangeDirection::Increase
                } else if t < f {
                    ChangeDirection::Decrease
                } else {
                    ChangeDirection::NoChange
                }
            }
            (LimitValue::Unlimited, LimitValue::Unlimited) => ChangeDirection::NoChange,
        };

        LimitChange {
            metric,
            from,
            to,
            direction,
        }
    }

    fn compare_price(from: &PlanPrice, to: &PlanPrice) -> PriceChange {
        match (from, to) {
            (PlanPrice::Free, PlanPrice::Free) => PriceChange::NoChange,
            (PlanPrice::Free, PlanPrice::Fixed { amount, .. }) => PriceChange::Increase {
                from: 0,
                to: *amount,
            },
            (PlanPrice::Fixed { amount, .. }, PlanPrice::Free) => PriceChange::Decrease {
                from: *amount,
                to: 0,
            },
            (
                PlanPrice::Fixed {
                    amount: from_amt, ..
                },
                PlanPrice::Fixed { amount: to_amt, .. },
            ) => {
                if to_amt > from_amt {
                    PriceChange::Increase {
                        from: *from_amt,
                        to: *to_amt,
                    }
                } else if to_amt < from_amt {
                    PriceChange::Decrease {
                        from: *from_amt,
                        to: *to_amt,
                    }
                } else {
                    PriceChange::NoChange
                }
            }
            (_, PlanPrice::Custom) => PriceChange::ToCustom,
            (PlanPrice::Custom, _) => PriceChange::FromCustom,
        }
    }
}

#[cfg(test)]
#[path = "../plans_tests/mod.rs"]
mod plans_tests;
