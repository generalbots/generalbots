//! Project planning draft and publication routes (#4287–#4293).

use crate::core::bot::api_catalog::ApiEndpoint;

#[rustfmt::skip]
pub(crate) const ROUTES: &[ApiEndpoint] = &[
    ApiEndpoint {
        method: "GET",
        path: "/api/project-planning/drafts",
        summary: "List editable Project planning drafts; nothing is committed",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/project-planning/drafts",
        summary: "Create an editable Project planning draft from a plain-language brief",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/project-planning/drafts/:draft_id",
        summary: "Read one editable Project planning draft with constraints, questions and schedule",
    },
    ApiEndpoint {
        method: "PUT",
        path: "/api/project-planning/drafts/:draft_id",
        summary: "Update editable Project planning draft constraints (dates, horizon, headcount, budget, calendar)",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/project-planning/drafts/:draft_id/cancel",
        summary: "Cancel an editable Project planning draft; committed project rows stay unchanged",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/project-planning/turn",
        summary: "Apply one typed Project planning operation or follow-up to a draft and return its draft id",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/project-planning/drafts/:draft_id/tasks/edit",
        summary: "Edit one task in a Project planning draft and recalculate the schedule",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/project-planning/drafts/:draft_id/allocate",
        summary: "Allocate roles and roster members in a Project planning draft",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/project-planning/drafts/:draft_id/level",
        summary: "Preview or apply resource leveling moves in a Project planning draft",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/project-planning/drafts/:draft_id/simulate-earlier",
        summary: "Simulate delivering a Project planning draft earlier",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/project-planning/drafts/:draft_id/question",
        summary: "Answer a read-only Project planning question without changing the draft",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/project-planning/drafts/:draft_id/publish",
        summary: "Publish an approved Project planning draft exactly once",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/project-planning/drafts/:draft_id/publish-preview",
        summary: "Preview publication impacts of the current Project planning draft revision",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/project-planning/drafts/:draft_id/publish-preview",
        summary: "Preview publication impacts of a Project planning draft without writing",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/project-planning/drafts/:draft_id/publish/downstream/retry",
        summary: "Retry failed downstream publication actions for an approved draft",
    },
];
