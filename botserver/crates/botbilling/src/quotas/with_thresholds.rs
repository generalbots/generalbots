use super::*;

impl QuotaManager {
    pub fn new() -> Self {
        Self {
            usage_cache: Arc::new(RwLock::new(HashMap::new())),
            db_pool: None,
            branch_ids: Arc::new(RwLock::new(HashMap::new())),
            alert_thresholds: vec![80.0, 90.0, 100.0],
            locale: botlib::i18n::Locale::default(),
        }
    }

    /// Use PostgreSQL (`billing_quota_usage`) as the durable, shared counter
    /// store (#4645). Plan and limit metadata stays cached per process.
    #[must_use]
    pub fn with_database(mut self, pool: DbPool) -> Self {
        self.db_pool = Some(pool);
        self
    }

    /// Construct a quota manager backed by the shared database counters.
    pub fn new_persistent(pool: DbPool) -> Self {
        Self::new().with_database(pool)
    }

    pub fn has_database(&self) -> bool {
        self.db_pool.is_some()
    }

    pub fn database_pool(&self) -> Option<&DbPool> {
        self.db_pool.as_ref()
    }

    pub(super) async fn branch_for(&self, organization_id: Uuid) -> Option<Uuid> {
        self.branch_ids.read().await.get(&organization_id).copied()
    }

    /// Sets the language used for generated quota alerts.
    #[must_use]
    pub fn with_locale(mut self, locale: botlib::i18n::Locale) -> Self {
        self.locale = locale;
        self
    }

    pub fn with_thresholds(thresholds: Vec<f64>) -> Self {
        Self {
            usage_cache: Arc::new(RwLock::new(HashMap::new())),
            db_pool: None,
            branch_ids: Arc::new(RwLock::new(HashMap::new())),
            alert_thresholds: thresholds,
            locale: botlib::i18n::Locale::default(),
        }
    }

    pub async fn set_quotas(&self, quotas: OrganizationQuotas) {
        let mut cache = self.usage_cache.write().await;
        cache.insert(quotas.organization_id, quotas);
    }

    pub async fn get_quotas(&self, organization_id: Uuid) -> Option<OrganizationQuotas> {
        let cached = {
            let cache = self.usage_cache.read().await;
            cache.get(&organization_id).cloned()
        };
        match (cached, &self.db_pool) {
            (Some(mut quotas), Some(_)) => {
                match self.db_usage_snapshot(organization_id) {
                    Ok(usage) => {
                        quotas.usage = usage;
                        Some(quotas)
                    }
                    Err(error) => {
                        tracing::warn!("Failed to read persistent quota usage: {error}");
                        None
                    }
                }
            }
            (cached, _) => cached,
        }
    }

    /// Check a metric against the current usage without consuming quota.
    ///
    /// Kept for the storage admission helper and legacy callers (#4645).
    pub async fn check_quota(
        &self,
        organization_id: Uuid,
        metric: UsageMetric,
        increment: u64,
    ) -> Result<QuotaCheckResult, BillingError> {
        if self.db_pool.is_some() {
            let quotas = self
                .get_quotas(organization_id)
                .await
                .ok_or(BillingError::SubscriptionNotFound)?;
            let (current, limit) = self.get_metric_values(&quotas, metric);
            return Ok(self.build_check_result(metric, increment, current, limit));
        }
        let cache = self.usage_cache.read().await;
        let quotas = cache
            .get(&organization_id)
            .ok_or(BillingError::SubscriptionNotFound)?;
        let (current, limit) = self.get_metric_values(quotas, metric);
        Ok(self.build_check_result(metric, increment, current, limit))
    }

    /// Atomically check the live value and apply the increment under a single
    /// write lock (#2788). The old implementation checked under a read lock,
    /// released it, then re-acquired a write lock to increment; N concurrent
    /// callers could all observe the same pre-increment value and bust the cap.
    /// Computing `allowed` against the value we are about to mutate closes
    /// that window. When the increment is refused, usage is left untouched.
    pub async fn increment_usage(
        &self,
        organization_id: Uuid,
        metric: UsageMetric,
        amount: u64,
    ) -> Result<QuotaCheckResult, BillingError> {
        if self.db_pool.is_some() {
            let limit = {
                let cache = self.usage_cache.read().await;
                let quotas = cache
                    .get(&organization_id)
                    .ok_or(BillingError::SubscriptionNotFound)?;
                self.get_metric_values(quotas, metric).1
            };
            let branch_id = self.branch_for(organization_id).await;
            return self.db_reserve_metric(organization_id, branch_id, metric, amount, limit);
        }

        let mut cache = self.usage_cache.write().await;
        let quotas = cache
            .get_mut(&organization_id)
            .ok_or(BillingError::SubscriptionNotFound)?;

        let (current, limit) = self.get_metric_values(&quotas, metric);
        let check_result = self.build_check_result(metric, amount, current, limit);

        if check_result.allowed {
            self.apply_increment(&mut quotas.usage, metric, amount);
        }

        Ok(check_result)
    }

