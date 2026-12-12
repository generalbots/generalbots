use super::*;
use crate::forms::normalize_email;
use crate::persistence::{
    CampaignClick, DbStore, FileStore, FormSubmission, MemoryStore, PublishedSite, WebaSnapshot,
    WebaStore,
};
use crate::weba_scope::{
    adopt_unscoped_snapshot, resolve_branch_from_db, resolve_site_owner, SiteOwner,
};
use std::path::PathBuf;

/// Runtime state plus its durable backing store (#2538).
///
/// The maps remain for cheap reads; every mutation is mirrored to the store so
/// a restart rebuilds them from the last snapshot.
pub struct WebaState {
    pub(crate) apps: RwLock<HashMap<Uuid, WebApp>>,
    pub(crate) pages: RwLock<HashMap<Uuid, WebAppPage>>,
    pub(crate) published: RwLock<HashMap<Uuid, PublishedSite>>,
    pub(crate) submissions: RwLock<Vec<FormSubmission>>,
    pub(crate) clicks: RwLock<Vec<CampaignClick>>,
    pub(crate) publish_counter: std::sync::atomic::AtomicI64,
    pub(crate) rate_limiter: crate::forms::RateLimiter,
    /// One async lock per `(site id, e-mail)`, so two simultaneous posts of the
    /// same form are serialized instead of both creating a XRM lead (#3078).
    pub(crate) submission_locks: std::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    pub(crate) branch_id: Uuid,
    store: Arc<dyn WebaStore>,
    save_lock: tokio::sync::Mutex<()>,
}

impl WebaState {
    /// Production constructor. Picks the most durable store available from the
    /// environment and reloads the branch snapshot before the first request.
    #[must_use]
    pub fn new() -> Self {
        // #3078 — a nil store cannot own a form: `resolve_form_branch` rejects
        // it, so every published form answered 409 `site_not_bound`. Resolve
        // the branch of the snapshot store from the environment, then from the
        // default bot, and say so once at boot when neither exists. Sites carry
        // their own owner ([`SiteOwner`]); this branch is only the store's.
        let mut branch_id = branch_from_environment();
        if branch_id.is_nil() {
            branch_id = resolve_branch_from_db().unwrap_or_else(Uuid::nil);
        }
        if branch_id.is_nil() {
            log::error!(
                "WEBA has no owning branch: set WEBA_BRANCH_ID or create a default bot; \
                 published forms will refuse submissions until then"
            );
        }
        if let Some(store) = DbStore::try_default() {
            let store: Arc<dyn WebaStore> = Arc::new(store);
            adopt_unscoped_snapshot(store.as_ref(), branch_id);
            return Self::with_store(store, branch_id);
        }
        if let Some(directory) = std::env::var_os("WEBA_SNAPSHOT_DIR") {
            return Self::with_store(
                Arc::new(FileStore::new(PathBuf::from(directory))),
                branch_id,
            );
        }
        Self::with_store(Arc::new(MemoryStore::default()), branch_id)
    }

    /// Builds state around an explicit store and immediately reloads it.
    ///
    /// Loading happens synchronously before the locks exist, so boot never
    /// needs to nest a Tokio runtime inside the server's runtime.
    #[must_use]
    pub fn with_store(store: Arc<dyn WebaStore>, branch_id: Uuid) -> Self {
        let snapshot = match store.load(branch_id) {
            Ok(Some(snapshot)) => snapshot,
            Ok(None) => WebaSnapshot::default(),
            Err(error) => {
                log::error!("WEBA reload failed for branch {branch_id}: {error}");
                WebaSnapshot::default()
            }
        };
        let counter = snapshot.publish_counter;
        let apps = snapshot.apps.into_iter().map(|app| (app.id, app)).collect();
        let pages = snapshot
            .pages
            .into_iter()
            .map(|page| (page.id, page))
            .collect();
        let published = snapshot
            .published
            .into_iter()
            .map(|site| (site.app_id, site))
            .collect();
        Self {
            apps: RwLock::new(apps),
            pages: RwLock::new(pages),
            published: RwLock::new(published),
            submissions: RwLock::new(snapshot.submissions),
            clicks: RwLock::new(snapshot.clicks),
            publish_counter: std::sync::atomic::AtomicI64::new(counter),
            rate_limiter: crate::forms::RateLimiter::new(5, 1.0 / 60.0),
            submission_locks: std::sync::Mutex::new(HashMap::new()),
            branch_id,
            store,
            save_lock: tokio::sync::Mutex::new(()),
        }
    }

    /// Convenience constructor used by unit tests: no durability.
    #[must_use]
    pub fn with_memory(branch_id: Uuid) -> Self {
        Self::with_store(Arc::new(MemoryStore::default()), branch_id)
    }

    /// File-backed constructor used by reload-on-boot tests and desktop mode.
    #[must_use]
    pub fn with_file_store(directory: impl Into<PathBuf>, branch_id: Uuid) -> Self {
        Self::with_store(Arc::new(FileStore::new(directory)), branch_id)
    }

    /// Replaces every in-memory map with the latest durable snapshot.
    /// Boot uses the synchronous load in [`Self::with_store`]; this explicit
    /// form is available for hot reloads and tests.
    pub async fn reload(&self) {
        let snapshot = match self.store.load(self.branch_id) {
            Ok(Some(snapshot)) => snapshot,
            Ok(None) => return,
            Err(error) => {
                log::error!("WEBA reload failed for branch {}: {error}", self.branch_id);
                return;
            }
        };
        let mut apps = self.apps.write().await;
        apps.clear();
        for app in snapshot.apps {
            apps.insert(app.id, app);
        }
        let mut pages = self.pages.write().await;
        pages.clear();
        for page in snapshot.pages {
            pages.insert(page.id, page);
        }
        let mut published = self.published.write().await;
        published.clear();
        for site in snapshot.published {
            published.insert(site.app_id, site);
        }
        let mut submissions = self.submissions.write().await;
        *submissions = snapshot.submissions;
        let mut clicks = self.clicks.write().await;
        *clicks = snapshot.clicks;
        self.publish_counter.store(
            snapshot.publish_counter,
            std::sync::atomic::Ordering::SeqCst,
        );
    }

