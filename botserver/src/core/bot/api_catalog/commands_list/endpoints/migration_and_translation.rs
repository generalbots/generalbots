use super::super::ApiEndpoint;

pub(super) static MIGRATION_AND_TRANSLATION: &[ApiEndpoint] = &[
    // Migration import from an external assistant export bundle (#3092/#3104).
    // The two writes are admin-only: they add skills, memories and files to a
    // bot, the same class as a schema or a connector change. The reads stay
    // open so a regular session can still list what was imported.
    ApiEndpoint {
        method: "POST",
        path: "/api/migration/import",
        summary: "Upload an export bundle and answer its dry-run import plan (bot_id, bundle_base64, filename); admin-only",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/migration/import/:import_id/apply",
        summary: "Apply a dry-run plan and write the imported items (import_id); admin-only, idempotent",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/migration/import/:import_id/report",
        summary: "Download the verification report of one import as JSON (import_id)",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/migration/import/:import_id/audit",
        summary: "Every audit event of one import, oldest first (import_id)",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/migration/imports",
        summary: "This workspace's import history, newest first (bot_id)",
    },
    // Translation workspace (#3096/#3104): every route is scoped to the caller
    // that owns the drafts, glossaries and budget, so none of them is
    // admin-only.
    ApiEndpoint {
        method: "GET",
        path: "/api/translation/strategies",
        summary: "The translation strategies and target languages the workspace offers",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/translation/detect",
        summary: "Name the language of a text (text); answers language, label, confidence",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/translation/jobs",
        summary: "List the caller's translation drafts, most recently touched first (limit)",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/translation/jobs",
        summary: "Create a draft from a document or a chat turn (title, text, target_language, strategy, glossary_ids)",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/translation/jobs/:job_id",
        summary: "Read one draft with its segments and per-segment glossary hits",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/translation/jobs/:job_id/translate",
        summary: "Translate every pending segment with the draft's glossaries (overrides, max_cost_micro); answers cost, latency and glossary hits",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/translation/jobs/:job_id/approve",
        summary: "Approve a draft into a numbered version that stays restorable (note)",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/translation/jobs/:job_id/versions",
        summary: "List the approved versions of one draft",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/translation/jobs/:job_id/versions/:version",
        summary: "Read one approved version with its segments",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/translation/jobs/:job_id/versions/:version/restore",
        summary: "Load an earlier version back into the workspace as a new version",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/translation/jobs/:job_id/stream",
        summary: "Stream one translation run as server-sent events, segment by segment",
    },
    ApiEndpoint {
        method: "PATCH",
        path: "/api/translation/segments/:segment_id",
        summary: "Save a reviewer's edit of one segment (target); the glossary pass runs again on the edited text",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/translation/glossaries",
        summary: "List the caller's glossaries with their terms",
    },
    ApiEndpoint {
        method: "POST",
        path: "/api/translation/glossaries",
        summary: "Create a glossary (name, description, terms)",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/translation/glossaries/:glossary_id",
        summary: "Read one glossary with its terms",
    },
    ApiEndpoint {
        method: "GET",
        path: "/api/translation/budget",
        summary: "The caller's translation budget: cap, today's spend and what is left",
    },
];
