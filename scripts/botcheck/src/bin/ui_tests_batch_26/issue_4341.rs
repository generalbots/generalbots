use super::common::{check, contains, regex_match, root_file, suite_file};
const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
#[derive(Clone, Debug)]
struct Project {
    id: &'static str,
    name: &'static str,
    kind: &'static str,
    framework: &'static str,
    environment: &'static str,
}
#[derive(Debug)]
struct Transition {
    selected_id: String,
    selected_name: String,
    selected_kind: String,
    selected_framework: String,
    selected_environment: String,
    quick_id: String,
    quick_name: String,
    branch: String,
    known: Vec<Project>,
    pending_id: String,
    identity_pending: String,
    branch_loading: bool,
    list_sequence: u32,
    branch_sequence: u32,
    requests: Vec<(String, String)>,
}
impl Transition {
    fn with_bot() -> Self {
        let bot = Project {
            id: "bot-1",
            name: "Old Bot",
            kind: "bot",
            framework: "",
            environment: "development",
        };
        Self {
            selected_id: "bot-1".to_string(),
            selected_name: "Old Bot".to_string(),
            selected_kind: "bot".to_string(),
            selected_framework: String::new(),
            selected_environment: "development".to_string(),
            quick_id: "bot-1".to_string(),
            quick_name: "Old Bot".to_string(),
            branch: "main".to_string(),
            known: vec![bot],
            pending_id: String::new(),
            identity_pending: String::new(),
            branch_loading: false,
            list_sequence: 0,
            branch_sequence: 0,
            requests: Vec::new(),
        }
    }
    fn apply_selection(&mut self, project: &Project, persist_selector: bool) {
        self.selected_id = project.id.to_string();
        self.selected_name = project.name.to_string();
        self.selected_kind = project.kind.to_string();
        self.selected_framework = project.framework.to_string();
        self.selected_environment = project.environment.to_string();
        if persist_selector {
            self.quick_id = project.id.to_string();
            self.quick_name = project.name.to_string();
        }
        self.identity_pending = project.id.to_string();
        self.branch_loading = true;
        self.branch = "main".to_string();
        self.branch_sequence += 1;
    }
    fn reconcile_created(&mut self, project: Project) {
        self.list_sequence += 1;
        self.known.retain(|item| item.id != project.id);
        self.known.push(project.clone());
        self.pending_id = project.id.to_string();
        self.apply_selection(&project, true);
    }
    fn list_response(&mut self, sequence: u32, projects: &[Project]) {
        if sequence != self.list_sequence {
            return;
        }
        let pending_project = self
            .known
            .iter()
            .find(|item| item.id == self.pending_id.as_str())
            .cloned();
        let mut next = projects.to_vec();
        let mut found = false;
        if let Some(index) = next.iter().position(|item| item.id == self.pending_id.as_str()) {
            if let Some(server) = projects.get(index) {
                let mut merged = pending_project.clone().unwrap_or_else(|| server.clone());
                merged.id = server.id;
                merged.name = server.name;
                merged.kind = server.kind;
                merged.framework = server.framework;
                merged.environment = server.environment;
                if let Some(slot) = next.get_mut(index) {
                    *slot = merged;
                }
            }
            found = true;
        }
        if !found {
            if let Some(pending) = pending_project {
                if !pending.id.is_empty() {
                    next.push(pending);
                }
            }
        } else {
            self.pending_id.clear();
        }
        self.known = next;
        if let Some(match_project) = self
            .known
            .iter()
            .find(|item| item.id == self.selected_id)
            .cloned()
        {
            self.selected_name = match_project.name.to_string();
            self.selected_kind = match_project.kind.to_string();
            self.selected_framework = match_project.framework.to_string();
            self.selected_environment = match_project.environment.to_string();
            self.quick_id = match_project.id.to_string();
            self.quick_name = match_project.name.to_string();
        }
    }
    fn reserve_branch_sequence(&mut self) -> u32 {
        self.branch_sequence += 1;
        self.branch_sequence
    }
    fn branch_loading(&mut self) -> u32 {
        self.identity_pending = self.selected_id.clone();
        self.branch_loading = true;
        self.reserve_branch_sequence()
    }
    fn branch_response(&mut self, project: &str, sequence: u32, branch: &str) {
        if sequence != self.branch_sequence || project != self.selected_id {
            return;
        }
        self.identity_pending.clear();
        self.branch_loading = false;
        self.branch = branch.to_string();
        if let Some(option) = self.known.iter().find(|item| item.id == self.selected_id) {
            self.quick_id = option.id.to_string();
            self.quick_name = option.name.to_string();
        }
    }
    fn selection_ready(&self) -> bool {
        !self.selected_id.is_empty()
            && self.identity_pending != self.selected_id
            && !self.branch_loading
            && self.known.iter().any(|item| item.id == self.selected_id)
            && !self.branch.is_empty()
    }
    fn run(&mut self) {
        if !self.selection_ready() {
            return;
        }
        self.requests.push((
            format!("/api/vibe/projects/{}/run", self.selected_id),
            "browser".to_string(),
        ));
    }
    fn deploy(&mut self, destination: &str) {
        if !self.selection_ready() {
            return;
        }
        self.requests.push((
            "/api/vibe/run".to_string(),
            format!("{}@{}:{}", self.selected_id, destination, self.branch),
        ));
    }
    fn chat_message(&self) -> String {
        if self.selected_kind == "bot" {
            format!(
                "bot:{}:test",
                self.selected_name.to_lowercase().replace(' ', "-")
            )
        } else {
            format!("@{}", self.selected_name)
        }
    }
}
#[test]
fn issue_4341_selection_and_creation_source_contract() {
    let projects = suite_file("vibe/agents/02_projects.js");
    let delete = suite_file("vibe/agents/04_project_delete.js");
    let controls = suite_file("vibe/vibe-shell/toolbar/03_controls.js");
    let build = suite_file("vibe/vibe-shell/toolbar/05_build.js");
    let chat_info = suite_file("vibe/vibe-shell/toolbar/02_chat_info.js");
    let status = suite_file("vibe/vibe-shell/toolbar/04_status.js");
    let context = suite_file("vibe/vibe-run-context.js");
    let new_project = suite_file("vibe/vibe-new-project.js");
    contains(
        &new_project,
        "applyProjectSelection(canonical, true, { source: \"create\" });",
        "creation applies the canonical response through applyProjectSelection",
    );
    contains(
        &projects,
        "function applyProjectSelection(p, persist, opts)",
        "selection path reconciles all canonical fields",
    );
    for needle in [
        "window.currentProjectKindProjectId = idText;",
        "window.currentProjectFramework =",
        "window.vibeEnvironment = env;",
        "source: opts.source || \"\",",
        "if (sequence !== vibeProjectsLoadSequence) return;",
        "{ source: \"list\" }",
    ] {
        contains(&projects, needle, "project selection contract");
    }
    contains(
        &delete,
        "if (detail.source === \"list\") return;",
        "list reconciliation does not re-trigger the list fetch",
    );
    for needle in [
        "function findKnownProject(id)",
        "function selectionPending()",
        "function selectionReady()",
        "function projectTransitionBlocked()",
        "function reconcileCreatedProject(project)",
        "if (sequence !== projectListSequence) return;",
        "projects[pendingIndex] = Object.assign({}, pendingCreatedProject, projects[pendingIndex]);",
        "pendingCreatedProject = null;",
        "{ source: \"list\" }",
        "if (projectIdentityPending === request.project) projectIdentityPending = \"\";",
    ] {
        contains(&controls, needle, "toolbar selection race contract");
    }
    check(
        regex_match(
            r#"(?s)if \(source !== "list"\) \{.*?projectIdentityPending = pid;.*?loadBranches\(\);"#,
            &build,
        ),
        "selection events synchronize both selectors and reload branches",
    );
    for needle in [
        "selectionReady: selectionReady,",
        "selectionPending: selectionPending,",
        "projectTransitionBlocked()",
    ] {
        contains(&build, needle, "toolbar transition guard");
    }
    contains(
        &chat_info,
        "projectTransitionBlocked()",
        "Chat/Editor/Source Control/Run guard transition",
    );
    contains(&chat_info, "function stillSelected()", "Run ignores stale async responses");
    contains(&chat_info, "findKnownProject(projectId)", "Run resolves canonical selection");
    contains(
        &status,
        "if (typeof projectTransitionBlocked === \"function\" && projectTransitionBlocked()) return;",
        "Deploy guard transition",
    );
    contains(&status, "var targetId = String(projectId);", "Deploy captures destination project");
    check(
        !regex_match(
            r#"(?s)function deployProject\(\).*?localStorage\.getItem\("gb-vibe-project-id"\)"#,
            &status,
        ),
        "Deploy never resurrects a stale stored project",
    );
    for needle in [
        "function selectionLoading()",
        "function sameProjectOptions(quick, main)",
        "quick.disabled = main.disabled || !main.options.length || !projectId() || selectionLoading();",
        "syncQuickProjects();",
        "window.VibeShell.toolbar.selectionReady()",
        "sessionStorage.getItem(\"gb-vibe-project-id\")",
    ] {
        contains(&context, needle, "quick selector and context synchronization");
    }
    contains(
        &context,
        "function tick() {\n    ensureContextBar();\n    syncQuickProjects();",
        "context tick repairs deferred option list",
    );
}
#[test]
fn issue_4341_locale_catalogs_have_transition_key() {
    for locale in LOCALES {
        let catalog = root_file(&format!("botlib/locales/{locale}/suite-vibe.ftl"));
        contains(
            &catalog,
            "vibe-project-transition = ",
            &format!("{locale} catalog carries the transition hint"),
        );
    }
}
#[test]
fn issue_4341_creation_switches_selector_context_and_kind() {
    let mut fixture = Transition::with_bot();
    fixture.list_sequence += 1;
    let old_list_sequence = fixture.list_sequence;
    let website = Project { id: "site-1", name: "Field Site", kind: "website", framework: "htmx", environment: "development" };
    fixture.reconcile_created(website.clone());
    fixture.list_response(old_list_sequence, &[Project { id: "bot-1", name: "Old Bot", kind: "bot", framework: "", environment: "development" }]);
    check(
        fixture.selected_id == "site-1",
        "stale list response for the old selection is discarded",
    );
    let fresh_sequence = fixture.list_sequence;
    fixture.list_response(fresh_sequence, &[website]);
    let branch_sequence = fixture.branch_loading();
    fixture.branch_response("site-1", branch_sequence, "main");
    check(fixture.selected_id == "site-1", "new website is selected");
    check(fixture.selected_kind == "website", "kind is reconciled to website");
    check(
        fixture.quick_id == "site-1" && fixture.quick_name == "Field Site",
        "quick selector matches main selector",
    );
    check(fixture.selected_framework == "htmx", "runtime is reconciled");
    check(fixture.selected_environment == "development", "environment is reconciled");
    check(fixture.selection_ready(), "selection is ready after branch response");
    let before = fixture.requests.len();
    fixture.run();
    fixture.deploy("production");
    check(fixture.requests.len() == before + 2, "Run and Deploy dispatch for the website");
    check(
        fixture.requests.get(before).map(|item| item.0.as_str())
            == Some("/api/vibe/projects/site-1/run"),
        "Run targets the canonical website id",
    );
    check(
        fixture.requests.get(before + 1).map(|item| item.1.as_str())
            == Some("site-1@production:main"),
        "Deploy captures the canonical destination",
    );
    check(
        fixture.chat_message() == "@Field Site",
        "Chat references the website project, not the old bot",
    );
}
#[test]
fn issue_4341_transition_blocks_target_actions_until_identity_agrees() {
    let mut fixture = Transition::with_bot();
    let app = Project { id: "app-1", name: "Ledger App", kind: "apps", framework: "node", environment: "development" };
    fixture.reconcile_created(app);
    let known = fixture.known.clone();
    fixture.list_response(fixture.list_sequence, &known);
    let sequence = fixture.branch_loading();
    check(!fixture.selection_ready(), "branch loading keeps actions unavailable");
    fixture.run();
    fixture.deploy("production");
    check(fixture.requests.is_empty(), "no Run/Deploy request while identity is pending");
    fixture.branch_response("app-1", sequence, "develop");
    check(fixture.selection_ready(), "selection ready once branch agrees");
    fixture.run();
    check(
        fixture.requests.get(0).map(|item| item.0.as_str())
            == Some("/api/vibe/projects/app-1/run"),
        "Run uses the app project after transition",
    );
    let website = Project { id: "site-2", name: "Shop Site", kind: "website", framework: "htmx", environment: "development" };
    let old_app_branch_seq = fixture.reserve_branch_sequence();
    fixture.reconcile_created(website);
    let known = fixture.known.clone();
    fixture.list_response(fixture.list_sequence, &known);
    let site_branch_seq = fixture.branch_loading();
    fixture.branch_response("app-1", old_app_branch_seq, "old-stale");
    check(
        !fixture.selection_ready(),
        "stale branch response does not clear the new pending selection",
    );
    check(
        fixture.branch == "main",
        "stale branch response does not leak an old branch",
    );
    check(
        fixture.selected_id == "site-2",
        "stale branch response does not replace the selected project",
    );
    fixture.branch_response("site-2", site_branch_seq, "main");
    check(fixture.selection_ready(), "new website becomes ready");
}
#[test]
fn issue_4341_history_restore_and_website_to_bot_target() {
    let site = Project { id: "site-9", name: "Restored Site", kind: "website", framework: "htmx", environment: "development" };
    let bot = Project { id: "bot-9", name: "Sales Bot", kind: "bot", framework: "", environment: "production" };
    let mut fixture = Transition::with_bot();
    fixture.selected_id = "site-9".to_string();
    fixture.selected_name.clear();
    fixture.selected_kind.clear();
    fixture.quick_id.clear();
    fixture.quick_name.clear();
    fixture.known.clear();
    fixture.list_response(fixture.list_sequence, &[site, bot.clone()]);
    check(
        fixture.selected_name == "Restored Site",
        "history restore reconciles the canonical name",
    );
    check(fixture.selected_kind == "website", "history restore reconciles type");
    check(
        fixture.quick_id == "site-9" && fixture.quick_name == "Restored Site",
        "both selectors restored",
    );
    let sequence = fixture.branch_loading();
    fixture.branch_response("site-9", sequence, "main");
    check(fixture.selection_ready(), "restored site is ready without re-selecting");
    fixture.reconcile_created(bot);
    let known = fixture.known.clone();
    fixture.list_response(fixture.list_sequence, &known);
    let bot_seq = fixture.branch_loading();
    fixture.branch_response("bot-9", bot_seq, "main");
    check(
        fixture.chat_message() == "bot:sales-bot:test",
        "Website -> Bot targets the TEST bot conversation",
    );
    check(fixture.selection_ready(), "bot selection is ready");
}
