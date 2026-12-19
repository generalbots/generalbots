use super::*;
use std::sync::OnceLock;

/// The learning-loop commands land on the Settings Agent Skills card and may
/// focus one skill, so the `settings` app declares the `skill_id` key next to
/// its `section`. Only that app is extended; every other app keeps the table
/// it already declares (#3099).
static DEEP_LINK_PARAMS: OnceLock<Vec<(&'static str, &'static [DeepLinkParam])>> = OnceLock::new();

/// `settings` — the skill the Agent Skills card focuses.
const SKILLS_FOCUS_PARAM: DeepLinkParam = DeepLinkParam {
    key: "skill_id",
    description: "learned skill to focus, named by an accepted or rejected proposal",
    example: "close-monthly-books",
};

/// The growth-plan deep link opens the exact draft revision and period.
const GROWTH_PLAN_ID_PARAM: DeepLinkParam = DeepLinkParam {
    key: "plan_id",
    description: "growth plan draft id returned by goals.plan.draft",
    example: "plan-1",
};

const GROWTH_PLAN_REVISION_PARAM: DeepLinkParam = DeepLinkParam {
    key: "revision",
    description: "growth plan draft revision",
    example: "1",
};

const GROWTH_PLAN_PERIOD_PARAM: DeepLinkParam = DeepLinkParam {
    key: "period",
    description: "growth plan period key",
    example: "annual-2026",
};

const GROWTH_PLAN_BRANCH_PARAM: DeepLinkParam = DeepLinkParam {
    key: "branch_id",
    description: "growth plan branch scope kept stable across reloads",
    example: "123e4567-e89b-12d3-a456-426614174000",
};

const GROWTH_PLAN_DETAIL_UNIT_PARAM: DeepLinkParam = DeepLinkParam {
    key: "detail_unit",
    description: "optional department or unit used to filter the growth plan",
    example: "Marketing",
};

const GROWTH_PLAN_MODE_PARAM: DeepLinkParam = DeepLinkParam {
    key: "mode",
    description: "growth plan entry mode: manual or read-only",
    example: "manual",
};

/// The project planning deep link opens the exact editable schedule draft.
const PROJECT_DRAFT_ID_PARAM: DeepLinkParam = DeepLinkParam {
    key: "draft_id",
    description: "project planning draft id returned by project.planning.draft",
    example: "planning-draft-1",
};

/// Apps whose declared deep-link params are extended by this module, as
/// `(app_id, extra params)`. One entry today; the loop keeps the shape.
const EXTRA_DEEP_LINK_PARAMS: &[(&str, &[DeepLinkParam])] = &[
    ("settings", &[SKILLS_FOCUS_PARAM]),
    (
        "goals",
        &[
            GROWTH_PLAN_ID_PARAM,
            GROWTH_PLAN_REVISION_PARAM,
            GROWTH_PLAN_PERIOD_PARAM,
            GROWTH_PLAN_BRANCH_PARAM,
            GROWTH_PLAN_DETAIL_UNIT_PARAM,
            GROWTH_PLAN_MODE_PARAM,
        ],
    ),
    ("project", &[PROJECT_DRAFT_ID_PARAM]),
];

