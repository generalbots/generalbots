//! Fixed screen-source and focus tables for the artwork inventory.

pub const SCREEN_SOURCES: &[(&str, &[&str])] = &[
    ("admin", &["admin/index.html"]),
    ("auth", &["login.html"]),
    ("biometry", &["biometry/biometry.html"]),
    ("desktop", &["desktop.html"]),
    ("sales", &["sales/sales.html"]),
    ("sources", &["research/research.html"]),
    ("suite", &["desktop.html"]),
    ("templates-app", &["templates/templates.html"]),
    ("tools", &["settings/partials/16_protection.html"]),
    ("vdi", &["desktop/vdi.html"]),
    ("vibe-db", &["vibe/db.html"]),
    ("vibe-deploy", &["vibe/deploy.html"]),
    ("vibe-graph", &["vibe/graph.html"]),
    ("vibe-members", &["vibe/members.html"]),
    ("vibe-metering", &["vibe/members.html"]),
    ("vibe-metrics", &["vibe/metrics.html"]),
];

pub const SCREEN_FOCUS: &[(&str, &str)] = &[
    ("sources", r"sources-(panel|list)"),
    ("tools", r"protection"),
    ("vdi", r"vdi"),
];
