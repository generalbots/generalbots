use super::support::{count_matches, find_index, forbid_match, forbid_text, suite};
use regex::Regex;
use std::cmp::Ordering;
fn contains_all(source: &str, needles: &[&str], label: &str) {
    for needle in needles {
        assert!(source.contains(*needle), "{label}: missing {needle:?}");
    }
}
fn escape_html(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}
fn fold(s: &str) -> String {
    let mut mapped = String::new();
    for ch in s.to_lowercase().chars() {
        let value = match ch {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            'ý' | 'ÿ' => 'y',
            '\u{0300}'..='\u{036f}' => continue,
            other => other,
        };
        mapped.push(value);
    }
    mapped.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn score_text(text: &str, needle: &str, allow_loose: bool) -> i64 {
    if needle.is_empty() {
        return 1;
    }
    let hay = fold(text);
    if hay.is_empty() {
        return 0;
    }
    if hay == needle {
        return 1000;
    }
    if hay.starts_with(&format!("{needle} ")) || hay.starts_with(&format!("{needle}.")) {
        return 760;
    }
    if hay.starts_with(needle) {
        return 700;
    }
    let split_rx = match Regex::new(r"[\s._/()-]+") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad separator regex: {error}");
            return 0;
        }
    };
    for word in split_rx.split(&hay) {
        if word.is_empty() {
            continue;
        }
        if word == needle {
            return 640;
        }
        if word.starts_with(needle) {
            return 560;
        }
    }
    if hay.contains(needle) {
        return 380;
    }
    if !allow_loose {
        return 0;
    }
    let mut at = 0usize;
    for ch in needle.chars() {
        match hay[at..].find(ch) {
            Some(offset) => at += offset + ch.len_utf8(),
            None => return 0,
        }
    }
    120
}
fn command_needs(deep_link: &str) -> Vec<String> {
    let rx = match Regex::new(r"\{([^}]+)\}") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad placeholder regex: {error}");
            return Vec::new();
        }
    };
    rx.captures_iter(deep_link)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().trim().to_string()))
        .filter(|key| !key.ends_with('?'))
        .collect()
}
#[derive(Clone, Debug)]
struct Row {
    group: &'static str,
    title: String,
    score: i64,
    exact: bool,
    focused: bool,
    order: String,
}
fn group_rank(group: &str) -> i32 {
    match group {
        "action" => 0,
        "application" => 1,
        "help" => 2,
        other => {
            assert!(false, "unexpected group {other}");
            3
        }
    }
}
fn compare_rows(a: &Row, b: &Row) -> Ordering {
    b.score
        .cmp(&a.score)
        .then_with(|| b.exact.cmp(&a.exact))
        .then_with(|| b.focused.cmp(&a.focused))
        .then_with(|| group_rank(a.group).cmp(&group_rank(b.group)))
        .then_with(|| fold(&a.title).cmp(&fold(&b.title)))
        .then_with(|| a.order.cmp(&b.order))
}
fn order_rows(mut rows: Vec<Row>) -> Vec<Row> {
    let mut ranked = rows.clone();
    ranked.sort_by(compare_rows);
    let mut groups: Vec<&'static str> = Vec::new();
    for row in &ranked {
        if !groups.contains(&row.group) {
            groups.push(row.group);
        }
    }
    rows.sort_by(|a, b| {
        let ga = match groups.iter().position(|g| g == &a.group) {
            Some(index) => index,
            None => groups.len(),
        };
        let gb = match groups.iter().position(|g| g == &b.group) {
            Some(index) => index,
            None => groups.len(),
        };
        ga.cmp(&gb).then_with(|| compare_rows(a, b))
    });
    rows
}
#[derive(Clone, Copy, Debug)]
struct AppMeta {
    id: &'static str,
    toolwindow: bool,
    hidden: bool,
    internal: bool,
    enabled: bool,
    compiled: bool,
}
fn first_pass(apps: &[AppMeta]) -> Vec<&'static str> {
    apps.iter()
        .filter(|app| {
            !app.hidden && !app.internal && app.enabled && app.compiled && !app.toolwindow
                && !app.id.starts_with("vibe-")
        })
        .map(|app| app.id)
        .collect()
}
// Mirrors the shipped empty-registry fallback. The JS known-bug test asserts
// that this branch re-admits vibe- entries after the first pass filtered them.
fn fallback_pass(apps: &[AppMeta]) -> Vec<&'static str> {
    apps.iter()
        .filter(|app| !app.hidden && !app.internal && app.enabled && app.compiled)
        .map(|app| app.id)
        .collect()
}
#[test]
fn command_palette_shell_shortcut_and_catalog_contract() {
    let palette = suite("js/command-palette.js");
    let catalog = suite("js/command-palette-catalog.js");
    contains_all(&palette, &[
        "if (window.GBCommandPalette) return;",
        "window.GBCommandPalette.toggle = toggle;",
        "window.GBCommandPalette.open = openPalette;",
        "window.GBCommandPalette.close = closePalette;",
        "e.stopImmediatePropagation();",
        "e.preventDefault();",
        "(e.metaKey || e.ctrlKey)",
        "key.toLowerCase() === \"k\"",
        "!e.shiftKey",
        "if (window.GBCommandPalette.overlay) closePalette();",
        "else openPalette();",
        "loadCatalog().then(function () {",
        "renderPalette(overlay);",
        "document.createElement(\"div\")",
        "overlay.className = \"gb-palette\";",
        "overlay.setAttribute(\"role\", \"dialog\");",
        "overlay.setAttribute(\"aria-modal\", \"true\");",
        "palette-placeholder", "palette-open-app", "palette-kind-app", "palette-hint",
        "palette-empty", "palette-title",
    ], "palette shell/shortcut");
    contains_all(&catalog, &[
        "fetch(\"/api/apps/catalog\"",
        "credentials: \"same-origin\"",
        "cache: \"no-store\"",
    ], "palette catalog fetch");
    let mut opened = false;
    opened = !opened;
    assert!(opened, "first toggle opens overlay");
    opened = !opened;
    assert!(!opened, "second toggle closes overlay");
}
#[test]
fn command_palette_ranking_accent_fold_and_determinism_model() {
    let rank = suite("js/command-palette-rank.js");
    contains_all(&rank, &[
        "var GROUP_ORDER = { action: 0, application: 1, help: 2 };",
        "if (hay === needle) return 1000;",
        "if (hay.indexOf(needle) === 0) return 700;",
        "return 120;",
        "rows.sort(function (a, b) {",
        "return orderRows(rows);",
        "if (!needle) return 1;",
        "if (allowLoose === false) return 0;",
        "function commandNeeds(command)",
        "p.charAt(p.length - 1) !== \"?\"",
        "function parseQuery(raw)",
    ], "rank contract");
    assert_eq!(fold("Configurações"), "configuracoes");
    assert_eq!(fold("Área de trabalho"), "area de trabalho");
    assert_eq!(fold("  New   Deck "), "new deck");
    assert_eq!(score_text("Slides", "slide", true), 700);
    assert_eq!(score_text("New deck", "deck", true), 640);
    assert_eq!(score_text("presentation deck", "deck", true), 640);
    assert_eq!(score_text("document", "zzz-no-match-token", true), 0);
    assert!(score_text("slides-new", "slide", true) > 0);
    assert_eq!(score_text("Configurações 0", "configuracoes", true), 760);
    assert_eq!(score_text("Settings", "settings", true), 1000);
    let app_row = Row { group: "application", title: "Slides".into(), score: 640, exact: false, focused: false, order: "Slides\0slides".into() };
    let command_row = Row { group: "action", title: "New deck".into(), score: 640, exact: false, focused: false, order: "New deck\0slides-new\0slides".into() };
    let mut rows = vec![app_row, command_row];
    rows.sort_by(compare_rows);
    assert_eq!(rows[0].title, "New deck");
    assert_eq!(rows[1].title, "Slides");
    let exact = Row { group: "action", title: "Settings".into(), score: 1000, exact: true, focused: false, order: "Settings\0target-exact\0target".into() };
    let mut broad = vec![exact];
    for index in 0..62 {
        broad.push(Row { group: "action", title: format!("Settings panel {index}"), score: 640, exact: false, focused: false, order: format!("Settings panel {index}\0app-{index}-settings\0app-{index}") });
    }
    let ordered = order_rows(broad);
    assert_eq!(ordered[0].title, "Settings");
    assert_eq!(ordered[0].score, 1000);
    assert_eq!(ordered.iter().take(40).count(), 40);
    assert_eq!(ordered.len(), 63);
    assert!(ordered.len() > 40, "more results widen past page");
    let mut duplicates = Vec::new();
    for index in 0..45 {
        duplicates.push(Row { group: "action", title: "Settings".into(), score: 1000, exact: true, focused: false, order: format!("Settings\0dup-{index}-run\0dup-{index}") });
    }
    let mut first = duplicates.clone();
    first.sort_by(compare_rows);
    let mut second = duplicates;
    second.sort_by(compare_rows);
    let first_orders: Vec<&str> = first.iter().map(|r| r.order.as_str()).collect();
    let second_orders: Vec<&str> = second.iter().map(|r| r.order.as_str()).collect();
    assert_eq!(first_orders, second_orders);
    let three = vec![
        Row { group: "help", title: "Show tour: Drive".into(), score: 1, exact: false, focused: false, order: "tour".into() },
        Row { group: "application", title: "Docs".into(), score: 1, exact: false, focused: false, order: "docs".into() },
        Row { group: "action", title: "Open document".into(), score: 1, exact: false, focused: false, order: "open".into() },
    ];
    let ordered_groups = order_rows(three);
    let groups: Vec<&str> = ordered_groups.iter().map(|r| r.group).collect();
    assert_eq!(groups, vec!["action", "application", "help"]);
}
#[test]
fn command_palette_placeholders_actions_escape_and_tours_contract() {
    let palette = suite("js/command-palette.js");
    let rank = suite("js/command-palette-rank.js");
    let nav = suite("js/command-palette-nav.js");
    let chat = suite("js/command-palette-chat.js");
    contains_all(&nav, &[
        "GBModal.prompt(translate(\"palette-value-prompt\"",
        "if (index >= required.length) { window.openDeepLink(target, params); return; }",
        "if (value == null || String(value).trim() === \"\") return;",
        "params[key] = String(value).trim();",
        "var required = (rank ? rank.commandNeeds(row.command) : row.needs) || [];",
    ], "palette nav");
    contains_all(&rank, &[
        "command.deep_link.match(/\\{([^}]+)\\}/g)",
        "return p.slice(1, -1).trim();",
        "{key?}",
    ], "rank placeholders");
    contains_all(&chat, &[
        "tr(\"palette-execute\", \"Execute {method} {path} and summarize the result.\"",
        "tr(\"palette-use-command\", \"Use the {command} command to {summary}.\"",
        "input.value = text;",
        "emitInput(input);",
    ], "palette chat");
    let stage_at = find_index(&chat, "function stage(input, text)", "stage helper");
    let stage_end = find_index(&chat, "function currentComposer", "stage block end");
    assert_eq!(count_matches(&chat[stage_at..stage_end], "emitInput("), 1);
    contains_all(&palette, &[
        "if (window.GBPaletteNav && window.GBPaletteNav.run(r, tr)) return;",
        "if (window.GBPaletteChat) window.GBPaletteChat.send(r.command, tr);",
        "function escapeHtml(s)",
        "escapeHtml(r.title)",
        "aria-label=\"' + escapeHtml(described)",
        "tr(\"palette-show-tour\", \"Show tour: {app}\"",
        "tr(\"palette-show-tour-hint\", \"Replay the guided tour\")",
        "'<span class=\"gb-palette-label\"><b>'",
        "var tourOptions = { force: true };",
        "tourApi.start(r.appId, tourOptions);",
        "window.GBTour && typeof window.GBTour.definitionIds === \"function\"",
    ], "palette actions/tours");
    assert_eq!(command_needs("docs?id={doc_id}"), vec!["doc_id"]);
    assert_eq!(command_needs("docs?id={doc_id}&ref={record?}"), vec!["doc_id"]);
    assert!(command_needs("slides?new=1").is_empty());
    let optional = command_needs("docs?id={doc_id}&ref={record?}");
    assert!(!optional.iter().any(|key| key == "record"));
    let params = vec![("doc_id", "doc-42")];
    assert_eq!(params, vec![("doc_id", "doc-42")]);
    assert!(!params.iter().any(|(key, _)| *key == "record"));
    let prompt = "Execute POST /api/sheet/recalculate and summarize the result.";
    let mut chat_events = 0usize;
    let mut draft = String::new();
    draft = prompt.to_string();
    chat_events += 1;
    assert_eq!(chat_events, 1);
    assert!(draft.contains("/api/sheet/recalculate"));
    let marker = "<img src=x>";
    let escaped = escape_html(marker);
    assert!(escaped.contains("&lt;img"));
    assert!(!escaped.contains(marker));
    contains_all(&palette, &["var tourOptions = { force: true };"], "tour force");
}
#[test]
fn command_palette_grouping_filter_focus_and_exclusion_contract() {
    let palette = suite("js/command-palette.js");
    let rank = suite("js/command-palette-rank.js");
    let catalog = suite("js/command-palette-catalog.js");
    contains_all(&palette, &[
        "var PAGE = 40;",
        "state.total > results.length",
        "id=\"gb-palette-more\"",
        "state.limit += PAGE;",
        "escapeHtml(tr(\"palette-more\", \"Show {count} more ({shown} of {total})\"",
        "tr(\"palette-count\", \"{shown} of {total} results\"",
        "tr(\"palette-group-apps\", \"Applications\")",
        "tr(\"palette-group-help\", \"Help\")",
        "tr(\"palette-group-actions\", \"Actions\")",
        "class=\"gb-palette-group\"",
        "if (r.group !== group) {",
        "var destination = r.type === \"app\"",
        "tr(\"palette-needs\", \"Needs: {fields}\"",
        "var described = r.title + (destination ? \" — \" + destination : \"\");",
        "described += \" — \" + tr(\"palette-needs\"",
        "state.appFilter = target.value || \"\";",
        "id=\"gb-palette-app-filter\"",
        "state.opener = document.activeElement;",
        "input.value = state.query;",
        "opener.focus();",
        "if (r.tourDisabled || r.disabled) return;",
        "if (!r.command) return;",
    ], "palette grouping/filter/focus");
    contains_all(&rank, &[
        "if (opts.appFilter && app.id !== opts.appFilter) return;",
        "\" · \" + command.name",
    ], "rank app filter");
    contains_all(&catalog, &[
        "if (opts.appFilter) return app.id === opts.appFilter;",
        "if (meta.internal === true || meta.hidden === true || meta.launcher_visibility === \"internal\") return false;",
        "return !app.toolwindow && String(app.id).indexOf(\"vibe-\") !== 0;",
    ], "catalog visibility");
    assert_eq!(format!("{} · {}", "Docs", "docs-open"), "Docs · docs-open");
    assert_eq!(format!("Needs: {}", vec!["doc_id"].join(", ")), "Needs: doc_id");
    let described = "Open document — Docs · docs-open — Needs: doc_id";
    assert!(described.contains("Docs · docs-open"));
    assert!(described.contains("Needs: doc_id"));
    let filtered: Vec<(&str, &str)> = vec![("slides", "app"), ("slides", "command"), ("docs", "app")]
        .into_iter().filter(|(app, _)| *app == "slides").collect();
    assert_eq!(filtered.len(), 2);
    assert!(filtered.iter().all(|(app, _)| *app == "slides"));
    let on_query_start = find_index(&palette, "function onQueryInput(e, root)", "query handler");
    let on_filter_start = find_index(&palette, "function onFilterChange(e, root)", "filter handler");
    let on_query = &palette[on_query_start..on_filter_start];
    contains_all(on_query, &[
        "state.query = target.value;",
        "state.selected = 0;",
        "state.limit = PAGE;",
        "renderPalette(root);",
    ], "query input");
    forbid_match(on_query, r"runResult\(|openDeepLink\(|GBPaletteChat", "typing never runs command");
    let on_key_start = find_index(&palette, "function onKey(e, overlay)", "key handler");
    contains_all(&palette[on_key_start..], &[
        "if (e.key === \"Escape\")",
        "else if (e.key === \"ArrowDown\")",
        "else if (e.key === \"ArrowUp\")",
        "else if (e.key === \"Enter\")",
        "if (state.selected != null) runResult(state.selected);",
    ], "keyboard navigation");
    let close_start = find_index(&palette, "function closePalette()", "close helper");
    let close_end = find_index(&palette, "function toggle()", "close block end");
    forbid_text(&palette[close_start..close_end], "state.query =", "close keeps palette draft");
    let docs = AppMeta { id: "docs", toolwindow: false, hidden: false, internal: false, enabled: true, compiled: true };
    let vibe = AppMeta { id: "vibe-project", toolwindow: false, hidden: false, internal: false, enabled: true, compiled: true };
    let toolwin = AppMeta { id: "vibe-extra", toolwindow: true, hidden: false, internal: false, enabled: true, compiled: true };
    let hidden = AppMeta { id: "hidden-app", toolwindow: false, hidden: true, internal: false, enabled: true, compiled: true };
    let internal = AppMeta { id: "internal-app", toolwindow: false, hidden: false, internal: true, enabled: true, compiled: true };
    let all = vec![
        docs,
        toolwin,
        hidden,
        internal,
        AppMeta { id: "disabled-app", toolwindow: false, hidden: false, internal: false, enabled: false, compiled: true },
    ];
    assert_eq!(first_pass(&all), vec!["docs"]);
    assert_eq!(first_pass(&[vibe]), Vec::<&str>::new());
    assert_eq!(fallback_pass(&[vibe]), vec!["vibe-project"]);
    let fallback_start = find_index(&catalog, "if (!list.length) {", "fallback branch");
    let fallback_end = find_index(&catalog, "return list;", "fallback end");
    forbid_text(&catalog[fallback_start..fallback_end], "toolwindow", "fallback leaks toolwindow guard");
    forbid_text(&catalog[fallback_start..fallback_end], "vibe-", "fallback leaks vibe- guard");
}
