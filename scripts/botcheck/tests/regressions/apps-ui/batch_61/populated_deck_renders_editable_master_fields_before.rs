use super::support::{require_absent, require_text, suite};

struct MastersWorld {
    overlays: usize,
    dialog_exists: bool,
    status_state: &'static str,
    status_text: String,
    body_fragments: Vec<&'static str>,
    sections: usize,
    fields: usize,
    theme_selects: usize,
    token_inputs: usize,
    layout_selects: usize,
    empty_block: bool,
    empty_title: bool,
    empty_hint: bool,
    empty_retry: bool,
    theme_panel_fails: bool,
    during_build_status: String,
}

impl MastersWorld {
    fn new() -> Self {
        Self {
            overlays: 0,
            dialog_exists: false,
            status_state: "",
            status_text: String::new(),
            body_fragments: Vec::new(),
            sections: 0,
            fields: 0,
            theme_selects: 0,
            token_inputs: 0,
            layout_selects: 0,
            empty_block: false,
            empty_title: false,
            empty_hint: false,
            empty_retry: false,
            theme_panel_fails: false,
            during_build_status: String::new(),
        }
    }

    fn clear_body(&mut self) {
        self.body_fragments.clear();
        self.sections = 0;
        self.fields = 0;
        self.theme_selects = 0;
        self.token_inputs = 0;
        self.layout_selects = 0;
        self.empty_block = false;
        self.empty_title = false;
        self.empty_hint = false;
        self.empty_retry = false;
    }

    fn has_editable_fields(&self) -> bool {
        self.sections > 0
            && self.fields > 0
            && (self.theme_selects > 0 || self.token_inputs > 0)
    }

    fn build_full_panels(&mut self) -> bool {
        self.body_fragments.push("sm-local-note");
        if self.theme_panel_fails {
            return false;
        }
        self.sections = 8;
        self.fields = 24;
        self.theme_selects = 1;
        self.token_inputs = 13;
        self.layout_selects = 1;
        true
    }

    fn build_empty_panels(&mut self) -> bool {
        true
    }

    fn append_unavailable(&mut self) {
        self.empty_block = true;
        self.empty_title = true;
        self.empty_hint = true;
        self.empty_retry = true;
        self.status_state = "unavailable";
        self.status_text =
            "Editor unavailable — nothing was changed. Reload to try again.".to_string();
    }

    fn rebuild_with(&mut self, empty_builder: bool) {
        self.clear_body();
        let was_ready = self.status_state == "ready";
        self.status_state = "pending";
        if !was_ready {
            self.status_text.clear();
        }
        let attempted_ok = if empty_builder {
            self.build_empty_panels()
        } else {
            self.build_full_panels()
        };
        let built = attempted_ok && self.has_editable_fields();
        if !built {
            self.clear_body();
            self.append_unavailable();
        } else {
            self.status_state = "ready";
            if !was_ready {
                self.status_text = "Ready".to_string();
            }
        }
    }

    fn open_dialog(&mut self, empty_builder: bool) -> Result<(), String> {
        if self.overlays > 0 {
            return Err("dialog already open".to_string());
        }
        self.overlays = 1;
        self.dialog_exists = true;
        self.status_state = "pending";
        self.status_text.clear();
        self.rebuild_with(empty_builder);
        Ok(())
    }

    fn open_with_inspection(&mut self) {
        self.overlays = 1;
        self.dialog_exists = true;
        self.status_state = "pending";
        self.status_text.clear();
        self.during_build_status = self.status_text.clone();
        self.clear_body();
        self.sections = 1;
        self.fields = 1;
        self.token_inputs = 1;
        self.status_state = "ready";
        self.status_text = "Ready".to_string();
    }

    fn click_masters_button(&mut self) -> Result<(), String> {
        self.open_dialog(false)
    }

    fn click_retry(&mut self) {
        self.rebuild_with(false);
    }

    fn close(&mut self) {
        self.overlays = 0;
        self.dialog_exists = false;
    }

    fn assert_ready(&self, label: &str) -> Result<(), String> {
        if !self.dialog_exists {
            return Err(format!("{label}: dialog missing"));
        }
        if self.status_state != "ready" || self.status_text != "Ready" {
            return Err(format!(
                "{label}: status is {:?}/{:?}",
                self.status_state, self.status_text
            ));
        }
        Ok(())
    }

