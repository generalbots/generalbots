//! Default content for a new site (#3078).
//!
//! A site used to be created with no page at all: publishing produced an empty
//! snapshot and `/render/{slug}` answered "Page not found", so a campaign could
//! never point at a hotsite and no form could ever capture a lead. Every site
//! now starts with an index page that posts to the public form endpoint, which
//! is what the campaign link and the XRM lead path expect.

use super::*;
use crate::escape::escape_html;

/// Placeholder replaced with the request's `utm_campaign` at render time.
pub const CAMPAIGN_PLACEHOLDER: &str = "{{campaign}}";

/// Index page for `app_id`, titled and headed with the site name.
#[must_use]
pub fn index_page(app_id: Uuid, slug: &str, name: &str) -> WebAppPage {
    let now = chrono::Utc::now();
    WebAppPage {
        id: Uuid::new_v4(),
        app_id,
        path: "/".to_string(),
        title: name.to_string(),
        content: index_content(slug, name),
        layout: None,
        is_index: true,
        created_at: now,
        updated_at: now,
    }
}

/// Lead-capture markup. It is plain HTML on purpose: the published document is
/// sandboxed with `connect-src 'none'`, so only a native form POST can reach the
/// capture endpoint (`/forms/:slug/submit-form`).
#[must_use]
pub fn index_content(slug: &str, name: &str) -> String {
    let action = format!("/forms/{}/submit-form", escape_html(slug));
    let heading = escape_html(name);
    let input = "width:100%;padding:0.55rem;border:1px solid #ccc;border-radius:4px";
    format!(
        r#"<main style="max-width:42rem;margin:0 auto;padding:3rem 1.5rem;font-family:system-ui,-apple-system,'Segoe UI',Roboto,sans-serif;color:#111;">
  <h1 style="font-size:2rem;margin:0 0 1rem;">{heading}</h1>
  <p style="margin:0 0 2rem;color:#555;">Tell us how to reach you and we will get back to you.</p>
  <form method="post" action="{action}" style="display:grid;gap:0.75rem;">
    <input type="hidden" name="campaign" value="{placeholder}">
    <input type="text" name="website" tabindex="-1" autocomplete="off" style="position:absolute;left:-9999px;" aria-hidden="true">
    <label>Name<input type="text" name="name" autocomplete="name" style="{input}"></label>
    <label>E-mail<input type="email" name="email" required autocomplete="email" style="{input}"></label>
    <label>Company<input type="text" name="company" autocomplete="organization" style="{input}"></label>
    <label>Message<textarea name="message" rows="4" style="{input}"></textarea></label>
    <button type="submit" style="justify-self:start;padding:0.6rem 1.4rem;cursor:pointer;">Send</button>
  </form>
</main>"#,
        placeholder = CAMPAIGN_PLACEHOLDER
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeded_page_posts_to_the_public_form_endpoint() {
        let page = index_page(Uuid::new_v4(), "day-16", "Day 16 <Campaign>");
        assert!(page.is_index);
        assert_eq!(page.path, "/");
        assert!(page
            .content
            .contains("action=\"/forms/day-16/submit-form\""));
        assert!(page.content.contains("name=\"email\""));
        assert!(page.content.contains(CAMPAIGN_PLACEHOLDER));
        // The site name is escaped, never injected as markup.
        assert!(page.content.contains("Day 16 &lt;Campaign&gt;"));
        assert!(!page.content.contains("<Campaign>"));
    }
}
