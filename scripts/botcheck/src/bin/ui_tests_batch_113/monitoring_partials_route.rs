use super::support::{
    count_matches, exists, find_index, line_count, read, repo_root, require_text,
};
use std::fs;
use std::path::{Path, PathBuf};

const BOOT: &str = "botui/ui/suite/monitoring/monitoring.html";
const MON_DIR: &str = "botui/ui/suite/monitoring";
const PARTIAL_DIR: &str = "botui/ui/suite/monitoring/partials/";
const PARTIAL_PREFIX: &str = "/suite/monitoring/partials/";
const BOOT_REF: &str = "/suite/monitoring/partials/01_live_view.html";
const CHAIN_REF: &str = "/suite/monitoring/partials/02_grid_view.html";
const LIVE_PARTIAL: &str = "botui/ui/suite/monitoring/partials/01_live_view.html";
const GRID_PARTIAL: &str = "botui/ui/suite/monitoring/partials/02_grid_view.html";
const LOCAL: &str = "botui/src/ui_server/local_static.rs";
const PROXY: &str = "botui/src/ui_server/proxy.rs";
const ROUTER: &str = "botui/src/ui_server/mod.rs";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const GUARD: &str = "botui/ui/suite/tests/webtest-office-fidelity/99_monitoring_partials_route.js";
const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];
const DRILLDOWN_KEYS: [&str; 6] = [
    "monitoring-tile-title",
    "monitoring-tile-readings",
    "monitoring-tile-transitions",
    "monitoring-tile-trace",
    "monitoring-tile-action-retry",
    "monitoring-tile-stage-observe",
];

fn partial_refs(src: &str) -> Vec<String> {
    let marker = "hx-get=\"/suite/monitoring/partials/";
    let mut refs = Vec::new();
    let mut at = 0usize;
    loop {
        let rel = match src.get(at..).and_then(|rest| rest.find(marker)) {
            Some(offset) => offset,
            None => break,
        };
        let start = at + rel + marker.len();
        let rest = match src.get(start..) {
            Some(rest) => rest,
            None => break,
        };
        let end = match rest.find('"') {
            Some(offset) => offset,
            None => {
                assert!(false, "unterminated partial hx-get at offset {start}");
                break;
            }
        };
        let name = &rest[..end];
        refs.push(format!("{PARTIAL_PREFIX}{name}"));
        at = start + end + 1;
    }
    refs
}

fn collect_html(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "read_dir {}: {error}", dir.display());
            return;
        }
    };
    let mut items: Vec<PathBuf> = Vec::new();
    for entry in entries {
        match entry {
            Ok(entry) => items.push(entry.path()),
            Err(error) => assert!(false, "read_dir entry {}: {error}", dir.display()),
        }
    }
    items.sort();
    for full in items {
        if full.is_dir() {
            collect_html(&full, out);
        } else {
            let name = match full.file_name().and_then(|name| name.to_str()) {
                Some(name) => name,
                None => continue,
            };
            if name.ends_with(".html") {
                out.push(full);
            }
        }
    }
}

fn html_files(rel_dir: &str) -> Vec<PathBuf> {
    let dir = repo_root().join(rel_dir);
    let mut out = Vec::new();
    collect_html(&dir, &mut out);
    out.sort();
    out
}

#[test]
fn monitoring_partials_01_live_and_02_grid_ship_non_trivial_html() {
    for (url, rel) in [(BOOT_REF, LIVE_PARTIAL), (CHAIN_REF, GRID_PARTIAL)] {
        assert!(exists(rel), "missing shipped partial <{rel}> for {url}");
        let src = read(rel);
        assert!(
            src.len() > 500,
            "{rel} must be a non-trivial HTML fragment"
        );
        assert!(
            src.contains('<') && src.contains('>'),
            "{rel} must contain HTML markup"
        );
    }

    let boot_refs = partial_refs(&read(BOOT));
    assert_eq!(
        boot_refs.len(),
        1,
        "the Monitoring boot document must issue exactly one partial request"
    );
    assert_eq!(
        boot_refs[0].as_str(),
        BOOT_REF,
        "the boot partial URL must not be renamed or stale"
    );

    let live = read(LIVE_PARTIAL);
    assert!(
        partial_refs(&live)
            .iter()
            .any(|url| url.as_str() == CHAIN_REF),
        "01_live_view.html must chain to 02_grid_view.html"
    );
}

#[test]
fn monitoring_partial_references_resolve_without_query_strings() {
    let files = html_files(MON_DIR);
    assert!(
        files.len() > 2,
        "the Monitoring surface must hold its HTML files"
    );
    let root = repo_root();
    let mut refs: Vec<String> = Vec::new();
    for full in files {
        let src = match fs::read_to_string(&full) {
            Ok(text) => text,
            Err(error) => {
                assert!(false, "{}: {error}", full.display());
                continue;
            }
        };
        let rel = match full.strip_prefix(&root) {
            Ok(path) => path.to_string_lossy().replace('\\', "/"),
            Err(_) => full.to_string_lossy().to_string(),
        };
        for url in partial_refs(&src) {
            assert!(
                !url.contains('?'),
                "no query string on <{url}> in {rel}"
            );
            let name = match url.strip_prefix(PARTIAL_PREFIX) {
                Some(name) => name,
                None => "",
            };
            assert!(
                !name.is_empty() && !name.contains('/'),
                "partial URL must name a file directly under the partial dir: <{url}>"
            );
            assert!(
                exists(&format!("{PARTIAL_DIR}{name}")),
                "unresolved partial <{url}> referenced by {rel}"
            );
            refs.push(url);
        }
    }
    assert!(
        refs.iter().any(|url| url.as_str() == BOOT_REF)
            && refs.iter().any(|url| url.as_str() == CHAIN_REF),
        "the boot and chained partials must both be referenced somewhere in the surface"
    );
}

