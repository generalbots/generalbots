//! Explicit every-app layer classification (#4662).
//!
//! Every registry app is classified as one of four layers:
//!   * `Common`        — industry-neutral foundation rows from the common pack
//!   * `Overlay`       — common foundation plus delta rows from a vertical overlay
//!   * `ClientFixture` — UI-only fixture, no database rows are seeded
//!   * `Blocked`       — deliberately refused: no sample row is ever written

/// Layering taxonomy from issue #4662.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackLayer {
    Common,
    Overlay,
    ClientFixture,
    Blocked,
}

impl PackLayer {
    pub fn label(self) -> &'static str {
        match self {
            Self::Common => "common",
            Self::Overlay => "overlay",
            Self::ClientFixture => "client_fixture",
            Self::Blocked => "blocked",
        }
    }
}

/// One app's explicit layer, module and table ownership.
#[derive(Debug, Clone, Copy)]
pub struct AppClassification {
    pub app: &'static str,
    pub layer: PackLayer,
    pub module: &'static str,
    pub tables: &'static [&'static str],
    pub reason: &'static str,
}

macro_rules! layer {
    ($app:literal, $layer:ident, $module:literal, $tables:expr, $reason:literal) => {
        AppClassification {
            app: $app,
            layer: PackLayer::$layer,
            module: $module,
            tables: $tables,
            reason: $reason,
        }
    };
}

const OFFICE_TABLES: &[&str] = &["drive_files", "drive_shares", "drive_starred"];
pub(super) const PRODUCT_TABLES: &[&str] = &[
    "products",
    "services",
    "price_lists",
    "price_list_items",
    "product_price_lists",
    "product_prices",
    "product_variations",
    "product_stock",
    "product_categories",
];
pub(super) const PEOPLE_TABLES: &[&str] = &[
    "xrm_contacts",
    "xrm_leads",
    "xrm_activities",
    "xrm_accounts",
    "xrm_attachments",
    "xrm_deals",
    "xrm_notes",
    "xrm_pipeline_stages",
    "xrm_pipelines",
    "xrm_tasks",
];
pub(super) const HR_TABLES: &[&str] = &[
    "hr_holidays",
    "hr_clock_entries",
    "hr_employees",
    "hr_overtime_rules",
    "hr_schedules",
    "timeclock_employee_links",
    "timeclock_events",
    "timeclock_overtime",
    "timeclock_records",
    "timeclock_reports",
];
const CALENDAR_TABLES: &[&str] = &[
    "calendars",
    "calendar_events",
    "calendar_resources",
    "calendar_resource_bookings",
    "calendar_event_attendees",
    "calendar_event_reminders",
    "calendar_shares",
];
const BILLING_TABLES: &[&str] = &[
    "billing_invoices",
    "billing_invoice_items",
    "billing_quotes",
    "billing_quote_items",
];
const CANVAS_TABLES: &[&str] = &["canvases", "canvas_elements"];
pub(super) const MEET_TABLES: &[&str] = &[
    "meeting_rooms",
    "meeting_participants",
    "meeting_recordings",
    "meeting_transcriptions",
    "meeting_chat_messages",
    "meeting_polls",
    "scheduled_meetings",
    "meetings",
    "meet_minutes",
    "minutes_actions",
];
pub(super) const AUTOMATION_TABLES: &[&str] = &["agent_schedules", "agent_runs", "agent_spans"];
pub(super) const TASKS_TABLES: &[&str] = &[
    "tasks",
    "people",
    "people_skills",
    "people_person_skills",
    "people_time_off",
];
pub(super) const PROJECT_TABLES: &[&str] = &[
    "projects",
    "project_tasks",
    "execution_plans",
    "project_snapshots",
];
pub(super) const TAX_TABLES: &[&str] = &[
    "brazil_nfe",
    "brazil_nfse",
    "brazil_cte",
    "brazil_sped",
    "tax_calculations",
];
pub(super) const TRANSLATION_TABLES: &[&str] = &[
    "translation_glossaries",
    "translation_terms",
    "translation_jobs",
    "translation_segments",
    "translation_versions",
    "translation_version_segments",
];
const MEDIA_TABLES: &[&str] = &[
    "player_playlists",
    "player_playlist_items",
    "player_playback_events",
];