    pub async fn decrement_usage(
        &self,
        organization_id: Uuid,
        metric: UsageMetric,
        amount: u64,
    ) -> Result<(), BillingError> {
        if self.db_pool.is_some() {
            return self.db_decrement_metric(organization_id, metric, amount);
        }

        let mut cache = self.usage_cache.write().await;
        let quotas = cache
            .get_mut(&organization_id)
            .ok_or(BillingError::SubscriptionNotFound)?;

        self.apply_decrement(&mut quotas.usage, metric, amount);
        Ok(())
    }

    pub async fn set_usage(
        &self,
        organization_id: Uuid,
        metric: UsageMetric,
        value: u64,
    ) -> Result<(), BillingError> {
        if self.db_pool.is_some() {
            let exists = {
                let cache = self.usage_cache.read().await;
                cache.contains_key(&organization_id)
            };
            if !exists {
                return Err(BillingError::SubscriptionNotFound);
            }
            let branch_id = self.branch_for(organization_id).await;
            return self.db_set_metric(organization_id, branch_id, metric, value);
        }

        let mut cache = self.usage_cache.write().await;
        let quotas = cache
            .get_mut(&organization_id)
            .ok_or(BillingError::SubscriptionNotFound)?;

        self.set_metric_value(&mut quotas.usage, metric, value);
        Ok(())
    }

    pub async fn reset_daily_quotas(&self, organization_id: Uuid) -> Result<(), BillingError> {
        if self.db_pool.is_some() {
            self.db_reset_daily(Some(organization_id))?;
        }
        let mut cache = self.usage_cache.write().await;
        let quotas = cache
            .get_mut(&organization_id)
            .ok_or(BillingError::SubscriptionNotFound)?;

        quotas.usage.messages_today = 0;
        quotas.usage.api_calls_today = 0;
        quotas.usage.emails_today = 0;
        quotas.usage.builds_today = 0;
        quotas.usage.uploads_this_hour = 0;
        quotas.usage.last_reset = Some(chrono::Utc::now());

        Ok(())
    }

    pub async fn reset_all_daily_quotas(&self) {
        if self.db_pool.is_some() {
            if let Err(error) = self.db_reset_daily(None) {
                tracing::warn!("Failed to reset persistent quota usage: {error}");
            }
        }
        let mut cache = self.usage_cache.write().await;
        let now = chrono::Utc::now();

        for quotas in cache.values_mut() {
            quotas.usage.messages_today = 0;
            quotas.usage.api_calls_today = 0;
            quotas.usage.emails_today = 0;
            quotas.usage.builds_today = 0;
            quotas.usage.uploads_this_hour = 0;
            quotas.usage.last_reset = Some(now);
        }
    }

    pub async fn get_usage_summary(&self, organization_id: Uuid) -> Result<UsageSummary, BillingError> {
        let quotas = self
            .get_quotas(organization_id)
            .await
            .ok_or(BillingError::SubscriptionNotFound)?;

        let metrics = vec![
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
        ];

        let items: Vec<UsageSummaryItem> = metrics
            .into_iter()
            .map(|metric| {
                let (current, limit) = self.get_metric_values(&quotas, metric);
                let (remaining, percentage) = match limit {
                    LimitValue::Unlimited => (None, 0.0),
                    LimitValue::Limited(max) => {
                        let remaining = max.saturating_sub(current);
                        let percentage = (current as f64 / max as f64) * 100.0;
                        (Some(remaining), percentage)
                    }
                };

                UsageSummaryItem {
                    metric,
                    current,
                    limit: limit.value(),
                    remaining,
                    percentage_used: percentage,
                    is_unlimited: limit.is_unlimited(),
                }
            })
            .collect();

        Ok(UsageSummary {
            organization_id,
            plan_id: quotas.plan_id.clone(),
            items,
            period_start: quotas.period_start,
            period_end: quotas.period_end,
        })
    }

    pub async fn check_action(&self, organization_id: Uuid, metric: UsageMetric) -> QuotaAction {
        match self.check_quota(organization_id, metric, 1).await {
            Ok(result) => {
                if !result.allowed {
                    QuotaAction::Block {
                        message: format!(
                            "Quota exceeded for {:?}. Current: {}, Limit: {:?}",
                            metric, result.current, result.limit
                        ),
                    }
                } else if result.percentage_used >= 90.0 {
                    QuotaAction::Warn {
                        message: format!(
                            "Approaching quota limit for {:?}. {}% used.",
                            metric, result.percentage_used as u32
                        ),
                        percentage: result.percentage_used,
                    }
                } else {
                    QuotaAction::Allow
                }
            }
            Err(_) => QuotaAction::Block {
                message: "Unable to verify quota".to_string(),
            },
        }
    }

