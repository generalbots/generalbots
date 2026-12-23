//! Offline Rust botcheck regressions for issue #4338.
//!
//! These checks read the shipped UI, server, bootstrap and locale sources. They
//! do not start a browser, server, Node, Python or a nested Cargo build.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "missing {label}: {needle}");
}

fn absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "unexpected {label}: {needle}");
}

#[test]
fn mcp_panel_is_mounted_once_in_the_vibe_shell_and_toolbar_command_path() {
    let shell = read("botui/ui/suite/partials/vibe.html");
    let partial = read("botui/ui/suite/partials/vibe-mcp-panel.html");
    let build = read("botui/ui/suite/vibe/vibe-shell/toolbar/05_build.js");
    let palettes = read("botui/ui/suite/vibe/vibe-shell/20_palettes.js");
    let registry = read("botui/ui/suite/js/command-registry.js");
    let desktop = read("botui/ui/suite/desktop.html");

    assert_eq!(
        shell.matches("id=\"vibeMcpPanel\"").count(),
        1,
        "the Vibe shell mounts exactly one MCP panel"
    );
    assert_eq!(
        partial.matches("id=\"vibeMcpPanel\"").count(),
        1,
        "the standalone MCP partial still defines one panel"
    );
    assert_eq!(
        shell.matches("/suite/js/vibe-mcp.js").count(),
        1,
        "the Vibe shell loads the MCP controller once"
    );
    contains(&shell, "id=\"vibeMcpRun\"", "run context region");
    contains(&shell, "id=\"vibeMcpBot\"", "bot context region");
    contains(&shell, "role=\"status\" aria-live=\"polite\"", "status announcement");
    contains(&shell, "data-i18n=\"vibe-mcp-check-all\"", "localized check-all button");
    contains(&partial, "id=\"vibeMcpRun\"", "standalone run context region");
    contains(&partial, "id=\"vibeMcpBot\"", "standalone bot context region");

    contains(&build, "\"vibe-palette-mcp\"", "toolbar MCP command");
    contains(&build, "data-gb-command", "toolbar command decoration");
    contains(&build, "\"vibe.mcp\"", "toolbar keyboard command id");
    contains(&build, "vibe-mcp-toolbar", "localized toolbar label");
    contains(&palettes, "root: \"vibeMcpPanel\"", "single panel root");
    contains(&palettes, "window.vibeMcp.refreshServers()", "palette opens the existing controller");
    contains(&registry, "\"vibe.mcp\"", "registered Vibe MCP command");
    contains(&registry, "vibe-mcp-servers", "command label uses the MCP catalog key");
    contains(&desktop, "command-registry.js", "desktop loads the command registry");
}

#[test]
fn mcp_actions_resolve_the_authorized_bot_and_drop_stale_project_results() {
    let mcp = read("botui/ui/suite/js/vibe-mcp.js");

    contains(&mcp, "_isSafeBotId", "bot id validation");
    contains(&mcp, "/^[A-Za-z0-9][A-Za-z0-9_-]{0,127}$/", "safe bot id shape");
    contains(&mcp, "/api/vibe/projects/", "project-to-bot mapping lookup");
    contains(&mcp, "_setBotContext", "visible resolved bot context");
    contains(&mcp, "vibe-mcp-bot", "localized bot context key");
    contains(&mcp, "data-bot-id", "bot context data attribute");
    contains(&mcp, "_fetchRunContext", "selected/latest run context resolution");
    contains(&mcp, "_setRunContext", "visible run context");
    contains(&mcp, "vibe-mcp-run", "localized run context key");
    contains(&mcp, "data-run-id", "run context data attribute");
    contains(&mcp, "gb:vibe-run-context", "run context event subscription");
    contains(&mcp, "projectId === self._projectId()", "cache only the current project mapping");
    contains(&mcp, "_stillOnProject", "stale project guard");
    contains(&mcp, "seq !== self._state.seq || projectId !== self._projectId()", "stale list guard");
    contains(&mcp, "\"/api/sources/mcp?bot_id=\"", "list scoped to bot_id");
    contains(&mcp, "\"/api/sources/mcp/\" + encodeURIComponent(name) + \"/\" + (enable ? \"enable\" : \"disable\")", "toggle path");
    contains(&mcp, "\"?bot_id=\" + encodeURIComponent(botId)", "toggle scoped to bot_id");
    contains(&mcp, "\"/test?bot_id=\" + encodeURIComponent(botId)", "probe scoped to bot_id");
    contains(&mcp, "vibe-mcp-no-bot-mapping", "clear unavailable mapping state");
    contains(&mcp, "vibe-mcp-project-map-failed", "clear mapping failure state");

    let toggle = mcp
        .split_once("toggleServer: function (name, enable)")
        .map(|(_, tail)| tail)
        .unwrap_or("");
    contains(toggle, "self._stillOnProject(projectId)", "toggle ignores obsolete projects");
    contains(toggle, "self._revertSwitch(name, enable)", "toggle reverts the switch");

    let probe = mcp
        .split_once("testServer: function (name)")
        .map(|(_, tail)| tail)
        .unwrap_or("");
    contains(probe, "self._stillOnProject(projectId)", "probe ignores obsolete projects");

    let check_all = mcp
        .split_once("checkAll: function ()")
        .map(|(_, tail)| tail)
        .unwrap_or("");
    contains(check_all, "self._stillOnProject(projectId)", "check-all stops after project switch");
}

