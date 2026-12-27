pub(crate) use crate::{BillingError, LimitValue, UsageMetric};
pub(crate) use botlib::db_pool::DbPool;
pub(crate) use std::collections::HashMap;
pub(crate) use std::sync::Arc;
pub(crate) use tokio::sync::RwLock;
pub(crate) use uuid::Uuid;

pub struct QuotaManager {
    usage_cache: Arc<RwLock<HashMap<Uuid, OrganizationQuotas>>>,
    /// Durable, shared counter backend (#4645). When present, usage is stored
    /// in `billing_quota_usage` and read/written atomically for every replica;
    /// the in-memory map above remains only the plan/limit metadata cache.
    db_pool: Option<DbPool>,
    /// Last resolved branch per organization, used to attribute persisted
    /// usage and to apply `billing_quota_settings` overrides.
    branch_ids: Arc<RwLock<HashMap<Uuid, Uuid>>>,
    alert_thresholds: Vec<f64>,
    /// Language of the generated alert text (#2094). Background quota checks
    /// have no request to read a locale from, so the manager carries the
    /// workspace default and falls back to English.
    locale: botlib::i18n::Locale,
}

/// Resolved tenant + plan for a request or background operation.
#[derive(Debug, Clone)]
pub struct ResolvedQuotaScope {
    pub org_id: Uuid,
    pub branch_id: Option<Uuid>,
    pub plan_id: String,
    pub limits: QuotaLimits,
}

#[derive(Debug, Clone)]
pub struct OrganizationQuotas {
    pub organization_id: Uuid,
    pub plan_id: String,
    pub limits: QuotaLimits,
    pub usage: QuotaUsage,
    pub period_start: chrono::DateTime<chrono::Utc>,
    pub period_end: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone)]
pub struct QuotaLimits {
    pub messages_per_day: LimitValue,
    pub storage_bytes: LimitValue,
    pub api_calls_per_day: LimitValue,
    pub bots: LimitValue,
    pub users: LimitValue,
    pub kb_documents: LimitValue,
    pub apps: LimitValue,
    pub emails_per_day: LimitValue,
    pub builds_per_day: LimitValue,
    pub uploads_per_hour: LimitValue,
}

#[derive(Debug, Clone, Default)]
pub struct QuotaUsage {
    pub messages_today: u64,
    pub storage_bytes: u64,
    pub api_calls_today: u64,
    pub bots: u64,
    pub users: u64,
    pub kb_documents: u64,
    pub apps: u64,
    pub emails_today: u64,
    pub builds_today: u64,
    pub uploads_this_hour: u64,
    pub last_reset: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone)]
pub struct QuotaCheckResult {
    pub allowed: bool,
    pub metric: UsageMetric,
    pub current: u64,
    pub limit: Option<u64>,
    pub remaining: Option<u64>,
    pub percentage_used: f64,
    pub alerts: Vec<QuotaAlert>,
}

#[derive(Debug, Clone)]
pub struct QuotaAlert {
    pub metric: UsageMetric,
    pub threshold: f64,
    pub current_percentage: f64,
    pub message: String,
}

#[derive(Debug, Clone)]
pub enum QuotaAction {
    Allow,
    Warn { message: String, percentage: f64 },
    Block { message: String },
}

#[derive(Debug, Clone)]
pub struct UsageSummary {
    pub organization_id: Uuid,
    pub plan_id: String,
    pub items: Vec<UsageSummaryItem>,
    pub period_start: chrono::DateTime<chrono::Utc>,
    pub period_end: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone)]
pub struct UsageSummaryItem {
    pub metric: UsageMetric,
    pub current: u64,
    pub limit: Option<u64>,
    pub remaining: Option<u64>,
    pub percentage_used: f64,
    pub is_unlimited: bool,
}

pub struct QuotaMiddleware {
    quota_manager: Arc<QuotaManager>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LimitValue;

