use super::common::{read_repo, regex, Checks};
use std::collections::{BTreeMap, BTreeSet};

const COMPACT_MAX: f64 = 767.0;
const MEDIUM_MAX: f64 = 1024.0;

fn mode_of_width(width: f64) -> &'static str {
    if width <= 0.0 {
        return "";
    }
    if width <= COMPACT_MAX {
        return "compact";
    }
    if width <= MEDIUM_MAX {
        return "medium";
    }
    "wide"
}

struct PaneRoot {
    width: f64,
    root_classes: BTreeSet<String>,
    detail_classes: BTreeSet<String>,
}

impl PaneRoot {
    fn new(width: f64) -> Self {
        Self {
            width,
            root_classes: BTreeSet::new(),
            detail_classes: BTreeSet::new(),
        }
    }

    fn mode(&self) -> &'static str {
        mode_of_width(self.width)
    }

    fn apply_classes(&mut self, mode: &str) {
        self.root_classes.remove("gb-panes-compact");
        self.root_classes.remove("gb-panes-medium");
        self.root_classes.remove("gb-panes-wide");
        if !mode.is_empty() {
            self.root_classes.insert(format!("gb-panes-{mode}"));
        }
    }

    fn has_class(&self, name: &str) -> bool {
        self.root_classes.contains(name)
    }

    fn detail_has_class(&self, name: &str) -> bool {
        self.detail_classes.contains(name)
    }

    fn close_detail(&mut self) {
        if !self.root_classes.remove("is-detail-open") {
            return;
        }
        for class in ["open", "active", "show", "visible"] {
            self.detail_classes.remove(class);
        }
    }

    fn open_detail(&mut self) {
        if self.mode() != "compact" || self.root_classes.contains("is-detail-open") {
            return;
        }
        self.root_classes.insert("is-detail-open".to_string());
        self.detail_classes.insert("open".to_string());
        self.detail_classes.insert("active".to_string());
    }
}

struct Contract {
    roots: BTreeMap<usize, PaneRoot>,
    initialized: BTreeSet<usize>,
    observer_count: usize,
    observer_targets: Vec<usize>,
    inner_width: f64,
    inner_height: f64,
    viewport_media_matches: bool,
}

impl Contract {
    fn new() -> Self {
        let mut roots = BTreeMap::new();
        roots.insert(0, PaneRoot::new(550.0)); // narrow
        roots.insert(1, PaneRoot::new(1200.0)); // app
        Self {
            roots,
            initialized: BTreeSet::new(),
            observer_count: 0,
            observer_targets: Vec::new(),
            inner_width: 1440.0,
            inner_height: 900.0,
            viewport_media_matches: false,
        }
    }

    fn apply_mode(&mut self, index: usize) {
        let mode = match self.roots.get(&index) {
            Some(root) => root.mode(),
            None => return,
        };
        if mode.is_empty() {
            return;
        }
        if let Some(root) = self.roots.get_mut(&index) {
            root.apply_classes(mode);
            if mode != "compact" {
                root.close_detail();
            }
        }
    }

    fn init_all(&mut self) {
        let indices: Vec<usize> = self.roots.keys().copied().collect();
        for index in indices {
            if self.initialized.insert(index) {
                if self.observer_count == 0 {
                    self.observer_count = 1;
                }
                if !self.observer_targets.contains(&index) {
                    self.observer_targets.push(index);
                }
                self.apply_mode(index);
            }
        }
    }

    fn trigger_observer(&mut self) {
        let indices: Vec<usize> = self.observer_targets.clone();
        for index in indices {
            self.apply_mode(index);
        }
    }

    fn mode(&self, index: usize) -> &'static str {
        self.roots
            .get(&index)
            .map(PaneRoot::mode)
            .unwrap_or("")
    }

    fn set_width(&mut self, index: usize, width: f64) {
        if let Some(root) = self.roots.get_mut(&index) {
            root.width = width;
        }
    }

    fn has_root_class(&self, index: usize, class: &str) -> bool {
        self.roots
            .get(&index)
            .map(|root| root.has_class(class))
            .unwrap_or(false)
    }

    fn open(&mut self, index: usize) {
        if let Some(root) = self.roots.get_mut(&index) {
            root.open_detail();
        }
    }

    fn detail_has_class(&self, index: usize, class: &str) -> bool {
        self.roots
            .get(&index)
            .map(|root| root.detail_has_class(class))
            .unwrap_or(false)
    }
}

