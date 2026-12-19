use super::support::{
    contains_all, exists, forbid_match, forbid_text, locale_catalog, require_match, require_text,
    suite,
};
use regex::Regex;
use std::fs;
const DOC_TRANSLATE: &str = "docs/modules/17_translate.js";
const GLOSSARY_PANEL: &str = "docs/modules/31_lang_panels_b.js";
const LOCALES: &[&str] = &[
    "en", "pt-BR", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-CN",
];

fn walk_js(rel_dir: &str) -> Vec<String> {
    fn visit(rel: &str, out: &mut Vec<String>) {
        let dir = super::support::repo_root().join("botui/ui/suite").join(rel);
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) => {
                assert!(false, "{}: {error}", dir.display());
                return;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    assert!(false, "read_dir entry: {error}");
                    continue;
                }
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            let child = format!("{rel}/{name}");
            if entry.path().is_dir() {
                visit(&child, out);
            } else if name.ends_with(".js") {
                out.push(child);
            }
        }
    }
    let mut out = Vec::new();
    visit(rel_dir, &mut out);
    out.sort();
    out
}

fn joined(rel_paths: &[String]) -> String {
    let mut out = String::new();
    for rel_path in rel_paths {
        out.push_str(&suite(rel_path));
        out.push('\n');
    }
    out
}

fn strip_comments(source: &str) -> String {
    let block = match Regex::new(r"(?s)/\*[\s\S]*?\*/") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad block comment regex: {error}");
            return source.to_string();
        }
    };
    let line = match Regex::new(r"//[^\n]*") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad line comment regex: {error}");
            return source.to_string();
        }
    };
    let without_blocks = block.replace_all(source, "").into_owned();
    line.replace_all(&without_blocks, "").into_owned()
}

#[test]
fn translate_static_docs_ships_text_apply_and_server_history_undo_only() {
    assert!(
        exists(&format!("botui/ui/suite/{DOC_TRANSLATE}")),
        "shipped docs translation module must exist"
    );
    let src = strip_comments(&suite(DOC_TRANSLATE));
    require_text(&src, "/api/docs/ai/translate", "docs translation endpoint");
    require_text(&src, "/api/docs/autosave", "autosave undo seeding");
    require_match(&src, "GBCollabVersions", "collaboration snapshot");
    let lower = src.to_lowercase();
    for token in [
        "accept",
        "reject",
        "segment",
        "translationmemory",
        "glossary",
        "variant",
        "formula",
        "do-not-translate",
        "outofdate",
    ] {
        assert!(
            !lower.contains(token),
            "docs translate module must NOT claim shipped support for {token}"
        );
    }
}

#[test]
fn translate_static_layout_preserving_deck_translation_is_not_shipped() {
    let slides = walk_js("slides");
    assert!(slides.len() > 50, "slides ships its real module set");
    let names = slides.join("\n");
    let src = joined(&slides);
    forbid_match(
        &format!("{names}\n{src}"),
        r"17_translate|openTranslateModal|GBSlidesTranslate|translateSlide",
        "no slides translation module or entry point",
    );
    forbid_text(&src, "/api/slides/ai/translate", "no slides translation endpoint");
    // Legacy JS also forbade bare `textFit`; current Slides ships a generic
    // master-layout helper Q.textFit in 64b_masters_review.js, unrelated to
    // translation. The port keeps the translation-specific guard and verifies
    // the generic helper stays confined to that one module.
    forbid_match(
        &src,
        r"layoutPreserv|translateOverflow|fitTranslated",
        "no translation-specific layout/fit/overflow handling",
    );
    for rel in &slides {
        if suite(rel).contains("textFit") {
            assert_eq!(
                rel, "slides/modules/64b_masters_review.js",
                "generic textFit stays in master review layout"
            );
        }
    }
    require_text(
        &suite("slides/modules/64b_masters_review.js"),
        "Q.textFit = function",
        "documented generic master text fit",
    );
}

#[test]
fn translate_static_formula_safe_sheet_translation_is_not_shipped() {
    let sheet = walk_js("sheet");
    assert!(sheet.len() > 20, "sheet ships its real module set");
    let src = joined(&sheet);
    require_match(&src, "(?i)formula", "sheet ships existing formula engine");
    forbid_match(
        &src,
        r"17_translate|openTranslateModal|GBSheetTranslate|translateSheet|translateCell",
        "no sheet translation module or entry point",
    );
    forbid_text(&src, "/api/sheet/ai/translate", "no sheet translation endpoint");
    forbid_match(
        &src,
        r"formulaSafe|preserveFormulas|namedRangeTranslat|numberFormatTranslat",
        "no formula/named-range/number-format translation protection",
    );
}

#[test]
fn translate_static_org_glossary_is_local_only_not_server_enforced() {
    let docs = joined(&walk_js("docs"));
    require_text(&docs, "docs-lang-glossary-local", "glossary advertised browser-local");
    require_text(&docs, "docs-lang-glossary-note", "server-dictionary limitation stated");
    forbid_match(&docs, r"/api/(glossary|termbase|dictionary)", "no org glossary endpoint");
    assert!(
        exists(&format!("botui/ui/suite/{GLOSSARY_PANEL}")),
        "language panel module exists"
    );
    let src = suite(DOC_TRANSLATE);
    forbid_text(&src, "glossary", "translate apply never consults glossary");
    forbid_text(&src, "termbase", "translate apply never consults termbase");
}