    pub(super) fn build_check_result(
        &self,
        metric: UsageMetric,
        increment: u64,
        current: u64,
        limit: LimitValue,
    ) -> QuotaCheckResult {
        let new_value = current.saturating_add(increment);

        let (allowed, remaining, percentage) = match limit {
            LimitValue::Unlimited => (true, None, 0.0),
            LimitValue::Limited(max) => {
                let allowed = new_value <= max;
                let remaining = max.saturating_sub(new_value);
                let percentage = (new_value as f64 / max as f64) * 100.0;
                (allowed, Some(remaining), percentage)
            }
        };

        let alerts = self.generate_alerts(metric, percentage);

        QuotaCheckResult {
            allowed,
            metric,
            current: new_value,
            limit: limit.value(),
            remaining,
            percentage_used: percentage,
            alerts,
        }
    }

    pub(super) fn get_metric_values(&self, quotas: &OrganizationQuotas, metric: UsageMetric) -> (u64, LimitValue) {
        match metric {
            UsageMetric::Messages => (quotas.usage.messages_today, quotas.limits.messages_per_day),
            UsageMetric::StorageBytes => (quotas.usage.storage_bytes, quotas.limits.storage_bytes),
            UsageMetric::ApiCalls => (quotas.usage.api_calls_today, quotas.limits.api_calls_per_day),
            UsageMetric::Bots => (quotas.usage.bots, quotas.limits.bots),
            UsageMetric::Users => (quotas.usage.users, quotas.limits.users),
            UsageMetric::KbDocuments => (quotas.usage.kb_documents, quotas.limits.kb_documents),
            UsageMetric::Apps => (quotas.usage.apps, quotas.limits.apps),
            UsageMetric::EmailsPerDay => (quotas.usage.emails_today, quotas.limits.emails_per_day),
            UsageMetric::BuildsPerDay => (quotas.usage.builds_today, quotas.limits.builds_per_day),
            UsageMetric::UploadsPerHour => (quotas.usage.uploads_this_hour, quotas.limits.uploads_per_hour),
        }
    }

    pub(super) fn apply_increment(&self, usage: &mut QuotaUsage, metric: UsageMetric, amount: u64) {
        match metric {
            UsageMetric::Messages => usage.messages_today += amount,
            UsageMetric::StorageBytes => usage.storage_bytes += amount,
            UsageMetric::ApiCalls => usage.api_calls_today += amount,
            UsageMetric::Bots => usage.bots += amount,
            UsageMetric::Users => usage.users += amount,
            UsageMetric::KbDocuments => usage.kb_documents += amount,
            UsageMetric::Apps => usage.apps += amount,
            UsageMetric::EmailsPerDay => usage.emails_today += amount,
            UsageMetric::BuildsPerDay => usage.builds_today += amount,
            UsageMetric::UploadsPerHour => usage.uploads_this_hour += amount,
        }
    }

    pub(super) fn apply_decrement(&self, usage: &mut QuotaUsage, metric: UsageMetric, amount: u64) {
        match metric {
            UsageMetric::Messages => usage.messages_today = usage.messages_today.saturating_sub(amount),
            UsageMetric::StorageBytes => usage.storage_bytes = usage.storage_bytes.saturating_sub(amount),
            UsageMetric::ApiCalls => usage.api_calls_today = usage.api_calls_today.saturating_sub(amount),
            UsageMetric::Bots => usage.bots = usage.bots.saturating_sub(amount),
            UsageMetric::Users => usage.users = usage.users.saturating_sub(amount),
            UsageMetric::KbDocuments => usage.kb_documents = usage.kb_documents.saturating_sub(amount),
            UsageMetric::Apps => usage.apps = usage.apps.saturating_sub(amount),
            UsageMetric::EmailsPerDay => usage.emails_today = usage.emails_today.saturating_sub(amount),
            UsageMetric::BuildsPerDay => usage.builds_today = usage.builds_today.saturating_sub(amount),
            UsageMetric::UploadsPerHour => usage.uploads_this_hour = usage.uploads_this_hour.saturating_sub(amount),
        }
    }

    pub(super) fn set_metric_value(&self, usage: &mut QuotaUsage, metric: UsageMetric, value: u64) {
        match metric {
            UsageMetric::Messages => usage.messages_today = value,
            UsageMetric::StorageBytes => usage.storage_bytes = value,
            UsageMetric::ApiCalls => usage.api_calls_today = value,
            UsageMetric::Bots => usage.bots = value,
            UsageMetric::Users => usage.users = value,
            UsageMetric::KbDocuments => usage.kb_documents = value,
            UsageMetric::Apps => usage.apps = value,
            UsageMetric::EmailsPerDay => usage.emails_today = value,
            UsageMetric::BuildsPerDay => usage.builds_today = value,
            UsageMetric::UploadsPerHour => usage.uploads_this_hour = value,
        }
    }

    pub(super) fn generate_alerts(&self, metric: UsageMetric, percentage: f64) -> Vec<QuotaAlert> {
        self.alert_thresholds
            .iter()
            .filter(|&&threshold| percentage >= threshold)
            .map(|&threshold| QuotaAlert {
                metric,
                threshold,
                current_percentage: percentage,
                message: self.alert_message(metric, threshold, percentage),
            })
            .collect()
    }
}
