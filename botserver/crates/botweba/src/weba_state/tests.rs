//! Tests for `WebaState` (#3078).

use super::*;
use crate::forms::{upsert_submission, FormSubmitRequest};

fn app(id: Uuid, slug: &str) -> WebApp {
    WebApp {
        id,
        name: "Test".to_string(),
        slug: slug.to_string(),
        description: None,
        template: WebAppTemplate::Blank,
        status: WebAppStatus::Draft,
        config: WebAppConfig::default(),
        branch_id: Uuid::nil(),
        org_id: Uuid::nil(),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    }
}

fn page(id: Uuid, app_id: Uuid, content: &str) -> WebAppPage {
    WebAppPage {
        id,
        app_id,
        path: "/".to_string(),
        title: "Home".to_string(),
        content: content.to_string(),
        layout: None,
        is_index: true,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    }
}

fn request() -> FormSubmitRequest {
    FormSubmitRequest {
        email: "Person@Example.com".to_string(),
        name: Some("Person".to_string()),
        message: None,
        fields: HashMap::new(),
        website: None,
        campaign: None,
    }
}

#[tokio::test]
async fn persists_and_reloads_from_file() {
    let directory = std::env::temp_dir().join(format!("weba-test-{}", Uuid::new_v4()));
    let branch = Uuid::new_v4();
    let state = WebaState::with_file_store(&directory, branch);
    let app_id = Uuid::new_v4();
    state.apps.write().await.insert(app_id, app(app_id, "site"));
    let page_id = Uuid::new_v4();
    state
        .pages
        .write()
        .await
        .insert(page_id, page(page_id, app_id, "v1"));
    state.persist().await;

    let reloaded = WebaState::with_file_store(&directory, branch);
    assert_eq!(reloaded.apps.read().await.len(), 1);
    assert_eq!(reloaded.pages.read().await.len(), 1);
    let _ = std::fs::remove_dir_all(directory);
}

#[tokio::test]
async fn branch_scoping_is_respected() {
    let directory = std::env::temp_dir().join(format!("weba-test-{}", Uuid::new_v4()));
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    let state = WebaState::with_file_store(&directory, first);
    let app_id = Uuid::new_v4();
    state
        .apps
        .write()
        .await
        .insert(app_id, app(app_id, "private"));
    state.persist().await;

    let other = WebaState::with_file_store(&directory, second);
    assert!(other.apps.read().await.is_empty());
    let _ = std::fs::remove_dir_all(directory);
}

#[tokio::test]
async fn publish_freezes_an_immutable_snapshot() {
    let state = WebaState::with_memory(Uuid::nil());
    let app_id = Uuid::new_v4();
    let page_id = Uuid::new_v4();
    state.apps.write().await.insert(app_id, app(app_id, "site"));
    state
        .pages
        .write()
        .await
        .insert(page_id, page(page_id, app_id, "published text"));

    let first = state
        .publish(app_id)
        .await
        .expect("publish creates a snapshot");
    assert_eq!(first.version, 1);
    state
        .pages
        .write()
        .await
        .get_mut(&page_id)
        .expect("page exists")
        .content = "draft edit".to_string();
    let live = state.live_site("site").await.expect("site is live");
    assert_eq!(live.pages[0].content, "published text");
    let second = state
        .publish(app_id)
        .await
        .expect("republish creates a new version");
    assert_eq!(second.version, 2);
}

#[tokio::test]
async fn unpublish_removes_the_live_snapshot() {
    let state = WebaState::with_memory(Uuid::nil());
    let app_id = Uuid::new_v4();
    state.apps.write().await.insert(app_id, app(app_id, "site"));
    assert!(state.publish(app_id).await.is_some());
    assert!(state.unpublish(app_id).await);
    assert!(state.live_site("site").await.is_none());
}

#[tokio::test]
async fn submissions_dedupe_by_email() {
    let state = WebaState::with_memory(Uuid::nil());
    let first = upsert_submission(None, Uuid::nil(), &request(), "site", None);
    state.record_submission(first.clone()).await;
    let updated = upsert_submission(Some(&first), Uuid::nil(), &request(), "site", None);
    state.record_submission(updated).await;
    assert_eq!(state.submissions.read().await.len(), 1);
}

/// #3078 — two sites of two different branches must each resolve to their
/// own tenant, so a captured lead is never written into the other branch.
#[tokio::test]
async fn each_published_site_owns_its_branch() {
    let process_branch = Uuid::new_v4();
    let state = WebaState::with_memory(process_branch);
    let first_branch = Uuid::new_v4();
    let second_branch = Uuid::new_v4();
    let first_id = Uuid::new_v4();
    let second_id = Uuid::new_v4();

    let mut first = app(first_id, "first");
    first.branch_id = first_branch;
    let mut second = app(second_id, "second");
    second.branch_id = second_branch;
    {
        let mut apps = state.apps.write().await;
        apps.insert(first_id, first);
        apps.insert(second_id, second);
    }
    state.publish(first_id).await.expect("first publishes");
    state.publish(second_id).await.expect("second publishes");

    let first_site = state.live_site("first").await.expect("first is live");
    let second_site = state.live_site("second").await.expect("second is live");
    let first_owner = state.site_owner(&first_site).await;
    let second_owner = state.site_owner(&second_site).await;

    assert_eq!(first_owner.branch_id, first_branch);
    assert_eq!(second_owner.branch_id, second_branch);
    assert_ne!(first_owner.branch_id, process_branch);
    assert_ne!(second_owner.branch_id, process_branch);
}

/// A visitor whose verified branch is not the site owner is refused, even
/// when the other branch has its own sites (#3078): the tenant rule is driven
/// by the site row, so no cross-tenant write can happen.
#[tokio::test]
async fn a_visitor_of_another_branch_cannot_write_to_the_site() {
    use crate::configure_routes::{resolve_form_branch, FormTenantError};

    let state = WebaState::with_memory(Uuid::new_v4());
    let site_branch = Uuid::new_v4();
    let other_branch = Uuid::new_v4();
    let app_id = Uuid::new_v4();
    let mut site_app = app(app_id, "guarded");
    site_app.branch_id = site_branch;
    state.apps.write().await.insert(app_id, site_app);
    state.publish(app_id).await.expect("site publishes");

    let site = state.live_site("guarded").await.expect("site is live");
    let owner = state.site_owner(&site).await;

    assert_eq!(resolve_form_branch(owner.branch_id, None), Ok(site_branch));
    assert_eq!(
        resolve_form_branch(owner.branch_id, Some(other_branch)),
        Err(FormTenantError::BranchMismatch)
    );
}

/// A site created before the owner column existed falls back to the store
/// branch, so its forms keep working instead of answering 409 forever.
#[tokio::test]
async fn a_legacy_site_uses_the_store_branch() {
    let process_branch = Uuid::new_v4();
    let state = WebaState::with_memory(process_branch);
    let app_id = Uuid::new_v4();
    state
        .apps
        .write()
        .await
        .insert(app_id, app(app_id, "legacy"));
    state.publish(app_id).await.expect("legacy publishes");

    let site = state.live_site("legacy").await.expect("legacy is live");
    assert_eq!(state.site_owner(&site).await.branch_id, process_branch);
}