/// Every registry app with its layer, module and table ownership.
pub const APP_LAYERS: &[AppClassification] = &[
    layer!("about", ClientFixture, "", &[], "static page: client fixture only"),
    layer!("analytics", Common, "analytics", &["dashboards", "dashboard_widgets", "dashboard_data_sources"], "sample dashboard, widget and data source"),
    layer!("approvals", Common, "approvals", &["approval_chains", "approval_requests"], "sample approval chain and pending request"),
    layer!("attendant", Common, "attendant", &["attendant_queues", "handoff_queue", "handoff_events", "user_sessions"], "sample queue and handoff case"),
    layer!("automations", Common, "automations", AUTOMATION_TABLES, "inactive sample schedules with completed/failed runs, step spans, skipped outcomes and a deterministic non-email webhook outcome; seed never triggers a run or sends a message"),
    layer!("banking", Common, "banking", &["bank_transactions", "banking_feed_accounts"], "sample bank account and transactions; no payment capture"),
    layer!("billing", Common, "billing", BILLING_TABLES, "draft invoices and quotes only; no payment rows"),
    layer!("browser", ClientFixture, "", &[], "client-only browser state"),
    layer!("calculator", ClientFixture, "", &[], "pure client-side state"),
    layer!("calendar", Common, "calendar", CALENDAR_TABLES, "sample calendar, events, resource and attendee"),
    layer!("campaigns", Blocked, "", &[], "campaigns send real messages"),
    layer!("canvas", Overlay, "canvas", CANVAS_TABLES, "sample canvas and element plus design overlay"),
    layer!("chat", ClientFixture, "", &[], "chat is user conversation"),
    layer!("clock", ClientFixture, "", &[], "pure client-side clock"),
    layer!("database", Overlay, "database", &["database_saved_queries"], "sample saved query plus database overlay"),
    layer!("designer", Common, "canvas", CANVAS_TABLES, "sample designer dialog on the sample canvas"),
    layer!("desktop", ClientFixture, "", &[], "shell: client fixture only"),
    layer!("docs", Overlay, "office", OFFICE_TABLES, "sample Drive document metadata plus documents overlay"),
    layer!("drive", Common, "office", OFFICE_TABLES, "sample Drive folder, file, share and star rows"),
    layer!("editor", ClientFixture, "", &[], "editor buffers are user-owned"),
    layer!("events", Blocked, "", &[], "admin event stream reflects real runtime events"),
    layer!("fraud", Common, "fraud", &["fraud_rules", "fraud_events"], "sample fraud rule and flagged event"),
    layer!("goals", Common, "goals", &["okr_objectives", "okr_key_results"], "sample objective and key result"),
    layer!("handoff", Common, "attendant", &["attendant_queues", "handoff_queue", "handoff_events", "user_sessions"], "sample handoff queue item and event"),
    layer!("hr", Common, "hr", HR_TABLES, "sample holiday and attendance rows"),
    layer!("integrations", Common, "integrations", &["integration_connections"], "disabled sample connector without credentials"),
    layer!("jukebox", Common, "media", MEDIA_TABLES, "sample completed audio playlist item"),
    layer!("kyc", Common, "kyc", &["identity_profiles", "identity_kyc_workflows", "identity_documents", "identity_faces", "identity_kyc_decisions", "identity_signatures", "identity_signed_documents", "identity_certificates"], "synthetic profiles, workflows, evidence, decision, signatures and certificate"),
    layer!("learn", Common, "learn", super::learn::TABLES, "courses, lessons, progress, quiz attempt, certificate, assignment and path"),
    layer!("lists", Common, "lists", &["marketing_lists", "marketing_contacts", "marketing_list_contacts", "marketing_suppressions"], "static audience, dynamic segment, five contacts and one opt-out"),
    layer!("mail", Blocked, "", &[], "sample data never sends or queues mail"),
    layer!("meet", Common, "meet", MEET_TABLES, "sample room, minutes, two scheduled synthetic rooms with participants, chat, polls, transcripts and metadata-only plus ready-media recordings"),
    layer!("memory", Common, "memory", &["bot_memory_extended"], "sample bot memory row"),
    layer!("migration", Blocked, "", &[], "migration jobs are operator-owned"),
    layer!("minutes", Common, "meet", MEET_TABLES, "sample minutes and action item"),
    layer!("monitoring", Common, "monitoring", &["monitoring_cameras", "monitoring_alert_rules"], "sample camera and alert rule"),
    layer!("notepad", Common, "notes", &["app_notes"], "sample sticky note"),
    layer!("notes", Common, "notes", &["app_notes"], "sample note"),
    layer!("o365", Blocked, "", &[], "connected account data is operator-owned"),
    layer!("paper", Common, "office", OFFICE_TABLES, "sample paper document metadata in Drive"),
    layer!("people", Common, "people", PEOPLE_TABLES, "sample customer contacts"),
    layer!("photos", ClientFixture, "", &[], "media files are user-owned"),
    layer!("plan", Common, "projects", PROJECT_TABLES, "sample plan snapshot and execution plan"),
    layer!("player", Overlay, "media", MEDIA_TABLES, "sample playlist and media overlay"),
    layer!("plugins", Blocked, "", &[], "installed plugins are operator-owned"),
    layer!("pos", Common, "pos", &["pos_products", "pos_orders"], "sample products, orders and a return"),
    layer!("preview", ClientFixture, "", &[], "shell preview: client fixture only"),
    layer!("products", Common, "products", PRODUCT_TABLES, "sample catalog, categories, prices and stock"),
    layer!("project", Overlay, "projects", PROJECT_TABLES, "sample project plus code automation overlay"),
    layer!("recycle", ClientFixture, "", &[], "reflects real deleted rows"),
    layer!("research", Overlay, "research", &["research_projects", "research_findings"], "sample research project plus research overlay"),
    layer!("retail", Common, "retail", &["retail_branches", "retail_promotions", "retail_suppliers", "retail_product_stock", "retail_product_prices", "retail_stock_movements", "retail_reorders"], "sample stores, stock, prices, promotion, supplier, movements and reorder"),
    layer!("settings", Blocked, "", &[], "configuration is operator-owned"),
    layer!("sheet", Overlay, "office", OFFICE_TABLES, "sample Drive workbook metadata plus spreadsheets overlay"),
    layer!("slides", Overlay, "office", OFFICE_TABLES, "sample Drive deck metadata plus presentations overlay"),
    layer!("social", Blocked, "", &[], "social posts are outbound messages"),
    layer!("store", Blocked, "", &[], "checkout can charge a real payment"),
    layer!("tasks", Overlay, "tasks", TASKS_TABLES, "sample task, redistribution candidates (capacity/skills/leave) plus personal productivity overlay"),
    layer!("tax", Common, "tax", TAX_TABLES, "sample fiscal documents, SPED periods and calculation history"),
    layer!("templates", Blocked, "", &[], "templates are tenant-owned"),
    layer!("terminal", ClientFixture, "", &[], "terminal sessions are client state"),
    layer!(
        "tickets",
        Common,
        "tickets",
        &[
            "support_tickets",
            "ticket_categories",
            "ticket_sla_policies",
            "ticket_canned_responses",
            "ticket_tags",
            "ticket_comments",
            "ticket_kb_articles",
        ],
        "sample tickets, SLA, responses, tags, comments and KB articles"
    ),
    layer!("timeclock", Common, "hr", HR_TABLES, "sample time clock entry"),
    layer!("timer", ClientFixture, "", &[], "pure client-side timer"),
    layer!("translation", Common, "translation", TRANSLATION_TABLES, "sample glossary, job and segment"),
    layer!("vault", Blocked, "", &[], "secrets are never sample data"),
    layer!("vibe", Blocked, "", &[], "projects raise real VMs"),
    layer!("video", Common, "video", &["video_projects"], "sample video project"),
    layer!("vision", Common, "vision", &["monitoring_events"], "sample vision evidence event"),
    layer!("weather", Blocked, "", &[], "no live provider calls in branch packs; local fixture preferences are reserved for the demo account"),
    layer!("workspace", Common, "workspace", &["workspaces", "workspace_pages"], "sample workspace page and comment"),
    layer!("xrm", Overlay, "people", PEOPLE_TABLES, "sample customer contacts plus business overlay"),
];

/// Explicit classification for one app.
pub fn classification_for(app: &str) -> Option<&'static AppClassification> {
    APP_LAYERS.iter().find(|entry| entry.app == app)
}