    fn current_snapshot(&self) -> impl std::future::Future<Output = WebaSnapshot> + '_ {
        async move {
            let apps = self.apps.read().await;
            let pages = self.pages.read().await;
            let published = self.published.read().await;
            let submissions = self.submissions.read().await;
            let clicks = self.clicks.read().await;
            WebaSnapshot {
                apps: apps.values().cloned().collect(),
                pages: pages.values().cloned().collect(),
                published: published.values().cloned().collect(),
                submissions: submissions.clone(),
                clicks: clicks.clone(),
                publish_counter: self
                    .publish_counter
                    .load(std::sync::atomic::Ordering::SeqCst),
            }
        }
    }

    /// Records a campaign click on a published page. `persist` is called after
    /// the guard is dropped: it takes read locks on the same collection.
    pub async fn record_click(&self, click: CampaignClick) {
        self.clicks.write().await.push(click);
        self.persist().await;
    }

    /// Writes the whole branch state as one atomic snapshot.
    pub async fn persist(&self) {
        let _guard = self.save_lock.lock().await;
        let snapshot = self.current_snapshot().await;
        if let Err(error) = self.store.save(self.branch_id, &snapshot) {
            log::error!("WEBA persist failed for branch {}: {error}", self.branch_id);
        }
    }

    /// Freezes the current draft pages into an immutable version and flips the
    /// app to published. Repeated publishes create new versions; drafts never
    /// mutate an already published snapshot.
    pub async fn publish(&self, app_id: Uuid) -> Option<PublishedSite> {
        let version = self
            .publish_counter
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        let (slug, name, branch_id, org_id) = {
            let apps = self.apps.read().await;
            let app = apps.get(&app_id)?;
            (
                app.slug.clone(),
                app.name.clone(),
                app.branch_id,
                app.org_id,
            )
        };
        let pages = {
            let pages = self.pages.read().await;
            pages
                .values()
                .filter(|page| page.app_id == app_id)
                .cloned()
                .collect::<Vec<_>>()
        };
        let site = PublishedSite {
            app_id,
            slug,
            name,
            version,
            published_at: chrono::Utc::now(),
            pages,
            branch_id,
            org_id,
        };
        self.published.write().await.insert(app_id, site.clone());
        if let Some(app) = self.apps.write().await.get_mut(&app_id) {
            app.status = WebAppStatus::Published;
            app.updated_at = chrono::Utc::now();
        }
        self.persist().await;
        Some(site)
    }

    /// Removes the live snapshot and returns the app to draft.
    pub async fn unpublish(&self, app_id: Uuid) -> bool {
        let removed = self.published.write().await.remove(&app_id).is_some();
        let mut apps = self.apps.write().await;
        if let Some(app) = apps.get_mut(&app_id) {
            app.status = WebAppStatus::Draft;
            app.updated_at = chrono::Utc::now();
        }
        drop(apps);
        if removed {
            self.persist().await;
        }
        removed
    }

    /// Returns the published snapshot for a slug, if its app is still live.
    /// The snapshot owns the slug, so renaming a draft cannot repoint a live URL.
    pub(crate) async fn live_site(&self, slug: &str) -> Option<PublishedSite> {
        let site = {
            let published = self.published.read().await;
            published.values().find(|site| site.slug == slug).cloned()?
        };
        let live = self
            .apps
            .read()
            .await
            .get(&site.app_id)
            .is_some_and(|app| matches!(app.status, WebAppStatus::Published));
        if live {
            Some(site)
        } else {
            None
        }
    }

    /// Tenant that owns a published site (#3078).
    ///
    /// Resolved from the site row itself — never from the process-wide default
    /// bot. The published snapshot is consulted for sites created before the
    /// owner column existed; the store branch is the last resort.
    pub(crate) async fn site_owner(&self, site: &PublishedSite) -> SiteOwner {
        let app = self.apps.read().await.get(&site.app_id).cloned();
        let (app_branch, app_org) = match app {
            Some(app) => (app.branch_id, app.org_id),
            None => (Uuid::nil(), Uuid::nil()),
        };
        resolve_site_owner(
            app_branch,
            app_org,
            site.branch_id,
            site.org_id,
            self.branch_id,
        )
    }

    /// Adds or updates a submission, keyed by normalised e-mail within a slug.
    pub async fn record_submission(&self, submission: FormSubmission) {
        let mut submissions = self.submissions.write().await;
        let email = normalize_email(&submission.email);
        if let Some(existing) = submissions
            .iter_mut()
            .find(|item| item.slug == submission.slug && item.email == email)
        {
            *existing = submission;
        } else {
            submissions.push(submission);
        }
        drop(submissions);
        self.persist().await;
    }
}

impl Default for WebaState {
    fn default() -> Self {
        Self::new()
    }
}

fn branch_from_environment() -> Uuid {
    std::env::var("WEBA_BRANCH_ID")
        .ok()
        .and_then(|value| Uuid::parse_str(&value).ok())
        .unwrap_or_else(Uuid::nil)
}

#[cfg(test)]
mod tests;