    fn create_test_quotas(org_id: Uuid, plan_id: &str) -> OrganizationQuotas {
        let now = chrono::Utc::now();
        OrganizationQuotas {
            organization_id: org_id,
            plan_id: plan_id.to_string(),
            limits: QuotaLimits {
                messages_per_day: LimitValue::Limited(100),
                storage_bytes: LimitValue::Limited(1024 * 1024 * 100),
                api_calls_per_day: LimitValue::Limited(1000),
                bots: LimitValue::Limited(5),
                users: LimitValue::Limited(10),
                kb_documents: LimitValue::Limited(50),
                apps: LimitValue::Limited(10),
                emails_per_day: LimitValue::Limited(50),
                builds_per_day: LimitValue::Limited(25),
                uploads_per_hour: LimitValue::Limited(25),
            },
            usage: QuotaUsage::default(),
            period_start: now,
            period_end: now + chrono::Duration::days(30),
        }
    }

    fn create_unlimited_quotas(org_id: Uuid) -> OrganizationQuotas {
        let now = chrono::Utc::now();
        OrganizationQuotas {
            organization_id: org_id,
            plan_id: "enterprise".to_string(),
            limits: QuotaLimits {
                messages_per_day: LimitValue::Unlimited,
                storage_bytes: LimitValue::Unlimited,
                api_calls_per_day: LimitValue::Unlimited,
                bots: LimitValue::Unlimited,
                users: LimitValue::Unlimited,
                kb_documents: LimitValue::Unlimited,
                apps: LimitValue::Unlimited,
                emails_per_day: LimitValue::Unlimited,
                builds_per_day: LimitValue::Unlimited,
                uploads_per_hour: LimitValue::Unlimited,
            },
            usage: QuotaUsage::default(),
            period_start: now,
            period_end: now + chrono::Duration::days(30),
        }
    }

    #[tokio::test]
    async fn test_set_and_get_quotas() {
        let manager = QuotaManager::new();
        let org_id = Uuid::new_v4();
        let quotas = create_test_quotas(org_id, "business");

        manager.set_quotas(quotas.clone()).await;

        let retrieved = manager.get_quotas(org_id).await;
        assert!(retrieved.is_some());
        let retrieved = retrieved.unwrap();
        assert_eq!(retrieved.organization_id, org_id);
        assert_eq!(retrieved.plan_id, "business");
    }

    #[tokio::test]
    async fn test_check_quota_within_limit() {
        let manager = QuotaManager::new();
        let org_id = Uuid::new_v4();
        manager.set_quotas(create_test_quotas(org_id, "business")).await;

        let result = manager.check_quota(org_id, UsageMetric::Messages, 50).await;
        assert!(result.is_ok());
        let check = result.unwrap();
        assert!(check.allowed);
        assert_eq!(check.current, 50);
        assert_eq!(check.limit, Some(100));
        assert_eq!(check.remaining, Some(50));
        assert_eq!(check.percentage_used, 50.0);
    }

    #[tokio::test]
    async fn test_check_quota_exceeds_limit() {
        let manager = QuotaManager::new();
        let org_id = Uuid::new_v4();
        manager.set_quotas(create_test_quotas(org_id, "business")).await;

        let result = manager.check_quota(org_id, UsageMetric::Messages, 101).await;
        assert!(result.is_ok());
        let check = result.unwrap();
        assert!(!check.allowed);
        assert_eq!(check.remaining, Some(0));
    }

    #[tokio::test]
    async fn test_check_quota_unlimited() {
        let manager = QuotaManager::new();
        let org_id = Uuid::new_v4();
        manager.set_quotas(create_unlimited_quotas(org_id)).await;

        let result = manager.check_quota(org_id, UsageMetric::Messages, 1_000_000).await;
        assert!(result.is_ok());
        let check = result.unwrap();
        assert!(check.allowed);
        assert_eq!(check.limit, None);
        assert_eq!(check.percentage_used, 0.0);
    }

