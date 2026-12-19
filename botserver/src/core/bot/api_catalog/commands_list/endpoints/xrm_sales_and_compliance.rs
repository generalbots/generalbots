use super::super::ApiEndpoint;

pub(super) static XRM_SALES_AND_COMPLIANCE: &[ApiEndpoint] = &[
        ApiEndpoint {
            method: "GET",
            path: "/api/bots/:bot_id/integration-connections/:connection_id/events",
            summary: "List the sanitized audit event trail of an integration connection",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/bots/:bot_id/integration-actions/invoke",
            summary: "Execute an implemented provider action (provider, action, params); credentials load from Vault and never return",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/apps/integrations/context",
            summary: "Resolve the default active bot id, name and integration-connections base URL for suite apps",
        },
        // Conversation autotasks (#1613): work that outlives the chat turn
        ApiEndpoint {
            method: "GET",
            path: "/api/conversations/:conversation_id/autotasks",
            summary: "List the cron/systemd jobs a conversation owns, with live status, schedule and next run",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/conversations/:conversation_id/autotasks",
            summary: "Create a conversation autotask (title, schedule, command, kind=cron|systemd); installs a cron entry or systemd unit in the agent workspace",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/conversation-autotasks/:id/cancel",
            summary: "Stop a conversation autotask: removes the cron entry or disables the systemd unit and marks the row stopped",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/conversation-autotasks",
            summary: "List all conversation cron/systemd jobs owned by the current user, across conversations",
        },
        ApiEndpoint {
            method: "DELETE",
            path: "/api/conversation-autotasks/:id",
            summary: "Delete a conversation autotask: removes the workspace entry and deletes the row",
        },
        // File version history (GB7-14)
        ApiEndpoint {
            method: "POST",
            path: "/api/files/versions/list",
            summary: "List stored revisions of a Drive file (path, bucket, scope); every overwrite keeps the previous revision",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/files/versions/restore",
            summary: "Restore a Drive file revision by version key; the current content is snapshotted first",
        },
        // Computer use (GB7-19/GB7-20): proposal -> consent -> execution
        ApiEndpoint {
            method: "POST",
            path: "/api/computer/actions",
            summary: "Propose a browser or terminal action for a conversation (session_id, kind, action); the suite asks the user for consent",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/computer/actions/pending",
            summary: "Poll the actions awaiting consent for a session (session_id, kind=browser|terminal)",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/computer/actions/:id",
            summary: "Read one computer-use action with the user's decision and its result",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/terminal/exec",
            summary: "Execute an approved terminal command inside the user's workspace container; requires approved=true and refuses destructive patterns",
        },
        // Learning / LMS
        ApiEndpoint {
            method: "GET",
            path: "/api/learn/courses",
            summary: "List published courses with filters (category, difficulty, search)",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/learn/courses",
            summary: "Create a course draft",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/learn/courses/:id/enroll",
            summary: "Enroll the current user in a course",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/learn/progress",
            summary: "Current user learning progress and stats",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/learn/certifications",
            summary: "List certifications earned by the current user",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/learn/leaderboard",
            summary: "Leaderboard of learners by XP",
        },
        // Sales / XRM pipeline — #2540: one canonical prefix. The old
        // /api/sales/* aliases are 410 tombstones and are not advertised.
        ApiEndpoint {
            method: "GET",
            path: "/api/xrm/deals",
            summary: "List XRM deals with stage, value, probability and owner",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/xrm/deals",
            summary: "Create a XRM deal (title, value, stage, expected close date)",
        },
        ApiEndpoint {
            method: "PUT",
            path: "/api/xrm/deals/:id",
            summary: "Update a XRM deal (stage moves, value, probability, notes)",
        },
        ApiEndpoint {
            method: "DELETE",
            path: "/api/xrm/deals/:id",
            summary: "Delete a XRM deal",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/xrm/contacts",
            summary: "List XRM contacts available for deals",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/xrm/activities",
            summary: "List recent XRM activities (calls, emails, meetings)",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/xrm/pipeline",
            summary: "Pipeline funnel summary grouped by stage with weighted value",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/xrm/stats",
            summary: "Branch-scoped XRM totals from real rows: contacts, accounts, open leads and opportunities, pipeline value, won this month (count and value), average open deal, conversion rate and per-metric currency groups",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/xrm/quotes",
            summary: "List XRM quotes (former /api/sales/quotes)",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/xrm/orders",
            summary: "List XRM orders (former /api/sales/orders)",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/xrm/quotes",
            summary: "Create a quote from a deal (deal_id, product_id, amount, currency) — amount/currency/tax inherit from the product or deal",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/xrm/orders",
            summary: "Create an order from a deal (deal_id, product_id, total, currency) — total/currency/tax inherit from the product or deal",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/xrm/quotes/:id/approve",
            summary: "Approve a quote and raise one billing invoice for its deal (idempotent; 409 when the deal is already invoiced for another amount)",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/xrm/orders/:id/approve",
            summary: "Approve an order and raise one billing invoice for its deal (idempotent; 409 when the deal is already invoiced for another amount)",
        },
        // Marketing campaigns, lists and templates
        ApiEndpoint {
            method: "GET",
            path: "/api/xrm/campaigns",
            summary: "List marketing campaigns across channels",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/xrm/campaigns",
            summary: "Create a marketing campaign (name, channel, content template)",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/xrm/campaigns/:id/send",
            summary: "Send a campaign to its recipient list",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/xrm/lists",
            summary: "List audience lists with member counts",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/xrm/lists",
            summary: "Create an audience list (name, type, segment query)",
        },
        ApiEndpoint {
            method: "DELETE",
            path: "/api/xrm/lists/:id",
            summary: "Delete an audience list",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/xrm/templates",
            summary: "List channel templates (email, WhatsApp, social, SMS)",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/xrm/templates/:id/impact",
            summary: "List scheduled messages a template edit would affect",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/xrm/templates",
            summary: "Create a channel template with variables",
        },
        ApiEndpoint {
            method: "DELETE",
            path: "/api/xrm/templates/:id",
            summary: "Delete a channel template",
        },
        // VDI / remote desktop
        ApiEndpoint {
            method: "GET",
            path: "/api/desktop/connections",
            summary: "List active and saved remote desktop (VNC/RDP) connections for the user",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/desktop/connect",
            summary: "Register a remote desktop connection (VNC or RDP, credentials vaulted)",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/desktop/connections/kill",
            summary: "Terminate all active desktop sessions for the current user",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/desktop/connections/:id",
            summary: "Get a single desktop connection by id",
        },
        ApiEndpoint {
            method: "DELETE",
            path: "/api/desktop/connections/:id",
            summary: "Delete a desktop connection and terminate its session",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/desktop/health/rdp",
            summary: "Probe an RDP endpoint (host, port) and confirm an RDP server is listening",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/desktop/health/tcp",
            summary: "Probe TCP reachability of a host and port",
        },
        // Compliance
        ApiEndpoint {
            method: "GET",
            path: "/api/compliance/frameworks",
            summary: "List compliance frameworks with control counts",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/compliance/frameworks",
            summary: "Create a compliance framework (LGPD, GDPR, SOC 2, ISO 27001, PCI-DSS, custom)",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/compliance/frameworks/:framework_id",
            summary: "Framework detail with controls, evidence and coverage",
        },
        ApiEndpoint {
            method: "PUT",
            path: "/api/compliance/frameworks/:framework_id",
            summary: "Update a compliance framework",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/compliance/frameworks/:framework_id/archive",
            summary: "Archive a compliance framework",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/compliance/frameworks/:framework_id/export.csv",
            summary: "Audit-ready compliance scorecard CSV export",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/compliance/frameworks/:framework_id/soa",
            summary: "ISO 27001 Statement of Applicability generated from the risk register",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/compliance/frameworks/:framework_id/soa.csv",
            summary: "Statement of Applicability CSV with documented/tested/operating evidence status",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/compliance/risks/register",
            summary: "Normalized ISO 27001 risk register with validation defects",
        },
        // ISO audit, management review, competence and handover (#3590 #3591)
        ApiEndpoint {
            method: "GET",
            path: "/api/compliance/iso/audits",
            summary: "List internal audits (admin)",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/compliance/iso/audits",
            summary: "Plan an internal audit with an independent auditor (admin)",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/compliance/iso/audits/:audit_id/complete",
            summary: "Complete an internal audit with a conclusion (admin or named auditor)",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/compliance/iso/reviews",
            summary: "List management reviews (admin)",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/compliance/iso/reviews",
            summary: "Schedule a management review with a chair (admin)",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/compliance/iso/reviews/:review_id/complete",
            summary: "Complete a management review with all ISO 9.3 inputs and decisions",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/compliance/iso/readiness",
            summary: "ISO readiness: overdue audits/reviews, open findings and unverified corrective actions (admin)",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/compliance/iso/competence/:user_id",
            summary: "Role-specific security competence from real RBAC roles and training records",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/compliance/iso/handover/check",
            summary: "Check a role handover: both people hold the role, are competent and completed every item",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/compliance/controls",
            summary: "Add a control to a compliance framework",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/compliance/evidence/attach",
            summary: "Attach drive evidence to a control",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/compliance/evidence/:evidence_id/approve",
            summary: "Approve attached evidence",
        },
        // KYC review of a XRM customer (#3080)
        ApiEndpoint {
            method: "GET",
            path: "/api/kyc/contacts/:contact_id",
            summary: "KYC pack of a XRM contact: risk score with its reasons, documents, cases and decision history",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/kyc/contacts/:contact_id/request",
            summary: "Open an identity/risk check for a XRM contact (admin) and log it on the contact timeline; never approves",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/kyc/verifications/:id/verify",
            summary: "Approve a KYC case (admin). Requires {\"confirmed\": true} for an explicit decision",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/kyc/verifications/:id/reject",
            summary: "Reject a KYC case (admin). Requires {\"confirmed\": true} and a reason",
        },
        ApiEndpoint {
            method: "GET",
            path: "/api/kyc/verifications/:id/decisions",
            summary: "Append-only decision trail of a KYC case (who, from/to status, reason, risk score)",
        },
        // Search / research
        ApiEndpoint {
            method: "GET",
            path: "/api/ui/search",
            summary: "Unified search across business entities",
        },
        ApiEndpoint {
            method: "POST",
            path: "/api/ui/research/web/search",
            summary: "Web search (DuckDuckGo)",
        },
];
