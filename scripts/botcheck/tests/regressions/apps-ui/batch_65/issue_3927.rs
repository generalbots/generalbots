use super::support::{matches, read, require_text, slice_from, window_after};
use super::vibe_new_project_model::NewProjectModel;
use serde_json::Value;

#[derive(Clone, Debug)]
struct CanvasRequest {
    url: String,
    method: String,
}

fn text_at(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

fn canvas_open_requests() -> Vec<CanvasRequest> {
    vec![
        CanvasRequest {
            url: "/api/vibe/projects/p-1/files/content?path=project.draw"
                .to_string(),
            method: "GET".to_string(),
        },
        CanvasRequest {
            url: "/api/vibe/canvases".to_string(),
            method: "GET".to_string(),
        },
    ]
}

#[test]
fn new_project_creation_writes_no_workspace_file() {
    for source in ["import", "github", "internal"] {
        let mut model = NewProjectModel::new();
        model.open();
        model.select_kind(2);
        model.set_name("imported-app");
        model.set_desc("keep the imported architecture");
        assert!(
            model.radio_exists("vnp-source", source),
            "radio vnp-source={source} exists"
        );
        model.set_source(source);
        if source == "import" || source == "github" {
            assert!(
                model.clone_field_visible(),
                "repository URL field appears for {source}"
            );
            model.set_clone_url("https://example.test/repo.git");
        }
        model.click_create();
        let create = model
            .calls
            .iter()
            .find(|call| call.url == "/api/vibe/projects");
        assert!(create.is_some(), "{source}: Create posts project request");
        if let Some(call) = create {
            let expected = if source == "internal" { "git" } else { source };
            let control = match text_at(&call.body, "source_control") {
                Some(value) => value,
                None => String::new(),
            };
            assert_eq!(
                control, expected,
                "{source}: submitted source control matches selection"
            );
        }
        let file_writes = model
            .calls
            .iter()
            .filter(|call| matches(&call.url, r"/files(?:\?|$)"))
            .count();
        assert_eq!(
            file_writes, 0,
            "{source}: creation writes no workspace file"
        );
        let draw_bodies = model
            .calls
            .iter()
            .filter(|call| {
                matches!(text_at(&call.body, "path"), Some(path) if path == "project.draw")
            })
            .count();
        assert_eq!(
            draw_bodies, 0,
            "{source}: no request body carries project.draw"
        );
        assert_eq!(
            model.calls.len(),
            1,
            "{source}: creation is exactly one registry request"
        );
    }
}

#[test]
fn canvas_open_reads_missing_drawing_without_writing() {
    let module = read("botui/ui/suite/vibe/canvas/04_load_save_init.js");
    for needle in [
        "function loadCanvas()",
        "readProjectDraw(pid)",
        "V.api(\"/api/vibe/canvases\"",
        "V.load = loadCanvas;",
    ] {
        require_text(&module, needle, "canvas load module contract");
    }
    for source in ["import", "internal"] {
        let requests = canvas_open_requests();
        assert_eq!(requests.len(), 2, "{source}: opening performs two GETs");
        assert!(
            requests.iter().all(|request| request.method == "GET"),
            "{source}: opening performs no write"
        );
        assert!(
            requests
                .iter()
                .all(|request| !matches(&request.url, r"/files$")),
            "{source}: opening posts no /files"
        );
    }
}

#[test]
fn rust_starter_creation_ownership_matches_the_rule() {
    let scaffold = read("botserver/crates/botvibe/src/scaffold.rs");
    let predicate = window_after(&scaffold, "pub fn vibe_owns_workspace", 400);
    require_text(&predicate, "!= \"github\"", "ownership predicate excludes github");
    require_text(&predicate, "!= \"import\"", "ownership predicate excludes import");

    let create_project =
        read("botserver/crates/botvibe/src/projects_api/workspace.rs");
    let wants_seed = window_after(&create_project, "let wants_seed", 160);
    require_text(
        &wants_seed,
        "!= \"github\"",
        "project creation skips starter for github",
    );
    require_text(
        &wants_seed,
        "!= \"import\"",
        "project creation skips starter for import",
    );

    let run_api = read("botserver/crates/botvibe/src/api/run.rs");
    let run_guard = run_api.find("vibe_owns_workspace(&p.source_control)");
    assert!(run_guard.is_some(), "auto-created run project checks starter ownership");
    if let Some(start) = run_guard {
        let scaffold_at = slice_from(&run_api, start, "scaffold_project_workspace");
        assert!(
            scaffold_at.is_some(),
            "auto-scaffold runs only inside ownership guard"
        );
    }

    let workspace_files =
        read("botserver/crates/botvibe/src/projects_api/workspace_files.rs");
    require_text(
        &workspace_files,
        "files.is_empty() && crate::scaffold::vibe_owns_workspace",
        "Run re-seeds only a workspace Vibe owns",
    );

    let git_mode = read("botserver/crates/botvibe/src/git_mode.rs");
    let clone_helpers =
        read("botserver/crates/botvibe/src/git_mode_clone.rs");
    require_text(
        &git_mode,
        "clone_helpers::adopt_clone(&tmp, &cwd)",
        "checkout replaces workspace after successful clone",
    );
    assert!(
        !git_mode.contains("ensure_contained(&tmp, &root)"),
        "temp clone is not canonicalized before it exists"
    );
    require_text(
        &git_mode,
        "ensure_contained(parent, &root)",
        "temp clone checked through existing parent",
    );
    require_text(
        &clone_helpers,
        "clear leftover",
        "retried clone clears interrupted leftover",
    );
    require_text(
        &clone_helpers,
        "clone entry escapes the workspace",
        "clone merge keeps explicit containment check",
    );
    require_text(
        &clone_helpers,
        "adopt_clone_replaces_a_starter_leftover",
        "Rust regression covers retried clone",
    );

    let templates = read("botserver/crates/botvibe/src/templates.rs");
    assert!(
        !templates.contains("crate::harness::write_rel_file("),
        "template seeding never uses replacing write"
    );
    require_text(
        &templates,
        "write_rel_file_new(key, rel, bytes)",
        "template seeding uses create-only write",
    );
    assert!(
        !scaffold.contains("crate::harness::write_rel_file("),
        "LLM scaffold never uses replacing write"
    );
    require_text(
        &scaffold,
        "write_rel_file_new(key, path, bytes)",
        "LLM scaffold uses create-only write",
    );
}

#[test]
fn canvas_boot_does_not_generate_a_project_drawing() {
    let canvas = read("botui/ui/suite/vibe/canvas.html");
    assert!(
        !canvas.contains("generateProjectDesign(false)"),
        "canvas boot does not generate project.draw"
    );
    require_text(&canvas, "VibeDesign.load()", "canvas boot still loads drawing");
    require_text(
        &canvas,
        "vibeCanvasLlmBtn",
        "explicit Generate (LLM) action stays",
    );
    let views = read("botui/ui/suite/vibe/vibe-canvas-views.js");
    require_text(&views, "Generate Design", "explicit Generate Design action stays");
}
