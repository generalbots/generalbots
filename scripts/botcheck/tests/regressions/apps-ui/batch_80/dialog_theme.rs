//! Port of `issue_4147_dialog_theme_offline.js`.

use crate::apps_ui::batch_80::batch_common::common::{regex, Checks};
use regex::Regex;
use std::collections::BTreeSet;

const DIALOG_FILES: [&str; 31] = [
    "js/collab-share.js",
    "js/collab-versions.js",
    "js/collab-activity.js",
    "js/collab-follow.js",
    "js/collab-conflict.js",
    "js/collab-comments/01_helpers.js",
    "js/collab-comments/99_panel.js",
    "js/usage-stats.js",
    "js/privacy-controls.js",
    "js/data-export.js",
    "js/auto-update.js",
    "js/auto-update-settings.js",
    "js/lock-screen.js",
    "js/docs-advanced.js",
    "js/slides-advanced.js",
    "drive/modules/08_modals.js",
    "drive/modules/11_external.js",
    "drive/modules/12_offline_sync_folder.js",
    "drive/modules/05c_upload_queue.js",
    "drive/modules/05d_upload_files.js",
    "sheet/css/05_modal_find_replace.css",
    "sheet/js/modules-sheet-advanced/22_panels.js",
    "sheet/js/modules-sheet-advanced/90_validation_manager.js",
    "sheet/js/modules-sheet-advanced/18_charts.js",
    "sheet/js/modules-sheet-advanced/33_charting_svg.js",
    "chat/modules/60_computer_use.js",
    "chat/modules/61_terminal_use.js",
    "chat/modules/62_sandbox.js",
    "docs/modules/15_readonly.js",
    "biometry/biometry.html",
    "assistant/assistant-blocks.css",
];

const NAVY_HEX: [&str; 17] = [
    "0f172a", "1e293b", "334155", "14142a", "16213e", "1a2f47", "475569", "64748b",
    "94a3b8", "f8fafc", "e2e8f0", "cbd5e1", "93c5fd", "60a5fa", "0b1220", "16202f",
    "1e3a8a",
];

const DUAL_TOKENS: [&str; 8] = [
    "--id-accent",
    "--id-ink",
    "--id-text",
    "--id-muted",
    "--id-paper",
    "--id-surface-solid",
    "--id-line",
    "--id-fill",
];

const SINGLE_TOKENS: [&str; 22] = [
    "--id-surface",
    "--id-line-soft",
    "--id-accent-hover",
    "--id-accent-text",
    "--id-accent-soft",
    "--id-on-accent",
    "--id-overlay-heavy",
    "--id-danger-text",
    "--id-danger-line",
    "--id-success",
    "--id-success-soft",
    "--id-success-text",
    "--id-warn",
    "--id-warn-soft",
    "--id-warn-text",
    "--id-shadow-float",
    "--id-radius-control",
    "--id-radius-sm",
    "--id-radius-pill",
    "--id-font-sans",
    "--id-font-mono",
    "--id-focus",
];

const SURFACE_ROOTS: [(&str, &str); 8] = [
    ("js/collab-share.js", "#gb-share-dialog{"),
    ("js/collab-versions.js", "#gb-versions-panel{"),
    ("js/collab-activity.js", "#gb-activity-panel{"),
    ("js/collab-comments/01_helpers.js", "#gb-comments-panel{"),
    (
        "drive/modules/08_modals.js",
        "container.style.cssText = \"background: var(--id-surface-solid)",
    ),
    (
        "drive/modules/11_external.js",
        "background:var(--id-surface-solid);border:1px solid var(--id-line)",
    ),
    (
        "drive/modules/12_offline_sync_folder.js",
        "background:var(--id-surface-solid);border:1px solid var(--id-line)",
    ),
    (
        "chat/modules/62_sandbox.js",
        "background:var(--id-surface-solid);border-left:1px solid var(--id-line)",
    ),
];

