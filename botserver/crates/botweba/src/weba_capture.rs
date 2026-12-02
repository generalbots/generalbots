//! Capture lookups and site teardown for the WebA snapshot (#3078).
//!
//! Kept apart from the publish/reload core so each file owns one responsibility:
//! the site owner verifies what a public form captured, a resubmit reuses it,
//! and deleting the site deletes its records.

use super::*;

impl WebaState {
    /// Latest stored submission for `slug` + `email`, used to make a resubmit
    /// idempotent instead of creating a second CRM lead (#3078).
    pub async fn submission(&self, slug: &str, email: &str) -> Option<FormSubmission> {
        let email = normalize_email(email);
        self.submissions
            .read()
            .await
            .iter()
            .find(|item| item.slug == slug && item.email == email)
            .cloned()
    }

    /// Marks the stored submission as written to the CRM and persists it.
    pub async fn mark_submission_synced(&self, id: Uuid) {
        let mut found = false;
        {
            let mut submissions = self.submissions.write().await;
            if let Some(item) = submissions.iter_mut().find(|item| item.id == id) {
                item.crm_synced = true;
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
        self.pages.write().await.retain(|_, page| page.app_id != app_id);
        self.published.write().await.remove(&app_id);
        self.submissions
            .write()
            .await
            .retain(|item| item.site_id != app_id);
        self.clicks.write().await.retain(|click| click.app_id != app_id);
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
        assert!(state.submission("site", "other@example.com").await.is_none());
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
        assert!(stored.is_some_and(|item| item.crm_synced));
        let _ = std::fs::remove_dir_all(directory);
    }

    #[tokio::test]
    async fn forgetting_a_site_drops_its_submissions_and_clicks() {
        let state = WebaState::with_memory(Uuid::nil());
        let app_id = Uuid::new_v4();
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