    #[tokio::test]
    async fn test_increment_usage() {
        let manager = QuotaManager::new();
        let org_id = Uuid::new_v4();
        manager.set_quotas(create_test_quotas(org_id, "business")).await;

        let result = manager.increment_usage(org_id, UsageMetric::Messages, 10).await;
        assert!(result.is_ok());
        assert!(result.unwrap().allowed);

        let quotas = manager.get_quotas(org_id).await.unwrap();
        assert_eq!(quotas.usage.messages_today, 10);
    }

    #[tokio::test]
    async fn test_concurrent_increment_never_exceeds_cap() {
        let manager = Arc::new(QuotaManager::new());
        let org_id = Uuid::new_v4();
        manager.set_quotas(create_test_quotas(org_id, "business")).await;

        // 200 parallel callers each request a single Messages unit against a
        // cap of 100. With the check and increment behind separate locks every
        // caller would read 0, pass, and push usage to 200 (#2788).
        let callers = 200usize;
        let mut handles = Vec::with_capacity(callers);
        for _ in 0..callers {
            let manager = Arc::clone(&manager);
            handles.push(tokio::spawn(async move {
                manager
                    .increment_usage(org_id, UsageMetric::Messages, 1)
                    .await
                    .map(|result| result.allowed)
            }));
        }

        let mut admitted = 0usize;
        for handle in handles {
            match handle.await {
                Ok(Ok(true)) => admitted += 1,
                Ok(Ok(false)) | Ok(Err(_)) | Err(_) => {}
            }
        }

        let quotas = manager.get_quotas(org_id).await.expect("quotas exist");
        assert!(admitted <= 100, "cap exceeded: {admitted} callers admitted");
        assert_eq!(admitted, 100, "exactly the cap should be admitted");
        assert_eq!(quotas.usage.messages_today, admitted as u64);
    }

    #[tokio::test]
    async fn test_concurrent_storage_reservation_never_exceeds_cap() {
        let manager = Arc::new(QuotaManager::new());
        let org_id = Uuid::new_v4();
        let mut quotas = create_test_quotas(org_id, "business");
        quotas.limits.storage_bytes = LimitValue::Limited(100);
        manager.set_quotas(quotas).await;

        // Mirror the upload path: N parallel reservations of 1 byte against a
        // 100-byte cap. Only the first 100 may be admitted (#2788).
        let callers = 200usize;
        let mut handles = Vec::with_capacity(callers);
        for _ in 0..callers {
            let manager = Arc::clone(&manager);
            handles.push(tokio::spawn(async move {
                manager
                    .increment_usage(org_id, UsageMetric::StorageBytes, 1)
                    .await
                    .map(|result| result.allowed)
            }));
        }

        let mut admitted = 0usize;
        for handle in handles {
            match handle.await {
                Ok(Ok(true)) => admitted += 1,
                Ok(Ok(false)) | Ok(Err(_)) | Err(_) => {}
            }
        }

        let quotas = manager.get_quotas(org_id).await.expect("quotas exist");
        assert!(admitted <= 100, "storage cap exceeded: {admitted}");
        assert_eq!(admitted, 100);
        assert_eq!(quotas.usage.storage_bytes, admitted as u64);
    }

    #[tokio::test]
    async fn test_decrement_usage() {
        let manager = QuotaManager::new();
        let org_id = Uuid::new_v4();
        manager.set_quotas(create_test_quotas(org_id, "business")).await;

        manager.increment_usage(org_id, UsageMetric::Bots, 3).await.unwrap();
        let result = manager.decrement_usage(org_id, UsageMetric::Bots, 1).await;
        assert!(result.is_ok());

        let quotas = manager.get_quotas(org_id).await.unwrap();
        assert_eq!(quotas.usage.bots, 2);
    }

