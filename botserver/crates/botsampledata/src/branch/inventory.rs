//! App inventory and pack plan for branch sample data (#3382, #4662).

/// Support state of one registry app in the sample pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackStatus {
    /// A common pack exists and is safe to enable.
    Supported,
    /// No database pack: static/client fixture or an operator-owned surface.
    Unsupported,
    /// Deliberately refused: real payments, mail, campaigns or outbound work.
    Blocked,
}

/// One row of the app inventory printed by `sampledata preview`.
#[derive(Debug, Clone, Copy)]
pub struct AppPack {
    pub app: &'static str,
    pub module: &'static str,
    pub status: PackStatus,
    pub reason: &'static str,
}

/// One seed pack and the tables it owns.
#[derive(Debug, Clone, Copy)]
pub struct ModuleSpec {
    pub name: &'static str,
    pub apps: &'static [&'static str],
    pub tables: &'static [&'static str],
    /// Rows a clean seed tries to create; used by `preview` before enabling.
    pub planned_rows: usize,
}

/// The common app pack modules implemented today. Vertical overlays live in
/// `overlays.rs` and never own tables; they compose over these modules.
pub const MODULES: &[ModuleSpec] = &[
    ModuleSpec {
        name: "pos",
        apps: &["pos"],
        tables: &["pos_products", "pos_orders"],
        planned_rows: 5,
    },
    ModuleSpec {
        name: "products",
        apps: &["products"],
        tables: super::layers::PRODUCT_TABLES,
        planned_rows: 28,
    },
    ModuleSpec {
        name: "automations",
        apps: &["automations"],
        tables: super::layers::AUTOMATION_TABLES,
        planned_rows: 14,
    },
    ModuleSpec {
        name: "people",
        apps: &["people", "xrm"],
        tables: super::layers::PEOPLE_TABLES,
        planned_rows: 27,
    },
    ModuleSpec {
        name: "calendar",
        apps: &["calendar"],
        tables: &[
            "calendars",
            "calendar_events",
            "calendar_resources",
            "calendar_resource_bookings",
            "calendar_event_attendees",
            "calendar_event_reminders",
            "calendar_shares",
        ],
        planned_rows: 13,
    },
    ModuleSpec {
        name: "tickets",
        apps: &["tickets"],
        tables: &[
            "support_tickets",
            "ticket_categories",
            "ticket_sla_policies",
            "ticket_canned_responses",
            "ticket_tags",
            "ticket_comments",
            "ticket_kb_articles",
        ],
        planned_rows: 20,
    },
    ModuleSpec {
        name: "billing",
        apps: &["billing"],
        tables: &["billing_invoices", "billing_invoice_items", "billing_quotes", "billing_quote_items"],
        planned_rows: 5,
    },
    ModuleSpec {
        name: "office",
        apps: &["docs", "sheet", "slides", "paper", "drive"],
        tables: &["drive_files", "drive_shares", "drive_starred"],
        planned_rows: 16,
    },
    ModuleSpec {
        name: "analytics",
        apps: &["analytics"],
        tables: &["dashboards", "dashboard_widgets", "dashboard_data_sources"],
        planned_rows: 3,
    },
    ModuleSpec {
        name: "approvals",
        apps: &["approvals"],
        tables: &["approval_chains", "approval_requests"],
        planned_rows: 2,
    },
    ModuleSpec {
        name: "attendant",
        apps: &["attendant", "handoff"],
        tables: &["attendant_queues", "handoff_queue", "handoff_events", "user_sessions"],
        planned_rows: 4,
    },
    ModuleSpec {
        name: "banking",
        apps: &["banking"],
        tables: &["bank_transactions", "banking_feed_accounts"],
        planned_rows: 2,
    },
    ModuleSpec {
        name: "tax",
        apps: &["tax"],
        tables: super::layers::TAX_TABLES,
        planned_rows: 8,
    },
    ModuleSpec {
        name: "kyc",
        apps: &["kyc"],
        tables: &["identity_profiles", "identity_kyc_workflows", "identity_documents", "identity_faces", "identity_kyc_decisions", "identity_signatures", "identity_signed_documents", "identity_certificates"],
        planned_rows: 16,
    },
    ModuleSpec {
        name: "fraud",
        apps: &["fraud"],
        tables: &["fraud_rules", "fraud_events"],
        planned_rows: 2,
    },
    ModuleSpec {
        name: "hr",
        apps: &["hr", "timeclock"],
        tables: super::layers::HR_TABLES,
        planned_rows: 38,
    },
    ModuleSpec {
        name: "learn",
        apps: &["learn"],
        tables: super::learn::TABLES,
        planned_rows: super::learn::PLANNED_ROWS,
    },
    ModuleSpec {
        name: "lists",
        apps: &["lists"],
        // People owns xrm_contacts. Lists tracks its synthetic candidates by ledger row.
        tables: &["marketing_lists", "marketing_contacts", "marketing_list_contacts", "marketing_suppressions"],
        planned_rows: 13,
    },
    ModuleSpec {
        name: "projects",
        apps: &["project", "plan"],
        tables: super::layers::PROJECT_TABLES,
        planned_rows: 4,
    },
    ModuleSpec {
        name: "tasks",
        apps: &["tasks"],
        tables: super::layers::TASKS_TABLES,
        planned_rows: 14,
    },
    ModuleSpec {
        name: "workspace",
        apps: &["workspace"],
        tables: &["workspaces", "workspace_pages"],
        planned_rows: 2,
    },
    ModuleSpec {
        name: "translation",
        apps: &["translation"],
        tables: super::layers::TRANSLATION_TABLES,
        planned_rows: 11,
    },
    ModuleSpec {
        name: "meet",
        apps: &["meet", "minutes"],
        tables: &[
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
        ],
        planned_rows: 28,
    },
    ModuleSpec {
        name: "canvas",
        apps: &["canvas", "designer"],
        tables: &["canvases", "canvas_elements"],
        planned_rows: 2,
    },
    ModuleSpec {
        name: "memory",
        apps: &["memory"],
        tables: &["bot_memory_extended"],
        planned_rows: 1,
    },
    ModuleSpec {
        name: "monitoring",
        apps: &["monitoring"],
        tables: &["monitoring_cameras", "monitoring_alert_rules"],
        planned_rows: 2,
    },
    ModuleSpec {
        name: "vision",
        apps: &["vision"],
        tables: &["monitoring_events"],
        planned_rows: 1,
    },
    ModuleSpec {
        name: "integrations",
        apps: &["integrations"],
        tables: &["integration_connections"],
        planned_rows: 1,
    },
    ModuleSpec {
        name: "research",
        apps: &["research"],
        tables: &["research_projects", "research_findings"],
        planned_rows: 2,
    },
    ModuleSpec {
        name: "notes",
        apps: &["notes", "notepad"],
        tables: &["app_notes"],
        planned_rows: 2,
    },
    ModuleSpec {
        name: "goals",
        apps: &["goals"],
        tables: &["okr_objectives", "okr_key_results"],
        planned_rows: 3,
    },
    ModuleSpec {
        name: "media",
        apps: &["player", "jukebox"],
        tables: &["player_playlists", "player_playlist_items", "player_playback_events"],
        planned_rows: 3,
    },
    ModuleSpec {
        name: "video",
        apps: &["video"],
        tables: &["video_projects"],
        planned_rows: 1,
    },
    ModuleSpec {
        name: "retail",
        apps: &["retail"],
        tables: &["retail_branches", "retail_promotions", "retail_suppliers", "retail_product_stock", "retail_product_prices", "retail_stock_movements", "retail_reorders"],
        planned_rows: 14,
    },
    ModuleSpec {
        name: "database",
        apps: &["database"],
        tables: &["database_saved_queries"],
        planned_rows: 1,
    },
];

