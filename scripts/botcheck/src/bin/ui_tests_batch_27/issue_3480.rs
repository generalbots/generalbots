//! Port of `botui/ui/suite/tests/issue_3480_offline.js` (#3480).

#[cfg(test)]
mod tests {
    use crate::batch::preview_model::{escape, render, sample, tokens};
    use crate::batch::{count_occurrences, read_repo, LOCALES};
    use regex::Regex;

    const VARIABLES: [&str; 6] = [
        "contact.name",
        "contact.email",
        "company",
        "date",
        "bot.name",
        "user.name",
    ];

    fn line_count(text: &str) -> usize {
        Regex::new(r"\r?\n").expect("valid regex").split(text).count()
    }

    #[test]
    fn preview_module_is_pure_and_exposes_documented_api() {
        assert!(sample("contact.name").is_some());
        assert!(tokens(Some("{{contact.name}}")).len() == 1);
        let out = render("", Some(VARIABLES.as_slice()));
        assert_eq!(out.html, "");
        assert!(out.missing.is_empty());
        assert_eq!(escape("<>&\"'"), "&lt;&gt;&amp;&quot;&#39;");
    }

    #[test]
    fn every_offered_variable_resolves_to_its_sample() {
        for name in VARIABLES {
            let out = render(&format!("Value: {{{{{name}}}}}"), Some(VARIABLES.as_slice()));
            assert!(out.missing.is_empty(), "{name} resolves");
            assert!(!out.html.contains("tpl-missing"), "{name} not marked");
            assert!(!out.html.contains("{{"), "{name} token substituted");
        }
    }

    #[test]
    fn tokens_allow_spaces_and_unknown_tokens_are_counted_once() {
        let spaced = render("Hello {{ company }}", Some(VARIABLES.as_slice()));
        assert!(spaced.html.contains("Acme Corp"));
        assert!(spaced.missing.is_empty());

        let unknown = render("{{contact.nam}} / {{contact.nam}}", Some(VARIABLES.as_slice()));
        assert_eq!(unknown.missing, vec!["contact.nam".to_string()]);
        assert!(unknown
            .html
            .contains("<mark class=\"tpl-missing\" data-token=\"contact.nam\">"));
        assert_eq!(count_occurrences(&unknown.html, "<mark class=\"tpl-missing\""), 2);
    }

    #[test]
    fn catalog_is_an_allowlist_and_markup_is_escaped() {
        let gated = render("{{company}}", Some(&["contact.name"][..]));
        assert_eq!(gated.missing[0], "company");
        assert!(!gated.html.contains("Acme Corp"));
        let bare = render("{{company}}", None);
        assert!(bare.missing.is_empty());
        assert!(bare.html.contains("Acme Corp"));

        let escaped = render(
            "<img src=x onerror=alert(1)>\n{{contact.name}}",
            Some(VARIABLES.as_slice()),
        );
        assert!(!escaped.html.contains("<img"));
        assert!(escaped.html.contains("&lt;img"));
        assert!(escaped
            .html
            .starts_with("&lt;img src=x onerror=alert(1)&gt;<br>John Doe"));
    }

    #[test]
    fn tokens_lists_distinct_names_in_source_order() {
        assert_eq!(
            tokens(Some("{{contact.name}} {{company}} {{contact.name}}")),
            vec!["contact.name".to_string(), "company".to_string()]
        );
        assert!(tokens(Some("no variables")).is_empty());
        assert!(tokens(None).is_empty());
    }

    #[test]
    fn campaigns_loads_preview_assets_in_dependency_order() {
        let html = read_repo("botui/ui/suite/campaigns/campaigns.html");
        let css = html.find("/suite/templates/templates-editor-live.css");
        let preview = html.find("/suite/templates/templates-editor-preview.js");
        let full = html.find("/suite/templates/templates-editor-fullpreview.js");
        let editor = html.find("/suite/templates/templates-editor.js");
        assert!(css.is_some());
        assert!(preview.is_some());
        assert!(full.is_some());
        assert!(editor.is_some());
        assert!(preview.unwrap_or(usize::MAX) < editor.unwrap_or(0));
        assert!(full.unwrap_or(usize::MAX) < editor.unwrap_or(0));
        assert!(Regex::new("id=\"campaigns-templates-host\"")
            .expect("valid regex")
            .is_match(&html));
    }

