use super::common::{check, regex, root_file};

#[test]
fn issue_3466_mail_rail_rows_commands_and_compact_layout() {
    let layout = root_file("botui/ui/suite/mail/mail-layout.js");
    let ui = root_file("botui/ui/suite/mail/modules/12_mail_ui.js");
    let view = root_file("botui/ui/suite/mail/modules/12b_mail_view.js");
    let search = root_file("botui/ui/suite/mail/modules/04_search_accounts.js");
    let templates = root_file("botui/ui/suite/mail/mail-templates.js");
    let rail_css = root_file("botui/ui/suite/mail/mail/09_mail_rail.css");
    let row_css = root_file("botui/ui/suite/mail/mail/09b_mail_rows.css");
    let reader_css = root_file("botui/ui/suite/mail/mail/10_mail_reader.css");
    let list_css = root_file("botui/ui/suite/mail/mail/08_mail_list_viewer.css");
    let thread = root_file("botserver/crates/botemail/src/conversation_render.rs");
    let html = root_file("botui/ui/suite/mail/mail.html");

    check(
        layout.contains(r#"data-i18n="mail-new-message""#),
        "New message is the labelled primary action",
    );
    check(
        layout.contains(r#"id="mail-rail-toggle""#) && layout.contains(r#"aria-expanded="true""#),
        "the rail has an expanded/collapsed toggle",
    );
    check(
        layout.contains(r#"aria-controls="mail-rail-body""#)
            && layout.contains(r#"id="mail-rail-body""#),
        "the toggle controls the collapsible rail body",
    );
    check(
        layout.contains(r#"id="mail-account-select""#) && layout.contains("mail-account-label"),
        "the account switcher is labelled",
    );
    check(
        layout.contains("hx-get=\"/api/ui/email/folders") && layout.contains(r#"id="mail-folders""#),
        "Inbox/Drafts/Sent/Archive folders load in the rail",
    );
    check(
        layout.contains(r#"data-mail-section="categories""#)
            && layout.contains(r#"id="labels-list""#),
        "categories share the rail",
    );
    check(
        layout.contains(r#"id="accounts-list""#),
        "accounts are listed in the rail",
    );
    check(
        layout.contains(r#"id="folder-count""#) && layout.contains(r#"class="mail-current""#),
        "the current mailbox and its count stay in the toolbar",
    );
    check(
        view.contains("mail-thread-unread-count") && view.contains(r#"classList.contains("unread")"#),
        "the current mailbox reports unread conversations",
    );
    check(
        rail_css.contains(".mail-layout.is-rail-collapsed")
            && rail_css.contains(".mail-rail-toggle"),
        "collapsing the rail only hides its body",
    );
    check(
        view.contains(r#"active.querySelector(".nav-label")"#)
            && view.contains("title.textContent"),
        "the active folder names the current mailbox",
    );

    check(
        templates.contains("mail-account-setup-hint")
            && regex("Nothing is saved until the connection is tested").is_match(&templates),
        "account setup explains the provider fields in plain language",
    );
    check(
        templates.contains("connectMailProvider")
            && templates.contains("Connect Microsoft 365")
            && templates.contains("Connect Google"),
        "provider sign-in is offered beside manual setup",
    );

    check(
        regex(r"\.mail-item-thread\s*\{[^}]*display:\s*grid").is_match(&list_css)
            && regex(r"grid-template-columns:\s*18px minmax\(0, 1fr\)").is_match(&list_css),
        "list rows use one aligned grid for checkbox, sender, subject, preview and meta",
    );
    check(
        list_css.contains(".mail-item-thread.unread") && list_css.contains(".mail-flag"),
        "unread state and flags are row affordances",
    );
    check(
        list_css.contains(".mail-item-attachment") && row_css.contains(".mail-labels"),
        "attachments and categories are row metadata, not nested cards",
    );
    check(
        row_css.contains(".mail-layout.is-compact .mail-item-thread")
            && ui.contains(r#"classList.toggle("is-compact""#),
        "compact and comfortable densities are real row states",
    );
    check(
        layout.contains(r#"id="mail-density-toggle""#)
            && layout.contains(r#"id="mail-reader-toggle""#),
        "density and reading-pane toggles are adjacent in the toolbar",
    );
    check(
        ui.contains("applyReader") && ui.contains(r#"classList.toggle("is-reader-hidden""#),
        "the reading pane can be hidden without losing the list",
    );
    check(
        layout.contains("data-gb-panes")
            && layout.contains(r#"data-gb-panes-rows=".mail-item""#),
        "the list/reading panes use the shared resizable contract",
    );
    check(
        ui.contains("restorePaneSize")
            && ui.contains("--gb-pane-primary-size")
            && ui.contains("writePrefs({ pane: size })"),
        "the pane width is adjustable and restored",
    );
    check(
        ui.contains(r#"var PREFIX = "gb-mail-ui:""#)
            && ui.contains("PREFIX + ((select && select.value)"),
        "layout preferences are keyed by the active account",
    );
    check(
        ui.contains(r#"pane: """#)
            && ui.contains(r#"thread: """#)
            && ui.contains(r#"density: "comfortable""#),
        "widths, density and selection live in the per-account prefs",
    );

    check(
        thread.contains(r#"data-i18n="email-reply""#)
            && thread.contains(r#"data-i18n="email-reply-all""#)
            && thread.contains(r#"data-i18n="mail-thread-forward""#),
        "Reply, Reply all and Forward sit on the selected conversation",
    );
    check(
        thread.contains(r#"data-i18n="mail-thread-archive""#)
            && thread.contains(r#"data-i18n="mail-move-to""#)
            && thread.contains(r#"data-i18n="mail-categorize""#)
            && thread.contains(r#"class="thread-more""#),
        "Archive, Move, Categorize and More are in the same selection toolbar",
    );
    check(
        layout.contains(r#"id="bulk-actions""#)
            && layout.contains("archiveSelected()")
            && layout.contains("mailMoveSelection()")
            && layout.contains("mailCategorizeSelection()"),
        "multiple rows switch to explicit batch commands",
    );
    check(
        layout.contains(r#"id="filter-has-attachment""#)
            && layout.contains(r#"id="filter-from""#)
            && layout.contains(r#"id="filter-date""#)
            && layout.contains(r#"id="filter-unread""#),
        "search filters cover sender, date, attachments, folder and unread",
    );
    check(
        search.contains("searchParams")
            && search.contains(r#"params.set("unread_only", "true")"#)
            && search.contains(r#"params.set("has_attachment", "true")"#)
            && search.contains(r#"params.set("date_from""#),
        "the filters become query parameters",
    );
    check(
        search.contains(r#"params.set("from""#)
            && search.contains(r#"params.set("limit""#)
            && search.contains(r#"params.set("cursor""#),
        "sender, page size and continuation are independent query parameters",
    );
    check(
        search.contains("renderSearchChips")
            && !search.contains(r#"id="mail-search-chips""#)
            && search.contains("mail-chip-clear"),
        "active filters render as removable chips",
    );
    check(
        search.contains("currentSearchFolder") && search.contains(r#"params.set("folder""#),
        "the chip summary includes the current folder",
    );
    check(
        view.contains("restoreScroll")
            && view.contains("prefs.scroll")
            && view.contains("writePrefs({ scroll: state.scrollAt })"),
        "the list scroll position is preserved on return",
    );
    check(
        layout.contains(r#"id="email-search""#)
            && !regex(r#"\$\(['"]#mail-list['"]\)\.innerHTML\s*=\s*['"]['"]"#)
                .is_match(&search),
        "the query field survives list swaps",
    );

    check(
        reader_css.contains("@media (max-width: 720px)")
            && reader_css.contains(".mail-sidebar")
            && reader_css.contains("transform: translateX(-100%)"),
        "at 390px the rail is a drawer over the list",
    );
    check(
        reader_css.contains(".mail-compose-fab")
            && layout.contains(r#"class="mail-compose-fab""#)
            && layout.contains(r#"aria-label="New message""#),
        "compose stays reachable as a named floating action",
    );
    check(
        list_css.contains("@container mail-main (max-width: 640px)")
            && list_css.contains("flex-direction: column"),
        "folder -> list -> message stacks inside a narrow window",
    );
    check(
        html.contains("/suite/js/panes/01_contract.js")
            && html.contains("/suite/css/gb-panes.css"),
        "the shared pane contract supplies Back at compact width",
    );
    check(
        html.contains("09b_mail_keys.js") && html.contains("09c_mail_swipe.js"),
        "keyboard triage and swipe are loaded",
    );
    check(
        html.contains("11_mail_reader.js") && html.contains("09_thread_context.js"),
        "conversation reading and contextual thread flow are loaded",
    );
    check(
        layout.contains("mail-shortcuts-modal") && layout.contains("mail-shortcut-next"),
        "the shortcut guide names keyboard triage",
    );
}