/// The common pack module that owns an app, if any.
pub fn module_for(app: &str) -> Option<&'static ModuleSpec> {
    MODULES.iter().find(|module| module.apps.contains(&app))
}

macro_rules! pack {
    ($app:literal, $module:literal, $status:ident, $reason:literal) => {
        AppPack {
            app: $app,
            module: $module,
            status: PackStatus::$status,
            reason: $reason,
        }
    };
}

/// Every registry app, whether a pack exists. A missing row here is a bug:
/// `preview` cannot claim to inventory the suite without it.
pub const APP_INVENTORY: &[AppPack] = &[
    pack!("about", "", Unsupported, "static page: client fixture only"),
    pack!("analytics", "analytics", Supported, "sample dashboard, widget and data source"),
    pack!("approvals", "approvals", Supported, "sample approval chain and pending request"),
    pack!("attendant", "attendant", Supported, "sample queue and handoff case"),
    pack!("automations", "automations", Supported, "inactive sample schedules, run steps/spans, skipped delivery outcomes and one paused deterministic non-email webhook outcome; fixture never triggers a run or sends a message"),
    pack!("banking", "banking", Supported, "sample bank account and transactions; no payment capture"),
    pack!("billing", "billing", Supported, "draft invoices and quotes only; no payment rows"),
    pack!("browser", "", Unsupported, "client-only browser state: client fixture"),
    pack!("calculator", "", Unsupported, "pure client-side state"),
    pack!("calendar", "calendar", Supported, "sample calendar, events, resource and attendee"),
    pack!("campaigns", "", Blocked, "campaigns send real messages"),
    pack!("canvas", "canvas", Supported, "sample canvas and element"),
    pack!("chat", "", Unsupported, "chat is user conversation: client fixture only"),
    pack!("clock", "", Unsupported, "pure client-side clock"),
    pack!("database", "database", Supported, "sample saved query"),
    pack!("designer", "canvas", Supported, "sample designer dialog on the sample canvas"),
    pack!("desktop", "", Unsupported, "shell: client fixture only"),
    pack!("docs", "office", Supported, "sample Drive document metadata and share"),
    pack!("drive", "office", Supported, "sample Drive folder, file, share and star rows"),
    pack!("editor", "", Unsupported, "editor buffers are user-owned: client fixture"),
    pack!("events", "", Blocked, "admin event stream reflects real runtime events"),
    pack!("fraud", "fraud", Supported, "sample fraud rule and flagged event"),
    pack!("goals", "goals", Supported, "sample objective and key result"),
    pack!("handoff", "attendant", Supported, "sample handoff queue item and event"),
    pack!("hr", "hr", Supported, "sample holiday and attendance rows"),
    pack!("integrations", "integrations", Supported, "disabled sample connector without credentials"),
    pack!("jukebox", "media", Supported, "sample completed audio playlist item"),
    pack!("kyc", "kyc", Supported, "synthetic profiles, workflows, evidence, decision, signatures and certificate"),
    pack!("learn", "learn", Supported, "courses, lessons, progress, quiz attempt, certificate, assignment and path"),
    pack!("lists", "lists", Supported, "static audience, dynamic segment, five contacts and one opt-out"),
    pack!("mail", "", Blocked, "sample data never sends or queues mail"),
    pack!("meet", "meet", Supported, "sample room, minutes and two scheduled synthetic rooms with participants, chat, polls, transcripts, metadata-only recordings and a ready-media recording/transcript"),
    pack!("memory", "memory", Supported, "sample bot memory row"),
    pack!("migration", "", Blocked, "migration jobs are operator-owned"),
    pack!("minutes", "meet", Supported, "sample minutes and action item"),
    pack!("monitoring", "monitoring", Supported, "sample camera and alert rule"),
    pack!("notepad", "notes", Supported, "sample sticky note"),
    pack!("notes", "notes", Supported, "sample note"),
    pack!("o365", "", Blocked, "connected account data is operator-owned"),
    pack!("paper", "office", Supported, "sample paper document metadata in Drive"),
    pack!("people", "people", Supported, "sample customer contacts"),
    pack!("photos", "", Unsupported, "media files are user-owned: client fixture"),
    pack!("plan", "projects", Supported, "sample plan snapshot and execution plan"),
    pack!("player", "media", Supported, "sample playlist, item and playback event"),
    pack!("plugins", "", Blocked, "installed plugins are operator-owned"),
    pack!("pos", "pos", Supported, "sample products, orders and a return"),
    pack!("preview", "", Unsupported, "shell preview: client fixture only"),
    pack!("products", "products", Supported, "sample catalog, categories, prices and stock"),
    pack!("project", "projects", Supported, "sample project and project task"),
    pack!("recycle", "", Unsupported, "reflects real deleted rows: client fixture"),
    pack!("research", "research", Supported, "sample research project and finding"),
    pack!("retail", "retail", Supported, "sample retail branch and promotion"),
    pack!("settings", "", Blocked, "configuration is operator-owned"),
    pack!("sheet", "office", Supported, "sample Drive workbook metadata and share"),
    pack!("slides", "office", Supported, "sample Drive deck metadata and share"),
    pack!("social", "", Blocked, "social posts are outbound messages"),
    pack!("store", "", Blocked, "checkout can charge a real payment"),
    pack!("tasks", "tasks", Supported, "sample task and redistribution candidates with capacity, skills and leave"),
    pack!("tax", "tax", Supported, "sample fiscal documents, SPED periods and calculation history"),
    pack!("templates", "", Blocked, "templates are tenant-owned"),
    pack!("terminal", "", Unsupported, "terminal sessions are client state"),
    pack!("tickets", "tickets", Supported, "sample support tickets"),
    pack!("timeclock", "hr", Supported, "sample time clock entry"),
    pack!("timer", "", Unsupported, "pure client-side timer"),
    pack!("translation", "translation", Supported, "sample glossary, job and segment"),
    pack!("vault", "", Blocked, "secrets are never sample data"),
    pack!("vibe", "", Blocked, "projects raise real VMs"),
    pack!("video", "video", Supported, "sample video project"),
    pack!("vision", "vision", Supported, "sample vision evidence event"),
    pack!("weather", "", Blocked, "no live provider calls in branch packs; local fixture preferences are reserved for the demo account"),
    pack!("workspace", "workspace", Supported, "sample workspace page and comment"),
    pack!("xrm", "people", Supported, "sample customer contacts, lead and activity"),
];