    #[tokio::test]
    async fn test_reset_daily_quotas() {
        let manager = QuotaManager::new();
        let org_id = Uuid::new_v4();
        manager.set_quotas(create_test_quotas(org_id, "business")).await;

        manager.increment_usage(org_id, UsageMetric::Messages, 50).await.unwrap();
        manager.increment_usage(org_id, UsageMetric::ApiCalls, 100).await.unwrap();
        manager.increment_usage(org_id, UsageMetric::Bots, 2).await.unwrap();

        let result = manager.reset_daily_quotas(org_id).await;
        assert!(result.is_ok());

        let quotas = manager.get_quotas(org_id).await.unwrap();
        assert_eq!(quotas.usage.messages_today, 0);
        assert_eq!(quotas.usage.api_calls_today, 0);
        assert_eq!(quotas.usage.bots, 2);
        assert!(quotas.usage.last_reset.is_some());
    }

    #[tokio::test]
    async fn test_check_action_allow() {
        let manager = QuotaManager::new();
        let org_id = Uuid::new_v4();
        manager.set_quotas(create_test_quotas(org_id, "business")).await;

        let action = manager.check_action(org_id, UsageMetric::Messages).await;
        assert!(matches!(action, QuotaAction::Allow));
    }

    #[tokio::test]
    async fn test_check_action_warn() {
        let manager = QuotaManager::new();
        let org_id = Uuid::new_v4();
        manager.set_quotas(create_test_quotas(org_id, "business")).await;

        manager.set_usage(org_id, UsageMetric::Messages, 91).await.unwrap();

        let action = manager.check_action(org_id, UsageMetric::Messages).await;
        assert!(matches!(action, QuotaAction::Warn { .. }));
    }

    #[tokio::test]
    async fn test_check_action_block() {
        let manager = QuotaManager::new();
        let org_id = Uuid::new_v4();
        manager.set_quotas(create_test_quotas(org_id, "business")).await;

        manager.set_usage(org_id, UsageMetric::Messages, 100).await.unwrap();

        let action = manager.check_action(org_id, UsageMetric::Messages).await;
        assert!(matches!(action, QuotaAction::Block { .. }));
    }

    #[test]
    fn test_quota_usage_default() {
        let usage = QuotaUsage::default();
        assert_eq!(usage.messages_today, 0);
        assert_eq!(usage.storage_bytes, 0);
        assert_eq!(usage.api_calls_today, 0);
        assert!(usage.last_reset.is_none());
    }

    #[tokio::test]
    async fn free_blocks_message_11_and_api_call_101() {
        let manager = QuotaManager::new();
        let org_id = Uuid::new_v4();
        manager.ensure_organization(org_id, Some("free")).await;

        for attempt in 1..=10 {
            let result = manager
                .increment_usage(org_id, UsageMetric::Messages, 1)
                .await
                .expect("free message admission");
            assert!(result.allowed, "free message {attempt} must be allowed");
        }
        let eleventh = manager
            .increment_usage(org_id, UsageMetric::Messages, 1)
            .await
            .expect("free message 11 result");
        assert!(!eleventh.allowed, "free message 11 must be blocked");
        assert_eq!(eleventh.current, 11);
        assert_eq!(eleventh.limit, Some(10));

        for attempt in 1..=100 {
            let result = manager
                .increment_usage(org_id, UsageMetric::ApiCalls, 1)
                .await
                .expect("free api admission");
            assert!(result.allowed, "free api call {attempt} must be allowed");
        }
        let call_101 = manager
            .increment_usage(org_id, UsageMetric::ApiCalls, 1)
            .await
            .expect("free api call 101 result");
        assert!(!call_101.allowed, "free API call 101 must be blocked");
        assert_eq!(call_101.limit, Some(100));

        let quotas = manager.get_quotas(org_id).await.expect("quotas exist");
        assert_eq!(quotas.usage.messages_today, 10);
        assert_eq!(quotas.usage.api_calls_today, 100);
    }

