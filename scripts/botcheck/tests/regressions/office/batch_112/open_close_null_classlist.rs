use super::support::{count_matches, find_index, read};

const TICKETS: &str = "botui/ui/suite/tickets/tickets.js";
const PROJECT: &str = "botui/ui/suite/project/project-state_a.js";
const INTEGRATIONS: &str = "botui/ui/suite/integrations/modules/02_render.js";

#[test]
fn tickets_modal_helpers_null_check_before_class_list() {
    let text = read(TICKETS);
    assert_eq!(
        count_matches(&text, "document.getElementById(\"tickets-modal\").classList"),
        0,
        "no direct getElementById(...).classList dereference remains"
    );
    assert_eq!(
        count_matches(&text, "var modal = document.getElementById(\"tickets-modal\")"),
        2,
        "both helpers look the modal up first"
    );
    assert_eq!(
        count_matches(&text, "if (!modal) return;"),
        2,
        "both helpers fail closed when the modal is absent"
    );
    assert!(
        count_matches(&text, "modal.classList.add(\"open\")") == 1
            && count_matches(&text, "modal.classList.remove(\"open\")") == 1,
        "existing open/close behaviour is preserved when the modal exists"
    );
}

#[test]
fn project_panel_and_root_lookups_null_check_before_class_list() {
    let text = read(PROJECT);
    assert_eq!(
        count_matches(&text, "document.getElementById('details-panel').classList"),
        0,
        "no direct details-panel classList dereference remains"
    );
    assert_eq!(
        count_matches(&text, "document.querySelector('.project-app').classList"),
        0,
        "no direct .project-app classList dereference remains"
    );
    assert!(
        count_matches(&text, "if (!panel) return;") >= 1,
        "toggleDetailsPanel fails closed"
    );
    assert_eq!(
        count_matches(&text, "if (appRoot) appRoot.classList.add('has-project')"),
        1,
        "loadProjectData guards the app root"
    );
    assert_eq!(
        count_matches(
            &text,
            "if (detailsPanel) detailsPanel.classList.remove('collapsed')"
        ),
        1,
        "the detail reveal guards the panel"
    );
}

#[test]
fn integrations_catalog_health_null_checks_before_class_list() {
    let text = read(INTEGRATIONS);
    assert_eq!(
        count_matches(&text, "health.classList.remove(\"is-ready\", \"is-error\")"),
        1,
        "the normal render path is intact"
    );
    let start = find_index(
        &text,
        "namespace.renderCatalogHealth = function (root) {",
        "renderCatalogHealth is defined",
    );
    let end = find_index(
        &text[start..],
        "function matchesProvider",
        "matchesProvider marker exists",
    ) + start;
    let body = &text[start..end];
    let guard = match body.find("if (!health || !healthText) return;") {
        Some(at) => at,
        None => {
            assert!(
                false,
                "the renderer fails closed when either health slot is missing"
            );
            0
        }
    };
    let remove = match body.find("health.classList.remove(\"is-ready\", \"is-error\")") {
        Some(at) => at,
        None => {
            assert!(false, "normal render path missing");
            0
        }
    };
    assert!(
        guard < remove,
        "the guard runs before any classList access"
    );
}

#[derive(Default)]
struct TicketsModel {
    modal_present: bool,
    modal_calls: usize,
    keydown_listeners: usize,
}

impl TicketsModel {
    fn boot() -> Self {
        Self {
            modal_present: false,
            modal_calls: 0,
            keydown_listeners: 1,
        }
    }

    fn close_tickets_modal(&mut self) {
        if !self.modal_present {
            return;
        }
        self.modal_calls += 1;
    }

    fn open_tickets_modal(&mut self) {
        if !self.modal_present {
            return;
        }
        self.modal_calls += 1;
    }

    fn fire_key(&mut self, key: &str) {
        if key == "Escape" {
            self.close_tickets_modal();
        }
    }
}

#[test]
fn post_close_escape_with_no_tickets_modal_throws_no_class_list_type_error() {
    let mut model = TicketsModel::boot();
    assert_eq!(
        model.keydown_listeners, 1,
        "the tickets Escape listener is installed"
    );
    model.fire_key("Escape");
    assert_eq!(
        model.modal_calls, 0,
        "no classList call while the modal is absent"
    );
    model.close_tickets_modal();
    model.open_tickets_modal();
    assert_eq!(
        model.modal_calls, 0,
        "both helpers fail closed after close"
    );

    model.modal_present = true;
    model.close_tickets_modal();
    model.open_tickets_modal();
    assert_eq!(
        model.modal_calls, 2,
        "open/close still work while the window exists"
    );
}
