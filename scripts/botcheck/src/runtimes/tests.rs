use super::{classify, detect, Finding};

fn scan_text(path: &str, content: &str) -> Vec<Finding> {
    let detector = detect::Detector::new().expect("compile runtime checks");
    let mut findings = Vec::new();
    let kind = classify::classify(path);
    if let classify::FileKind::Artifact(language) = kind {
        detector.record(&mut findings, path, 1, language, "artifact", path);
    } else {
        detector.scan_text(&mut findings, path, kind, content);
    }
    findings
}

#[test]
fn detects_artifacts_with_the_botmodels_boundary() {
    for (path, kind) in [
        ("scripts/generated/setup.py", "python-artifact"),
        ("botmodels-export/setup.py", "python-artifact"),
        ("scripts/requirements-lint.txt", "python-artifact"),
        ("BotModels/package.json", "node-artifact"),
        ("botmodels/child/pnpm-lock.yaml", "node-artifact"),
        (
            "bottemplates/apps/node-starter/package.json.tmpl",
            "node-artifact",
        ),
        (
            "bottemplates/apps/node-starter/package.json",
            "node-artifact",
        ),
    ] {
        assert!(
            scan_text(path, "")
                .iter()
                .any(|finding| finding.kind == kind),
            "{path}"
        );
    }
    assert!(scan_text("BotModels/worker.py", "import torch").is_empty());
    assert!(scan_text("botmodels/requirements.txt", "torch").is_empty());
    assert!(scan_text("botmodels/setup.sh", "python3 -m pip install torch").is_empty());
    assert_eq!(
        scan_text(
            "botmodels/worker.py",
            "subprocess.run(['node', 'worker.js'])"
        )[0]
        .kind,
        "node-python-spawn"
    );
    assert_eq!(
        scan_text("botmodels/setup.sh", "npm ci")[0].kind,
        "node-command"
    );
}

#[test]
fn detects_command_surfaces() {
    let examples = [
        (
            "tools/check",
            "#!/usr/bin/env -S python3 -I",
            "python-shebang",
        ),
        (
            "scripts/setup.sh",
            "python3 - <<'PY'\nprint(1)\nPY",
            "python-command",
        ),
        (
            "scripts/setup.sh",
            "export X=1; sudo apt-get -q install python3",
            "python-install",
        ),
        (
            "scripts/setup.sh",
            "apt-get install -y \\\n  python3-pip",
            "python-install",
        ),
        (
            "scripts/setup.sh",
            "install -m 755 some-file /opt/python",
            "",
        ),
        (
            "scripts/setup.sh",
            "cat > ./package.json <<'JSON'\n{}\nJSON",
            "node-generated-manifest",
        ),
        (
            "scripts/setup.ps1",
            "& node.exe generate.mjs",
            "node-command",
        ),
        (
            "desktop/install.nsh",
            "ExecWait '\"$INSTDIR\\python.exe\" worker.py'",
            "python-command",
        ),
        (
            "scripts/Dockerfile",
            "RUN [\"node\", \"setup.js\"]",
            "node-command",
        ),
        (
            "scripts/Containerfile",
            "FROM python:3.13-alpine",
            "python-command",
        ),
        (
            "ops/start.service",
            "ExecStart=/usr/bin/node /app/index.js",
            "node-command",
        ),
        (
            "scripts/generate.rs",
            "let x = SafeCommand::new(\n    \"python3\",\n);",
            "python-rust-spawn",
        ),
        (
            "scripts/generate.rs",
            "let x = SafeCommand::new(r#\"node\"#);",
            "node-rust-spawn",
        ),
        (
            "scripts/generate.rs",
            r#"std::fs::write(root.join("package.json"), contents)"#,
            "node-generated-manifest",
        ),
        (
            "scripts/generate.rs",
            "let x = r#\"#!/bin/sh\nexec node /app/index.js\n\"#;",
            "node-command",
        ),
        (
            "scripts/generate.rs",
            "let x = \"[Service]\\nExecStart=/usr/bin/python3 /app/serve.py\";",
            "python-command",
        ),
        (
            "scripts/generate.rs",
            "let x = r#\"steps:\n- uses: actions/setup-node@v4\n- run: npm ci\"#;",
            "node-generated-workflow",
        ),
        (
            "scripts/generate.rs",
            "let script = r#\"npm ci\"#;",
            "node-command",
        ),
        (
            "scripts/generate.rs",
            "let script = r#\"python3 -m pip install example\"#;",
            "python-command",
        ),
        // Fixture output must not hide an actual command chained onto an
        // installer error line. The detector's output filter is intentionally
        // limited to standalone captured output.
        (
            "scripts/generate.rs",
            r##"let script = r#"npm ERR!; npm ci"#;"##,
            "node-command",
        ),
        // A JavaScript variable named `node` can precede a real command in the
        // same generated script; masking that identifier must preserve the
        // later shell command.
        (
            "scripts/generate.rs",
            r##"let script = r#"node = document.querySelector('main'); npm ci"#;"##,
            "node-command",
        ),
        (
            ".github/workflows/ci.yml",
            "steps:\n  - uses: actions/setup-node@v4",
            "node-workflow",
        ),
        (
            ".forgejo/workflows/ci.yml",
            "steps:\n  - run: |\n      echo setup\n      npm ci",
            "node-command",
        ),
        (
            ".github/workflows/ci.yml",
            "steps:\n  - run: python3 -m pip install foo",
            "python-command",
        ),
        (
            "botapp/tauri.conf.json",
            r#"{"beforeDevCommand": "npx serve"}"#,
            "node-command",
        ),
        (
            "scripts/tool.mjs",
            r#"import { readFile } from "node:fs/promises";"#,
            "node-javascript",
        ),
    ];
    for (path, source, kind) in examples {
        let findings = scan_text(path, source);
        if kind.is_empty() {
            assert!(findings.is_empty(), "{path}: {findings:?}");
        } else {
            assert!(
                findings.iter().any(|finding| finding.kind == kind),
                "{path}: {kind}: {findings:?}"
            );
        }
    }
}

