//! Capture lookups and site teardown for the WebA snapshot (#3078).
//!
//! Kept apart from the publish/reload core so each file owns one responsibility:
//! the site owner verifies what a public form captured, a resubmit reuses it,
//! and deleting the site deletes its records.

use super::*;
use tokio::sync::OwnedMutexGuard;

impl WebaState {
    /// Serializes the whole capture sequence for one visitor (`site_id` + e-mail).
    ///
    /// Reading "is this submission already synced?" and writing the XRM lead
    /// used to be two separate steps: a double click (or a browser retry) ran
    /// both requests with `xrm_synced == false` and created two contacts/leads
    /// (#3078). Holding this claim from the lookup until the synced flag is
    /// stored makes the second request see the first one's result. The claim is
    /// per site and visitor, so unrelated visitors (or sites of other branches)
    /// never queue behind each other.
    pub async fn claim_submission(&self, site_id: Uuid, email: &str) -> OwnedMutexGuard<()> {
        let key = format!("{}|{}", site_id, normalize_email(email));
        let lock = {
            let mut locks = match self.submission_locks.lock() {
                Ok(locks) => locks,
                // A panic while holding the map lock cannot corrupt the
                // per-visitor locks; recover the map instead of failing.
                Err(poisoned) => poisoned.into_inner(),
            };
            // Drop entries nobody is waiting on, so distinct visitors cannot
            // grow this map without bound.
            locks.retain(|_, value| Arc::strong_count(value) > 1);
            let entry = locks
                .entry(key)
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())));
            Arc::clone(entry)
        };
        lock.lock_owned().await
    }

    /// Latest stored submission for `slug` + `email`, used to make a resubmit
    /// idempotent instead of creating a second XRM lead (#3078).
    pub async fn submission(&self, slug: &str, email: &str) -> Option<FormSubmission> {
        let email = normalize_email(email);
        self.submissions
            .read()
            .await
            .iter()
            .find(|item| item.slug == slug && item.email == email)
            .cloned()
    }

    /// Marks the stored submission as written to the XRM and persists it.
    pub async fn mark_submission_synced(&self, id: Uuid) {
        let mut found = false;
        {
            let mut submissions = self.submissions.write().await;
            if let Some(item) = submissions.iter_mut().find(|item| item.id == id) {
                item.xrm_synced = true;
                found = true;
            }
        }
        if found {
            self.persist().await;
        }
    }

    /// Records the campaign attribution result on the stored submission
    /// (#3078). An attribution is never downgraded: a later failed retry keeps
    /// the earlier success and only reports the new error while `attributed`
    /// stays true.
    pub async fn mark_submission_attribution(
        &self,
        id: Uuid,
        attributed: bool,
        error: Option<String>,
    ) {
        let mut found = false;
        {
            let mut submissions = self.submissions.write().await;
            if let Some(item) = submissions.iter_mut().find(|item| item.id == id) {
                item.attributed = item.attributed || attributed;
                item.attribution_error = if item.attributed { None } else { error };
                found = true;
            }
        }
        if found {
            self.persist().await;
        }
    }

    /// Removes every record that belongs to a deleted site so orphaned
    /// submissions and clicks cannot outlive the page (#3078).
    pub async fn forget_site(&self, app_id: Uuid) -> bool {
        let removed = self.apps.write().await.remove(&app_id).is_some();
        self.pages
            .write()
            .await
            .retain(|_, page| page.app_id != app_id);
        self.published.write().await.remove(&app_id);
        self.submissions
            .write()
            .await
            .retain(|item| item.site_id != app_id);
        self.clicks
            .write()
            .await
            .retain(|click| click.app_id != app_id);
        if removed {
            self.persist().await;
        }
        removed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::{upsert_submission, FormSubmitRequest};

    fn request() -> FormSubmitRequest {
        FormSubmitRequest {
            email: "Person@Example.com".to_string(),
            name: Some("Person".to_string()),
            message: None,
            fields: HashMap::new(),
            website: None,
            campaign: Some("day-16".to_string()),
        }
    }

    #[tokio::test]
    async fn finds_a_submission_by_site_and_email() {
        let state = WebaState::with_memory(Uuid::nil());
        let app_id = Uuid::new_v4();
        let submission = upsert_submission(None, app_id, &request(), "site", Some("day-16"));
        state.record_submission(submission).await;
        let found = state.submission("site", "person@example.com").await;
        assert_eq!(
            found.and_then(|item| item.campaign_id),
            Some("day-16".to_string())
        );
        assert!(state
            .submission("site", "other@example.com")
            .await
            .is_none());
    }

    #[tokio::test]
    async fn marking_a_submission_synced_survives_a_reload() {
        let directory = std::env::temp_dir().join(format!("weba-test-{}", Uuid::new_v4()));
        let branch = Uuid::new_v4();
        let state = WebaState::with_file_store(&directory, branch);
        let app_id = Uuid::new_v4();
        let submission = upsert_submission(None, app_id, &request(), "site", None);
        let id = submission.id;
        state.record_submission(submission).await;
        state.mark_submission_synced(id).await;

        let reloaded = WebaState::with_file_store(&directory, branch);
        let stored = reloaded.submission("site", "person@example.com").await;
        assert!(stored.is_some_and(|item| item.xrm_synced));
        let _ = std::fs::remove_dir_all(directory);
    }

    /// Two simultaneous posts of the same form must produce exactly one XRM
    /// write. Before the per-visitor claim, both tasks read
    /// `xrm_synced == false`, both ran `sync_crm` and both inserted a lead
    /// (#3078). The `yield_now` widens exactly the window a duplicate used.
    #[tokio::test]
    async fn concurrent_posts_write_the_xrm_once() {
        let state = Arc::new(WebaState::with_memory(Uuid::new_v4()));
        let site_id = Uuid::new_v4();
        let writes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut tasks = Vec::new();
        for _ in 0..2 {
            let state = Arc::clone(&state);
            let writes = Arc::clone(&writes);
            tasks.push(tokio::spawn(async move {
                let request = request();
                // Same critical section as `form_endpoints::submit_form_inner`.
                let claim = state.claim_submission(site_id, &request.email).await;
                let existing = state.submission("site", &request.email).await;
                let already_synced = existing.as_ref().is_some_and(|item| item.xrm_synced);
                let submission =
                    upsert_submission(existing.as_ref(), site_id, &request, "site", None);
                let id = submission.id;
                state.record_submission(submission).await;
                if !already_synced {
                    tokio::task::yield_now().await;
                    writes.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    state.mark_submission_synced(id).await;
                }
                drop(claim);
            }));
        }
        for task in tasks {
            task.await.expect("capture task joins");
        }

        assert_eq!(writes.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(state.submissions.read().await.len(), 1);
        assert!(state
            .submission("site", "person@example.com")
            .await
            .is_some_and(|item| item.xrm_synced));
    }

    #[tokio::test]
    async fn forgetting_a_site_drops_its_submissions_and_clicks() {
        let state = WebaState::with_memory(Uuid::nil());
        let app_id = Uuid::new_v4();
        let now = chrono::Utc::now();
        state.apps.write().await.insert(
            app_id,
            WebApp {
                id: app_id,
                name: "Site".to_string(),
                slug: "site".to_string(),
                description: None,
                template: WebAppTemplate::Blank,
                status: WebAppStatus::Published,
                config: WebAppConfig::default(),
                branch_id: Uuid::nil(),
                org_id: Uuid::nil(),
                created_at: now,
                updated_at: now,
            },
        );
        let submission = upsert_submission(None, app_id, &request(), "site", None);
        state.record_submission(submission).await;
        state
            .record_click(crate::persistence::CampaignClick {
                app_id,
                slug: "site".to_string(),
                campaign_id: "day-16".to_string(),
                path: "/".to_string(),
                clicked_at: chrono::Utc::now(),
            })
            .await;

        assert!(state.forget_site(app_id).await);
        assert!(state.submissions.read().await.is_empty());
        assert!(state.clicks.read().await.is_empty());
        assert!(!state.forget_site(app_id).await);
    }
}
