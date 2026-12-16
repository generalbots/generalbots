use super::support::{exists, find_index, line_count, read, require_match};
use regex::Regex;

const PARITY: &str = "botui/ui/suite/chat/assistant-parity/";
const CHAT: &str = "botui/ui/suite/partials/chat.html";

const EAGER: &[&str] = &[
    "02_model_dock.js",
    "04_blocks.js",
    "06_consent_vm.js",
    "06b_vm_bar.js",
    "07_agent_subscribe.js",
    "09_free_disclosure.js",
    "10_status.js",
    "11_send_guard.js",
    "12_author_heading.js",
    "99_init.js",
];

const LATE_INIT: &[&str] = &[
    "01_workshop.js",
    "03_drive_actions.js",
    "03b_drive_history.js",
    "05_attach_panel.js",
    "13_usage.js",
];

const LATE_BUDGET: &[&str] = &[
    "chat/chat-drive-upload.js",
    "links/links.js",
    "goals/modules/10_goal_picker_model.js",
    "goals/modules/11_goal_picker_dom.js",
    "goals/modules/12_goal_picker_surfaces.js",
];

fn script_tags(html: &str) -> Vec<(String, bool)> {
    let tag_rx = match Regex::new(r"(?i)<script\b([^>]*)>") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad tag regex: {error}");
            return Vec::new();
        }
    };
    let src_rx = match Regex::new(r#"(?i)src\s*=\s*["']([^"']+)["']"#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad src regex: {error}");
            return Vec::new();
        }
    };
    let defer_rx = match Regex::new(r"(?i)\bdefer\b") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad defer regex: {error}");
            return Vec::new();
        }
    };
    let mut out = Vec::new();
    for caps in tag_rx.captures_iter(html) {
        let attrs = match caps.get(1) {
            Some(m) => m.as_str(),
            None => continue,
        };
        if let Some(src) = src_rx.captures(attrs).and_then(|c| c.get(1)) {
            out.push((src.as_str().to_string(), defer_rx.is_match(attrs)));
        }
    }
    out
}

fn captures<'a>(text: &'a str, pattern: &str, label: &str) -> Option<regex::Captures<'a>> {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return None;
        }
    };
    let caps = rx.captures(text);
    assert!(caps.is_some(), "{label}: missing /{pattern}/");
    caps
}

fn group1<'a>(caps: &regex::Captures<'a>, label: &str) -> &'a str {
    match caps.get(1) {
        Some(m) => m.as_str(),
        None => {
            assert!(false, "{label}: missing capture");
            ""
        }
    }
}

fn has_dead_class(css: &str, cls: &str) -> bool {
    let pattern = format!(r"\.{}(?:[^\w-]|$)", Regex::escape(cls));
    match Regex::new(&pattern) {
        Ok(rx) => rx.is_match(css),
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            false
        }
    }
}

#[test]
fn parity_exports_and_merged_vm_file() {
    let exports: &[(&str, &[&str])] = &[
        ("01_workshop.js", &["workshop"]),
        ("02_model_dock.js", &["modelDock"]),
        ("03_drive_actions.js", &["driveActions"]),
        ("03b_drive_history.js", &["driveHistory"]),
        ("04_blocks.js", &["blocks"]),
        ("05_attach_panel.js", &["attachPanel"]),
        ("06_consent_vm.js", &["consentVm"]),
        ("06b_vm_bar.js", &["vmWait", "vmAllBar"]),
        ("07_agent_subscribe.js", &["agentSubscribe", "engineName", "engineNameByLimitKind"]),
        ("08_agent_gate.js", &["agentRuntimeReady"]),
        ("09_free_disclosure.js", &[]),
        ("10_status.js", &["engine"]),
        ("11_send_guard.js", &["sendGuard"]),
        ("12_author_heading.js", &["authors"]),
        ("13_usage.js", &["usage"]),
        ("99_init.js", &["init"]),
    ];
    for (file, names) in exports {
        let path = format!("{PARITY}{file}");
        assert!(exists(&path), "missing parity module {file}");
        let source = read(&path);
        for name in *names {
            let pattern = format!(r"P\.{}\s*=", Regex::escape(name));
            require_match(&source, &pattern, &format!("{file} exports P.{name}"));
        }
    }
    let merged = read(&format!("{PARITY}06b_vm_bar.js"));
    require_match(&merged, r"P\.vmWait\s*=", "06b exports vmWait");
    require_match(&merged, r"P\.vmAllBar\s*=", "06b exports vmAllBar");
    assert!(
        !exists(&format!("{PARITY}06b_vm_wait.js")),
        "06b_vm_wait.js should be gone (merged into 06b_vm_bar.js)"
    );
    assert!(
        !exists(&format!("{PARITY}06c_vm_all_bar.js")),
        "06c_vm_all_bar.js should be gone (merged into 06b_vm_bar.js)"
    );
}

