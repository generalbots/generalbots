use super::inline_completion_model::{open_suggestion, World};
use super::support::{check, check_eq, count_matches, read_rel, regex, require_match, repo_root};

const SUGGESTION: &str = " o resumo da reunião.";

#[test]
fn ghost_renders_in_modal_and_tab_accepts_once() -> Result<(), String> {
    let mut world = World::new(SUGGESTION);
    check(
        open_suggestion(&mut world, "Conforme combinamos, envio"),
        "the ghost suggestion renders after the writing pause",
    )?;
    check_eq(
        world.ghost_text(),
        Some(SUGGESTION),
        "the ghost keeps the separating space",
    )?;
    check(
        world.ghost.is_some() && world.modal_children.contains(&SUGGESTION.to_string()),
        "the ghost belongs to the compose dialog",
    )?;
    check(
        !world.body_children.contains(&SUGGESTION.to_string()),
        "the ghost is never a child of <body>",
    )?;
    let ghost_top = match world.ghost.as_ref() {
        Some(ghost) => ghost.top,
        None => 0.0,
    };
    let ghost_left = match world.ghost.as_ref() {
        Some(ghost) => ghost.left,
        None => 0.0,
    };
    check(
        ghost_top >= world.editor_rect.1 && ghost_top <= world.editor_rect.3,
        "the ghost paints inside the composing area",
    )?;
    check(
        ghost_left >= world.editor_rect.0 && ghost_left <= world.editor_rect.2,
        "the ghost is positioned at the caret line",
    )?;
    check(
        world.insert_button.is_some()
            && world
                .modal_children
                .iter()
                .any(|item| item == "gb-mail-inline-insert"),
        "the touch/keyboard Insert suggestion action renders in the composer",
    )?;
    let expected = "Conforme combinamos, envio o resumo da reunião.";
    check(world.keydown("Tab"), "Tab is consumed by the live suggestion")?;
    check_eq(
        world.draft.as_str(),
        expected,
        "Tab inserts the continuation exactly once",
    )?;
    check_eq(
        world.occurrence_count("resumo da reunião"),
        1,
        "the accepted text appears once",
    )?;
    check(world.ghost_text().is_none(), "accept removes the ghost")?;
    check(
        !world.keydown("Tab"),
        "Tab navigates normally once the suggestion is gone",
    )?;
    check_eq(
        world.draft.as_str(),
        expected,
        "a second Tab before the next response inserts nothing",
    )
}

#[test]
fn escape_dismisses_without_inserting() -> Result<(), String> {
    let mut world = World::new(SUGGESTION);
    check(
        open_suggestion(&mut world, "Hello"),
        "a ghost renders before Escape",
    )?;
    check(
        world.keydown("Escape"),
        "Escape is handled by the live suggestion",
    )?;
    check(world.ghost_text().is_none(), "Escape removes the ghost")?;
    check_eq(world.draft.as_str(), "Hello", "Escape leaves the draft untouched")
}

#[test]
fn stale_caret_and_selection_change_dismiss_ghost() -> Result<(), String> {
    let mut world = World::new(SUGGESTION);
    check(
        open_suggestion(&mut world, "Conforme combinamos, envio"),
        "a ghost renders before the caret moves",
    )?;
    world.set_caret(9);
    check(
        !world.keydown("Tab"),
        "Tab keeps navigating when no completion applies",
    )?;
    check_eq(
        world.draft.as_str(),
        "Conforme combinamos, envio",
        "a moved caret never receives the stale suggestion",
    )?;
    check_eq(
        world.occurrence_count("resumo"),
        0,
        "no ghost text is inserted for a stale caret",
    )?;
    check(world.ghost_text().is_none(), "the stale ghost is dropped")?;

    let mut world = World::new(SUGGESTION);
    check(
        open_suggestion(&mut world, "Conforme combinamos, envio"),
        "a ghost renders before the selection changes",
    )?;
    world.set_caret(4);
    world.selection_change();
    check(
        world.ghost_text().is_none(),
        "moving the caret inside the editor dismisses the ghost",
    )
}

#[test]
fn changed_text_refuses_stale_suggestion() -> Result<(), String> {
    let mut world = World::new(SUGGESTION);
    check(
        open_suggestion(&mut world, "Conforme combinamos, envio"),
        "a ghost renders before the text changes",
    )?;
    world.draft = "Conforme combinamos, envio tudo".to_string();
    check(
        !world.keydown("Tab"),
        "Tab keeps navigating after a draft change",
    )?;
    check_eq(
        world.draft.as_str(),
        "Conforme combinamos, envio tudo",
        "changed text never receives the stale suggestion",
    )?;
    check_eq(
        world.occurrence_count("resumo"),
        0,
        "no ghost text is inserted after the draft changed",
    )
}

#[test]
fn shipped_wiring_css_and_tokens_contract() -> Result<(), String> {
    let root = repo_root();
    let page = read_rel(&root, "botui/ui/suite/mail/mail.html")?;
    let templates = read_rel(&root, "botui/ui/suite/mail/mail-templates.js")?;
    let modal = read_rel(&root, "botui/ui/suite/mail/partials/04_compose_modal.html")?;
    let desktop = read_rel(&root, "botui/ui/suite/partials/mail.html")?;
    let module = read_rel(&root, "botui/ui/suite/mail/modules/10_inline_completion.js")?;
    let tag_re = regex(r"10_inline_completion\.js\?v=(\d+)")?;
    let tag = match tag_re.captures(&page) {
        Some(captures) => captures.get(1).map(|part| part.as_str().to_string()),
        None => None,
    };
    let version = match tag {
        Some(value) => value,
        None => return Err("mail.html loads the inline completion module".to_string()),
    };
    require_match(
        &page,
        r"mail-templates\.js\?v=\d+",
        "mail.html loads the compose form builder",
    )?;
    check(
        desktop.contains(&format!("10_inline_completion.js?v={version}")),
        "the desktop fragment loads the same module version",
    )?;
    check(
        modal.contains("id=\"compose-inline-completion\""),
        "the compose partial mounts the opt-in toggle",
    )?;
    check(
        templates.contains("id=\"compose-inline-completion\""),
        "the shipped compose form mounts the id the module reads",
    )?;
    check(
        module.contains("getElementById(\"compose-inline-completion\")"),
        "the module reads the mounted id",
    )?;

    let css = read_rel(&root, "botui/ui/suite/mail/mail/02_modal.css")?;
    let ghost_re = regex(r"(?s)\.gb-mail-inline-ghost\s*\{([^}]*)\}")?;
    let body = match ghost_re.captures(&css) {
        Some(captures) => captures.get(1).map(|part| part.as_str().to_string()),
        None => None,
    };
    let body = match body {
        Some(value) => value,
        None => return Err("the shipped CSS styles the ghost".to_string()),
    };
    require_match(
        &body,
        r"color:\s*var\(--id-muted\)",
        "the ghost uses the muted identity token",
    )?;
    require_match(
        &body,
        r"opacity:\s*\.72",
        "the ghost stays visually muted over the draft",
    )?;
    let tokens = read_rel(&root, "botui/ui/suite/identity/tokens.css")?;
    check_eq(
        count_matches(&tokens, r"--id-muted:")?,
        2,
        "--id-muted is defined for both light and dark themes",
    )?;
    Ok(())
}