const SLIDE_FRAME: &str = "position:fixed;top:0;left:0;right:0;bottom:0;background:var(--id-paper)";

fn literal_color_decl(line: &str) -> bool {
    let re = match Regex::new(
        r"(?i)(?:background|color|border(?:-[a-z]+)?|box-shadow|fill|stroke)\s*:\s*#([0-9a-f]{3,8})",
    ) {
        Ok(compiled) => compiled,
        Err(_) => return false,
    };
    for capture in re.captures_iter(line) {
        if let Some(hex) = capture.get(1) {
            let value = hex.as_str().to_lowercase();
            if value != "fff" && value != "ffffff" {
                return true;
            }
        }
    }
    false
}

fn read_suite(checks: &mut Checks, root: &std::path::Path, rel: &str) -> Option<String> {
    match crate::apps_ui::batch_80::batch_common::common::read_text(root, &format!("botui/ui/suite/{rel}")) {
        Ok(text) => Some(text),
        Err(error) => {
            checks.check(false, format!("missing file: {error}"));
            None
        }
    }
}

pub fn run(checks: &mut Checks) {
    let root = crate::apps_ui::batch_80::batch_common::common::repo_root();

    let navy_pattern = format!("(?i)#(?:{})\\b", NAVY_HEX.join("|"));
    let navy_re = regex(&navy_pattern);
    let rgba_re = regex(r"(?i)rgba\(\s*15\s*,\s*23\s*,\s*42");
    let mut navy_hits = Vec::new();
    for rel in DIALOG_FILES {
        let source = match read_suite(checks, &root, rel) {
            Some(source) => source,
            None => continue,
        };
        for (index, line) in source.lines().enumerate() {
            let navy = navy_re.as_ref().map_or(false, |re| re.is_match(line));
            let rgba = rgba_re.as_ref().map_or(false, |re| re.is_match(line));
            if navy || rgba {
                let preview = line.trim().chars().take(110).collect::<String>();
                navy_hits.push(format!("{rel}:{} {preview}", index + 1));
            }
        }
    }
    checks.check(
        navy_hits.is_empty(),
        if navy_hits.is_empty() {
            format!("{} files clean of navy/slate literals", DIALOG_FILES.len())
        } else {
            format!(
                "{} hardcoded navy/slate line(s): {}",
                navy_hits.len(),
                navy_hits.join(" ; ")
            )
        },
    );

    let mut literal_hits = Vec::new();
    for rel in DIALOG_FILES {
        let source = match read_suite(checks, &root, rel) {
            Some(source) => source,
            None => continue,
        };
        for (index, line) in source.lines().enumerate() {
            if literal_color_decl(line) {
                let preview = line.trim().chars().take(110).collect::<String>();
                literal_hits.push(format!("{rel}:{} {preview}", index + 1));
            }
        }
    }
    checks.check(
        literal_hits.is_empty(),
        format!(
            "dialog declarations use tokens, not literal colours ({} literal declarations)",
            literal_hits.len()
        ),
    );

    let token_re = regex(r"var\((--id-[a-z0-9-]+)");
    let mut missing_tokens = Vec::new();
    for rel in DIALOG_FILES {
        let source = match read_suite(checks, &root, rel) {
            Some(source) => source,
            None => continue,
        };
        let mut used = BTreeSet::new();
        if let Some(re) = &token_re {
            for capture in re.captures_iter(&source) {
                if let Some(token) = capture.get(1) {
                    used.insert(token.as_str().to_string());
                }
            }
        }
        if used.len() < 2 {
            missing_tokens.push(format!("{rel} ({} token(s))", used.len()));
        }
    }
    checks.check(
        missing_tokens.is_empty(),
        if missing_tokens.is_empty() {
            format!("{} files reference --id-* tokens", DIALOG_FILES.len())
        } else {
            format!("insufficient --id-* usage: {}", missing_tokens.join(", "))
        },
    );

    let mut bad_roots = Vec::new();
    for (rel, marker) in SURFACE_ROOTS {
        let source = match read_suite(checks, &root, rel) {
            Some(source) => source,
            None => continue,
        };
        let at = match source.find(marker) {
            Some(value) => value,
            None => {
                bad_roots.push(format!("{rel} missing marker {marker}"));
                continue;
            }
        };
        let window = source[at..].chars().take(220).collect::<String>();
        if !window.contains("var(--id-surface-solid)") {
            bad_roots.push(format!("{rel} root has no --id-surface-solid"));
        }
    }
    checks.check(
        bad_roots.is_empty(),
        if bad_roots.is_empty() {
            format!("{} roots themed", SURFACE_ROOTS.len())
        } else {
            bad_roots.join("; ")
        },
    );

    let slides_advanced = match read_suite(checks, &root, "js/slides-advanced.js") {
        Some(source) => source,
        None => String::new(),
    };
    let surface_re = regex(r"var\(--id-surface-solid\)");
    let slides_ok = slides_advanced.contains(SLIDE_FRAME)
        && surface_re
            .as_ref()
            .map_or(false, |re| re.is_match(&slides_advanced));
    checks.check(
        slides_ok,
        "presenter frame uses --id-paper and slide masters use surface tokens",
    );

    let sheet_rels = [
        "sheet/js/modules-sheet-advanced/22_panels.js",
        "sheet/js/modules-sheet-advanced/90_validation_manager.js",
        "sheet/js/modules-sheet-advanced/18_charts.js",
        "sheet/js/modules-sheet-advanced/33_charting_svg.js",
    ];
    let fallback_re = regex(r"var\(--sheet-(?:bg|bg-elevated|border|fg|muted),\s*var\(--id-");
    let mut bad_sheets = Vec::new();
    for rel in sheet_rels {
        let source = match read_suite(checks, &root, rel) {
            Some(source) => source,
            None => continue,
        };
        let ok = fallback_re
            .as_ref()
            .map_or(false, |re| re.is_match(&source));
        if !ok {
            bad_sheets.push(format!("{rel} fallback is not a token"));
        }
    }
    checks.check(
        bad_sheets.is_empty(),
        if bad_sheets.is_empty() {
            format!("{} sheet modules tokenised", sheet_rels.len())
        } else {
            bad_sheets.join("; ")
        },
    );

    let css = match read_suite(checks, &root, "css/identity-tokens.css") {
        Some(source) => source,
        None => String::new(),
    };
    let mut problems = Vec::new();
    for token in DUAL_TOKENS {
        let pattern = format!(r"--{}\s*:", &token[2..]);
        let count = regex(&pattern).map_or(0, |re| re.find_iter(&css).count());
        if count < 2 {
            problems.push(format!("{token} defined {count}x (need light+dark)"));
        }
    }
    for token in SINGLE_TOKENS {
        if !css.contains(&format!("{token}:")) {
            problems.push(format!("{token} not defined"));
        }
    }
    checks.check(
        problems.is_empty(),
        if problems.is_empty() {
            format!(
                "{} dual + {} single tokens present",
                DUAL_TOKENS.len(),
                SINGLE_TOKENS.len()
            )
        } else {
            problems.join("; ")
        },
    );

    let legacy_re = regex(r"(?i)var\(--id-[a-z0-9-]+,\s*#[0-9a-f]{3,8}\)");
    let mut legacy_hits = Vec::new();
    for rel in DIALOG_FILES {
        let source = match read_suite(checks, &root, rel) {
            Some(source) => source,
            None => continue,
        };
        for (index, line) in source.lines().enumerate() {
            let hit = legacy_re
                .as_ref()
                .map_or(false, |re| re.is_match(line));
            if hit {
                legacy_hits.push(format!("{rel}:{}", index + 1));
            }
        }
    }
    checks.check(
        legacy_hits.is_empty(),
        if legacy_hits.is_empty() {
            "0 legacy colour fallbacks".to_string()
        } else {
            format!("legacy fallback(s): {}", legacy_hits.join(", "))
        },
    );
}