#[test]
fn parity_eager_tags_late_lists_and_stylesheets() {
    let html = read(CHAT);
    let init = read(&format!("{PARITY}99_init.js"));
    let budget = read("botui/ui/suite/js/boot-budget.js");
    let tags = script_tags(&html);

    for file in EAGER {
        let needle = format!("assistant-parity/{file}");
        let hits: Vec<&(String, bool)> =
            tags.iter().filter(|tag| tag.0.contains(&needle)).collect();
        assert_eq!(hits.len(), 1, "{file} must appear exactly once in partials/chat.html");
        assert!(hits[0].1, "{file} must stay deferred (never parser-blocking)");
    }
    for file in LATE_INIT.iter().chain(LATE_BUDGET.iter()) {
        let needle = format!("/{file}");
        assert!(
            !tags.iter().any(|tag| tag.0.contains(&needle)),
            "{file} is loaded late and must not be a static tag"
        );
    }

    for file in LATE_INIT {
        assert!(init.contains(file), "99_init.js must load {file}");
        let name = format!("chat/assistant-parity/{file}");
        assert!(
            !budget.contains(&name),
            "{file} must be owned by 99_init, not boot-budget"
        );
        assert!(exists(&format!("{PARITY}{file}")), "missing late parity file {file}");
    }
    for file in LATE_BUDGET {
        assert!(budget.contains(file), "boot-budget.js must load {file}");
        assert!(exists(&format!("botui/ui/suite/{file}")), "missing late file {file}");
    }
    let drive_actions = find_index(&init, "03_drive_actions.js", "init lists 03_drive_actions");
    let drive_history = find_index(&init, "03b_drive_history.js", "init lists 03b_drive_history");
    assert!(
        drive_actions < drive_history,
        "03_drive_actions builds the menu that calls 03b_drive_history; order must hold"
    );
    assert!(init.contains("safe(\"agentGate\")"), "99_init keeps mounting the agent gate");
    assert!(init.contains("08_agent_gate.js"), "99_init keeps loading 08_agent_gate.js");
    assert!(init.contains("loadLate(0"), "99_init mounts the late modules after load");

    for href in ["/suite/links/links.css?v=1", "/suite/goals/goal-picker.css?v=1"] {
        assert!(budget.contains(href), "boot-budget.js must inject {href}");
        let tag = format!("href=\"{href}\"");
        assert!(!html.contains(&tag), "{href} must not block chat first paint");
    }
}

#[test]
fn parity_css_contract() {
    let css = read(&format!("{PARITY}assistant-parity.css"));
    for cls in [
        "gb-parity-model-dock",
        "gb-parity-block-body",
        "gb-parity-block-chip--running",
        "gb-parity-block-chip--failed",
        "gb-parity-usage-trigger",
        "gb-parity-attach-panel",
        "gb-parity-vm-btn",
        "gb-parity-vm-allbar",
        "gb-parity-send-dock-text",
    ] {
        assert!(
            css.contains(&format!(".{cls}")),
            "assistant-parity.css must keep .{cls}"
        );
    }
    for cls in [
        "gb-parity-dialog-panel",
        "gb-parity-guide-step",
        "gb-parity-compare-grid",
        "gb-parity-action-item",
        "gb-parity-confirm-panel",
        "gb-parity-attach-card",
        "gb-parity-block-icon",
        "gb-parity-gauge-label",
        "gb-parity-block-summary",
    ] {
        assert!(
            !has_dead_class(&css, cls),
            ".{cls} styled nothing (dead port rules were removed)"
        );
    }
    let open = css.matches('{').count();
    let close = css.matches('}').count();
    assert_eq!(open, close, "assistant-parity.css braces are unbalanced");
}