/// Deep-link params for an app id (empty when none are declared).
///
/// The tables from the app modules are merged once, at first use, into a single
/// lookup; the merged copy is leaked so the accessor keeps answering a
/// `'static` slice without allocating on every call.
pub fn deep_link_params_for_app(app_id: &str) -> &'static [DeepLinkParam] {
    DEEP_LINK_PARAMS
        .get_or_init(|| {
            let mut merged: Vec<(&'static str, &'static [DeepLinkParam])> =
                all_deep_links().copied().collect();
            for (app, extra) in EXTRA_DEEP_LINK_PARAMS {
                match merged.iter_mut().find(|(id, _)| id == app) {
                    Some(entry) => {
                        let mut params: Vec<DeepLinkParam> = entry.1.to_vec();
                        params.extend_from_slice(extra);
                        let leaked: &'static [DeepLinkParam] = Box::leak(params.into_boxed_slice());
                        entry.1 = leaked;
                    }
                    // An app the tables do not know yet still gets its params,
                    // so a declared key is never silently missing.
                    None => {
                        let leaked: &'static [DeepLinkParam] =
                            Box::leak(extra.to_vec().into_boxed_slice());
                        merged.push((app, leaked));
                    }
                }
            }
            merged
        })
        .iter()
        .find(|(id, _)| *id == app_id)
        .map(|(_, params)| *params)
        .unwrap_or(&[])
}
/// Every command across all applications.
pub static ALL_COMMANDS_CORE: &[AppCommand] = &[
    // ——— AI ———
    cmd("chat", "chat.resume", "Resume conversation", "Resume or start a chat with the assistant.", &[], None, false),
    cmd("vibe", "vibe.runs.list", "List assistant runs", "List generative assistant runs and workflows.", &[("limit", "optional max results")], Some("app://vibe?run_id={run_id?}"), false),
    cmd("vibe", "vibe.project.change", "Change a Vibe project", "Run an authenticated Vibe agent request against the referenced project workspace.", &[("project_id", "selected Vibe project UUID"), ("project_name", "selected project name"), ("intent", "requested code or project change")], None, false),
    cmd("research", "research.web.search", "Search the web", "Search the web (DuckDuckGo) for current facts, news or prices.", &[("query", "the search terms"), ("max_results", "optional 1-25")], Some("app://research?q={query?}"), false),
    cmd("research", "research.discover", "Deep research", "Performs deep research on a topic across web and knowledge bases.", &[("topic", "the topic")], None, false),
    cmd("video", "video.projects.list", "List video projects", "List AI video editing/generation projects.", &[], Some("app://video?project_id={project_id?}"), false),
    cmd("jukebox", "jukebox.generate", "Create a song", "Create a complete song or instrumental from a description, style and optional lyrics.", &[("description", "the song brief"), ("lyrics", "optional structured lyrics"), ("duration", "10-600 seconds")], Some("app://jukebox?job_id={job_id?}"), false),
    cmd("vision", "vision.analyze", "Analyze an image", "Run computer vision analysis on an image (labels, QR codes, description). Reply with the description in chat; link app://vision only with the real analysis id (image_id) returned by the call.", &[("image", "image url or key")], Some("app://vision?image_id={image_id?}"), false),
    cmd("learn", "learn.courses.list", "List courses", "List available learning courses and assessments.", &[], Some("app://learn?course_id={course_id?}"), false),
    // ——— Office ———
    cmd("mail", "mail.list", "List emails", "List emails from the unified inbox.", &[("folder", "optional folder"), ("limit", "optional")], Some("app://mail?message_id={message_id?}"), false),
    // #3083 — the chat `SEND MAIL` (and `SEND MAIL … USING`) surface. Without a
    // chat-executable entry the model answered "I don't have a SEND MAIL tool"
    // and tried to drive the Mail app instead. Sending through the same
    // authenticated user as the Mail app is not an admin-only action.
    cmd("mail", "mail.send", "Send an email", "Send an e-mail message. Use this for every e-mail request (never the Mail app to press Send); when it answers that outbound mail is not configured, tell the user which SMTP settings are missing.", &[("to", "recipient address"), ("subject", "subject"), ("body", "message body"), ("using", "optional connected account e-mail (Gmail/Outlook) instead of the bot relay")], None, false),
    cmd("calendar", "calendar.events.list", "List events", "List calendar events.", &[("start", "start date"), ("end", "end date")], Some("app://calendar?event_id={event_id?}"), false),
    cmd("meet", "meet.recordings.list", "List recordings", "List meeting recordings and transcriptions.", &[], Some("app://meet?meeting_id={meeting_id?}"), false),
    cmd("meet", "meet.recordings.start", "Start recording", "Start recording a meeting (host only).", &[("room_id", "meeting room id")], None, false),
    cmd("meet", "meet.recordings.stop", "Stop recording", "Stop the active recording of a meeting (host only).", &[("room_id", "meeting room id")], None, false),
    // #2275 — the endpoint needs the bucket as well as the path; a path-only
    // link was dead on arrival (`400 bucket and path are required`).
    cmd("docs", "docs.list", "List documents", "List documents in the workspace.", &[], Some("app://docs?id={id?}"), false),
    cmd("docs", "docs.search", "Search documents", "Search documents by title or topic and return matching document ids.", &[("query", "search text, e.g. Q3 report")], Some("app://docs?id={id?}"), false),
    cmd("docs", "docs.open", "Open document", "Open a document by id in the Docs app.", &[("id", "document id")], Some("app://docs?id={id}"), false),
    cmd("sheet", "sheet.open", "Open spreadsheet", "Open a spreadsheet and read cells.", &[("file_id", "spreadsheet id"), ("cell", "optional A1 cell")], Some("app://sheet?file_id={file_id}&cell={cell?}"), false),
    // #4302 — human tasks are not AutoTask runs and deadline questions are not follow-ups/transfers.
    cmd("tasks", "tasks.list", "List tasks", "List human Tasks in the current branch (not AutoTask automation runs), optionally narrowed to an assignee; read-only, zero writes/sends. For due-date risk questions call tasks.deadlines.overdue or tasks.deadlines.due_soon with an explicit scope.", &[("assigned_to", "me or owner user id"), ("assignee_id", "optional owner user id")], Some("app://tasks?task_id={task_id?}"), false),
    cmd("tasks", "tasks.autotask.create", "Create automated task", "AutoTask automation only (never for human-task reminders, follow-ups, replies or transfers): turn a plain-language request into an automated task and run it (classify, plan, generate BASIC script, execute).", &[("intent", "what should be automated")], Some("app://tasks"), true),
    cmd("tasks", "tasks.autotask.list", "List automated tasks", "List AutoTask automation runs (not human tasks), their status and pending approvals.", &[("filter", "all/active/completed")], Some("app://tasks?task_id={task_id?}"), false),
    cmd("tasks", "tasks.autotask.approve", "Approve automated task", "Approve a pending AutoTask automation run for execution (never a human-task transfer).", &[("task_id", "task id")], Some("app://tasks?task_id={task_id}"), true),
    cmd("tasks", "tasks.autotask.cancel", "Cancel automated task", "Cancel a queued or running AutoTask automation run.", &[("task_id", "task id")], Some("app://tasks?task_id={task_id}"), true),
    cmd("tasks", "tasks.autotask.stats", "AutoTask statistics", "AutoTask automation statistics: runs, success rate, pending approvals (not human-task deadlines).", &[], Some("app://tasks"), false),
    cmd("project", "project.tasks.list", "List project tasks", "List project phases, tasks and deliverables.", &[("project_id", "optional project")], Some("app://project?project_id={project_id?}"), false),
    cmd("plan", "plan.okrs.list", "List OKRs", "List strategic objectives and key results.", &[], None, false),
    cmd("goals", "goals.okrs.list", "List goals", "List objectives and key results with progress.", &[], Some("app://goals?okr_id={okr_id?}"), false),
    // #3219 — "what is related to X?" answers from the one entity-link resolver.
    cmd("goals", "goals.links.related", "Related records", "List the records related to a goal (or any entity link): pass a gb:// link such as gb://goal/<uuid>.", &[("subject", "entity link, e.g. gb://goal/<uuid>")], None, false),
    cmd("minutes", "minutes.list", "List minutes", "List meeting minutes and action items.", &[], Some("app://minutes?minutes_id={minutes_id?}"), false),
    cmd("timeclock", "timeclock.entries", "List time entries", "List time tracking and attendance entries.", &[], Some("app://timeclock?entry_id={entry_id?}"), false),
    // #3376 — Message Templates are no longer an app of their own: they live
    // in Campaigns' Templates tab, so the verb targets campaigns there.
    cmd("campaigns", "campaigns.templates.list", "List message templates", "List channel message templates for email, WhatsApp, social, bot and notifications.", &[], Some("app://campaigns?tab=templates&template={template_id?}"), false),
    cmd("canvas", "canvas.open", "Open canvas", "Open a creative canvas or whiteboard.", &[("id", "canvas id")], Some("app://canvas?canvas_id={id}"), false),
    cmd("paper", "paper.notes.list", "List notes", "List rich notes and documents.", &[], Some("app://paper?note_id={note_id?}"), false),
    cmd("slides", "slides.list", "List presentations", "List presentation decks.", &[], Some("app://slides?deck_id={deck_id?}"), false),
    cmd("preview", "preview.open", "Preview a file", "Open the preview app on a generated file or document (finalize-only: no record ops).", &[("file", "file name or path"), ("bucket", "optional bucket")], Some("app://preview?file={file}&bucket={bucket?}"), false),
    cmd("notepad", "notepad.open", "Open notepad", "Open the plain text notepad.", &[], Some("app://notepad"), false),
    // ——— Business ———
    cmd("xrm", "xrm.people.list", "List people", "List XRM people/contacts and their pipeline stage.", &[], Some("app://xrm?person_id={person_id?}"), false),
    cmd("xrm", "xrm.links.related", "Related records", "List the records related to a XRM contact, deal, lead or account: pass a gb:// link such as gb://contact/<uuid>.", &[("subject", "entity link, e.g. gb://contact/<uuid>")], None, false),
    cmd("xrm", "xrm.people.search", "Search people", "Search people by name and return a deep link to the matched record.", &[("query", "name to search")], Some("app://xrm?person_id={person_id?}"), false),
    cmd("xrm", "xrm.pipeline.forecast", "Sales forecast", "Report the weighted pipeline forecast and funnel conversion rates for the coming months.", &[("periods", "optional number of months ahead (default 3)")], Some("app://xrm"), false),
    cmd("xrm", "xrm.leads.create", "Create lead", "Capture a new lead with contact data and value (creates/links contact and account).", &[("title", "short lead title"), ("first_name", "prospect first name"), ("last_name", "prospect last name"), ("email", "prospect email"), ("company", "prospect company"), ("value", "estimated value"), ("currency", "currency code, default USD")], None, false),
    cmd("xrm", "xrm.leads.report", "Pipeline report", "Summarize leads by stage with counts and total value.", &[], Some("app://xrm"), false),
    cmd("xrm", "xrm.deal.create", "Create deal", "Create a deal in the pipeline, creating/linking the contact (by email) and account (by company) when given.", &[("title", "deal title"), ("value", "deal value"), ("currency", "currency code, default USD"), ("stage", "initial stage, default new"), ("email", "contact e-mail, links or creates the contact"), ("company", "company name, links or creates the account")], Some("app://xrm"), false),
    cmd("xrm", "xrm.deal.move-stage", "Move deal stage", "Move a deal to another pipeline stage (same rule as the kanban drag-and-drop).", &[("deal_id", "deal uuid"), ("stage", "target stage name")], Some("app://xrm"), false),
    cmd("xrm", "xrm.contact.create", "Create contact", "Capture a contact, deduplicated by e-mail inside the workspace.", &[("email", "contact e-mail"), ("first_name", "first name"), ("last_name", "last name"), ("phone", "phone"), ("company", "company name")], Some("app://xrm?person_id={contact_id?}"), false),
    cmd("people", "people.list", "List people", "List contacts and leads.", &[], Some("app://people?person_id={person_id?}"), false),
    cmd("people", "people.search", "Search people", "Search contacts/leads by name, with deep link to the record.", &[("query", "name or email")], Some("app://people?person_id={person_id?}"), false),
    cmd("billing", "billing.invoice.list", "List invoices", "List invoices, quotes and payment status.", &[], Some("app://billing?invoice_id={invoice_id?}"), false),
    // #2203 — a money write must be executable, not merely a form to fill in.
    cmd("billing", "billing.invoice.create", "Create invoice", "Create a draft invoice for a customer; customer and amount are required.", &[("customer", "customer name"), ("amount", "invoice total"), ("currency", "currency code, default USD"), ("due_date", "YYYY-MM-DD, default issue date + 7 days"), ("customer_email", "optional customer e-mail"), ("notes", "optional notes")], Some("app://billing?invoice_id={invoice_id?}"), false),
    cmd("billing", "billing.subscription.status", "Subscription status", "Report the current plan and subscription status.", &[], None, false),
    cmd("products", "products.items.list", "List products", "List product catalog items and services.", &[("category", "optional category")], Some("app://products?product_id={product_id?}"), false),
    // #2204 — create/update were implemented and dispatched but absent from the
    // catalog, so the model could never discover them and "add a product" fell
    // back to opening an empty grid.
    cmd("products", "products.items.create", "Add product", "Add a product to the catalog; name and price are required.", &[("name", "product name"), ("price", "unit price"), ("sku", "optional SKU"), ("category", "optional category"), ("description", "optional description"), ("currency", "currency code, default USD")], Some("app://products?product_id={product_id?}"), false),
    cmd("products", "products.items.update", "Update product", "Update a catalog product by id (or name): price, description, active flag and rename.", &[("product_id", "product uuid"), ("name", "product name to look up, or the new name together with product_id"), ("price", "new price"), ("description", "new description"), ("is_active", "true/false")], Some("app://products?product_id={product_id?}"), false),
    cmd("tickets", "tickets.list", "List tickets", "List support tickets and their status.", &[], Some("app://tickets?ticket_id={ticket_id?}"), false),
    cmd("tickets", "tickets.create", "Create ticket", "Create a support ticket.", &[("subject", "subject"), ("priority", "priority")], None, true),
    cmd("banking", "banking.transactions.list", "List transactions", "List bank transactions for a period.", &[("period", "optional YYYY-MM")], Some("app://banking?transaction_id={transaction_id?}"), false),
    cmd("banking", "banking.reconcile", "Reconcile account", "Run bank reconciliation.", &[], None, true),
    cmd("pos", "pos.sales.list", "List sales", "List point-of-sale orders and sales.", &[], Some("app://pos?order_id={order_id?}"), false),
    cmd("retail", "retail.stock.list", "List stock", "List retail inventory and stock levels.", &[], Some("app://retail?product_id={product_id?}"), false),
    cmd("hr", "hr.employees.list", "List employees", "List employees, onboarding and requests.", &[], Some("app://hr?employee_id={employee_id?}"), false),
    cmd("tax", "tax.calculate", "Calculate tax", "Calculate Brazilian service taxes for a service value or registered service.", &[("service", "optional service name or id"), ("value", "the service amount")], None, false),
    cmd("tax", "tax.documents.list", "List tax documents", "List Brazilian tax documents (NF-e, NFS-e, CT-e).", &[], Some("app://tax?doc_id={doc_id?}"), false),
    cmd("kyc", "kyc.verifications.list", "List verifications", "List KYC identity verifications.", &[], Some("app://kyc?verification_id={verification_id?}"), false),
    cmd("fraud", "fraud.cases.list", "List cases", "List anti-fraud cases and assessments.", &[], Some("app://fraud?case_id={case_id?}"), false),
    cmd("handoff", "handoff.queue.list", "List queue", "List human handoff and escalation queue.", &[], Some("app://handoff?handoff_id={handoff_id?}"), false),
    cmd("campaigns", "campaigns.list", "List campaigns", "List marketing campaigns across channels.", &[], Some("app://campaigns?campaign_id={campaign_id?}"), false),
    cmd("lists", "lists.list", "List lists", "List structured data lists.", &[], Some("app://lists?list_id={list_id?}"), false),
    cmd("social", "social.feed.list", "List feed", "List social media feed.", &[], Some("app://social?post_id={post_id?}"), false),
    cmd("attendant", "attendant.queue.list", "List queue", "List the human attendant queue.", &[], Some("app://attendant?queue_id={queue_id?}"), false),
    cmd("analytics", "analytics.dashboard", "Get dashboard", "Get business analytics dashboard metrics.", &[], Some("app://analytics?report_id={report_id?}"), false),
    cmd("analytics", "dashboards.list", "List dashboards", "List dashboards with their widgets.", &[], Some("app://analytics"), false),
    cmd("analytics", "dashboards.get", "Get dashboard", "Get a dashboard with its widgets and layout.", &[("dashboard_id", "dashboard uuid")], Some("app://analytics"), false),
    cmd("analytics", "dashboards.widgets.update", "Edit widget", "Update a widget's title, size or chart configuration.", &[("dashboard_id", "dashboard uuid"), ("widget_id", "widget uuid")], Some("app://analytics"), false),
    cmd("monitoring", "monitoring.health", "Check health", "System health: services, resources and alerts.", &[], None, false),
    // ——— Dev ———
    cmd("editor", "editor.file.open", "Open file", "Open a file in the code editor.", &[("file", "file path")], Some("app://editor?file_id={file}"), false),
    cmd("designer", "bas.script.open", "Open script", "Open a BASIC script for editing.", &[("script", "script name")], Some("app://designer?script_id={script}"), false),
    cmd("database", "database.tables.list", "List tables", "List database tables.", &[], Some("app://database?table={table?}"), false),
    cmd("database", "database.query", "Run read-only query", "Run a read-only SQL query against a table.", &[("table", "table name"), ("limit", "optional")], None, true),
    // #2752 — stores credentials and changes TABLE scope: admin-only.
    cmd("database", "database.connections.create", "Create database connection", "Create or update an external database connection (conn-*) used by the TABLE keyword; the password is a sensitive key and is vaulted, never written to config.csv.", &[("name", "connection name"), ("server", "database host"), ("database", "database name"), ("username", "optional user"), ("password", "optional password (vaulted)"), ("port", "optional port"), ("driver", "optional postgres/mysql/mariadb/mssql")], None, true),
    // #2034 — the REST surface has always supported writes; the catalogue was
    // read-only, so a model following it could list and query but never add or
    // delete a row. These verbs describe the existing endpoints; the chat
    // dispatcher in api_catalog runs them directly, with no HTTP RBAC layer.
    // #2752 — EVERY state-changing verb is admin-only at the catalogue level:
    // `execute_command`'s role gate is the only authorization for chat commands.
    cmd("database", "database.rows.insert", "Add row", "Insert a row into a table; values is a JSON object of column names to values. Returns the created row with its id.", &[("table", "table name"), ("values", "JSON object of column values")], None, true),
    cmd("database", "database.rows.update", "Update row", "Update one row by primary key; values is a JSON object of the columns to change.", &[("table", "table name"), ("id", "row id"), ("values", "JSON object of columns to change")], None, true),
    cmd("database", "database.rows.delete", "Delete row", "Delete one row by primary key. List the row and ask the user to confirm before calling this.", &[("table", "table name"), ("id", "row id")], None, true),
    cmd("database", "database.rows.batch_delete", "Delete rows", "Delete several rows by id in one call. List them and ask the user to confirm first.", &[("table", "table name"), ("ids", "JSON array of row ids")], None, true),
    cmd("database", "database.rows.import", "Import rows", "Import rows into a table from CSV text (header row required) or a JSON array of objects; creates the table when asked.", &[("table", "table name"), ("csv", "CSV text, header row required"), ("json", "JSON array of objects"), ("create", "optional true to create the table first")], None, true),
    cmd("database", "database.table.create", "Create table", "Create a table from a column list; columns is a JSON array of {name, type} definitions.", &[("name", "table name"), ("columns", "JSON array of column definitions")], None, true),
    cmd("database", "database.column.add", "Add column", "Add a column to an existing table.", &[("table", "table name"), ("name", "column name"), ("type", "column type")], None, true),
    cmd("browser", "browser.session.open", "Open browser", "Open an embedded browser session to a URL.", &[("url", "the url")], Some("app://browser?url={url}"), false),
    cmd("integrations", "integrations.connectors.list", "List connectors", "List external system connectors and webhooks.", &[], Some("app://integrations?connector_id={connector_id?}"), false),
    cmd("integrations", "integrations.catalog.search", "Search integration catalog", "Search integration providers by text, category, or implementation status.", &[("q", "optional provider or capability query"), ("category", "optional category"), ("status", "optional built/partial/planned/unsupported status")], None, false),
    // #2060 — connect any connector from chat, driven by the provider's own
    // auth profile (field labels and setup steps, never values).
    // #2061 — remember a declined setup offer so it is not repeated.
    cmd("integrations", "integrations.decline", "Decline connector offer", "Record that the user declined connecting this provider, so the assistant does not offer it again.", &[("provider", "provider slug")], None, false),
    cmd("integrations", "integrations.catalog.provider", "Read connector profile", "Read one integration provider: auth method, credential field labels, numbered setup steps and its actions.", &[("provider", "provider slug")], None, false),
    cmd("integrations", "integrations.connect.start", "Start connector setup", "Start connecting a provider from chat: returns the provider's own credential fields (secret fields are typed into the form, never into chat), its numbered setup guide, least_privilege and the connect path. For oauth2 providers send the OAuth start link instead of asking for keys, then run integrations.connectors.test before acting.", &[("provider", "provider slug")], Some("app://integrations?provider={provider}"), false),
    cmd("integrations", "integrations.actions.list", "List provider actions", "List safe action metadata for an integration provider without exposing authentication metadata.", &[("provider", "provider id, e.g. aws or zendesk")], None, false),
    cmd("integrations", "integrations.invoke", "Invoke integration action", "Execute one implemented provider action (e.g. aws.s3.objects.list) through the tenant's active connection; credentials never appear in the output.", &[("provider", "provider catalog id, e.g. aws"), ("action", "catalog action key, e.g. s3.objects.list"), ("params", "JSON object with the action parameters")], None, false),
    cmd("integrations", "integrations.sources.list", "List integration sources", "List connected data sources, models and MCP servers.", &[], Some("app://integrations"), false),
    cmd("integrations", "integrations.connectors.test", "Test connector", "Run a live connectivity check on a configured connector.", &[("connector_id", "connector uuid")], None, false),
    cmd("integrations", "integrations.connectors.sync", "Sync connector", "Trigger an immediate sync for a configured connector.", &[("connector_id", "connector uuid")], None, false),
    cmd("integrations", "integrations.connectors.create", "Create connector", "Create a provider connection after its secure adapter is available.", &[("provider", "provider catalog id"), ("name", "connection name")], None, false),
    cmd("integrations", "integrations.api-keys.list", "List API keys", "List API keys with scopes, expiry and last-used time.", &[], None, false),
    cmd("integrations", "integrations.api-keys.create", "Create API key", "Create an API key with name, optional comma-separated scopes and optional expiry in days.", &[("name", "key name"), ("scopes", "optional comma-separated scopes"), ("expires_in_days", "optional expiry in days")], None, true),
    cmd("integrations", "integrations.api-keys.revoke", "Revoke API key", "Revoke an API key by id.", &[("key_id", "api key uuid")], None, true),
    cmd("integrations", "integrations.webhooks.list", "List webhooks", "List webhook endpoints with their events and status.", &[], None, false),
    cmd("integrations", "integrations.webhooks.create", "Add webhook", "Register a webhook endpoint with URL and optional comma-separated events.", &[("url", "https endpoint"), ("events", "optional comma-separated events")], None, true),
    cmd("integrations", "integrations.webhooks.test", "Test webhook", "Send a signed test event to a webhook endpoint.", &[("webhook_id", "webhook uuid")], None, false),
    cmd("integrations", "integrations.webhooks.deliveries", "Webhook deliveries", "List the delivery history of a webhook endpoint.", &[("webhook_id", "webhook uuid")], None, false),
    cmd("desktop", "vdi.list", "List remote desktops", "List saved remote desktop (VNC/RDP) connections for the user.", &[], None, false),
    cmd("desktop", "vdi.connect", "Connect to remote desktop", "Register and open a VNC or RDP remote desktop session to a host.", &[("host", "target host"), ("port", "target port"), ("protocol", "vnc or rdp")], Some("app://desktop/vdi.html"), false),
    cmd("desktop", "vdi.health.rdp", "Probe RDP server", "Check whether an RDP server is listening on host:port.", &[("host", "target host"), ("port", "target port")], None, false),
    cmd("workspace", "workspace.pages.list", "List pages", "List workspace pages.", &[], Some("app://workspace?page_id={page_id?}"), false),
    cmd("settings", "admin.users.list", "List users", "List organization users, roles and groups.", &[], None, true),
    cmd("settings", "settings.read", "Read settings", "Read user and workspace settings.", &[], None, false),
    // ——— System ———
    cmd("drive", "drive.list", "List files", "List drive files for a folder.", &[("path", "optional folder"), ("bucket", "optional bucket")], Some("app://drive?path={path?}&bucket={bucket?}"), false),
    cmd("drive", "drive.search", "Search files", "Search drive files by name.", &[("query", "file name")], Some("app://drive?path={path?}&bucket={bucket?}"), false),
    cmd("settings", "biometry.status", "Biometry status", "Report biometric verification status.", &[], None, false),
    cmd("player", "player.streams.list", "List streams", "List media streams.", &[], Some("app://player?media_id={media_id?}"), false),
    cmd("player", "player.playlists.list", "List playlists", "List the user's media playlists.", &[], Some("app://player"), false),
    cmd("player", "player.playlists.create", "Create playlist", "Create a media playlist.", &[("name", "playlist name")], Some("app://player"), false),
    cmd("player", "player.playlists.add", "Add to playlist", "Add a media stream to a playlist.", &[("playlist_id", "playlist uuid"), ("media_id", "stream id")], Some("app://player"), false),
    cmd("player", "player.playlists.play", "Play playlist", "Start playback of a playlist.", &[("playlist_id", "playlist uuid")], Some("app://player"), false),
    // ——— Legacy core commands (kept for backward compatibility: the chat
    // prompt and executors reference these exact names) ———
    cmd("tax", "service.tax", "Calculate service taxes", "Compute Brazilian service taxes for a service value or registered service (IRPJ, CSLL, PIS/COFINS, ISS).", &[("service", "optional service name or id"), ("value", "the service amount; required when no service is given")], None, false),
    cmd("banking", "banking.diagnosis", "Financial diagnosis", "Cash-flow health of the account: revenue, expenses, net, pending reconciliation and tax rates.", &[("period", "optional YYYY-MM month filter")], None, false),
    cmd("banking", "banking.import", "Import cash-flow", "Import a month's cash-flow sheet (CSV stored in the bot drive) into the financial model.", &[("file_key", "drive path of the CSV"), ("period", "optional YYYY-MM")], None, false),
    cmd("drive", "drive.write", "Store a file", "Store a file (e.g. an invoice) in the bot drive under a folder path.", &[("path", "folder/file name"), ("content_base64", "the file bytes in base64")], None, false),
    cmd("drive", "drive.file", "Organize a file", "Organize a stored drive file (e.g. an attached invoice) into its folder.", &[("from", "current drive path"), ("to", "destination folder path")], None, false),
    // #2047 — write straight to a connected external drive (Google Drive or
    // OneDrive), the same capability the save button and the
    // `save_to_external_drive` tool use.
    cmd("drive", "drive.save_to_external", "Save to external drive", "Save generated workspace files to a connected Google Drive or OneDrive account.", &[("provider", "gdrive or onedrive"), ("files", "optional JSON array of output/ file names"), ("folder", "optional destination folder")], Some("app://drive"), false),
    cmd("drive", "drive.archive", "Archive invoices", "Move invoice-like files from the drive inbox into an archive folder to keep it clean.", &[("source", "optional source folder (empty = whole drive)"), ("destination", "archive folder path")], None, false),
    cmd("billing", "payroll.diagnosis", "Payroll diagnosis", "Aggregate a branch's monthly invoice totals as a payroll financial basis.", &[("period", "optional YYYY-MM month filter")], None, false),
    cmd("research", "web.search", "Search the web", "Search the web (DuckDuckGo) for current facts, news or prices.", &[("query", "the search terms"), ("max_results", "optional 1-25")], None, false),
    cmd("settings", "apps.find", "Find an app", "Find a suite application by a description of what the user wants to do.", &[("query", "what the user wants to accomplish")], None, false),
    // #2063 — the 100-skill pack: names in the prompt, bodies on demand.
    cmd("settings", "api.find", "Find an API command", "Discover which backend command or endpoint matches a described need.", &[("query", "the described need")], None, false),
    // #3104 — the prompt carries only a shortlist; this is the catalogue on
    // demand. It answers up to 40 rows with method, path and parameter names,
    // filtered by the caller's role, a family or a keyword.
    cmd("settings", "commands.list", "List available commands", "Enumerate the commands and endpoints this session may use, with their parameters (family/query narrow the list; at most 40 rows). Call it when you must name a whole surface instead of searching for one thing.", &[("family", "optional domain, e.g. translation, migration, crm, drive"), ("query", "optional words to match names, paths and summaries"), ("limit", "optional row cap, at most 40")], None, false),
    cmd("settings", "api.exec", "Run any API endpoint", "Execute any registered backend endpoint on demand (create, update, search or delete data in any app).", &[("method", "HTTP method: GET, POST, PUT, PATCH or DELETE"), ("path", "registered endpoint path, e.g. /api/xrm/contacts"), ("params", "JSON object of path params and body/query fields")], None, false),
    cmd("settings", "skills.list", "List installed skills", "List every skill installed for this bot: name and one-line description (all of them, enabled by default).", &[], None, false),
    cmd("settings", "skills.find", "Load a skill package", "Load the full SKILL.md of the installed skills that match a task description, so the agent follows that skill.", &[("query", "what the task is about, e.g. 'branded slide deck'")], None, false),
    // #3099 — the learning loop. A learned skill is written by the agent from a
    // finished run, and it is only stored after a human reviewed it: these
    // commands take a chat session to that review. The routes they name are the
    // ones registered in `botsources/src/routes.rs`; `skills.list` answers with
    // the same four routes (method, path, params, returned JSON) so the model
    // can drive them without inventing a path.
    cmd("settings", "skills.learned.list", "List learned skills", "List the skills this bot learned from its own runs — agent-authored, versioned, each with the run id it came from. Read the list, then review one in Settings → Integrations → Agent Skills.", &[], Some("app://settings?section=integrations"), false),
    cmd("settings", "skills.proposals.create", "Propose a learned skill", "Derive a reusable skill from a finished multi-step run (3 or more steps) and return it with its line-level diff. Nothing is stored: review the diff, then accept it. Routes to POST /api/sources/skills/proposals with params {run}.", &[("run", "the finished run: run_id, task and steps[{order, tool, summary}]")], Some("app://settings?section=integrations"), false),
    // Admin-only: storing a proposal rewrites the bot's skill store, which every
    // later session loads from. The executor denies it for a non-admin caller.
    cmd("settings", "skills.proposals.accept", "Accept a learned skill", "Store a reviewed learning proposal as a new agent-authored, versioned skill, keeping the run id it came from. Routes to POST /api/sources/skills/proposals/accept with params {proposal}.", &[("proposal", "the reviewed proposal object: skill_id, name, version, markdown and diff")], Some("app://settings?section=integrations&skill_id={skill_id?}"), true),
    // #3099 — a learned skill is toggled from chat without leaving the
    // conversation. Both are admin-only: the flag changes what every later
    // session loads from the prompt block.
    cmd("settings", "skills.enable", "Enable a skill", "Advertise a stored skill in the prompt block again (its row and provenance never changed while it was disabled). Answers {skill_id, enabled}.", &[("skill_id", "the id shown by skills.learned.list")], Some("app://settings?section=integrations"), true),
    cmd("settings", "skills.disable", "Disable a skill", "Stop advertising a stored skill: the row and its provenance stay and skills.enable restores it. Answers {skill_id, enabled}.", &[("skill_id", "the id shown by skills.learned.list")], Some("app://settings?section=integrations"), true),
];
/// #2035/#2039/#2040 — the newer verb blocks live in their own file so this
/// table stays under the size limit. The two slices are joined once, lazily,
/// and every accessor below reads the joined list.
static ALL_COMMANDS_JOINED: OnceLock<Vec<AppCommand>> = OnceLock::new();