    #[test]
    fn editor_inserts_at_caret_and_supports_drop() {
        let js = read_repo("botui/ui/suite/templates/templates-editor.js");
        assert!(js.contains("var insertTarget = null"));
        assert!(js.contains("var target = insertTarget || field(\"body\")"));
        assert!(js.contains("target.selectionStart") && js.contains("target.selectionEnd"));
        assert!(js.contains("target.selectionStart = target.selectionEnd"));
        assert!(js.contains("input.addEventListener(\"focus\""));
        assert!(js.contains("[body, subject].forEach"));
        assert!(js.contains("function bindDrop(input)"));
        assert!(js.contains("bindDrop(input);"));
        assert!(js.contains("insertTarget = input;"));
        assert!(js.contains("getData(\"text/plain\")"));
        assert!(js.contains(".replace(/[{}]/g, \"\")"));
    }

    #[test]
    fn typing_and_full_preview_refresh_through_catalog() {
        let js = read_repo("botui/ui/suite/templates/templates-editor.js");
        assert!(js.contains("input.addEventListener(\"input\", renderLivePreview)"));
        assert!(js.contains("api.render(field(\"body\").value, deps.variables)"));
        assert!(js.contains("api.render(field(\"subject\").value, deps.variables)"));
        assert!(js.contains("subjectNode.hidden = !email"));
        assert!(js.contains("templates-unresolved"));
        assert!(js.contains("aria-live=\"polite\""));
        assert!(js.contains("fullPreview.open(row)"));

        let full = read_repo("botui/ui/suite/templates/templates-editor-fullpreview.js");
        assert!(full.contains("data-role=\"full-subject\""));
        assert!(full.contains("data-role=\"full-unresolved\""));
        assert!(full.contains("modal.querySelector(\".tpl-full-preview\")"));
        assert!(full.contains("api.render(row.subject || \"\", variables)"));
        assert!(full.contains("api.render(row.body || \"\", variables)"));
    }

    #[test]
    fn live_preview_stays_in_design_system_and_files_stay_short() {
        let css = read_repo("botui/ui/suite/templates/templates-editor-live.css");
        let css = Regex::new(r"/\*[\s\S]*?\*/")
            .expect("valid regex")
            .replace_all(&css, "")
            .to_string();
        assert!(!Regex::new(r"#[0-9a-fA-F]{3,8}\b")
            .expect("valid regex")
            .is_match(&css));
        let tokens_css = read_repo("botui/ui/suite/identity/tokens.css");
        let usage = Regex::new(r"var\((--id-[a-z0-9-]+)")
            .expect("valid regex");
        for captures in usage.captures_iter(&css) {
            if let Some(name) = captures.get(1) {
                let needle = format!("{}:", name.as_str());
                assert!(tokens_css.contains(&needle), "{needle} is an identity token");
            }
        }
        for rel in [
            "botui/ui/suite/templates/templates-editor.js",
            "botui/ui/suite/templates/templates-editor-preview.js",
            "botui/ui/suite/templates/templates-editor-fullpreview.js",
            "botui/ui/suite/templates/templates-editor-live.css",
        ] {
            let lines = line_count(&read_repo(rel));
            assert!(lines <= 450, "{rel} is {lines} lines");
        }
    }

    #[test]
    fn labels_exist_in_every_locale() {
        let keys = [
            "templates-live-preview",
            "templates-sample-values",
            "templates-insert-at-caret",
            "templates-unresolved",
            "templates-missing-count",
            "templates-dirty",
            "templates-revision",
            "templates-preview-empty",
        ];
        for locale in LOCALES {
            let rel = format!("botlib/locales/{locale}/ui-apps-runtime.ftl");
            let text = read_repo(&rel);
            for key in keys {
                let pattern = format!("(?m)^{key} =");
                assert!(
                    Regex::new(&pattern).expect("valid regex").is_match(&text),
                    "{locale} defines {key}"
                );
            }
        }
    }
}
