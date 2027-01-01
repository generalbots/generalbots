use super::common::{check, contains, regex_match, root_file};

#[test]
fn issue_3470_settings_find_preview_and_context_chat() {
    let find = root_file("botui/ui/suite/settings/settings-find.js");
    let preview = root_file("botui/ui/suite/settings/settings-preview.js");
    let chat = root_file("botui/ui/suite/settings/context-chat.js");
    let sidebar = root_file("botui/ui/suite/settings/partials/00_sidebar.html");
    let appearance = root_file("botui/ui/suite/settings/partials/03_appearance_storage.html");
    let index = root_file("botui/ui/suite/settings/index.html");
    let find_css = root_file("botui/ui/suite/settings/settings-find-preview.css");
    let responsive = root_file("botui/ui/suite/settings/settings-responsive.css");

    check(
        sidebar.contains(r#"id="settings-find-input""#)
            && sidebar.contains(r#"role="combobox""#),
        "the sidebar offers a combobox labelled Find a setting",
    );
    check(
        sidebar.contains(r#"role="listbox""#) && sidebar.contains(r#"id="settings-find-results""#),
        "results form a real listbox",
    );
    check(
        find.contains(r#"control.closest("label")"#) && find.contains("control.getAttribute"),
        "the index reads the visible label of each nested control",
    );
    check(
        find.contains(r#"event.key === "ArrowDown""#)
            && find.contains(r#"event.key === "ArrowUp""#)
            && find.contains(r#"event.key === "Enter""#),
        "Arrow keys and Enter drive the result list",
    );
    check(
        find.contains("target.scrollIntoView")
            && find.contains("target.focus")
            && find.contains(r#"target.classList.add("settings-find-hit")"#),
        "Enter jumps to, focuses and highlights the matching control",
    );
    check(
        find.contains("GBSettingsActivateSection"),
        "a collapsed section is activated before the jump",
    );
    check(
        find.contains(r#"(event.ctrlKey || event.metaKey) && String(event.key).toLowerCase() === "k""#),
        "Find has a keyboard shortcut",
    );

    check(
        appearance.contains(r#"id="settings-preview-card""#)
            && appearance.contains("data-preview-line"),
        "appearance and density render a compact in-place preview",
    );
    check(
        preview.contains("function preview()")
            && preview.contains("data-density")
            && preview.contains("data-preview-density"),
        "the preview follows the chosen theme and density",
    );
    check(
        index.contains(r#"id="settings-preview-footer""#)
            && index.contains("settings-preview-footer-copy"),
        "Apply, Revert and Cancel live in the sticky footer",
    );
    check(
        index.contains(r#"id="settings-preview-apply""#)
            && index.contains(r#"id="settings-preview-revert""#)
            && index.contains(r#"id="settings-preview-cancel""#),
        "the footer exposes all three decisions",
    );
    check(
        preview.contains("settings-preview-pending") && preview.contains("No pending changes"),
        "the footer names the pending change count",
    );
    check(
        preview.contains("settings-preview-changed") && preview.contains("settings-preview-key-"),
        "pending changes name the keys that changed",
    );
    check(
        preview.contains("function takeSnapshot()")
            && preview.contains("snapshot = values")
            && preview.contains(r#"persist("compact", snapshot.compact)"#)
            && preview.contains(r#"persist("textsize", snapshot.textsize)"#),
        "Revert restores the density and text size snapshot",
    );
    check(
        preview.contains("window.GBThemeState.preview(choice)")
            && preview.contains("window.GBThemeState.saved()")
            && preview.contains("await window.GBThemeState.cancel()"),
        "theme preview and Revert use the resolver's draft and saved preference",
    );
    check(
        preview.contains("if (!hasDirty()) return"),
        "Apply is a no-op without pending changes",
    );
    check(
        preview.contains(r#""This browser refused to save the change. Your edit stays on screen"#)
            && preview.contains("return;")
            && preview.find("snapshot = values").unwrap_or(0)
                > preview.find("settings-preview-denied").unwrap_or(usize::MAX),
        "a refused save keeps the edited control and explains the restriction",
    );
    let apply_body = preview
        .split("function apply()")
        .nth(1)
        .unwrap_or("")
        .split("function restoreTextSize")
        .next()
        .unwrap_or("");
    check(
        apply_body.find("window.GBThemeState.commit()").unwrap_or(usize::MAX)
            < apply_body.find("settings-preview-saved").unwrap_or(0),
        "the resolver commits the Appearance choice before reporting Saved",
    );
    check(
        apply_body.find("settings-preview-denied").unwrap_or(usize::MAX)
            < apply_body.find("snapshot = values").unwrap_or(0)
            && apply_body.find("snapshot = values").unwrap_or(usize::MAX)
                < apply_body.find("settings-preview-saved").unwrap_or(0),
        "Saved comes after the write and never inside the failure branch",
    );
    check(
        apply_body.matches("settings-preview-saved").count() == 1,
        "a successful save is the only path that reports Saved",
    );

    check(
        chat.contains("window.GBEntityChat.mount")
            || chat.contains("GBEntityChat.handoff")
            || chat.contains("GBSession"),
        "the handoff uses the shared #3469/#3369 Chat surface",
    );
    check(
        chat.contains("section: activeSection()") && chat.contains("key: sectionKey()"),
        "only the active section and preference key travel",
    );
    check(
        !chat.contains("localStorage")
            && !chat.contains("document.cookie")
            && !regex_match(r#""value"\s*:"#, &chat),
        "stored values and credentials stay out of the context",
    );
    check(
        chat.contains("Explain what this setting affects")
            && chat.contains("settings-context-explain"),
        "the default question is the requested plain-language one",
    );
    check(
        chat.contains("textarea")
            && chat.contains("question.value =")
            && chat.contains("setSelectionRange"),
        "the question is editable and keeps the caret",
    );
    check(
        chat.contains("var previous = input.value") && chat.contains("previous + separator"),
        "an existing Chat draft is preserved",
    );
    check(
        !regex_match(r"sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(", &chat),
        "the handoff never sends or executes automatically",
    );
    check(
        chat.contains("recheck") && chat.contains("settings-context-denied"),
        "access is rechecked when resolving the reference",
    );
    check(
        chat.contains("settings-context-remove") && chat.contains("remove.addEventListener"),
        "the context chip is removable",
    );
    check(
        chat.contains("returnFocus.focus()"),
        "closing the panel restores focus",
    );
    check(
        chat.contains(r#"event.key === "Escape""#),
        "Escape closes the panel",
    );

    check(
        index.contains("/suite/css/entity-chat.css") && index.contains("context-chat.js"),
        "the shared Assistant panel style is loaded",
    );
    check(
        !regex_match(r"(^|[^.\w$])alert\s*\(", &format!("{find}{preview}{chat}")),
        "settings never uses a blocking alert",
    );
    check(
        preview.contains("settings-preview-denied") && chat.contains("settings-context-denied"),
        "refusals are explained inline",
    );
    check(
        !regex_match(r"draggable|dragstart", &format!("{find}{preview}{chat}")),
        "no command depends on dragging",
    );
    check(
        chat.contains(r#"button.addEventListener("click""#)
            && chat.contains(r#"button.type = "button""#),
        "a visible button is the touch alternative to a drag gesture",
    );
    check(
        find.contains("settings-find-hit") && find_css.contains(".settings-find-hit"),
        "the jumped control keeps a visible highlight style",
    );
    check(
        responsive.contains("@media") && find_css.contains("@media"),
        "settings find/preview have narrow-window rules",
    );
    check(
        index.contains("settings-find.js") && index.contains("settings-preview.js"),
        "both interaction modules are loaded by the app entry",
    );

    let locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    let keys = [
        "settings-find-label",
        "settings-preview-pending",
        "settings-preview-denied",
        "settings-context-explain",
        "settings-context-title",
    ];
    for locale in locales {
        let catalog = root_file(&format!("botlib/locales/{locale}/settings-preview-find.ftl"));
        for key in keys {
            contains(
                &catalog,
                &format!("{key} ="),
                &format!("{locale} carries {key}"),
            );
        }
    }
}