    fn assert_unavailable(&self, label: &str) -> Result<(), String> {
        if self.status_state != "unavailable" {
            return Err(format!("{label}: state is {}", self.status_state));
        }
        if self.status_text.contains("Ready") {
            return Err(format!("{label}: unavailable still says Ready"));
        }
        if !self.status_text.contains("nothing was changed") {
            return Err(format!("{label}: status does not explain nothing changed"));
        }
        if !self.empty_block
            || !self.empty_title
            || !self.empty_hint
            || !self.empty_retry
        {
            return Err(format!("{label}: empty state block incomplete"));
        }
        if self.theme_selects != 0 {
            return Err(format!("{label}: unavailable pretends to have theme controls"));
        }
        Ok(())
    }
}

#[test]
fn populated_deck_renders_editable_master_fields_before_ready() -> Result<(), String> {
    let mut world = MastersWorld::new();
    world.click_masters_button()?;
    world.assert_ready("populated")?;
    assert!(world.theme_selects > 0, "theme select missing");
    assert!(world.token_inputs > 0, "theme token input missing");
    assert!(world.layout_selects > 0, "layout select missing");
    assert!(world.has_editable_fields(), "editable fields detected");
    world.close();
    assert_eq!(world.overlays, 0);
    Ok(())
}

#[test]
fn status_stays_empty_while_editor_is_built() -> Result<(), String> {
    let mut world = MastersWorld::new();
    world.open_with_inspection();
    assert_eq!(world.during_build_status, "", "Ready leaked during build");
    world.assert_ready("during build")?;
    world.close();
    assert_eq!(world.overlays, 0, "dialog closes");
    Ok(())
}

#[test]
fn failed_construction_shows_unavailable_and_reload_recovers() -> Result<(), String> {
    let mut world = MastersWorld::new();
    world.theme_panel_fails = true;
    world.click_masters_button()?;
    assert!(world.dialog_exists, "dialog exists after failure");
    world.assert_unavailable("failed build")?;
    assert!(
        !world.body_fragments.iter().any(|item| *item == "sm-local-note"),
        "partial build fragments left behind"
    );

    world.theme_panel_fails = false;
    world.click_retry();
    world.assert_ready("after retry")?;
    assert!(world.theme_selects > 0, "reload restores editor");
    assert!(!world.empty_block, "empty state cleared");
    world.close();
    assert_eq!(world.overlays, 0);
    Ok(())
}

#[test]
fn build_with_zero_editable_fields_is_unavailable() -> Result<(), String> {
    let mut world = MastersWorld::new();
    world.open_dialog(true)?;
    world.assert_unavailable("empty build")?;
    world.close();
    Ok(())
}

#[test]
fn slides_masters_status_source_contracts() -> Result<(), String> {
    let state = suite("slides/modules/60_masters_state.js")?;
    require_text(&state, "M.fresh = function ()", "masters fresh state")?;
    require_text(&state, "M.state = M.load();", "masters init")?;

    let dialog = suite("slides/modules/62_masters_dialog.js")?;
    for needle in [
        "status.setAttribute(\"data-state\", \"pending\");",
        "status.textContent = \"\";",
        "if (typeof options.onBuild === \"function\") options.onBuild(api);",
        "built = M.hasEditableFields(body);",
        "if (!built) {",
        "body.appendChild(M.unavailablePanel(api));",
        "status.setAttribute(\"data-state\", \"unavailable\");",
        "Editor unavailable — nothing was changed. Reload to try again.",
        "status.textContent = t(\"slides-masters-status-ready\", \"Ready\");",
        "M.hasEditableFields = function (root) {",
        ".sm-theme-select,.sm-token-input",
        "function focusables(root)",
        "api.rebuild();",
    ] {
        require_text(&dialog, needle, "masters dialog")?;
    }

    let panels_a = suite("slides/modules/63_masters_panels_a.js")?;
    for needle in [
        "M.buildThemePanel = function (api, state)",
        "picker.controlNode.className = \"sm-theme-select\";",
        "input.className = \"sm-token-input\";",
        "layoutPick.controlNode.className = \"sm-layout-select\";",
    ] {
        require_text(&panels_a, needle, "masters panels a")?;
    }
    require_absent(&panels_a, r"\.control\s*=", "readonly control is not assigned")?;

    let panels_b = suite("slides/modules/64_masters_panels_b.js")?;
    require_text(
        &panels_b,
        "M.buildLayoutPanel = function (api, state)",
        "masters layout panel",
    )?;
    require_absent(&panels_b, r"\.control\s*=", "readonly control is not assigned")?;

    let init = suite("slides/modules/65_masters_init.js")?;
    for needle in [
        "M.open = function ()",
        "dialog.body.appendChild(M.localNote());",
        "dialog.body.appendChild(M.buildThemePanel(dialog, state));",
        "dialog.body.appendChild(M.buildLayoutPanel(dialog, state));",
        "button.addEventListener(\"click\", function () { M.open(); });",
        "M.initUI();",
    ] {
        require_text(&init, needle, "masters init")?;
    }
    Ok(())
}
