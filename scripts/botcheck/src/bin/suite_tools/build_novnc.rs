//! Bundle noVNC ES modules, port of suite/desktop/build-novnc.py.

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const BUNDLE_ORDER: [&str; 29] = [
    "util/int.js",
    "util/logging.js",
    "util/strings.js",
    "util/browser.js",
    "util/element.js",
    "util/events.js",
    "util/eventtarget.js",
    "util/cursor.js",
    "input/keysym.js",
    "input/xtscancodes.js",
    "input/keyboard.js",
    "input/gesturehandler.js",
    "encodings.js",
    "decoders/raw.js",
    "decoders/copyrect.js",
    "decoders/rre.js",
    "decoders/hextile.js",
    "decoders/tight.js",
    "decoders/tightpng.js",
    "decoders/zrle.js",
    "decoders/jpeg.js",
    "base64.js",
    "inflator.js",
    "deflator.js",
    "websock.js",
    "display.js",
    "ra2.js",
    "crypto/crypto.js",
    "rfb.js",
];

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../botui/ui/suite/desktop")
}

pub(crate) fn strip_es_module(content: &str) -> String {
    let export_word = Regex::new(r"\bexport\s+").ok();
    let mut lines = Vec::new();
    for original in content.split('\n') {
        let stripped = original.trim();
        if stripped.starts_with("import ") {
            continue;
        }
        if stripped.starts_with("export {") || stripped == "export {" {
            continue;
        }
        let mut line = original.to_string();
        if stripped.starts_with("export default ") {
            line = line.replace("export default ", "");
        }
        if Regex::new(r"^\s*export\s+")
            .map(|rx| rx.is_match(stripped))
            .unwrap_or(false)
        {
            if let Some(rx) = &export_word {
                line = rx.replace_all(&line, "").to_string();
            }
        }
        lines.push(line);
    }
    lines.join("\n")
}

pub(crate) fn get_export_name(content: &str) -> Option<String> {
    let rx = Regex::new(r"export\s+default\s+(?:(?:class|function)\s+)?(\w+)").ok()?;
    rx.captures(content)
        .and_then(|captures| captures.get(1))
        .map(|matched| matched.as_str().to_string())
}

pub(crate) fn build(core: &Path, output: &Path) -> Result<i32, String> {
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let mut parts: Vec<String> = Vec::new();
    for rel_path in BUNDLE_ORDER {
        let full_path = core.join(rel_path);
        if !full_path.exists() {
            eprintln!("SKIP (not found): {rel_path}");
            continue;
        }
        let content = fs::read_to_string(&full_path)
            .map_err(|error| format!("{}: {error}", full_path.display()))?;
        let cleaned = strip_es_module(&content);
        let export_name = get_export_name(&content);
        let module_name = rel_path.replace('/', "_").replace(".js", "");
        parts.push(format!("// === {rel_path} ==="));
        parts.push(format!("(function() {{ // module {module_name}"));
        parts.push(cleaned);
        if let Some(name) = export_name {
            parts.push(format!(
                "window['{name}'] = typeof {name} !== 'undefined' ? {name} : window['{name}'];"
            ));
        }
        parts.push("})();".to_string());
        parts.push(String::new());
    }
    let mut bundle = parts.join("\n");
    bundle.push_str(
        "\n// noVNC namespace for RFB class access\nif (typeof window.noVNC === 'undefined') {\n    window.noVNC = {};\n}\nif (typeof RFB !== 'undefined') {\n    window.noVNC.RFB = RFB;\n}\nif (typeof Display !== 'undefined') {\n    window.noVNC.Display = Display;\n}\nif (typeof Websock !== 'undefined') {\n    window.noVNC.Websock = Websock;\n}\n",
    );
    fs::write(output, &bundle).map_err(|error| error.to_string())?;
    let size = fs::metadata(output).map(|meta| meta.len()).unwrap_or(bundle.len() as u64);
    let size_kb = size as f64 / 1024.0;
    println!("Bundled noVNC -> {} ({size_kb:.0} KB)", output.display());
    Ok(0)
}

pub(crate) fn run(_args: &[String]) -> i32 {
    let workspace = workspace();
    let core = workspace.join("vendor").join("novnc").join("core");
    let output = workspace.join("vendor").join("novnc-bundle.js");
    match build(&core, &output) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("build-novnc failed: {error}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_es_module_removes_imports_and_exports() {
        let source = "import { x } from './x.js';\nexport default class Foo {}\nexport { Foo };\n  export const y = 1;\nkeep();";
        let cleaned = strip_es_module(source);
        assert!(!cleaned.contains("import "));
        assert!(cleaned.contains("class Foo {}"));
        assert!(!cleaned.contains("export {"));
        assert!(cleaned.contains("const y = 1;"));
        assert!(cleaned.contains("keep();"));
    }

    #[test]
    fn export_name_is_extracted() {
        assert_eq!(
            get_export_name("export default class RFB {}"),
            Some("RFB".to_string())
        );
        assert_eq!(get_export_name("const x = 1;"), None);
    }
}