pub(crate) fn all_commands() -> &'static [AppCommand] {
    ALL_COMMANDS_JOINED.get_or_init(|| {
        ALL_COMMANDS_CORE
            .iter()
            .chain(super::app_commands_extra::all_commands_extra().iter())
            .copied()
            .collect()
    })
}
/// Commands declared for an app id (ordered by declaration).
pub fn commands_for_app(app_id: &str) -> Vec<&'static AppCommand> {
    all_commands().iter().filter(|c| c.app == app_id).collect()
}
/// Look up a command by its fully-qualified name.
pub fn command_by_name(name: &str) -> Option<&'static AppCommand> {
    all_commands().iter().find(|c| c.name == name)
}
/// Per-app UI automation sequence hints, injected into the web `__ui_plan__`
/// prompt so the LLM plans realistic navigation for each application.
pub static UI_SEQUENCE_HINTS: &[(&str, &str)] = &[
    ("xrm", "open → click the relevant tab (Contacts/Deals/Pipeline) → use search or select a row → click Edit/New"),
    ("people", "open → contacts list auto-loads → select a person → panel shows the record"),
    // #2203/#2204 — a money/catalog write must use the command, not hand-filled
    // form clicks: the planner used to open the form and narrate success.
    ("billing", "open → invoices list auto-loads → use the filter/search → click an invoice to view details; to CREATE an invoice call billing.invoice.create (customer, amount, currency, due_date) — never fill the New Invoice form by hand"),
    ("products", "open → items grid auto-loads → filter by category/status → click a row to edit; to ADD a product call products.items.create (name, price) and to change one call products.items.update (product_id|name, price)"),
    ("tickets", "open → ticket list auto-loads → select a ticket → use status/assign actions"),
    ("banking", "open → transactions auto-load → use search → click a transaction to view details"),
    ("tasks", "open → task list auto-loads → use filter chips (all/complete/completed/active/awaiting/paused/blocked/overdue/due-soon/assigned-to-me) and owner/priority/stage filters → select a task to edit deadline/owner → click Redistribute to preview affected people, excluded candidates and capacity, then Move task only after explicit review; deadline status questions are read-only and use tasks.deadlines.overdue / tasks.deadlines.due_soon, never an edit or AutoTask plan"),
    ("project", "open → project list auto-loads → create or select a project → timeline/gantt renders; for a plain-language schedule use project.planning.draft (one structured operation, no click per task) and open the returned draft_id, then edit the known constraints in the AI schedule draft before verifying missing questions or publishing"),
    ("mail", "open → unified inbox auto-loads → click a message → reply/compose actions; to SEND an e-mail call mail.send (to, subject, body, optional using) — never click Send in a plan"),
    ("calendar", "open → events load → click a day/event to open it"),
    ("meet", "open → join a room or list recordings"),
    ("minutes", "open → meetings/transcripts list → select one to view action items"),
    (
        "docs",
        "open → the editor shows a blank document, draw it in ONE step: {\"op\":\"fill\",\"field\":\"document body\",\"value\":\"<markdown>\"} — value is markdown-lite: '# ' / '## ' headings, '- ' bullets, '1. ' numbered items, blank line between paragraphs, **bold**; never emit one fill per line and never wrap the value in HTML tags",
    ),
    ("sheet", "open → spreadsheet loads from drive params → write cells with sheet.cells.set; when the user asks for colours, number formats, merge or conditional rules pass `merge` (A1 range, e.g. \"A1:E1\"), `styles` (A1 -> {background,color,font_weight,font_size}), `formats` (A1 -> number format code) and `conditional` ([{range,rule_type:cellIs,condition:lessThan|greaterThan|equal,value,bg_color}]) in the SAME call — writing values only leaves the sheet unstyled/unmerged; for a legend add a plain row of coloured cells, one per category (#2155, #2260, #2263)"),
    ("drive", "open → tab bar (Bots/My Files/Shared/Public/Root) → navigate folders → open/select files"),
    (
        "database",
        "open → schema loads → to CREATE a table click + New Table → fill Table Name → fill Column Name → select Column Type → click Create Table; to query pick a table → run queries",
    ),
    ("social", "open → feed auto-loads → create a post via New Post"),
    ("hr", "open → employees list loads → switch tabs (Recruitment/Attendance/Performance)"),
    ("kyc", "open → verifications list loads → select a verification"),
    ("tax", "open → documents load → tabs are NFe/NFSe/CTe/SPED; to land on a specific one pass {\"tab\":\"nfse\"} (nfe|nfse|cte|sped) — the app otherwise opens on NF-e, so a click on the requested tab is required when no param is sent"),
    ("analytics", "open → dashboards load → pick a report/dashboard"),
    ("monitoring", "open → health panels load → switch service/env filters"),
    ("attendant", "open → queue console loads → take/assign sessions"),
    ("campaigns", "open → campaigns list loads → filter views or open a campaign modal; the Templates tab lists message templates (tab=templates&template=<id>) and opens one for editing"),
    ("pos", "open → product grid renders → add to cart → checkout"),
    ("retail", "open → tabs load → filter by branch → view stock"),
    ("integrations", "open -> explore providers and action verbs -> inspect authentication and least-privilege guidance -> review connected services"),
    ("workspace", "open → pages list loads → open a page"),
    ("editor", "open → file tree → open a file"),
    ("vibe", "open → runs list → run/inspect an assistant run"),
    ("weather", "open → fill the Search city field → click Search (there is no form submit) → current conditions and the week forecast render"),
    ("research", "open → search UI loads → run a web search"),
    ("video", "open → projects/cameras load → open a project"),
    ("learn", "open → courses load → open a course"),
    ("admin", "open → dashboard loads → manage users/roles/groups/billing"),
    (
        "settings",
        "open → the Profile section is already shown → to reach another section click its nav item (Profile, Security, Appearance, Notifications) → fill fields by their label; the Agent Skills card lives in Integrations: agent-authored rows carry a badge with the version and the originating run id, and Review opens the line-level diff of the stored document with Accept, Disable/Enable and Delete",
    ),
    ("about", "open → read the build card (version, edition, licenses)"),
    ("automations", "open → automation list loads → New automation → describe it → pick a schedule → Save"),
    ("browser", "open → type a URL in the address bar → Enter; Switch tabs with the tab strip"),
    ("calculator", "open → type the expression in the display → results update as you type"),
    ("canvas", "open → draw or paste an SVG → select elements → Export from the toolbar"),
    ("chat", "open → type in the composer → Enter; attach files with the paperclip"),
    ("clock", "open → pick a timezone → the time updates live; Stopwatch and Timer are the other tabs"),
    ("designer", "open → flow canvas loads → drag nodes or describe the flow → Save → Deploy"),
    ("desktop", "open → launcher shows apps → click a tile to open its window"),
    ("fraud", "open → cases list loads → select a case → review the assessment"),
    ("goals", "open → Plan from a goal (goals.plan.draft) creates one editable cross-department growth-plan draft and opens the Growth plan tab by plan_id/revision/period/branch_id; use goals.plan.draft for growth goals, 'detalhe apenas Marketing' detail requests (same plan_id) and cancellation (pass plan_id) — never simulate a chain of form submissions; use goals.plan.revenue.query for read-only questions like 'quanto faturamos?'; keep goals.objective.create + New Objective for a simple single objective"),
    ("handoff", "open → queue loads → take a conversation or assign it"),
    ("jukebox", "open → describe the song → Generate → the track appears in the list"),
    ("lists", "open → lists load → open one → add or edit items"),
    ("memory", "open → search the memory list → edit an entry inline → sync state shows"),
    ("notes", "open → click '+ New Note' → fill field 'text' with the note content → it saves as you type"),
    ("notepad", "open → click 'New' → fill field 'text' with the note content → it saves as you type"),

    ("o365", "open → connect the account → browse OneDrive or the unified mail view"),
    ("paper", "open → click '+' to create a note (a note must be open, otherwise the fill has no editor) → then write the whole note in ONE step: {\"op\":\"fill\",\"field\":\"document body\",\"value\":\"<markdown-lite>\"} — '# ' / '## ' headings, '- ' bullets, '1. ' numbered items, blank line between paragraphs, **bold**; never emit one fill per line"),
    ("photos", "open → the library loads → select a photo → details and AI tags"),
    ("plan", "open → OKRs load → select a period → edit a key result"),
    ("player", "open → choose a stream or playlist → Play"),
    ("preview", "open with file=<name> (or url/html) → the file renders in the preview body; nothing else to click"),
    ("plugins", "open → plugin list loads → enable/disable an entry"),
    ("recycle", "open → deleted items list → Restore or Empty bin"),
    ("slides", "open → deck loads → + adds a slide → Present starts full screen"),
    ("store", "open → product grid loads → filter by category → a product opens its plan/details"),
    ("terminal", "open → a PTY opens in the workspace VM → type the command → Enter"),
    ("timeclock", "open → clock in/out → the timesheet lists the entries"),
    ("timer", "open → set the duration → Start; Stop and the status chip control it"),
    ("vision", "Image description is chat-native: run vision.analyze on the attached image and reply with labels + description in chat. Do NOT emit a __ui_plan__ for vision to answer a description request, and never invent an app://vision link — open the Vision app only when the user explicitly asks to inspect details, and then only with the real image_id."),
];
/// UI automation hint for an app id (empty string when not declared).
pub fn ui_sequence_hint_for(app_id: &str) -> &'static str {
    UI_SEQUENCE_HINTS
        .iter()
        .find(|(id, _)| *id == app_id)
        .map(|(_, hint)| *hint)
        .unwrap_or("")
}

#[cfg(test)]
#[path = "deep_link_params_for_app_tests.rs"]
mod tests;
