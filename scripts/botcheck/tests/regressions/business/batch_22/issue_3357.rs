use crate::business::batch_22::folder_root::helpers::{has, lacks, suite};

fn assert_phone_breakpoint(relative_path: &str, query: &str) {
    let css = suite(relative_path);
    has(&css, "#3357", &format!("{relative_path} tags issue"));
    has(&css, query, &format!("{relative_path} keeps phone breakpoint"));
    has(
        &css,
        "min-height: 44px",
        &format!("{relative_path} keeps 44px touch targets"),
    );
}

#[test]
fn issue_3357_phone_layouts_and_touch_targets() {
    assert_phone_breakpoint("admin/admin-states-responsive.css", "@media (max-width: 480px)");
    assert_phone_breakpoint("people/people-layout.css", "@media (max-width: 480px)");
    assert_phone_breakpoint("people/people-detail-forms.css", "@media (max-width: 480px)");
    assert_phone_breakpoint("hr/hr.css", "@media (max-width: 480px)");
    assert_phone_breakpoint("xrm/xrm-detail-forms.css", "@media (max-width: 480px)");
    assert_phone_breakpoint("vault/vault.css", "@media (max-width: 600px)");

    let xrm = suite("xrm/xrm-workspace.css");
    has(&xrm, "#3357", "XRM workspace tags issue");
    has(
        &xrm,
        "@container xrm (max-width: 480px)",
        "XRM workspace keeps phone container query",
    );
    has(&xrm, "min-height: 44px", "XRM workspace keeps touch targets");

    let admin = suite("admin/admin-states-responsive.css");
    has(
        &admin,
        "left: calc(-1 * min(280px, 86vw))",
        "closed admin drawer is fully off-screen",
    );
}

#[test]
fn issue_3357_rbac_denials_are_visible_and_actionable() {
    let roles_css = suite("admin/roles-inline.css");
    has(&roles_css, ".rbac-denied", "roles page styles denial region");
    has(
        &roles_css,
        ".rbac-denied[hidden] { display: none; }",
        "roles denial respects hidden attribute",
    );

    let roles_html = suite("admin/roles.html");
    has(&roles_html, "id=\"rbac-denied\"", "roles page exposes denial region");
    has(&roles_html, "role=\"alert\"", "roles denial is announced");
    has(
        &roles_html,
        "aria-live=\"assertive\"",
        "roles denial uses assertive live updates",
    );
    has(
        &roles_html,
        "event.detail.successful",
        "denied create-role request does not close/reset form",
    );

    let roles_js = suite("admin/modals/04_roles.js");
    has(&roles_js, "admin-rbac-denied", "roles denial explains missing permission");
    has(
        &roles_js,
        "admin-rbac-signin",
        "expired session asks the user to sign in again",
    );
    has(&roles_js, "function showDenied(", "roles denial has one render path");
    has(&roles_js, "htmx:responseError", "initial HTMX loads surface denials");
    has(&roles_js, "403", "roles denial covers 403 responses");
    has(
        &roles_js,
        "function clearDenied(",
        "successful RBAC call clears stale denial",
    );
    has(
        &roles_js,
        "htmx:afterRequest",
        "successful HTMX calls clear stale denial",
    );

    let org_js = suite("admin/organization-switcher-inline.js");
    has(&org_js, "admin-org-denied", "organization list denial is explained");
    has(
        &org_js,
        "admin-org-create-denied",
        "organization create denial is explained",
    );
    has(
        &org_js,
        "response.status === 403 || response.status === 401",
        "organization actions branch on 401/403",
    );

    let org_css = suite("admin/organization-switcher-inline.css");
    has(&org_css, ".org-status", "organization denials have inline status");
    has(
        &org_css,
        ".org-status:empty { display: none; }",
        "organization status collapses when empty",
    );
}

#[test]
fn issue_3357_contextual_chat_only_writes_reviewed_draft() {
    let entity_chat = suite("js/entity-chat.js");
    has(&entity_chat, "Nothing is sent", "contextual Chat says draft is not sent");
    has(
        &entity_chat,
        "dispatchEvent(new Event(\"input\"",
        "contextual Chat only updates composer",
    );
    lacks(&entity_chat, "sendMessage(", "contextual Chat never calls sendMessage");
    lacks(&entity_chat, ".send(", "contextual Chat never calls transport send");
    lacks(
        &entity_chat,
        "requestSubmit(",
        "contextual Chat never submits the composer",
    );

    let ask_about = suite("chat/chat-ask-about.js");
    has(
        &ask_about,
        "nothing is sent automatically",
        "Chat remember/reply documents no-autosend rule",
    );
    lacks(
        &ask_about,
        "sendMessage(",
        "Chat remember/reply does not send automatically",
    );
    lacks(&ask_about, ".send(", "Chat remember/reply does not use transport send");
}

#[test]
fn issue_3357_people_and_hr_keep_ambiguous_imports_visible() {
    let people_io = suite("people/modules/people-io.js");
    has(&people_io, "people-import-review", "People importer exposes review list");
    has(
        &people_io,
        "state.importReview = review",
        "People importer keeps unreviewed rows",
    );
    has(
        &people_io,
        "import-review-row",
        "People importer renders each row with its line",
    );
    lacks(
        &people_io,
        "rows.slice(0, 20)",
        "People review does not hide rows after 20",
    );
    has(
        &suite("people/people-detail-forms.css"),
        "max-height: 40vh",
        "People review list scrolls instead of growing page",
    );

    let candidates = suite("hr/modules/04_candidates.js");
    has(&candidates, "hr_candidate_reviews", "HR review decisions are persisted");
    has(
        &candidates,
        "hr-review-state-advance",
        "HR review offers an advance decision",
    );
    has(
        &candidates,
        "hr-review-state-unrelated",
        "HR review can mark a row unrelated",
    );
    has(
        &candidates,
        "hr-review-reason-required",
        "HR review records a reason",
    );
    has(&candidates, "data-hr-reason", "HR review binds the reason field");
}
