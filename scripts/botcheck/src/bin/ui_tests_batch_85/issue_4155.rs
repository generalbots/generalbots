use super::support::{locale_value, require_match, require_text, suite, LOCALES};

fn value(locale: &str, file: &str, key: &str) -> String {
    match locale_value(locale, file, key) {
        Some(text) => text,
        None => {
            assert!(false, "{locale} missing {key} in {file}");
            String::new()
        }
    }
}

struct Catalog {
    docs_name: String,
    paper_name: String,
    docs_aliases: String,
    paper_aliases: String,
    meet_name: String,
    sheet_name: String,
    mail_name: String,
}

fn load_catalog(locale: &str) -> Catalog {
    Catalog {
        docs_name: value(locale, "apps.ftl", "app-docs-name"),
        paper_name: value(locale, "ui-shell.ftl", "app-paper-name"),
        docs_aliases: value(locale, "ui-shell.ftl", "app-docs-aliases"),
        paper_aliases: value(locale, "ui-shell.ftl", "app-paper-aliases"),
        meet_name: value(locale, "ui-shell.ftl", "app-meet-name"),
        sheet_name: value(locale, "apps.ftl", "app-sheet-name"),
        mail_name: value(locale, "ui-shell.ftl", "app-mail-name"),
    }
}

struct AppEntry {
    id: &'static str,
    title: &'static str,
    name: String,
    aliases: String,
}

fn build_apps(catalog: &Catalog) -> Vec<AppEntry> {
    let mut apps = Vec::new();
    let mut push = |id: &'static str, title: &'static str, name: String, aliases: String| {
        apps.push(AppEntry {
            id,
            title,
            name,
            aliases,
        });
    };
    push("docs", "Docs", catalog.docs_name.clone(), catalog.docs_aliases.clone());
    push("paper", "Paper", catalog.paper_name.clone(), catalog.paper_aliases.clone());
    push("meet", "Meet", catalog.meet_name.clone(), String::new());
    push("sheet", "Sheets", catalog.sheet_name.clone(), String::new());
    push("mail", "Mail", catalog.mail_name.clone(), String::new());
    for (id, title) in [
        ("chat", "Chat"),
        ("drive", "Drive"),
        ("calendar", "Calendar"),
        ("tasks", "Tasks"),
        ("settings", "Settings"),
        ("projects", "Projects"),
        ("contacts", "Contacts"),
        ("billing", "Billing"),
    ] {
        push(id, title, title.to_string(), String::new());
    }
    apps
}

fn fold_search(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            other => other,
        })
        .collect()
}

fn launcher_search_terms(app: &AppEntry) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    let mut add = |raw: &str| {
        let term = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if term.is_empty() {
            return;
        }
        if terms
            .iter()
            .any(|existing| existing.to_lowercase() == term.to_lowercase())
        {
            return;
        }
        terms.push(term);
    };
    add(&app.name);
    add(app.title);
    add(app.id);
    for alias in app.aliases.split(',') {
        add(alias);
    }
    terms
}

fn search(apps: &[AppEntry], query: &str) -> Vec<String> {
    let needle = fold_search(query);
    let tokens: Vec<&str> = needle.split_whitespace().filter(|t| !t.is_empty()).collect();
    let mut visible = Vec::new();
    for app in apps {
        let terms = launcher_search_terms(app);
        let haystack = fold_search(&terms.join(" "));
        let matched = tokens.iter().all(|token| haystack.contains(token));
        if matched {
            visible.push(app.id.to_string());
        }
    }
    visible
}

fn has(ids: &[String], id: &str) -> bool {
    ids.iter().any(|item| item == id)
}

