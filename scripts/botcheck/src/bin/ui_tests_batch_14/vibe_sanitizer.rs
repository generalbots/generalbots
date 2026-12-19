use super::common::{read_rel, Checks};
use regex::Regex;

fn script_index(html: &str, src: &str) -> Option<usize> {
    let pattern = format!("<script[^>]+src=[\"'][^\"']*{}", regex::escape(src));
    Regex::new(&pattern)
        .ok()
        .and_then(|re| re.find(html))
        .map(|m| m.start())
}

#[test]
fn vibe_standalone_sanitizer_contract() {
    let mut checks = Checks::new();
    let pages = [
        "vibe/deploy.html",
        "vibe/db.html",
        "vibe/members.html",
        "vibe/metrics.html",
        "vibe/graph.html",
        "vibe/canvas.html",
        "partials/vibe.html",
    ];
    for page in pages {
        let html = read_rel(&format!("botui/ui/suite/{page}"));
        let sanitizer = script_index(&html, "chat/chat-sanitize.js");
        let helpers = script_index(&html, "vibe/vibe-helpers.js");
        checks.check(helpers.is_some(), &format!("{page} loads vibe-helpers.js"));
        checks.check(sanitizer.is_some(), &format!("{page} loads chat-sanitize.js"));
        checks.check(
            matches!((sanitizer, helpers), (Some(s), Some(h)) if s < h),
            &format!("{page} loads chat-sanitize.js before vibe-helpers.js"),
        );
        checks.check(
            !html.contains("vibe-helpers.js?v=12"),
            &format!("{page} does not pin pre-#3627 vibe-helpers.js?v=12"),
        );
    }

    let helpers_source = read_rel("botui/ui/suite/vibe/vibe-helpers.js");
    checks.check(
        Regex::new(r"function vibeSanitizeHtml\s*\(")
            .map(|re| re.is_match(&helpers_source))
            .unwrap_or(false),
        "vibe-helpers.js defines the single sanitizer entry point",
    );
    checks.check(
        Regex::new(r#"window\.GBSanitize\s*&&\s*typeof window\.GBSanitize\.html\s*===\s*["']function["']"#)
            .map(|re| re.is_match(&helpers_source))
            .unwrap_or(false),
        "vibe-helpers.js checks for GBSanitize before rendering",
    );
    checks.check(
        helpers_source.contains("return esc(html);"),
        "vibe-helpers.js falls back to escaped text when GBSanitize is absent",
    );

    let design_surface = read_rel("botui/ui/suite/vibe/canvas/03_design_surface.js");
    checks.check(
        Regex::new(r"function safeGeneratedSvg\s*\(")
            .map(|re| re.is_match(&design_surface))
            .unwrap_or(false),
        "canvas design surface routes generated SVG through a sanitizer",
    );
    checks.check(
        design_surface.contains("VibeCanvasViews.sanitizeSvg"),
        "canvas design surface uses the shared SVG sanitizer",
    );
    checks.check(
        design_surface.contains("return \"\";"),
        "canvas design surface fails closed without the sanitizer",
    );

    let canvas_views = read_rel("botui/ui/suite/vibe/vibe-canvas-views.js");
    checks.check(
        canvas_views.contains("sanitizeSvg: sanitizeSvg,"),
        "vibe-canvas-views.js exports its SVG sanitizer",
    );

    for relative in [
        "vibe/canvas/04_load_save_init.js",
        "vibe/canvas/05_chat_llm.js",
    ] {
        let text = read_rel(&format!("botui/ui/suite/{relative}"));
        checks.check(text.contains("escSvg(item)"), &format!("{relative} escapes SVG item labels"));
        checks.check(text.contains("escSvg(title"), &format!("{relative} escapes the SVG title"));
    }
    checks.finish("vibe_standalone_sanitizer");
}