    #[tokio::test]
    async fn standard_unlimited_messages_api_but_capped_other_metrics() {
        let manager = QuotaManager::new();
        let org_id = Uuid::new_v4();
        manager.ensure_organization(org_id, Some("shared")).await;

        let unlimited_message = manager
            .increment_usage(org_id, UsageMetric::Messages, 1_000_000)
            .await
            .expect("standard messages");
        assert!(unlimited_message.allowed);
        assert_eq!(unlimited_message.limit, None);
        let unlimited_api = manager
            .increment_usage(org_id, UsageMetric::ApiCalls, 1_000_000)
            .await
            .expect("standard api");
        assert!(unlimited_api.allowed);
        assert_eq!(unlimited_api.limit, None);

        let capped = [
            (UsageMetric::Bots, 5_u64),
            (UsageMetric::Users, 5),
            (UsageMetric::Apps, 5),
            (UsageMetric::KbDocuments, 100),
            (UsageMetric::EmailsPerDay, 500),
            (UsageMetric::BuildsPerDay, 50),
            (UsageMetric::UploadsPerHour, 50),
        ];
        for (metric, cap) in capped {
            let at_cap = manager
                .increment_usage(org_id, metric, cap)
                .await
                .expect("standard cap admission");
            assert!(at_cap.allowed, "{metric:?} at cap must be allowed");
            let over = manager
                .increment_usage(org_id, metric, 1)
                .await
                .expect("standard over cap result");
            assert!(!over.allowed, "{metric:?} over cap must be blocked");
            assert_eq!(over.limit, Some(cap));
        }
    }

    #[tokio::test]
    async fn private_cloud_is_unlimited_for_every_metric() {
        let manager = QuotaManager::new();
        let org_id = Uuid::new_v4();
        manager.ensure_organization(org_id, Some("private-cloud")).await;

        for metric in [
            UsageMetric::Messages,
            UsageMetric::StorageBytes,
            UsageMetric::ApiCalls,
            UsageMetric::Bots,
            UsageMetric::Users,
            UsageMetric::KbDocuments,
            UsageMetric::Apps,
            UsageMetric::EmailsPerDay,
            UsageMetric::BuildsPerDay,
            UsageMetric::UploadsPerHour,
        ] {
            let result = manager
                .increment_usage(org_id, metric, 1_000_000_000)
                .await
                .expect("private cloud admission");
            assert!(result.allowed, "{metric:?} must be unlimited");
            assert_eq!(result.limit, None);
        }
    }

    #[tokio::test]
    async fn concurrent_free_boundary_admits_exactly_ten_messages() {
        let manager = Arc::new(QuotaManager::new());
        let org_id = Uuid::new_v4();
        manager.ensure_organization(org_id, Some("free")).await;

        let callers = 200usize;
        let mut handles = Vec::with_capacity(callers);
        for _ in 0..callers {
            let manager = Arc::clone(&manager);
            handles.push(tokio::spawn(async move {
                manager
                    .increment_usage(org_id, UsageMetric::Messages, 1)
                    .await
                    .map(|result| result.allowed)
            }));
        }
        let mut admitted = 0usize;
        for handle in handles {
            if let Ok(Ok(true)) = handle.await {
                admitted += 1;
            }
        }
        assert_eq!(admitted, 10, "exactly the Free cap must be admitted");
        let quotas = manager.get_quotas(org_id).await.expect("quotas exist");
        assert_eq!(quotas.usage.messages_today, 10);
    }
}

mod with_thresholds;
mod alert_message;
mod quota_manager;
mod check_and_increment;
mod bot_slots;
mod plan_resolution;
mod persistence;
mod request_scope;

pub use check_and_increment::*;
pub use bot_slots::*;
pub use plan_resolution::*;
pub use persistence::*;
pub use request_scope::*;
