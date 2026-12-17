//! Offline Rust regression contract for #4506: restored Vibe project context
//! must be validated once and shared by both selectors, Editor, Run, branch and
//! Source Control; an unavailable repository is never shown as a clean one.
//!
//! These checks read shipped sources and locale catalogs only. They do not
//! start a server, browser, Node, Python or a nested Cargo build.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(
        source.contains(needle),
        "missing {label}: expected to find {needle:?}"
    );
}

fn absent(source: &str, needle: &str, label: &str) {
    assert!(
        !source.contains(needle),
        "unexpected {label}: must not contain {needle:?}"
    );
}

#[test]
fn restored_stored_id_resolves_one_validated_context_before_actions() {
    let shell = read("botui/ui/suite/vibe/vibe-shell/00_shell_state.js");
    contains(&shell, "storedProjectId: function ()", "stored request id helper");
    contains(&shell, "return raw ? String(raw) : null;", "only hydrated id is current");
    absent(
        &shell,
        "return sessionStorage.getItem(\"gb-vibe-project-id\") || null;",
        "session storage id is not returned as a validated project",
    );

    let controls = read("botui/ui/suite/vibe/vibe-shell/toolbar/03_controls.js");
    for needle in [
        "var projectsLoaded = false;",
        "if (projectsInFlight && !projectsLoaded) return true;",
        "var loading = !!(projectsInFlight || !projectsLoaded);",
        "storedId = sessionStorage.getItem(\"gb-vibe-project-id\") ||",
        "localStorage.getItem(\"gb-vibe-project-id\") || \"\";",
        "applyProjectSelection(target, persistSelection, { source: \"list\" });",
        "syncProjectSelect();",
        "syncQuickProjectsExternal();",
        "loadBranches();",
    ] {
        contains(&controls, needle, "toolbar hydration contract");
    }

    let projects = read("botui/ui/suite/vibe/agents/02_projects.js");
    for needle in [
        "storedId = sessionStorage.getItem(\"gb-vibe-project-id\") || \"\";",
        "storedId = localStorage.getItem(\"gb-vibe-project-id\") || \"\";",
        "applyProjectSelection(preferred || projects[0], true, { source: \"list\" });",
        "applyProjectSelection(selected, true, { source: \"list\" });",
        "applyProjectSelection(projects[0], true, { source: \"list\" });",
    ] {
        contains(&projects, needle, "sidebar restore contract");
    }

    let build = read("botui/ui/suite/vibe/vibe-shell/toolbar/05_build.js");
    absent(&build, "editorPid", "Editor never uses an unvalidated captured project id");
    contains(&build, "var pid = S.projectId();", "Editor uses the hydrated project id");
    contains(&build, "openSharedApp(\"editor\", { project: pid });", "Editor receives the same project");

    let context = read("botui/ui/suite/vibe/vibe-run-context.js");
    contains(
        &context,
        "quick.disabled = main.disabled || !main.options.length || !projectId() || selectionLoading();",
        "quick selector mirrors the hydrated main selector",
    );
    contains(&context, "if (window.VibeShell.toolbar) return \"\";", "context ignores unvalidated storage while shell hydrates");
}

#[test]
fn source_control_never_falls_back_to_an_unrelated_repository() {
    let guard = read("botserver/crates/botgit/src/path_guard.rs");
    absent(&guard, "DEFAULT_REPO", "default checkout constant removed");
    absent(&guard, "/tmp/git-repo", "fixed fallback checkout removed");
    for needle in [
        "pub fn resolve_repo(query_repo: Option<&str>) -> Result<String, String>",
        "return Err(\"no project repository selected\".to_string());",
        "pub fn workspace_slug(project: &str) -> String",
        "let slug = workspace_slug(name);",
        "ensure_contained(&root.join(&slug), &root)",
        "if !candidate.join(\".git\").exists() {",
        "return Err(format!(\"project repository '{slug}' has no git checkout\"));",
    ] {
        contains(&guard, needle, "fail-closed repo resolution");
    }
    for forbidden in [".unwrap(", ".expect(", "panic!(", "#[allow"] {
        absent(&guard, forbidden, "production panic/lint escape");
    }

    let handlers = read("botserver/crates/botgit/src/handlers.rs");
    assert_eq!(
        handlers.matches("resolve_repo(").count(),
        9,
        "every Source Control handler resolves its repository explicitly"
    );
    for needle in [
        "fn failure_json(operation: &str, error: String)",
        "\"success\": false,",
        "Err(error) => return Ok(failure_json(",
        "error: Some(error),",
        "let listing = match run_git(&repo, &ls_args)",
        "could not read repository tree:",
        "could not read repository status:",
        "commit::commit_request(&repo, &payload.message, &payload.files, &runner)",
    ] {
        contains(&handlers, needle, "handler error contract");
    }
    absent(&guard, "return DEFAULT_REPO", "no route replay against default checkout");

    let unit = read("botserver/crates/botgit/src/resolve_repo_tests.rs");
    contains(&unit, "fn a_missing_or_blank_repo_is_unavailable_not_a_default_checkout()", "unit contract updated");
    contains(&unit, "workspace_slug(\"My Project\")", "slug normalization covered");
    absent(&unit, "DEFAULT_REPO", "old default fallback expectation removed");

    let ui_state = read("botui/ui/suite/vibe/dialog-git/01_state_ui.js");
    absent(&ui_state, "var name = \"vibe\";", "dialog no longer falls back to a literal repo");
    contains(&ui_state, "if (!hasId || !name) return \"\";", "dialog requires validated project context");

    let data = read("botui/ui/suite/vibe/dialog-git/04_data.js");
    for needle in [
        "vibe-git-no-project",
        "vibe-git-repository-unavailable",
        "vibe-git-status-error",
        "vibe-git-tree-load-failed",
        "vibe-git-branch-unavailable",
        "vibe-git-unavailable",
        "Status error:",
        "D.esc(err)",
        "data.error || data.success === false",
        "function showRepositoryError(message)",
        "function setToolbarAvailability(available)",
        "if (!repo || M.state.error)",
        "data.success === true || data.status === \"success\"",
        "if (andPush) M.pushBranch();",
    ] {
        contains(&data, needle, "Source Control unavailable-state contract");
    }
    let success = data.find("data.success === true || data.status === \"success\"")
        .unwrap_or_else(|| panic!("commit success branch missing"));
    let push = data.find("if (andPush) M.pushBranch();")
        .unwrap_or_else(|| panic!("commit push call missing"));
    let failure = data.find("vibe-git-commit-failed")
        .unwrap_or_else(|| panic!("commit failure branch missing"));
    assert!(success < push && push < failure, "failed commit still never pushes");

    let commit_ui = read("botui/ui/suite/vibe/dialog-git/03_commit.js");
    for needle in ["vibeGitStageAll", "M.state.error", "M.state.available === false", "vibe-git-unavailable"] {
        contains(&commit_ui, needle, "commit mutations disabled while unavailable");
    }

    let tree = read("botui/ui/suite/vibe/dialog-git/02_tree.js");
    for needle in [
        "vibe-git-no-project",
        "vibe-git-tree-load-failed",
        "if (data && (data.error || data.success === false))",
    ] {
        contains(&tree, needle, "tree distinguishes unavailable from empty");
    }

    let review = read("botui/ui/suite/vibe/vibe-run-review.js");
    contains(&review, "if (!data || data.error || data.http_status >= 400", "review status error is not clean");
}

