//! App inventory and pack plan for branch sample data (#3382).

/// Support state of one registry app in the sample pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackStatus {
    /// A seed pack exists and is safe to enable.
    Supported,
    /// No pack exists yet; enabling does nothing for this app.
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

/// The packs implemented today. Keep the table list complete: `disable` uses
/// the ledger, but `preview` and the guard tests use this inventory.
pub const MODULES: &[ModuleSpec] = &[
    ModuleSpec {
        name: "pos",
        apps: &["pos"],
        tables: &["pos_products", "pos_orders"],
        planned_rows: 6,
    },
    ModuleSpec {
        name: "products",
        apps: &["products"],
        tables: &[
            "products",
            "product_price_lists",
            "product_prices",
            "product_variations",
            "product_stock",
        ],
        planned_rows: 12,
    },
    ModuleSpec {
        name: "people",
        apps: &["people", "xrm"],
        tables: &["xrm_contacts"],
        planned_rows: 3,
    },
    ModuleSpec {
        name: "calendar",
        apps: &["calendar"],
        tables: &["calendars", "calendar_events"],
        planned_rows: 3,
    },
    ModuleSpec {
        name: "tickets",
        apps: &["tickets"],
        tables: &["support_tickets"],
        planned_rows: 2,
    },
    ModuleSpec {
        name: "billing",
        apps: &["billing"],
        tables: &["billing_invoices", "billing_invoice_items"],
        planned_rows: 3,
    },
];

/// The pack that owns an app, if any.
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
    pack!("about", "", Unsupported, "static page: nothing to seed"),
    pack!("analytics", "", Unsupported, "dashboards read other packs"),
    pack!(
        "approvals",
        "",
        Unsupported,
        "workflow approvals are user-owned"
    ),
    pack!(
        "attendant",
        "",
        Unsupported,
        "no branch-scoped queue pack yet"
    ),
    pack!(
        "automations",
        "",
        Blocked,
        "outbound automations are never started"
    ),
    pack!(
        "banking",
        "",
        Unsupported,
        "financial accounts are real data"
    ),
    pack!(
        "billing",
        "billing",
        Supported,
        "draft invoices only; no payment rows"
    ),
    pack!("browser", "", Unsupported, "no branch-scoped browser state"),
    pack!("calculator", "", Unsupported, "pure client-side state"),
    pack!(
        "calendar",
        "calendar",
        Supported,
        "sample calendar and events"
    ),
    pack!("campaigns", "", Blocked, "campaigns send real messages"),
    pack!(
        "canvas",
        "",
        Unsupported,
        "no branch-scoped canvas pack yet"
    ),
    pack!(
        "chat",
        "",
        Unsupported,
        "chat is user conversation, never demo"
    ),
    pack!("clock", "", Unsupported, "pure client-side clock"),
    pack!("clock-widget", "", Unsupported, "pure client-side widget"),
    pack!("compliance", "", Unsupported, "audit evidence must be real"),
    pack!("concierge", "", Unsupported, "agent plans are user-owned"),
    pack!(
        "database",
        "",
        Unsupported,
        "no branch-scoped saved queries"
    ),
    pack!(
        "designer",
        "",
        Unsupported,
        "no branch-scoped designer pack"
    ),
    pack!("desktop", "", Unsupported, "shell: nothing to seed"),
    pack!("docs", "", Unsupported, "documents are user-owned"),
    pack!("drive", "", Unsupported, "files are user-owned"),
    pack!("editor", "", Unsupported, "editor buffers are user-owned"),
    pack!("events", "", Unsupported, "no branch-scoped event pack yet"),
    pack!("fraud", "", Unsupported, "no branch-scoped fraud pack yet"),
    pack!("goals", "", Unsupported, "goals are user-owned"),
    pack!(
        "handoff",
        "",
        Unsupported,
        "no branch-scoped handoff pack yet"
    ),
    pack!("hr", "", Unsupported, "people records are real data"),
    pack!(
        "integrations",
        "",
        Unsupported,
        "connections hold real credentials"
    ),
    pack!("jukebox", "", Unsupported, "pure client-side media"),
    pack!("kyc", "", Unsupported, "identity data must be real"),
    pack!("learn", "", Unsupported, "no branch-scoped course pack yet"),
    pack!("lists", "", Unsupported, "no branch-scoped list pack yet"),
    pack!(
        "mail",
        "",
        Blocked,
        "sample data never sends or queues mail"
    ),
    pack!("meet", "", Unsupported, "no branch-scoped meeting pack yet"),
    pack!("memory", "", Unsupported, "agent memory is user-owned"),
    pack!(
        "migration",
        "",
        Unsupported,
        "migration jobs are operator-owned"
    ),
    pack!(
        "minutes",
        "",
        Unsupported,
        "no branch-scoped minutes pack yet"
    ),
    pack!(
        "monitoring",
        "",
        Unsupported,
        "monitoring reflects the real service"
    ),
    pack!("notepad", "", Unsupported, "notes are user-owned"),
    pack!("notes", "", Unsupported, "notes are user-owned"),
    pack!("o365", "", Unsupported, "connected account data"),
    pack!("paper", "", Unsupported, "documents are user-owned"),
    pack!("people", "people", Supported, "sample customer contacts"),
    pack!("photos", "", Unsupported, "media is user-owned"),
    pack!("plan", "", Unsupported, "plans are user-owned"),
    pack!("player", "", Unsupported, "pure client-side media"),
    pack!(
        "plugins",
        "",
        Unsupported,
        "installed plugins are operator-owned"
    ),
    pack!(
        "pos",
        "pos",
        Supported,
        "sample products, orders and a return"
    ),
    pack!("preview", "", Unsupported, "shell: nothing to seed"),
    pack!(
        "products",
        "products",
        Supported,
        "sample catalog, prices and stock"
    ),
    pack!(
        "project",
        "",
        Unsupported,
        "no branch-scoped project pack yet"
    ),
    pack!("recycle", "", Unsupported, "reflects deleted real rows"),
    pack!("research", "", Unsupported, "hidden app: not advertised"),
    pack!(
        "retail",
        "",
        Unsupported,
        "no branch-scoped retail pack yet"
    ),
    pack!(
        "settings",
        "",
        Unsupported,
        "configuration is operator-owned"
    ),
    pack!("sheet", "", Unsupported, "spreadsheets are user-owned"),
    pack!("slides", "", Unsupported, "presentations are user-owned"),
    pack!("social", "", Unsupported, "posts are outbound messages"),
    pack!("store", "", Blocked, "checkout can charge a real payment"),
    pack!("tasks", "", Unsupported, "tasks are not branch-scoped"),
    pack!("tax", "", Unsupported, "fiscal documents are real data"),
    pack!("templates", "", Unsupported, "templates are tenant-owned"),
    pack!("terminal", "", Unsupported, "shell: nothing to seed"),
    pack!("tickets", "tickets", Supported, "sample support tickets"),
    pack!("timeclock", "", Unsupported, "time entries are real data"),
    pack!("timer", "", Unsupported, "pure client-side timer"),
    pack!(
        "translation",
        "",
        Unsupported,
        "catalogues are shipped assets"
    ),
    pack!("vault", "", Unsupported, "secrets are never sample data"),
    pack!("vibe", "", Unsupported, "projects raise real VMs"),
    pack!("video", "", Unsupported, "media is user-owned"),
    pack!("vision", "", Unsupported, "models work on real media"),
    pack!("weather", "", Unsupported, "live external data"),
    pack!("workspace", "", Unsupported, "pages are user-owned"),
    pack!("xrm", "people", Supported, "sample customer contacts"),
];