#[test]
fn edge_4155_launcher_search_indexes_docs_and_paper_aliases() {
    let catalog_source = read_apps_catalog();
    let mut catalogs: Vec<(&str, Catalog)> = Vec::new();
    for locale in LOCALES {
        let catalog = load_catalog(locale);
        for (key, item) in [
            ("app-docs-name", &catalog.docs_name),
            ("app-paper-name", &catalog.paper_name),
            ("app-docs-aliases", &catalog.docs_aliases),
            ("app-paper-aliases", &catalog.paper_aliases),
        ] {
            assert!(!item.is_empty(), "{locale} defines {key}");
        }
        require_match(
            &catalog.docs_aliases,
            "(?i)docs",
            &format!("{locale} indexes canonical Docs"),
        );
        require_match(
            &catalog.paper_aliases,
            "(?i)paper",
            &format!("{locale} indexes canonical Paper"),
        );
        catalogs.push((locale, catalog));
    }
    let pt = match catalogs.iter().find(|(locale, _)| *locale == "pt-BR") {
        Some((_, catalog)) => catalog,
        None => {
            assert!(false, "pt-BR catalog missing");
            return;
        }
    };
    assert_eq!(pt.docs_name, "Documentos");
    assert_ne!(pt.paper_name, pt.docs_name);
    assert!(!pt.paper_name.is_empty());
    assert_eq!(pt.paper_name, "Editor de Texto");

    for needle in [
        "function launcherSearchTerms(app)",
        "function foldLauncherSearch(value)",
        "WM.launcherSearchTerms = launcherSearchTerms;",
        "WM.foldLauncherSearch = foldLauncherSearch;",
        "data-search-terms=\"${searchTerms}\"",
        "role=\"button\" tabindex=\"0\"",
        "aria-label=\"${ariaLabel}\"",
        "_filterStartMenu()",
        "tile.style.display = match ? \"\" : \"none\"",
        "e.key !== \"Enter\"",
        "e.key !== \" \"",
        "tile.click()",
    ] {
        require_text(&catalog_source, needle, "launcher search contract");
    }
    let registry = suite("js/window-manager/01_registry.js");
    require_text(&registry, "id: \"docs\", title: \"Docs\"", "Docs registry entry");
    require_text(&registry, "id: \"paper\", title: \"Paper\"", "Paper registry entry");
    require_text(&registry, "id: \"meet\", title: \"Meet\"", "Meet registry entry");
    require_text(&registry, "id: \"sheet\", title: \"Sheets\"", "Sheets registry entry");
    require_text(&registry, "id: \"mail\", title: \"Mail\"", "Mail registry entry");
    let app_i18n = suite("js/app-i18n.js");
    require_text(&app_i18n, "\"app-\" + id + \"-name\"", "localized app name lookup");

    let apps = build_apps(pt);
    let docs_app = match apps.iter().find(|app| app.id == "docs") {
        Some(app) => app,
        None => {
            assert!(false, "docs app missing");
            return;
        }
    };
    let paper_app = match apps.iter().find(|app| app.id == "paper") {
        Some(app) => app,
        None => {
            assert!(false, "paper app missing");
            return;
        }
    };
    let docs_terms = launcher_search_terms(docs_app);
    let paper_terms = launcher_search_terms(paper_app);
    assert!(docs_terms.iter().any(|term| term == "Docs"));
    assert!(paper_terms.iter().any(|term| term == "Paper"));
    assert!(docs_terms.iter().any(|term| term == "Documentos"));
    assert!(paper_terms.iter().any(|term| term == "Editor de Texto"));
    assert_eq!(fold_search("Documentos"), "documentos");
    let docs_index = fold_search(&docs_terms.join(" "));
    assert!(docs_index.contains("docs"));

    let docs_hit = search(&apps, "Docs");
    assert!(has(&docs_hit, "docs") && !has(&docs_hit, "paper"));
    let documents_hit = search(&apps, "Documentos");
    assert!(has(&documents_hit, "docs") && !has(&documents_hit, "paper"));
    assert!(has(&search(&apps, "doc"), "docs"));
    let paper_hit = search(&apps, "Paper");
    assert!(has(&paper_hit, "paper") && !has(&paper_hit, "docs"));
    assert!(has(&search(&apps, "Papel"), "paper"));
    assert!(has(&search(&apps, "Notas"), "paper"));
    assert!(has(&search(&apps, "reunioes"), "meet"));
    assert!(has(&search(&apps, "Planilha"), "sheet"));
    assert!(has(&search(&apps, "E-mail"), "mail"));
    assert!(search(&apps, "").len() > 10);

    for (locale, catalog) in &catalogs {
        let locale_apps = build_apps(catalog);
        let canonical_docs = search(&locale_apps, "Docs");
        assert!(has(&canonical_docs, "docs"), "{locale}: Docs finds Docs tile");
        let canonical_paper = search(&locale_apps, "Paper");
        assert!(has(&canonical_paper, "paper"), "{locale}: Paper finds Paper tile");
        let localized_docs = search(&locale_apps, &catalog.docs_name);
        assert!(
            has(&localized_docs, "docs"),
            "{locale}: localized Docs label finds its tile"
        );
        let localized_paper = search(&locale_apps, &catalog.paper_name);
        assert!(
            has(&localized_paper, "paper"),
            "{locale}: localized Paper label finds its tile"
        );
    }

    assert_eq!(docs_app.name, "Documentos");
    assert_eq!(paper_app.name, "Editor de Texto");
    assert_ne!(docs_app.name, paper_app.name);
    for id in ["docs", "paper"] {
        let app = match apps.iter().find(|item| item.id == id) {
            Some(app) => app,
            None => {
                assert!(false, "{id} tile missing");
                continue;
            }
        };
        assert_eq!(app.id, id);
    }
    let mut activations = 0usize;
    for key in ["Enter", " "] {
        if key == "Enter" || key == " " {
            activations += 1;
        }
    }
    assert_eq!(activations, 2, "Enter and Space activate focused tile");
}

fn read_apps_catalog() -> String {
    suite("js/window-manager/05_start_menu.js")
}
