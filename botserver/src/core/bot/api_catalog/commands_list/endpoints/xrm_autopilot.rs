use super::super::ApiEndpoint;

/// #3330 — the deterministic XRM autopilot primitives.
///
/// Advertised so `api.find`/`api.exec` can discover the scan, handoff, task
/// queue, prompt and bounded-loop surface from chat; none of these routes
/// submits a form on its own.
pub(super) static XRM_AUTOPILOT: &[ApiEndpoint] = &[
    ApiEndpoint {
        method: "POST",
        path: "/api/xrm/forms/scan",
        summary: "Scan a form from a URL or inline html and return fields, vendor, fingerprint, required-fact gates and human-gate flags; never submits",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/xrm/forms/map",
        summary: "Map scanned fields to canonical profile keys using the label rules and learned tricks; never writes the profile",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/xrm/forms/handoff",
        summary: "Record a fill run plus a human_review task and Browser deep link; the autopilot never submits",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/xrm/forms/runs/:id/fill-plan",
        summary: "Concrete fill plan for a run with the submit policy decision; checkboxes and submission stay human",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/xrm/forms/runs/:id/execute",
        summary: "Return the execution contract for the visible Browser tab; submission is allowed only with an explicit human confirmation",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/xrm/forms/runs/:id/confirm",
        summary: "Record a human-confirmed outcome for a fill run and learn from the reviewed field map; the server never submits",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/xrm/forms/tricks",
        summary: "List learned form tricks with confidence, successes and failures for this branch",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/xrm/tasks",
        summary: "List the XRM task queue by type and status (hunt, form, human_review, submit, verify)",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/xrm/tasks/:id/claim",
        summary: "Claim an open XRM task and optionally record the visible Browser session id",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/xrm/tasks/:id/done",
        summary: "Mark an XRM task done with optional evidence",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/xrm/tasks/:id/block",
        summary: "Mark an XRM task blocked with the exact blocker and reason",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/xrm/profile",
        summary: "Read the canonical branch profile facts the autopilot uses for required-fact gates",
    },
    ApiEndpoint {
        method: "PUT",
        path: "/api/xrm/profile",
        summary: "Store canonical branch profile facts; values are never serialized back in a field map",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/xrm/autopilot/tick",
        summary: "Claim exactly one open form/hunt task for the autopilot without scanning it",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/xrm/autopilot/step",
        summary: "Advance one claimed task: scan, map with profile and tricks, then record a human handoff; never submits",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/xrm/autopilot/loop",
        summary: "Run the bounded claim-to-advance cycle (max_steps, default 5, cap 25); every task ends done or blocked",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/xrm/harvest",
        summary: "Write-free standalone harvest of publicly published e-mails and social links; login/CAPTCHA pages are handed to a human",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/xrm/hunt/dry-run",
        summary: "Classify a public page and return a reviewed harvest proposal without writing anything",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/xrm/hunt/apply",
        summary: "Apply a reviewed harvest proposal (confirm=true plus expected_proposal); the only hunt write path",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/xrm/prompts/:slug",
        summary: "Read the active versioned reviewer prompt for hunt, system or form",
    },
    ApiEndpoint {
        method: "PUT",
        path: "/api/xrm/prompts/:slug",
        summary: "Publish a new versioned reviewer prompt with optimistic version checking",
    },
];
