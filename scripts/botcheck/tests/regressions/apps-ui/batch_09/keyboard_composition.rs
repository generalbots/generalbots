use super::common::{read_rel, Checks};
use super::keyboard_model::{is_editable, Doc, Event, Keyboard, Target, Win};

fn source_contains_checked(checks: &mut Checks) -> Result<(), String> {
    let source = read_rel("botui/ui/suite/js/gb-keyboard.js")?;
    for needle in [
        "var GRACE_MS = 350;",
        "function isComposingEvent(event)",
        "if (event.isComposing === true) return true;",
        "if (event.keyCode === 229 || event.which === 229) return true;",
        "if (armedEnter && event.key === \"Enter\" && now() - lastCompositionEnd <= GRACE_MS)",
        "function classify(event)",
        "function commandAllowed(event, options)",
        "if (opts.dialog !== true) return false;",
        "if (isEditable(event.target) && opts.editor !== true) return false;",
        "version: \"3610\"",
        "registerOverlay: registerOverlay",
        "topDialog: topDialog",
    ] {
        checks.check(
            source.contains(needle),
            format!("gb-keyboard.js lost precedence contract: {needle}"),
        );
    }
    Ok(())
}

fn check() -> Result<(), String> {
    let mut checks = Checks::new();
    source_contains_checked(&mut checks)?;

    let mut kb = Keyboard::new();
    let input = Target::new(1, "INPUT");
    let body = Target::new(2, "BODY");
    let mut doc = Doc {
        active_element: Some(input.clone()),
        dialogs: Vec::new(),
    };
    let mut win = Win::new();

    checks.check(is_editable(Some(&input)), "input is editable");
    checks.check(!is_editable(Some(&body)), "body is not editable");

    kb.dispatch(
        &mut doc,
        &mut win,
        "compositionstart",
        Event::composition_event(input.clone()),
    );
    checks.check(kb.is_tracked_composing(), "compositionstart is tracked");
    let enter_event = Event::key_event("Enter", input.clone());
    checks.check_eq(
        kb.classify(&enter_event, &doc),
        "composition",
        "composition wins over the editor",
    );

    let enter = kb.dispatch(
        &mut doc,
        &mut win,
        "keydown",
        Event::key_event("Enter", input.clone()),
    );
    checks.check_eq(
        win.commands,
        0,
        "Enter during composition never reaches Send/Run/Save/Confirm",
    );
    checks.check(
        !enter.default_prevented,
        "composition Enter is not cancelled for the input method",
    );

    let escape = kb.dispatch(
        &mut doc,
        &mut win,
        "keydown",
        Event::key_event("Escape", input.clone()),
    );
    checks.check_eq(
        win.commands,
        0,
        "Escape during composition never dismisses a layer",
    );
    checks.check(
        !escape.default_prevented,
        "composition Escape is left to the input method",
    );

    kb.dispatch(
        &mut doc,
        &mut win,
        "compositionend",
        Event::composition_event(input.clone()),
    );
    checks.check(
        !kb.is_tracked_composing(),
        "compositionend clears the composing state",
    );
    checks.check_eq(kb.top_dialog(&doc), None, "no dialog is open");

    let enter = kb.dispatch(
        &mut doc,
        &mut win,
        "keydown",
        Event::key_event("Enter", input.clone()),
    );
    checks.check_eq(
        win.commands,
        0,
        "the confirming Enter after compositionend is swallowed",
    );
    checks.check(
        enter.default_prevented,
        "the swallowed confirming Enter cannot add a newline",
    );

    let enter = kb.dispatch(
        &mut doc,
        &mut win,
        "keydown",
        Event::key_event("Enter", input.clone()),
    );
    checks.check_eq(
        win.commands,
        1,
        "the next explicit Enter is delivered exactly once",
    );
    checks.check(
        !enter.default_prevented,
        "the next explicit Enter is not cancelled",
    );

    win.commands = 0;
    kb.dispatch(
        &mut doc,
        &mut win,
        "keydown",
        Event::key_event("Enter", input.clone()).with_key_code(229),
    );
    checks.check_eq(win.commands, 0, "keyCode 229 is treated as composition");

    kb.reset();
    win.commands = 0;
    let dialog = Target::new(10, "DIV");
    doc.dialogs = vec![dialog.clone()];
    checks.check_eq(
        kb.top_dialog(&doc),
        Some(dialog.clone()),
        "topDialog finds the visible dialog",
    );
    checks.check_eq(
        kb.classify(&Event::key_event("Enter", body.clone()), &doc),
        "dialog",
        "the topmost dialog owns Enter",
    );
    let body_enter = Event::key_event("Enter", body.clone());
    checks.check(
        !kb.command_allowed(&body_enter, false, false, &doc),
        "global shortcuts wait for the dialog",
    );
    checks.check(
        kb.command_allowed(&body_enter, true, false, &doc),
        "the dialog handler is allowed in the dialog",
    );

    doc.dialogs = Vec::new();
    let input_enter = Event::key_event("Enter", input.clone());
    checks.check(
        kb.command_allowed(&input_enter, false, true, &doc),
        "the active editor handler opts in",
    );
    checks.check(
        !kb.command_allowed(&input_enter, false, false, &doc),
        "global shortcuts wait for the active editor",
    );
    checks.check_eq(
        kb.classify(&Event::key_event("Escape", input.clone()), &doc),
        "editor",
        "the active editor owns its keys",
    );

    let inside = Target::new(20, "BUTTON");
    let below = Target::new(21, "DIV");
    let mut modal = Target::new(22, "DIV");
    modal.has_contains = true;
    modal.contains_ids = vec![inside.id];
    doc.dialogs = vec![below.clone(), modal];
    checks.check(
        !kb.command_allowed(&Event::key_event("Enter", body.clone()), true, false, &doc),
        "an outer dialog does not steal Enter from the modal above",
    );
    checks.check(
        kb.command_allowed(&Event::key_event("Enter", inside.clone()), true, false, &doc),
        "the topmost dialog owns Enter inside itself",
    );
    checks.check(
        !kb.command_allowed(&Event::key_event("Enter", below.clone()), true, false, &doc),
        "the lower dialog stays silent while the modal is open",
    );
    doc.dialogs = vec![dialog];

    kb.dispatch(
        &mut doc,
        &mut win,
        "compositionstart",
        Event::composition_event(input.clone()),
    );
    checks.check(
        !kb.command_allowed(&input_enter, true, true, &doc),
        "composition beats dialog and editor opt-ins",
    );
    kb.dispatch(
        &mut doc,
        &mut win,
        "compositionend",
        Event::composition_event(input.clone()),
    );
    kb.reset();
    doc.dialogs = Vec::new();

    checks.finish("keyboard_composition")
}

#[cfg(test)]
#[test]
fn keyboard_composition() -> Result<(), String> {
    check()
}