#[test]
fn parity_workshop_label_fit() {
    let js = read(&format!("{PARITY}01_workshop.js"));
    let css = read(&format!("{PARITY}assistant-parity.css"));

    require_match(
        &js,
        r#"button\.setAttribute\("aria-label", label\)"#,
        "workshop button keeps aria-label",
    );
    require_match(&js, r"button\.title = label", "workshop button keeps title tooltip");

    let base_caps = match captures(
        &css,
        r"#chat-app \.gb-parity-workshop-btn\s*\{([^}]*)\}",
        "static workshop button block",
    ) {
        Some(caps) => caps,
        None => return,
    };
    let base = group1(&base_caps, "static workshop button block");
    require_match(base, r"min-width\s*:", "workshop button keeps 44px hit target");
    assert!(
        !matches_fixed_width(base),
        "workshop button must not pin a fixed width while label visible"
    );

    let injected_caps = match captures(
        &js,
        r"'(\.gb-parity-workshop-btn\{[\s\S]*?\.gb-parity-workshop-lbl\{display:none\}\})'",
        "injected workshop styles",
    ) {
        Some(caps) => caps,
        None => return,
    };
    let injected = group1(&injected_caps, "injected workshop styles");
    for (label, styles) in [("static", css.as_str()), ("injected", injected)] {
        let has_nowrap = match Regex::new(
            r"\.gb-parity-workshop-lbl[^{]*\{[^}]*white-space\s*:\s*nowrap",
        ) {
            Ok(rx) => rx.is_match(styles),
            Err(error) => {
                assert!(false, "bad nowrap regex: {error}");
                false
            }
        };
        if !has_nowrap {
            continue;
        }
        let block_pattern = r"(?:#chat-app\s+)?\.gb-parity-workshop-btn\s*\{([^}]*)\}";
        let block_caps = match captures(styles, block_pattern, &format!("{label} workshop block")) {
            Some(caps) => caps,
            None => return,
        };
        let block = group1(&block_caps, &format!("{label} workshop block"));
        assert!(
            !matches_fixed_width(block),
            "{label} workshop button pins width while label is nowrap — label would clip"
        );
    }

    let narrow_caps = match captures(
        &css,
        r"@media \(max-width: 1100px\) \{([\s\S]*?)\n\}",
        "1100px workshop breakpoint",
    ) {
        Some(caps) => caps,
        None => return,
    };
    let narrow = group1(&narrow_caps, "1100px workshop breakpoint");
    require_match(
        narrow,
        r"\.gb-parity-workshop-lbl\s*\{\s*display:\s*none",
        "narrow header hides workshop label",
    );
    require_match(
        narrow,
        r"width:\s*calc\(var\(--id-space-10\) \+ var\(--id-space-1\)\)",
        "narrow header keeps 44px square target",
    );
    require_match(
        injected,
        r"@media \(max-width:1100px\)",
        "injected styles keep same narrow breakpoint",
    );
}

fn matches_fixed_width(block: &str) -> bool {
    match Regex::new(r"(?:^|[;{])\s*width\s*:") {
        Ok(rx) => rx.is_match(block),
        Err(error) => {
            assert!(false, "bad width regex: {error}");
            false
        }
    }
}

#[test]
fn parity_line_limit() {
    for file in [
        "01_workshop.js", "02_model_dock.js", "03_drive_actions.js",
        "03b_drive_history.js", "04_blocks.js", "05_attach_panel.js",
        "06_consent_vm.js", "06b_vm_bar.js", "07_agent_subscribe.js",
        "08_agent_gate.js", "09_free_disclosure.js", "10_status.js",
        "11_send_guard.js", "12_author_heading.js", "13_usage.js", "99_init.js",
    ] {
        let lines = line_count(&read(&format!("{PARITY}{file}")));
        assert!(lines <= 450, "{file} is {lines} lines (limit 450)");
    }
    let stub = line_count(&read("botui/ui/suite/tests/chat-parity-stub-dom.js"));
    assert!(stub <= 450, "stub DOM stays small");
    let budget = line_count(&read("botui/ui/suite/js/boot-budget.js"));
    assert!(budget <= 450, "boot-budget.js stays under the limit");
}
