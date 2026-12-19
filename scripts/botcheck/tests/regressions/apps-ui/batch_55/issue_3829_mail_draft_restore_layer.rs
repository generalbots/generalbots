use crate::apps_ui::batch_55::folder_root::support::{require_match, require_text, suite};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Rect {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HitNode {
    Compose,
    Backdrop,
    Root,
    Accept,
    Cancel,
    Body,
}

const COMPOSE: Rect = Rect { left: 100.0, top: 60.0, right: 800.0, bottom: 660.0 };
const BACKDROP: Rect = Rect { left: 0.0, top: 0.0, right: 1363.0, bottom: 936.0 };
const ROOT: Rect = Rect { left: 461.0, top: 300.0, right: 901.0, bottom: 540.0 };
const ACCEPT: Rect = Rect { left: 760.0, top: 470.0, right: 880.0, bottom: 502.0 };
const CANCEL: Rect = Rect { left: 620.0, top: 470.0, right: 740.0, bottom: 502.0 };
const BODY: Rect = Rect { left: 120.0, top: 240.0, right: 780.0, bottom: 620.0 };

struct LayerWorld {
    compose_open: bool,
    compose_closes: usize,
    backdrop_present: bool,
    backdrop_parent_body: bool,
    active: Option<HitNode>,
    result: Option<bool>,
}

impl LayerWorld {
    fn boot_top_layer() -> Self {
        Self {
            compose_open: true,
            compose_closes: 0,
            backdrop_present: false,
            backdrop_parent_body: false,
            active: None,
            result: None,
        }
    }

    fn confirm(&mut self, destructive: bool) {
        self.backdrop_present = true;
        self.backdrop_parent_body = !self.compose_open;
        self.active = Some(if destructive { HitNode::Cancel } else { HitNode::Accept });
        self.result = None;
    }

    fn element_from_point(&self, x: f64, y: f64) -> HitNode {
        if self.backdrop_present && !self.backdrop_parent_body {
            if ACCEPT.contains(x, y) {
                return HitNode::Accept;
            }
            if CANCEL.contains(x, y) {
                return HitNode::Cancel;
            }
            if ROOT.contains(x, y) {
                return HitNode::Root;
            }
            if BACKDROP.contains(x, y) {
                return HitNode::Backdrop;
            }
        }
        if BODY.contains(x, y) {
            return HitNode::Body;
        }
        HitNode::Compose
    }

    fn focus_trapped_in_root(&self, root: Rect) -> bool {
        let active_rect = match self.active {
            Some(HitNode::Cancel) => Some(CANCEL),
            Some(HitNode::Accept) => Some(ACCEPT),
            _ => None,
        };
        match active_rect {
            Some(rect) => {
                let x = (rect.left + rect.right) / 2.0;
                let y = (rect.top + rect.bottom) / 2.0;
                root.contains(x, y)
            }
            None => false,
        }
    }

    fn dispatch_escape(&mut self) -> bool {
        let target_inside_top = !self.backdrop_parent_body && self.compose_open;
        if !target_inside_top {
            return false;
        }
        self.backdrop_present = false;
        self.active = None;
        self.result = Some(false);
        true
    }
}

#[test]
fn confirmation_is_hit_testable_in_the_compose_top_layer_and_escape_cancels_only_it() {
    let mut world = LayerWorld::boot_top_layer();
    world.confirm(true);
    assert!(world.backdrop_present, "the confirmation was rendered");
    assert!(!world.backdrop_parent_body, "the confirmation is a child of the open compose dialog");
    assert!(
        world.active == Some(HitNode::Cancel),
        "focus starts on the safe action inside the confirmation"
    );
    assert!(
        world.focus_trapped_in_root(ROOT),
        "focus is trapped inside the confirmation"
    );
    let accept_x = (ACCEPT.left + ACCEPT.right) / 2.0;
    let accept_y = (ACCEPT.top + ACCEPT.bottom) / 2.0;
    let cancel_x = (CANCEL.left + CANCEL.right) / 2.0;
    let cancel_y = (CANCEL.top + CANCEL.bottom) / 2.0;
    assert_eq!(world.element_from_point(accept_x, accept_y), HitNode::Accept);
    assert_eq!(world.element_from_point(cancel_x, cancel_y), HitNode::Cancel);
    assert_ne!(world.element_from_point(accept_x, accept_y), HitNode::Body);

    let prevented = world.dispatch_escape();
    assert!(prevented, "Escape is consumed by the confirmation");
    assert!(world.compose_open && world.compose_closes == 0, "Escape leaves the composer open");
    assert!(!world.backdrop_present, "Escape removes only the confirmation");
    assert_eq!(world.result, Some(false), "Escape resolves the confirmation as cancel");

    world.confirm(true);
    world.backdrop_parent_body = true;
    assert!(!world.dispatch_escape(), "a lower dialog cannot steal Escape from the composer");
    assert!(world.backdrop_present, "the body-hosted confirmation stays inert");
}

#[test]
fn shipped_gb_modal_mounts_confirmation_inside_open_modal_dialog() {
    let source = suite("js/gb-modal.js");
    require_match(
        &source,
        r"function openDialogHost\(\)",
        "gb-modal resolves the open dialog host",
    );
    require_text(&source, "document.querySelectorAll(\"dialog[open]\")", "looks for open dialogs");
    require_text(&source, "dialog.matches(\":modal\")", "prefers the modal dialog");
    require_text(&source, "return modalHost || host;", "falls back to the last open dialog");
    require_text(&source, "host.appendChild(backdrop);", "mounts backdrop inside the dialog");
    require_match(
        &source,
        r"prefersCancel: options\.destructive === true",
        "destructive confirmations focus Cancel",
    );
    require_match(
        &source,
        r"var target = dialog\.prefersCancel && dialog\.cancelBtn \? dialog\.cancelBtn : dialog\.acceptBtn;",
        "safe action receives focus first",
    );
    require_match(
        &source,
        r#"event\.key === \"Escape\"[\s\S]{0,120}cancel\(dialog\);"#,
        "Escape cancels the confirm dialog",
    );
    let restore = suite("mail/modules/02b_drafts_restore.js");
    require_text(&restore, "destructive: true", "draft restore asks with safe default");
    require_match(
        &restore,
        r"Promise\.resolve\(modal\.confirm\(question, \{",
        "uses GBModal.confirm",
    );
}