#[test]
fn mcp_requests_check_transport_body_revert_and_read_back_persisted_state() {
    let mcp = read("botui/ui/suite/js/vibe-mcp.js");

    contains(&mcp, "if (!response.ok)", "HTTP status checked");
    contains(&mcp, "contentType.indexOf(\"application/json\")", "JSON content type checked");
    contains(&mcp, "data && (data.error || data.message)", "error body parsed for HTTP failures");
    contains(&mcp, "data.success !== true", "HTTP 200 failure body rejected");
    contains(&mcp, "_revertSwitch", "switch revert helper");
    contains(&mcp, "input.checked = !enable", "failed toggle restores checkbox");
    contains(&mcp, "var readBack = self.refreshServers();", "failure reads back persisted state");
    contains(&mcp, "self._showErrorBanner(message);", "failure shows retry banner");
    contains(&mcp, "mcp-retry-btn", "retry button");
    contains(&mcp, "vibe-mcp-toggle-failed", "localized toggle failure");
    absent(&mcp, "body: \"\"", "empty toggle body");
}

#[test]
fn mcp_csv_update_preserves_short_and_quoted_records() {
    let handler = read("botserver/crates/botsources/src/handlers/mcp_handlers/handle_list_mcp_servers_json.rs");

    let writer = handler
        .split_once("pub(super) fn set_mcp_server_enabled")
        .map(|(_, tail)| tail)
        .unwrap_or("");
    contains(writer, "while new_columns.len() < 6", "short rows padded to enabled column");
    contains(writer, "new_columns.get_mut(5)", "enabled column updated");
    contains(writer, "csv_escape_column(column)", "every rewritten column is escaped");
    contains(writer, "value.replace('\"', \"\\\"\\\"\")", "quotes escaped");
    contains(writer, "MCP server '{}' not found", "missing row error");
    absent(writer, "new_columns.join(\",\")", "raw join without escaping");
    contains(&handler, "pub(super) fn parse_csv_columns", "quoted CSV parser");
}

#[test]
fn bot_projects_link_payload_bot_id_for_both_adopted_and_created_prod_rows() {
    let ensure = read("botserver/crates/botvibe/src/bootstrap/ensure.rs");

    contains(&ensure, "let prod_id = match find_branch_bot", "created bot id kept");
    contains(&ensure, "serde_json::json!({ \"bot_id\": prod_id.to_string() })", "payload records actual bot id");
    contains(&ensure, "UPDATE vibe_projects SET payload = payload || $2::jsonb", "project payload link written");
    contains(&ensure, "created PROD bot", "creation path retained");
    contains(&ensure, "adopted bot", "adoption path retained");
}

#[test]
fn mcp_locale_catalogs_cover_toolbar_bot_context_and_panel_strings() {
    let keys = [
        "vibe-mcp-toolbar",
        "vibe-mcp-bot",
        "vibe-mcp-run",
        "vibe-mcp-run-none",
        "vibe-mcp-run-state",
        "vibe-mcp-run-calls",
        "vibe-mcp-check-all",
        "vibe-mcp-check",
        "vibe-mcp-select-project",
        "vibe-mcp-no-bot-mapping",
        "vibe-mcp-project-map-failed",
        "vibe-mcp-empty",
        "vibe-mcp-invalid-response",
        "vibe-mcp-http-error",
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/apps.ftl"));
        for key in keys {
            let needle = format!("\n{key} = ");
            assert!(
                catalog.contains(&needle),
                "{locale} is missing MCP key {key}"
            );
        }
        let bot_line = catalog
            .lines()
            .find(|line| line.starts_with("vibe-mcp-bot = "))
            .unwrap_or("");
        assert!(
            bot_line.contains("{bot}"),
            "{locale} bot context keeps the {{bot}} placeholder"
        );
    }
}