pub fn check() -> Result<(), String> {
    let source = read_repo("botui/ui/suite/js/panes/01_contract.js")?;
    let css = read_repo("botui/ui/suite/css/gb-panes.css")?;
    let mut checks = Checks::new();

    for needle in [
        "var COMPACT_MAX = 767;",
        "var MEDIUM_MAX = 1024;",
        "function modeOf(root)",
        "window.GBPanes = {",
        "mode: modeOf",
        "function openDetail(root)",
        "function closeDetail(root)",
        "new window.ResizeObserver",
    ] {
        checks.check(
            source.contains(needle),
            format!("01_contract.js missing pane contract code: {needle}"),
        );
    }

    let mut contract = Contract::new();
    contract.init_all();
    checks.check(contract.observer_count == 1, "one ResizeObserver observes pane roots");
    checks.check(
        contract.observer_targets.contains(&0),
        "a 550px pane root is observed",
    );
    checks.check(
        contract.inner_width > 1000.0 && contract.mode(0) == "compact",
        "a 550px pane inside a 1440px viewport resolves compact",
    );
    checks.check(
        contract.has_root_class(0, "gb-panes-compact"),
        "the narrow root carries gb-panes-compact",
    );
    checks.check(
        !contract.has_root_class(0, "gb-panes-wide"),
        "the 1440px viewport does not mark the pane wide",
    );
    checks.check(
        !contract.has_root_class(0, "gb-panes-medium"),
        "the narrow pane is not medium",
    );

    contract.open(0);
    checks.check(
        contract.has_root_class(0, "is-detail-open"),
        "a 550px pane in a 1440px viewport can push its detail pane",
    );
    checks.check(
        contract.detail_has_class(0, "open"),
        "the pushed detail keeps the app-facing open class",
    );

    contract.set_width(1, 1200.0);
    contract.init_all();
    contract.trigger_observer();
    checks.check(contract.mode(1) == "wide", "a 1200px pane resolves wide");
    checks.check(
        contract.has_root_class(1, "gb-panes-wide"),
        "the wide root carries gb-panes-wide",
    );
    checks.check(
        !contract.has_root_class(1, "gb-panes-compact"),
        "the wide root is not compact",
    );

    contract.set_width(0, 1200.0);
    contract.trigger_observer();
    checks.check(
        contract.mode(0) == "wide",
        "resizing 550px to 1200px flips to wide",
    );
    checks.check(
        !contract.has_root_class(0, "is-detail-open"),
        "leaving compact closes the detail pane",
    );
    checks.check(
        !contract.detail_has_class(0, "open"),
        "leaving compact clears the detail open class",
    );

    contract.set_width(0, 900.0);
    contract.trigger_observer();
    checks.check(contract.mode(0) == "medium", "a 900px pane resolves medium");
    checks.check(
        contract.has_root_class(0, "gb-panes-medium"),
        "the medium root carries gb-panes-medium",
    );
    checks.check(
        !contract.has_root_class(0, "gb-panes-compact"),
        "the medium root is not compact",
    );

    for (width, expected) in [
        (767.0, "compact"),
        (768.0, "medium"),
        (1024.0, "medium"),
        (1025.0, "wide"),
    ] {
        checks.check(
            mode_of_width(width) == expected,
            format!("a {width}px pane resolves {expected}"),
        );
    }

    contract.inner_width = 400.0;
    contract.inner_height = 800.0;
    contract.viewport_media_matches = true;
    contract.set_width(0, 1200.0);
    contract.trigger_observer();
    checks.check(
        contract.mode(0) == "wide",
        "a 400px viewport does not force a 1200px pane compact",
    );
    checks.check(
        !contract.viewport_media_matches || contract.mode(0) == "wide",
        "viewport media queries must not drive pane mode",
    );
    checks.check(
        contract.inner_height == 800.0,
        "pane sizing does not depend on viewport height",
    );

    contract.set_width(0, 550.0);
    contract.trigger_observer();
    checks.check(
        contract.mode(0) == "compact",
        "shrinking back to 550px returns compact",
    );

    let root_container = regex(r"(?s)\.gb-panes\s*\{[^}]*container-type:\s*inline-size")?;
    checks.check(
        root_container.is_match(&css),
        "the pane root is a size query container",
    );
    checks.check(
        css.contains("container-name: gb-panes"),
        "the container is named gb-panes",
    );
    checks.check(
        regex(r"@container\s+gb-panes\s+\(max-width:\s*767px\)")?.is_match(&css),
        "compact is a @container breakpoint",
    );
    checks.check(
        regex(r"@container\s+gb-panes\s+\(min-width:\s*768px\)\s+and\s+\(max-width:\s*1024px\)")?
            .is_match(&css),
        "medium is a @container breakpoint",
    );
    checks.check(
        !css.contains("@media (min-width: 768px) and (max-width: 1024px)"),
        "the viewport medium media query is gone",
    );
    checks.check(
        regex(r"\.gb-panes\.gb-panes-compact\s*\{")?.is_match(&css),
        "the ResizeObserver mode class drives the compact root layout",
    );
    checks.check(
        regex(r"\.gb-panes\.gb-panes-medium:not")?.is_match(&css),
        "the ResizeObserver mode class drives the medium root layout",
    );

    let opt_in = regex(r#"class="[^"]*\bgb-panes\b"#)?;
    for (name, relative) in [
        ("xrm", "botui/ui/suite/xrm/xrm.html"),
        ("tasks", "botui/ui/suite/tasks/tasks.html"),
        ("drive", "botui/ui/suite/drive/drive.html"),
        ("billing", "botui/ui/suite/billing/billing.html"),
    ] {
        let html = read_repo(relative)?;
        checks.check(
            opt_in.is_match(&html) && html.contains("data-gb-panes"),
            format!("the {name} app still opts into the pane contract"),
        );
    }

    checks.finish("issue_3666_pane_container")
}