#[test]
fn ignores_prose_data_and_browser_code() {
    for (path, text) in [
        ("docs/operations.md", "Run npm ci and python3 before development."),
        ("docs/toc.json", r#"{"command": "npm run example"}"#),
        ("botbook/example.csv", "\nnode,python\n"),
        ("botui/ui/dashboard.js", "const node = document.querySelector('main'); window.fetch('/api');"),
        ("botui/ui/pdf.worker.mjs", "import { render } from './worker.mjs'; const proc = typeof process !== 'undefined' && process.versions;"),
        ("scripts/setup.sh", "echo \"python -m tool\"\n# npm ci"),
        ("scripts/build.rs", "//! Example: Command::new(\"node\")\nlet label = \"Python runtime support\";"),
        ("scripts/build.rs", "fn check() { let name = \"node\"; }"),
        ("scripts/fixture.rs", "let output = \"Python 3.12.0\\n\";"),
        ("scripts/fixture.rs", "let output = \"pip 24.0\\n\";"),
        (
            "scripts/fixture.rs",
            r##"let javascript = r#"function walk(node) { node.children.forEach(walk); }"#;"##,
        ),
        (
            "scripts/fixture.rs",
            r##"let output = r#"npm ERR! network request failed\nPython 3.12.0\npip dependency install failed"#;"##,
        ),
        (".github/workflows/ci.yml", "steps:\n  - name: npm ci\n    run: cargo check"),
    ] {
        assert!(scan_text(path, text).is_empty(), "{path}");
    }
}

#[test]
fn records_a_stable_signature_with_no_source_text() {
    let original = scan_text("scripts/build.sh", "npm run private-script");
    let shifted = scan_text(
        "scripts/build.sh",
        "\n# Build step\n  npm run private-script",
    );
    assert_eq!(original[0].line, 1);
    assert_eq!(shifted[0].line, 3);
    assert_eq!(original[0].signature, shifted[0].signature);
    let serialized = serde_json::to_string(&shifted).expect("serialize finding");
    assert!(!serialized.contains("private-script"));
}
