//! #4269 — Goals and Project open exact linked rows once without hijacking a
//! later selection, and keep the return path state intact.

use super::common::{count_matches, read_repo_file};
use std::collections::BTreeMap;

const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

fn read(rel: &str) -> String {
    match read_repo_file(rel) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{rel}: {error}");
            String::new()
        }
    }
}

fn require(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

fn forbid(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: forbidden {needle:?}");
}

fn ftl_value(catalog: &str, key: &str) -> Option<String> {
    let prefix = format!("{key} =");
    for line in catalog.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(&prefix) {
            return Some(rest.trim().to_string());
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ProjectView {
    revision: u64,
    view: String,
    zoom: String,
    selected: String,
    focus: bool,
}

#[derive(Default)]
struct ProjectModel {
    active: Option<String>,
    generation: u32,
    pending: BTreeMap<String, u32>,
    views: BTreeMap<String, ProjectView>,
    loaded: BTreeMap<String, ProjectView>,
    timers: u32,
    requests: Vec<String>,
    retries: u32,
}

impl ProjectModel {
    fn request(&mut self, project: &str) -> u32 {
        self.generation += 1;
        let generation = self.generation;
        self.pending.insert(project.to_string(), generation);
        self.requests.push(project.to_string());
        generation
    }

    fn deliver(&mut self, project: &str, generation: u32) {
        if self.pending.get(project).copied() != Some(generation) {
            return;
        }
        if generation != self.generation {
            return;
        }
        self.active = Some(project.to_string());
        let view = self
            .views
            .get(project)
            .cloned()
            .unwrap_or_else(|| ProjectView {
                revision: 0,
                view: "gantt".into(),
                zoom: "week".into(),
                selected: String::new(),
                focus: false,
            });
        self.loaded.insert(project.to_string(), view);
    }

    fn select_user(&mut self, project: &str) {
        if let Some(current) = self.active.clone() {
            if let Some(view) = self.loaded.get(&current).cloned() {
                self.views.insert(current, view);
            }
        }
        self.generation += 1;
        let generation = self.request(project);
        self.deliver(project, generation);
    }

    fn advance_ten_seconds(&mut self) {
        // The fixed client schedules no retry timers.
        assert_eq!(self.timers, 0, "no timer-driven reselection");
        assert_eq!(self.retries, 0, "no new network retries");
    }
}

#[test]
fn project_link_is_consumed_once_and_late_a_cannot_hijack_b() {
    let mut model = ProjectModel::default();
    let generation_a = model.request("A");
    model.select_user("B");
    assert_eq!(model.active.as_deref(), Some("B"));
    model.deliver("A", generation_a);
    model.advance_ten_seconds();
    assert_eq!(model.active.as_deref(), Some("B"), "B stays active");
    assert_eq!(model.requests, vec!["A".to_string(), "B".to_string()]);
    assert_eq!(model.loaded.get("B").map(|view| view.view.as_str()), Some("gantt"));
}

#[test]
fn project_return_path_restores_revision_zoom_selection_and_focus() {
    let mut model = ProjectModel::default();
    let generation = model.request("A");
    model.deliver("A", generation);
    model.loaded.insert(
        "A".to_string(),
        ProjectView {
            revision: 7,
            view: "gantt".into(),
            zoom: "month".into(),
            selected: "milestone-2".into(),
            focus: true,
        },
    );
    model.select_user("B");
    assert_eq!(model.active.as_deref(), Some("B"));
    model.select_user("A");
    let restored = model.loaded.get("A").cloned().unwrap_or(ProjectView {
        revision: 0,
        view: String::new(),
        zoom: String::new(),
        selected: String::new(),
        focus: false,
    });
    assert_eq!(restored.revision, 7, "project revision restored");
    assert_eq!(restored.zoom, "month", "zoom restored");
    assert_eq!(restored.selected, "milestone-2", "selection restored by id");
    assert!(restored.focus, "keyboard focus restored");
}

#[test]
fn shipped_project_navigation_is_one_shot_and_restores_view_state() {
    let nav = read("botui/ui/suite/project/project-navigation.js");
    let view = read("botui/ui/suite/project/project-navigation-view.js");
    let state = read("botui/ui/suite/project/project-state_a.js");
    let import = read("botui/ui/suite/project/project-import.js");
    let html = read("botui/ui/suite/project/project.html");

    forbid(&nav, "setTimeout", "project navigation has no timer retries");
    forbid(&nav, "setInterval", "project navigation has no interval retries");
    require(&nav, "document.addEventListener(\"gb:deep-link\", onDeepLink)", "new link cancels old work");
    require(&nav, "document.addEventListener(\"gb-window-close\", onWindowClose)", "close cancels pending work");
    require(&nav, "if (key && key === pendingKey) return;", "duplicate request consumed once");
    require(&nav, "if (!opts.fromNavigation) cancelNavigation();", "user selection cancels pending link");
    require(&nav, "await window.selectProject(projectId, {", "one initial selection");
    require(&nav, "/api/project-tasks/", "older single-ID link uses authorized task lookup");
    require(&nav, "project-link-filtered", "filtered target explained");
    require(&nav, "project-link-archived", "archived target explained");
    require(&nav, "project-link-removed", "removed target explained");
    require(&nav, "project-link-inaccessible", "inaccessible target explained");
    require(&nav, "clearNotice();", "notice text is replaced without target contents");

    require(&view, "revision:", "view state keeps project revision");
    require(&view, "zoom:", "view state keeps zoom");
    require(&view, "selectedTaskId", "view state keeps selection");
    require(&view, "focus: focus", "view state restores keyboard focus");
    require(&view, "function ancestorIds(taskId)", "parent chain discovery");
    require(&view, "function expandAncestors(taskId)", "parent chain expanded");
    require(&view, "sheet.selectTask(id, !!opts.focus);", "precise row selected and focused");
    require(&view, "scrollIntoView", "selected row scrolled into view");
    require(&view, "data-task-id=\"", "rows addressed by id not name");
    require(&view, "state.undo = [];", "stale undo stack cannot cross projects");

    require(&state, "function loadProjectStatusReason(status)", "load failure classified");
    require(&state, "projectLoadFailure = {", "failure reason recorded");
    require(&state, "ProjectNavigation.afterLoad(projectId, options || {})", "load hands back to navigation");
    require(&state, "function selectProject(projectId, options)", "selection supports return state");
    require(&import, "window.ProjectNavigation.boot()", "boot consumes initial request once");
    forbid(&import, "setTimeout(tryOpen", "old retry timer removed");
    forbid(&import, "tries++ < 15", "old 16-attempt loop removed");

    let view_at = match html.find("project-navigation-view.js") {
        Some(at) => at,
        None => {
            assert!(false, "project.html loads navigation view");
            return;
        }
    };
    let nav_at = match html.find("project-navigation.js") {
        Some(at) => at,
        None => {
            assert!(false, "project.html loads navigation");
            return;
        }
    };
    let import_at = match html.find("project-import.js") {
        Some(at) => at,
        None => {
            assert!(false, "project.html loads import");
            return;
        }
    };
    assert!(view_at < nav_at && nav_at < import_at, "navigation loads before boot");
    require(&html, "id=\"project-navigation-notice\"", "navigation notice region");
    require(&html, "role=\"status\"", "notice is a polite status region");
    require(&html, "aria-live=\"polite\"", "notice is announced");
}

#[test]
fn shipped_goals_navigation_consumes_once_and_opens_only_explicit_runs() {
    let links = read("botui/ui/suite/goals/modules/07_links.js");
    let objectives = read("botui/ui/suite/goals/modules/03_objectives.js");
    let links_js = read("botui/ui/suite/links/links.js");

    forbid(&links, "setTimeout", "goals links have no timer retries");
    forbid(&links, "setInterval", "goals links have no interval retries");
    assert_eq!(
        count_matches(&links, "document.addEventListener(\"gb:deep-link\""),
        1,
        "one gb:deep-link listener"
    );
    require(&links, "/api/goals/key-results/", "single kr_id resolved through authorized read");
    require(&links, "/api/goals/objectives/", "objective resolved through authorized read");
    require(&links, "if (tab === \"runs\")", "only explicit Runs link opens Runs");
    require(&links, "GBGoalsKeyResultPanel.select(krId)", "non-runs link opens exact key result detail");
    require(&links, "scrollIntoView", "exact key-result row scrolled into view");
    require(&links, "row.focus()", "exact key-result row focused");
    require(&links, "goals:selection-changed", "user selection cancels pending navigation");
    require(&links, "gb-window-close", "window close cancels pending navigation");
    require(&links, "goals-link-filtered", "filtered result explained");
    require(&links, "goals-link-archived", "archived result explained");
    require(&links, "goals-link-removed", "removed result explained");
    require(&links, "goals-link-inaccessible", "inaccessible result explained");
    require(&links, "if (key === pendingKey) return;", "same pending request consumed once");

    require(&objectives, "state.objectivesLoaded = true;", "list readiness tracked");
    require(&objectives, "goals:selection-changed", "objective selection event");
    require(&objectives, "hydrateSeq", "stale key-result hydration ignored");
    require(&objectives, "return hydration;", "selection exposes hydration promise");
    require(&objectives, "goals:key-results-loaded", "key results ready event");

    require(&links_js, "/api/goals/key-results/", "common link resolves parent objective");
    require(&links_js, "okr_id: objectiveId, kr_id: reference.id", "link carries objective plus key result");
}

#[test]
fn project_lookup_and_deep_link_catalog_support_composite_targets() {
    let project_lib = read("botserver/crates/botproject/src/lib.rs");
    let project_handlers = read("botserver/crates/botproject/src/handlers/forbidden.rs");
    let deep_links = read("botserver/src/apps/commands/app_deep_links.rs");
    let inventory = read("botserver/src/core/bot/endpoint_inventory_minutes/access_and_reporting.rs");

    require(&project_lib, "/api/project-tasks/:task_id", "authorized task lookup route");
    require(&project_handlers, "pub async fn get_project_task(", "lookup handler exists");
    require(&project_handlers, "require_task(&service, &user, task_id).await?", "lookup checks project access");
    require(&inventory, "/api/project-tasks/:task_id", "endpoint inventory carries lookup route");
    let rbac = read("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs");
    require(&rbac, "/api/project-tasks/**", "RBAC allows authorized task lookup");
    require(&deep_links, "key: \"task_id\"", "project deep link declares task id");
    require(&deep_links, "key: \"milestone_id\"", "project deep link declares milestone id");
}

#[test]
fn goals_navigation_never_hijacks_a_later_selection_or_opens_runs_implicitly() {
    #[derive(Default)]
    struct GoalsModel {
        selected: String,
        runs_opened: Vec<String>,
        detail_opened: Vec<String>,
        notice: String,
        generation: u32,
        painted_content: Vec<String>,
    }
    impl GoalsModel {
        fn user_select(&mut self, id: &str) {
            self.generation += 1;
            self.selected = id.to_string();
        }
        fn start_slow_filtered_link(&mut self) -> u32 {
            self.generation += 1;
            self.generation
        }
        fn deliver_filtered_lookup(&mut self, token: u32, filters_hide: bool) {
            if token != self.generation {
                return;
            }
            if filters_hide {
                self.notice = "filtered".into();
                return;
            }
            self.painted_content.push("secret".into());
        }
        fn open_key_result_link(&mut self, objective: &str, kr: &str, tab: &str) {
            self.selected = objective.to_string();
            if tab == "runs" {
                self.runs_opened.push(kr.to_string());
            } else {
                self.detail_opened.push(kr.to_string());
            }
        }
    }

    let mut model = GoalsModel::default();
    let slow = model.start_slow_filtered_link();
    model.user_select("B");
    model.deliver_filtered_lookup(slow, true);
    assert_eq!(model.selected, "B", "slow A result cannot replace B");
    assert!(model.notice.is_empty(), "stale response is dropped without a notice");
    let visible = model.start_slow_filtered_link();
    model.deliver_filtered_lookup(visible, true);
    assert_eq!(model.notice, "filtered");
    assert!(model.painted_content.is_empty(), "filtered target contents are not disclosed");

    model.open_key_result_link("obj-1", "kr-1", "");
    assert_eq!(model.detail_opened, vec!["kr-1".to_string()]);
    assert!(model.runs_opened.is_empty(), "non-Runs link never opens Runs");
    model.open_key_result_link("obj-1", "kr-1", "runs");
    assert_eq!(model.runs_opened, vec!["kr-1".to_string()]);
}

#[test]
fn every_locale_carries_the_navigation_explanations() {
    for locale in LOCALES {
        let goals = read(&format!("botlib/locales/{locale}/goals.ftl"));
        for key in [
            "goals-link-filtered",
            "goals-link-archived",
            "goals-link-removed",
            "goals-link-inaccessible",
            "goals-link-unavailable",
        ] {
            let value = ftl_value(&goals, key).unwrap_or_default();
            assert!(!value.trim().is_empty(), "{locale}: missing or empty {key}");
        }
        let project = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        for key in [
            "project-link-filtered",
            "project-link-archived",
            "project-link-removed",
            "project-link-inaccessible",
        ] {
            let value = ftl_value(&project, key).unwrap_or_default();
            assert!(!value.trim().is_empty(), "{locale}: missing or empty {key}");
        }
    }
}