#[test]
fn repository_errors_and_new_keys_are_localized_in_all_catalogs() {
    let keys = [
        "vibe-git-no-project",
        "vibe-git-repository-unavailable",
        "vibe-git-status-error",
        "vibe-git-tree-load-failed",
        "vibe-git-branch-unavailable",
        "vibe-git-unavailable",
    ];
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-vibe.ftl"));
        for key in keys {
            let needle = format!("\n{key} = ");
            assert!(
                catalog.contains(&needle) || catalog.starts_with(&format!("{key} = ")),
                "{locale} catalog is missing {key}"
            );
        }
    }
}

#[test]
fn hydration_model_resolves_valid_stale_and_slow_restore_without_vm_stop() {
    #[derive(Clone)]
    struct Project {
        id: &'static str,
        name: &'static str,
        kind: &'static str,
        active: bool,
    }

    struct State {
        stored_id: Option<&'static str>,
        loaded: bool,
        current_id: Option<&'static str>,
        current_name: Option<&'static str>,
        current_kind: Option<&'static str>,
        branch: Option<&'static str>,
        vm_stops: u32,
    }

    impl State {
        fn new(stored_id: Option<&'static str>) -> Self {
            Self {
                stored_id,
                loaded: false,
                current_id: None,
                current_name: None,
                current_kind: None,
                branch: None,
                vm_stops: 0,
            }
        }

        fn actions_ready(&self) -> bool {
            self.loaded && self.current_id.is_some() && self.branch.is_some()
        }

        fn hydrate(&mut self, projects: &[Project]) {
            let target = self.stored_id.and_then(|stored| {
                projects.iter().find(|project| project.id == stored)
            }).or_else(|| {
                projects.iter().find(|project| project.active)
            }).or_else(|| projects.first());
            if let Some(project) = target {
                self.current_id = Some(project.id);
                self.current_name = Some(project.name);
                self.current_kind = Some(project.kind);
                self.stored_id = Some(project.id);
                self.branch = Some("main");
            }
            self.loaded = true;
        }

        fn manual_switch(&mut self, project: &Project) {
            self.current_id = Some(project.id);
            self.current_name = Some(project.name);
            self.current_kind = Some(project.kind);
            self.stored_id = Some(project.id);
            self.branch = Some("main");
            self.vm_stops += 1;
        }
    }

    let node = Project { id: "p-node", name: "Node API", kind: "apps", active: true };
    let other = Project { id: "qa", name: "QA App", kind: "apps", active: false };
    let all = [other.clone(), node.clone()];

    let mut slow = State::new(Some("p-node"));
    assert!(!slow.actions_ready(), "actions wait while the project list is slow");
    slow.hydrate(&all);
    assert!(slow.actions_ready(), "actions unlock once list and branch agree");
    assert_eq!(slow.current_id, Some("p-node"));
    assert_eq!(slow.current_name, Some("Node API"));
    assert_eq!(slow.current_kind, Some("apps"));
    assert_eq!(slow.branch, Some("main"));
    assert_eq!(slow.vm_stops, 0, "initial hydration never stops a VM");

    let mut stale = State::new(Some("gone"));
    stale.hydrate(&all);
    assert_eq!(stale.current_id, Some("p-node"), "stale id falls back through active/first");
    assert_eq!(stale.stored_id, Some("p-node"), "resolved selection is persisted");
    assert_eq!(stale.vm_stops, 0);

    let mut manual = State::new(Some("p-node"));
    manual.hydrate(&all);
    manual.manual_switch(&other);
    assert_eq!(manual.current_id, Some("qa"));
    assert_eq!(manual.current_name, Some("QA App"));
    assert_eq!(manual.stored_id, Some("qa"));
    assert_eq!(manual.vm_stops, 1, "only a real manual switch performs cleanup");
}