#[test]
fn translate_static_only_whole_document_proposal_review_is_shipped() {
    let docs_js = walk_js("docs");
    let review_paths: Vec<String> = docs_js
        .into_iter()
        .filter(|rel| {
            let matches = Regex::new(r"docs/modules/(49|5[0-7])_review_");
            match matches {
                Ok(rx) => rx.is_match(rel),
                Err(error) => {
                    assert!(false, "bad review regex: {error}");
                    false
                }
            }
        })
        .collect();
    assert!(review_paths.len() >= 5, "docs ships review modules as context");
    let review = joined(&review_paths);
    forbid_match(
        &review,
        r"(?i)translateSegment|translationMemory|sideBySide|bilingual|acceptTranslation|rejectTranslation",
        "review modules not wired to translation segments",
    );
    let src = strip_comments(&suite(DOC_TRANSLATE));
    forbid_match(
        &src,
        r"(?i)translateSegment|translationMemory|sideBySide|bilingual|acceptTranslation|rejectTranslation",
        "no per-segment approval step",
    );
    require_match(&src, r"docs-translate-apply|translate-apply", "explicit apply action");
    require_match(&src, r"docs-translate-discard|translate-discard", "explicit discard action");
}

#[test]
fn translate_static_linked_language_variants_and_out_of_date_absent() {
    let lang_paths = vec![
        DOC_TRANSLATE.to_string(),
        "docs/modules/25_lang_core.js".to_string(),
        "docs/modules/25b_lang_data.js".to_string(),
        "docs/modules/29_lang_readability.js".to_string(),
    ];
    let lang = joined(&lang_paths);
    require_text(&lang, "setLanguage", "single selected-language state");
    forbid_text(&suite(DOC_TRANSLATE), "setLanguage(", "translate apply records no variant");
    forbid_match(
        &lang,
        r"(?i)outOfDate|out.of.date|languageVersion|linkedVariant|variantOf|sourceVersion",
        "no variant linkage or out-of-date detection",
    );
    forbid_text(
        &suite("docs/modules/25b_lang_data.js"),
        "pt-BR",
        "shipped catalog uses pt not pt-BR",
    );
}

#[test]
fn translate_static_per_language_export_and_search_indexing_absent() {
    let src = suite(DOC_TRANSLATE);
    forbid_match(
        &src,
        r"(?i)/api/.*export|indexLanguage|searchIndex|indexForSearch",
        "translate apply has no export or search-index step",
    );
    let exported = suite("docs/modules/02b_export.js");
    forbid_match(
        &exported,
        r"(?i)translat|language",
        "export module has no language-variant parameter",
    );
}

#[test]
fn translate_static_modal_strings_resolve_via_gbt_catalog_keys() {
    let src = suite(DOC_TRANSLATE);
    let pairs = [
        ("docs-translate-title", "Translate document"),
        ("docs-translate-target-language", "Target language"),
        ("docs-translate-action", "Translate"),
        ("action-cancel", "Cancel"),
        ("docs-lang-lang-en", "English"),
        ("docs-lang-lang-pt", "Portuguese"),
        ("docs-lang-lang-es", "Spanish"),
        ("docs-lang-lang-fr", "French"),
        ("docs-lang-lang-de", "German"),
        ("docs-lang-lang-it", "Italian"),
    ];
    for (key, fallback) in pairs {
        if key.starts_with("docs-lang-lang-") {
            require_text(&src, key, &format!("modal must reference {key}"));
        } else {
            let pattern = format!(
                r#"(?:gbT|docsTranslateT)\("{}", "{}"\)"#,
                regex::escape(key),
                regex::escape(fallback)
            );
            require_match(&src, &pattern, &format!("modal resolves {fallback} via {key}"));
        }
    }
    require_match(
        &src,
        r#"docsTranslateT\("docs-translating", "Translating\.\.\."\)"#,
        "busy label keeps catalog key",
    );
    for literal in [
        ">Translate document<",
        ">Target language",
        ">Cancel</button>",
        ">Translate</button>",
        ">English</option>",
    ] {
        forbid_text(&src, literal, "modal HTML emits no raw user-facing literals");
    }
    require_text(&src, "[\"Portuguese\"", "server-facing Portuguese option value");
    require_text(&src, "[\"English\"", "server-facing English option value");
    let new_keys = [
        "docs-translate-title",
        "docs-translate-target-language",
        "docs-translate-action",
        "docs-translate-review-title",
        "docs-translate-original",
        "docs-translate-proposal",
        "docs-translate-apply",
        "docs-translate-discard",
        "docs-translate-cancelled",
        "docs-translate-ready",
        "docs-translate-stale",
    ];
    for locale in LOCALES {
        let backlog = locale_catalog(locale, "ui-hardcoded-backlog.ftl");
        for key in new_keys {
            require_match(
                &backlog,
                &format!(r"(?m)^{key} = .+$"),
                &format!("{locale} defines {key}"),
            );
        }
        let lang = locale_catalog(locale, "docs-language.ftl");
        require_match(
            &lang,
            r"(?m)^docs-lang-lang-it = .+$",
            &format!("{locale} defines docs-lang-lang-it"),
        );
    }
    require_match(
        &locale_catalog("en", "ui-hardcoded-backlog.ftl"),
        r"(?m)^docs-translate-title = Translate document$",
        "en fallback matches shipped literal",
    );
    contains_all(&src, &["translate-start", "translate-lang", "translate-apply", "translate-discard"], "modal ids");
}
