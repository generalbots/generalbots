use super::support::{forbid, read, require};
use std::path::Path;

pub(crate) fn check_pane_regressions(root: &Path, problems: &mut Vec<String>) {
    let video = read(root, "botui/ui/suite/video/video.css", problems);
    require(
        &video,
        &[
            "container: video-content / inline-size;",
            "@container video-content (max-width: 1024px)",
            "@container video-content (max-width: 600px)",
            "width: min(480px, calc(100vw - 24px));",
            "width: min(480px, calc(100cqw - 24px));",
            "max-height: min(80vh, calc(100dvh - 24px));",
        ],
        "botui/ui/suite/video/video.css",
        problems,
    );

    let fraud = read(root, "botui/ui/suite/fraud/fraud.css", problems);
    require(
        &fraud,
        &[
            "container: fraud-content / inline-size;",
            "@container fraud-content (max-width: 700px)",
            "width: min(500px, calc(100cqw - 24px));",
            "overflow-x: auto;",
        ],
        "botui/ui/suite/fraud/fraud.css",
        problems,
    );

    let tax = read(root, "botui/ui/suite/tax/tax.css", problems);
    require(
        &tax,
        &[
            "container: tax-content / inline-size;",
            "@container tax-content (max-width: 768px)",
            "width: min(560px, calc(100cqw - 24px));",
            "overflow-x: auto;",
        ],
        "botui/ui/suite/tax/tax.css",
        problems,
    );

    let jukebox = read(root, "botui/ui/suite/jukebox/jukebox.css", problems);
    require(
        &jukebox,
        &[
            "container: jukebox-app / size;",
            "@container jukebox-app (max-width: 520px)",
            "@container jukebox-app (max-height: 530px)",
            "overflow-y: auto;",
            "min-height: 44px;",
        ],
        "botui/ui/suite/jukebox/jukebox.css",
        problems,
    );

    let workspace_html = read(root, "botui/ui/suite/workspace/workspace.html", problems);
    require(
        &workspace_html,
        &[
            "id=\"workspace-sidebar-toggle\"",
            "id=\"workspace-sidebar-close\"",
            "id=\"workspace-sidebar-backdrop\"",
            "data-i18n-aria-label=\"sidebar-toggle\"",
            "data-i18n-aria-label=\"action-close\"",
            "/suite/workspace/workspace-mobile.js",
            "/suite/workspace/workspace-mobile.css",
        ],
        "botui/ui/suite/workspace/workspace.html",
        problems,
    );
    let workspace_css = read(root, "botui/ui/suite/workspace/workspace-mobile.css", problems);
    require(
        &workspace_css,
        &[
            "container: workspace-app / inline-size;",
            "@container workspace-app (max-width: 768px)",
            ".workspace-app .workspace-sidebar.open",
            ".workspace-app .workspace-mobile-bar",
            ".workspace-app .workspace-sidebar-backdrop:not([hidden])",
        ],
        "botui/ui/suite/workspace/workspace-mobile.css",
        problems,
    );
    let workspace_js = read(root, "botui/ui/suite/workspace/workspace-mobile.js", problems);
    require(
        &workspace_js,
        &[
            "\"use strict\";",
            ".gb-window-narrow",
            "aria-expanded",
            "ResizeObserver",
            "Escape",
        ],
        "botui/ui/suite/workspace/workspace-mobile.js",
        problems,
    );
    let workspace_members = read(root, "botui/ui/suite/workspace/workspace-members.js", problems);
    require(
        &workspace_members,
        &["gb-window-narrow", "getBoundingClientRect"],
        "botui/ui/suite/workspace/workspace-members.js",
        problems,
    );

    let browser_chrome = read(root, "botui/ui/suite/browser/browser-chrome.css", problems);
    require(
        &browser_chrome,
        &[
            "@media (max-width: 600px)",
            ".gb-window-narrow .browser-toolbar { flex-wrap: wrap;",
            ".gb-window-narrow .browser-url-bar { order: 3; flex: 1 1 100%; min-width: 0; }",
        ],
        "botui/ui/suite/browser/browser-chrome.css",
        problems,
    );
    let browser_embed = read(root, "botui/ui/suite/browser/browser-embed.css", problems);
    require(
        &browser_embed,
        &["width: min(380px, calc(100% - 24px));"],
        "botui/ui/suite/browser/browser-embed.css",
        problems,
    );

    let terminal = read(root, "botui/ui/suite/css/terminal-mobile.css", problems);
    require(
        &terminal,
        &[
            "container: term-root / inline-size;",
            "@container term-root (max-width: 520px)",
            "min-height: 44px;",
        ],
        "botui/ui/suite/css/terminal-mobile.css",
        problems,
    );
    let terminal_html = read(root, "botui/ui/suite/partials/terminal.html", problems);
    require(
        &terminal_html,
        &["/suite/css/terminal-mobile.css"],
        "botui/ui/suite/partials/terminal.html",
        problems,
    );

    let services_grid = read(root, "botui/ui/suite/monitoring/services-grid.css", problems);
    require(
        &services_grid,
        &[
            ".services-container { container: services-content / inline-size; }",
            "width: min(450px, 100cqw);",
            "right: calc(-1 * min(450px, 100cqw));",
            "height: calc(100dvh - 64px);",
        ],
        "botui/ui/suite/monitoring/services-grid.css",
        problems,
    );
    let services_responsive = read(root, "botui/ui/suite/monitoring/services-responsive.css", problems);
    require(
        &services_responsive,
        &[
            "@container services-content (max-width: 768px)",
            "width: 100cqw; right: -100cqw;",
        ],
        "botui/ui/suite/monitoring/services-responsive.css",
        problems,
    );
    let home_dashboard = read(root, "botui/ui/suite/monitoring/home-dashboard-inline.css", problems);
    forbid(
        &home_dashboard,
        &["min-height: 600px;"],
        "botui/ui/suite/monitoring/home-dashboard-inline.css",
        problems,
    );

    let events = read(root, "botui/ui/suite/events/events.css", problems);
    require(
        &events,
        &[
            "minmax(min(100%, 320px), 1fr)",
            ".gb-window-narrow .events-stream-grid { grid-template-columns: minmax(0, 1fr); }",
            ".gb-window-narrow .events-filter { flex: 1 1 100%; min-width: 0; max-width: 100%; }",
        ],
        "botui/ui/suite/events/events.css",
        problems,
    );

    let automations = read(root, "botui/ui/suite/automations/automations-board.css", problems);
    require(
        &automations,
        &[
            "minmax(min(100%, 320px), 1fr)",
            ".gb-window-narrow .auto-header",
            ".gb-window-narrow .auto-lane",
        ],
        "botui/ui/suite/automations/automations-board.css",
        problems,
    );

    let lists = read(root, "botui/ui/suite/lists/lists.css", problems);
    require(
        &lists,
        &[
            "minmax(min(100%, 320px), 1fr)",
            ".gb-window-narrow .gb-segment-dialog",
            ".gb-window-narrow .gb-segment-body { grid-template-columns: minmax(0, 1fr);",
        ],
        "botui/ui/suite/lists/lists.css",
        problems,
    );

    let store = read(root, "botui/ui/suite/store/store.css", problems);
    require(
        &store,
        &[
            "container: store-content / inline-size;",
            "@container store-content (max-width: 720px)",
            "grid-template-columns: minmax(0, 1fr);",
        ],
        "botui/ui/suite/store/store.css",
        problems,
    );

    let database = read(root, "botui/ui/suite/database/database-row-editor.css", problems);
    require(
        &database,
        &[
            ".db-root { container: db-root / inline-size; }",
            ".db-chat-dock { width: min(380px, calc(100cqw - 24px)); }",
            "@container db-root (max-width: 720px)",
            ".db-layout { flex-direction: column; overflow-y: auto; }",
            ".db-modal-content {\n    width: 100%;",
        ],
        "botui/ui/suite/database/database-row-editor.css",
        problems,
    );

    let memory = read(root, "botui/ui/suite/memory/memory-layout.css", problems);
    require(
        &memory,
        &[
            "container: mem-app / inline-size;",
            "width: min(480px, calc(100cqw - 2rem));",
            "@container mem-app (max-width: 720px)",
        ],
        "botui/ui/suite/memory/memory-layout.css",
        problems,
    );

    let vault = read(root, "botui/ui/suite/vault/vault.css", problems);
    require(
        &vault,
        &[
            "container: vault-app / inline-size;",
            "width: min(640px, calc(100cqw - 2rem));",
        ],
        "botui/ui/suite/vault/vault.css",
        problems,
    );
    let vault_html = read(root, "botui/ui/suite/vault/vault.html", problems);
    require(
        &vault_html,
        &["/suite/vault/vault-mobile.css"],
        "botui/ui/suite/vault/vault.html",
        problems,
    );
    let vault_mobile = read(root, "botui/ui/suite/vault/vault-mobile.css", problems);
    require(
        &vault_mobile,
        &[
            "@container vault-app (max-width: 1000px)",
            "@container vault-app (max-width: 600px)",
            ".vault-main.has-drawer .vault-table-wrap { display: none; }",
        ],
        "botui/ui/suite/vault/vault-mobile.css",
        problems,
    );

    let tickets_css = read(root, "botui/ui/suite/tickets/tickets-list-partials/01_tickets-container.css", problems);
    require(
        &tickets_css,
        &["container: tickets-content / inline-size;"],
        "botui/ui/suite/tickets/tickets-list-partials/01_tickets-container.css",
        problems,
    );
    let tickets = read(root, "botui/ui/suite/tickets/tickets-responsive.css", problems);
    require(
        &tickets,
        &[
            "@container tickets-content (max-width: 900px)",
            "@container tickets-content (max-width: 768px)",
            "[data-gb-app=\"tickets\"] .tickets-list {\n        width: 100%;",
        ],
        "botui/ui/suite/tickets/tickets-responsive.css",
        problems,
    );

    let people_search = read(root, "botui/ui/suite/people/people-layout-search.css", problems);
    require(
        &people_search,
        &["container: people-content / inline-size;"],
        "botui/ui/suite/people/people-layout-search.css",
        problems,
    );
    let people_html = read(root, "botui/ui/suite/people/people.html", problems);
    require(
        &people_html,
        &["/suite/people/people-mobile.css"],
        "botui/ui/suite/people/people.html",
        problems,
    );
    let people = read(root, "botui/ui/suite/people/people-mobile.css", problems);
    require(
        &people,
        &[
            "@container people-content (max-width: 480px)",
            ".contact-panel {\n        width: 100%;",
        ],
        "botui/ui/suite/people/people-mobile.css",
        problems,
    );

    let handoff = read(root, "botui/ui/suite/handoff/handoff.css", problems);
    require(
        &handoff,
        &[
            ".gb-window-narrow .handoff-header",
            ".gb-window-narrow .handoff-modal-dialog",
            ".gb-window-narrow .handoff-catchup-item { grid-template-columns: minmax(0, 1fr); }",
        ],
        "botui/ui/suite/handoff/handoff.css",
        problems,
    );

    let recycle = read(root, "botui/ui/suite/recycle/recycle.css", problems);
    require(
        &recycle,
        &[
            "flex-wrap: wrap;",
            "min-block-size: 44px;",
            "container: recycle / inline-size;",
            "@container recycle (max-width: 600px)",
            "grid-template-columns: auto minmax(0, 1fr);",
            ".gb-recycle .recycle-restore { grid-column: 2; }",
            ".gb-recycle .recycle-list {\n        flex: none;\n        overflow: visible;",
            ".gb-recycle .recycle-status-text { flex-basis: 100%; }",
            "overflow-wrap: anywhere;",
        ],
        "botui/ui/suite/recycle/recycle.css",
        problems,
    );

    let photos = read(root, "botui/ui/suite/photos/photos.css", problems);
    require(
        &photos,
        &[
            ".gb-window-narrow .gb-photos .photos-toolbar",
            ".gb-window-narrow .gb-photos .photos-lb-desktop",
            "min-width: 44px; min-height: 44px;",
        ],
        "botui/ui/suite/photos/photos.css",
        problems,
    );
}
