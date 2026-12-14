//! #3327 — the legacy XRM capability table and the GB home of each entry.
//!
//! One row per capability the legacy application offered. `route` names the
//! shipped GB surface that proves the capability survived the migration; a
//! `—` means there is no server surface (retained records or an explicit gap).
//! `compat::tests` pins every shipped route to the
//! [`SHIPPED_ROUTES`] list so the table cannot drift.

/// How a legacy capability is covered in GB today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    /// A first-class GB surface exists; `route` names it.
    Shipped,
    /// Deliberately retired: only the 410 hint remains (`/api/sales/*`).
    Retired,
    /// Records are retained for legal reasons and never imported.
    ArchiveOnly,
    /// Recognised, but no GB surface exists yet. An explicit, tested gap.
    Gap,
}

/// One row of the legacy → GB capability inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capability {
    /// Legacy XRM table area or API surface.
    pub legacy: &'static str,
    /// GB crate/module that owns the capability today.
    pub owner: &'static str,
    /// Canonical route, or `—` when the capability is not a server surface.
    pub route: &'static str,
    pub coverage: Coverage,
}

/// The GB surfaces that carry the legacy inventory. Every shipped row below
/// must name one of these paths; the app contract
/// (`issues/app-contracts/apps.toml`) documents the same canonical paths.
pub const SHIPPED_ROUTES: &[&str] = &[
    "/api/xrm/contacts",
    "/api/xrm/contacts/search",
    "/api/xrm/accounts",
    "/api/xrm/accounts/search",
    "/api/xrm/leads",
    "/api/xrm/leads/import",
    "/api/xrm/deals",
    "/api/xrm/opportunities",
    "/api/xrm/activities",
    "/api/xrm/pipeline/stages",
    "/api/xrm/stats",
    "/api/xrm/search",
    "/api/xrm/categories",
    "/api/xrm/pipelines",
    "/api/xrm/ideas",
    "/api/xrm/content",
    "/api/xrm/comments",
    "/api/xrm/links",
    "/api/xrm/tags",
    "/api/xrm/events",
    "/api/xrm/programmes",
    "/api/xrm/applications",
    "/api/xrm/intel/competitors",
    "/api/xrm/intel/keywords",
    "/api/xrm/intel/tools",
    "/api/xrm/intel/sources",
    "/api/xrm/intel/signals",
    "/api/xrm/intel/links",
    "/api/xrm/campaigns",
    "/api/xrm/lists",
    "/api/xrm/quotes",
    "/api/xrm/orders",
    "/api/xrm/revenue/attribution",
    "/api/xrm/audit",
    "/api/xrm/records/:entity/:id",
    "/api/people",
    "/api/people/teams",
    "/api/people/skills",
    "/api/products",
    "/api/products/price-lists",
    "/api/erp/inventory/items",
    "/api/billing/invoices",
    "/api/goals",
    "/api/docs",
    "/api/tasks",
    "/api/files/list",
    "/api/users",
    "/api/vault/items",
];

/// Legacy capability → shipped GB owner. Order follows the legacy app's own
/// menu: entities, content, marketing, commerce, workspace, directory.
pub const CAPABILITIES: &[Capability] = &[
    Capability {
        legacy: "accounts",
        owner: "botxrm::handlers::accounts",
        route: "/api/xrm/accounts",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "contacts",
        owner: "botxrm::handlers::contacts",
        route: "/api/xrm/contacts",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "leads",
        owner: "botxrm::handlers::deals",
        route: "/api/xrm/leads",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "deals/opportunities",
        owner: "botxrm::handlers::deals",
        route: "/api/xrm/deals",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "pipeline_stages",
        owner: "botxrm::stages",
        route: "/api/xrm/pipeline/stages",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "activities",
        owner: "botxrm::handlers::activities",
        route: "/api/xrm/activities",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "forecast/stats",
        owner: "botxrm::forecast",
        route: "/api/xrm/stats",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "categories",
        owner: "botxrm::categories",
        route: "/api/xrm/categories",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "ideas/content",
        owner: "botxrm::content",
        route: "/api/xrm/content",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "comments/links/tags",
        owner: "botxrm::content_meta",
        route: "/api/xrm/comments",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "programmes",
        owner: "botxrm::programmes",
        route: "/api/xrm/programmes",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "intel",
        owner: "botxrm::intel",
        route: "/api/xrm/intel/competitors",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "revenue_attribution",
        owner: "botxrm::revenue",
        route: "/api/xrm/revenue/attribution",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "record_notes",
        owner: "botxrm::content_meta (comments)",
        route: "/api/xrm/comments",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "free_notes",
        owner: "none — the notes/notepad apps are client-local",
        route: "—",
        coverage: Coverage::Gap,
    },
    Capability {
        legacy: "campaigns",
        owner: "botmarketing::campaigns",
        route: "/api/xrm/campaigns",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "marketing_lists",
        owner: "botmarketing::lists",
        route: "/api/xrm/lists",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "quotes",
        owner: "botsales::leads_quotes",
        route: "/api/xrm/quotes",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "orders",
        owner: "botsales::leads_quotes",
        route: "/api/xrm/orders",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "price_books",
        owner: "botproducts::list_price_lists",
        route: "/api/products/price-lists",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "products",
        owner: "botproducts",
        route: "/api/products",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "finance_ledger",
        owner: "botbilling",
        route: "/api/billing/invoices",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "attachments",
        owner: "botdrive",
        route: "/api/files/list",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "people",
        owner: "botpeople",
        route: "/api/people",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "teams",
        owner: "botpeople::teams",
        route: "/api/people/teams",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "jobs",
        owner: "botpeople",
        route: "/api/people/skills",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "users",
        owner: "botcoredirectory",
        route: "/api/users",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "okr",
        owner: "botanalytics::goals",
        route: "/api/goals",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "knowledge",
        owner: "botdocs",
        route: "/api/docs",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "work_items",
        owner: "bottasks",
        route: "/api/tasks",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "credentials",
        owner: "botserver::vault",
        route: "/api/vault/items",
        coverage: Coverage::Shipped,
    },
    Capability {
        legacy: "mailing_members",
        owner: "records retention",
        route: "—",
        coverage: Coverage::ArchiveOnly,
    },
    Capability {
        legacy: "datasets",
        owner: "records retention",
        route: "—",
        coverage: Coverage::ArchiveOnly,
    },
    Capability {
        legacy: "contact_qa",
        owner: "records retention",
        route: "—",
        coverage: Coverage::ArchiveOnly,
    },
    Capability {
        legacy: "sales_api",
        owner: "botxrm::routes_sales (410 tombstones)",
        route: "/api/xrm/deals",
        coverage: Coverage::Retired,
    },
    Capability {
        legacy: "crm_api",
        owner: "botxrm::compat (410 tombstones)",
        route: "/api/xrm",
        coverage: Coverage::Retired,
    },
];