#[test]
fn monitoring_partials_are_covered_by_local_first_serving_chain() {
    let local = read(LOCAL);
    for needle in [
        "\"partials\"",
        "\".html\"",
        "(_, Some(segment)) if LOCAL_SEGMENTS.contains(&segment)",
        "pub fn is_local_suite_asset(",
        "pub async fn try_serve_local_suite_asset(",
    ] {
        require_text(&local, needle, "local-first serving chain");
    }

    let proxy = read(PROXY);
    let call =
        "crate::ui_server::local_static::try_serve_local_suite_asset(&uri, &method).await";
    assert_eq!(
        count_matches(&proxy, call),
        1,
        "proxy_api must consult the local helper once"
    );
    let at_call = find_index(&proxy, call, "proxy local helper call");
    let at_local = find_index(&proxy, "return local;", "proxy local return");
    assert!(
        at_local > at_call,
        "a local hit must be returned before the backend proxy"
    );

    let router = read(ROUTER);
    let generic_route = r#".route("/suite/:dir/partials/*path", any(proxy_api))"#;
    let per_dir_route =
        r#".route(&format!("/suite/{dir}/partials/*path"), any(proxy_api))"#;
    assert_eq!(
        count_matches(&router, generic_route),
        1,
        "the embed branch keeps the generic partials proxy route"
    );
    assert_eq!(
        count_matches(&router, per_dir_route),
        1,
        "the disk-served branch registers the explicit per-dir partials proxy route"
    );
    assert_eq!(
        count_matches(&router, generic_route) + count_matches(&router, per_dir_route),
        2,
        "both serving branches register the partials proxy route"
    );
    require_text(&router, "for dir in SUITE_DIRS {", "disk branch enumerates suite dirs");
}

#[test]
fn monitoring_guard_is_wired_and_stays_small() {
    let guard = read(GUARD);
    assert!(
        guard.len() > 2500,
        "guard must be a non-trivial assertion set"
    );
    assert!(
        line_count(&guard) < 450,
        "guard must stay under 450 lines"
    );
    let runner = read(RUNNER);
    require_text(
        &runner,
        "require(\"./webtest-office-fidelity/99_monitoring_partials_route\")",
        "the guard must be registered in webtest-office-fidelity.js to run in CI",
    );
}

#[test]
fn monitoring_live_view_has_no_decorative_smil_and_exposes_provenance() {
    let live = read(LIVE_PARTIAL);
    assert_eq!(
        count_matches(&live, "<animateMotion"),
        0,
        "decorative packet motion must be removed; movement implies traffic"
    );
    for needle in [
        "data-telemetry-value=\"sessions\"",
        "data-telemetry-meta=\"sessions\"",
        "id=\"telemetry-status\"",
        "aria-live=\"polite\"",
        "/suite/monitoring/live-telemetry.js",
        "data-telemetry-retry",
    ] {
        require_text(&live, needle, "live view provenance hook");
    }
}

#[test]
fn monitoring_live_tile_opens_timestamped_drilldown_with_history_and_actions() {
    let live = read(LIVE_PARTIAL);
    for needle in [
        "id=\"telemetry-drilldown\"",
        "data-drilldown-readings",
        "data-drilldown-transitions",
        "data-drilldown-trace",
        "data-drilldown-actions",
        "aria-live=\"polite\"",
        "/suite/monitoring/telemetry-drilldown.css",
        "/suite/monitoring/live-drilldown.js",
    ] {
        require_text(&live, needle, "drilldown markup contract");
    }

    let drill = read("botui/ui/suite/monitoring/live-drilldown.js");
    for needle in [
        "\"/api/monitoring/live/tile/\"",
        "data-drillable",
        "setAttribute(\"role\", \"button\")",
        "AbortController",
        "event.key === \"Escape\"",
    ] {
        require_text(&drill, needle, "drilldown script contract");
    }
    assert!(
        line_count(&drill) < 450,
        "the drilldown script must stay under 450 lines"
    );
}

#[test]
fn monitoring_tile_endpoint_and_bounded_history_are_registered_server_side() {
    let lib = read("botserver/crates/botmonitoring/src/lib.rs");
    for needle in [
        "\"/api/monitoring/live/tile/:id\"",
        "tile_drilldown::tile::<S>",
        "pub mod tile_history;",
    ] {
        require_text(&lib, needle, "monitoring tile route contract");
    }

    let history = read("botserver/crates/botmonitoring/src/tile_history.rs");
    for needle in ["WINDOW_SECONDS", "SAMPLED_STATUS", "pub(super) fn transitions"] {
        require_text(&history, needle, "tile history contract");
    }

    let drilldown = read("botserver/crates/botmonitoring/src/tile_drilldown.rs");
    for needle in [
        "stage: \"observe\"",
        "stage: \"classify\"",
        "available:",
        "monitoring-tile-action-retry",
    ] {
        require_text(&drilldown, needle, "tile drilldown handler contract");
    }
}

#[test]
fn monitoring_drilldown_locale_catalogs_translate_all_keys() {
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-system.ftl"));
        for key in DRILLDOWN_KEYS {
            require_text(
                &catalog,
                &format!("{key} ="),
                &format!("{locale} must translate {key}"),
            );
        }
    }
}
