use super::{bind, VerbEndpoint};
use std::sync::OnceLock;

mod browser_media_endpoints;
mod links_endpoints;
mod office_endpoints;
mod office_review_endpoints;
mod task_deadline_endpoints;

static DATA: OnceLock<Vec<VerbEndpoint>> = OnceLock::new();

pub fn all() -> &'static [VerbEndpoint] {
    DATA.get_or_init(|| {
        // Order follows the historical split order.
        let mut v = Vec::with_capacity(
            office_endpoints::OFFICE_ENDPOINTS.len()
                + browser_media_endpoints::BROWSER_MEDIA_ENDPOINTS.len()
                + office_review_endpoints::OFFICE_REVIEW_ENDPOINTS.len()
                + links_endpoints::LINKS_ENDPOINTS.len()
                + task_deadline_endpoints::TASK_DEADLINE_ENDPOINTS.len(),
        );
        v.extend_from_slice(office_endpoints::OFFICE_ENDPOINTS);
        v.extend_from_slice(browser_media_endpoints::BROWSER_MEDIA_ENDPOINTS);
        v.extend_from_slice(office_review_endpoints::OFFICE_REVIEW_ENDPOINTS);
        v.extend_from_slice(links_endpoints::LINKS_ENDPOINTS);
        v.extend_from_slice(task_deadline_endpoints::TASK_DEADLINE_ENDPOINTS);
        v
    })
    .as_slice()
}
