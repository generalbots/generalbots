//! Port of `botui/ui/suite/tests/webtest-docs-lang/10_lang.js` (#2484).
//!
//! The JavaScript suite loads the shipped language modules into a stub DOM.
//! This port checks the shipped module contracts and exercises the same pure
//! helpers in a Rust model (tokenizer, edit distance, spelling, thesaurus,
//! autoformat, readability and catalog lookup).

use super::docs_lang_data::*;
use super::docs_lang_model::*;
use super::support::{require_match, require_text, suite};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const SOURCES: &[&str] = &[
    "docs/modules/25_lang_core.js",
    "docs/modules/25b_lang_data.js",
    "docs/modules/26_lang_spell.js",
    "docs/modules/28_lang_thesaurus.js",
    "docs/modules/29_lang_readability.js",
];

#[test]
fn lang_01_shipped_modules_export_pure_helpers() {
    let exports = [
        ("docs/modules/26_lang_spell.js", "NS.wordTokens = wordTokens;"),
        ("docs/modules/26_lang_spell.js", "NS.editDistance = distance;"),
        ("docs/modules/26_lang_spell.js", "NS.matchCase = matchCase;"),
        ("docs/modules/26_lang_spell.js", "NS.suggestionsFor = suggestionsFor;"),
        ("docs/modules/26_lang_spell.js", "NS.checkSpelling = checkSpelling;"),
        ("docs/modules/28_lang_thesaurus.js", "NS.thesaurusLookup = lookup;"),
        ("docs/modules/28_lang_thesaurus.js", "NS.autoformatText = autoformatText;"),
        ("docs/modules/29_lang_readability.js", "NS.countSyllables = countSyllables;"),
        ("docs/modules/29_lang_readability.js", "NS.sentenceParts = sentenceParts;"),
        ("docs/modules/29_lang_readability.js", "NS.roundMetric = round;"),
        ("docs/modules/29_lang_readability.js", "NS.buildReport = buildReport;"),
        ("docs/modules/29_lang_readability.js", "NS.languageName = languageName;"),
    ];
    for (file, needle) in exports {
        require_text(&suite(file), needle, "language helper export");
    }
    let data = suite("docs/modules/25b_lang_data.js");
    require_text(&data, "NS.LANGUAGES = [", "LANGUAGES catalog exported");
    require_text(&data, "NS.BASE_WORDS = CORE;", "CORE dictionary exported");
    require_text(&data, "NS.THESAURUS = {", "THESAURUS exported");
    require_text(&data, "NS.DOMAIN_TERMS = {", "DOMAIN_TERMS exported");
}

#[test]
fn lang_02_word_tokens_split_and_keep_exact_offsets() {
    let source = suite("docs/modules/26_lang_spell.js");
    require_text(&source, r"var pattern = /[A-Za-zÀ-ÖØ-öø-ÿ][A-Za-zÀ-ÖØ-öø-ÿ'’-]*/g;", "token pattern");
    let text = "alpha, beta.";
    let tokens = word_tokens(text);
    assert_eq!(tokens.len(), 2);
    assert_eq!(tokens[0], Token { word: "alpha".into(), start: 0, end: 5 });
    assert_eq!(tokens[1], Token { word: "beta".into(), start: 7, end: 11 });
    for token in &tokens {
        assert_eq!(&text[token.start..token.end], token.word);
    }
}

#[test]
fn lang_03_word_tokens_keep_accents_and_intra_word_marks() {
    let words: Vec<String> = word_tokens("Café São state-of-the-art don't")
        .into_iter()
        .map(|token| token.word)
        .collect();
    assert_eq!(words.join("|"), "Café|São|state-of-the-art|don't");
}

#[test]
fn lang_04_edit_distance_is_symmetric_and_counts_substitutions() {
    assert_eq!(edit_distance("kitten", "kitten"), 0);
    assert_eq!(edit_distance("cat", "cut"), 1);
    assert_eq!(edit_distance("cat", "cut"), edit_distance("cut", "cat"));
    assert_eq!(edit_distance("kitten", "sitting"), 3);
    assert_eq!(edit_distance("", "abc"), 3);
}

#[test]
fn lang_05_edit_distance_is_case_insensitive() {
    assert_eq!(edit_distance("Cat", "cat"), 0);
}

#[test]
fn lang_06_match_case_preserves_identity_casing() {
    for word in ["mac", "Mac", "MAC"] {
        assert_eq!(match_case(word, word), word);
    }
}

#[test]
fn lang_07_match_case_capitalizes_only_capitalized_source() {
    assert_eq!(match_case("Mac", "word"), "Word");
    assert_eq!(match_case("word", "word"), "word");
}

#[test]
fn lang_08_suggestions_rank_by_distance_within_limit() {
    let known = vec!["apples".to_string(), "appel".to_string(), "zebra".to_string()];
    let got = suggestions_for("apple", &known, 2);
    assert_eq!(got.len(), 2);
    assert_eq!(got[0], "apples");
    assert_eq!(got[1], "appel");
}

#[test]
fn lang_09_suggestions_exclude_exact_word_and_honour_limit() {
    let known: Vec<String> = ["cat", "cot", "cut", "car", "cap", "can"]
        .iter().map(|word| word.to_string()).collect();
    let got = suggestions_for("cat", &known, 2);
    assert_eq!(got.len(), 2);
    assert!(!got.contains(&"cat".to_string()));
}

#[test]
fn lang_10_check_spelling_flags_unknown_with_ranges_and_fields() {
    let source = suite("docs/modules/26_lang_spell.js");
    require_text(&source, "kind: \"spelling\",", "spelling kind");
    require_text(&source, "group: \"spelling\",", "spelling group");
    require_text(&source, "replacement: suggestions.length ? suggestions[0] : null,", "replacement slot");
    let base = parse_core_words(&suite("docs/modules/25b_lang_data.js"));
    let known: BTreeSet<String> = base.iter().cloned().collect();
    let known: Vec<String> = known
        .iter()
        .filter(|word| {
            let rx = match Regex::new(r"^[a-z]{3,}$") { Ok(rx) => rx, Err(_) => return false };
            rx.is_match(word)
        })
        .cloned()
        .collect();
    let unknown = "zzqxwv";
    let text = format!("{} {} {} {}", known[0], known[1], unknown, known[2]);
    let start = match text.find(unknown) {
        Some(value) => value,
        None => {
            assert!(false, "fixture text lacks unknown word");
            return;
        }
    };
    let issues = check_spelling(&text, &known_set(&base, &BTreeMap::new(), &BTreeMap::new(), &[]), &BTreeSet::new());
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].kind, "spelling");
    assert_eq!(issues[0].group, "spelling");
    assert_eq!(issues[0].original, unknown);
    assert_eq!(issues[0].start, start);
    assert_eq!(issues[0].end, start + unknown.len());
    assert_eq!(issues[0].replacement, issues[0].suggestions.first().cloned());
}

#[test]
fn lang_11_check_spelling_accepts_core_dictionary_words() {
    let base = parse_core_words(&suite("docs/modules/25b_lang_data.js"));
    assert!(base.len() > 8);
    let known = known_set(&base, &BTreeMap::new(), &BTreeMap::new(), &[]);
    let text = base[..8].join(" ");
    assert_eq!(check_spelling(&text, &known, &BTreeSet::new()).len(), 0);
}

#[test]
fn lang_12_check_spelling_honours_domain_dictionary_state() {
    let data = suite("docs/modules/25b_lang_data.js");
    let domains = parse_domain_terms(&data);
    let legal = match domains.get("legal").and_then(|terms| terms.first()) {
        Some(term) => term.clone(),
        None => {
            assert!(false, "legal domain terms missing");
            return;
        }
    };
    require_text(&suite("docs/modules/26_lang_spell.js"), "if (NS.state.domains[domain]) addWords(known, NS.DOMAIN_TERMS[domain]);", "domain dictionary state");
    let base = parse_core_words(&data);
    let mut enabled = BTreeMap::new();
    enabled.insert("legal".to_string(), false);
    let known = known_set(&base, &domains, &enabled, &[]);
    assert_eq!(check_spelling(&legal, &known, &BTreeSet::new()).len(), 1);
    enabled.insert("legal".to_string(), true);
    let known = known_set(&base, &domains, &enabled, &[]);
    assert_eq!(check_spelling(&legal, &known, &BTreeSet::new()).len(), 0);
}

#[test]
fn lang_13_check_spelling_honours_ignored_once_state() {
    let base = parse_core_words(&suite("docs/modules/25b_lang_data.js"));
    let known = known_set(&base, &BTreeMap::new(), &BTreeMap::new(), &[]);
    let word = "zzqonce";
    assert_eq!(check_spelling(word, &known, &BTreeSet::new()).len(), 1);
    let mut ignored = BTreeSet::new();
    ignored.insert(word.to_string());
    assert_eq!(check_spelling(word, &known, &ignored).len(), 0);
}

#[test]
fn lang_14_ignore_all_persists_custom_word_and_clears_issues() {
    let spell_source = suite("docs/modules/26_lang_spell.js");
    require_text(&spell_source, "NS.state.ignoredAllCache.push(clean);", "ignore-all cache update");
    require_text(&spell_source, "NS.addCustomWord(clean);", "ignore-all persists custom word");
    require_text(&spell_source, "NS.state.suggestions = (NS.state.suggestions || []).filter(", "ignore-all clears suggestions");
    let base = parse_core_words(&suite("docs/modules/25b_lang_data.js"));
    let word = "zzqall";
    let known = known_set(&base, &BTreeMap::new(), &BTreeMap::new(), &[]);
    let issues = check_spelling(word, &known, &BTreeSet::new());
    assert_eq!(issues.len(), 1);
    let mut cache: Vec<String> = Vec::new();
    let mut stored: BTreeMap<String, String> = BTreeMap::new();
    cache.push(word.to_string());
    let serialized = match serde_json::to_string(&cache) { Ok(value) => value, Err(_) => String::new() };
    stored.insert("docs2484:custom-words".to_string(), serialized);
    let known_after = known_set(&base, &BTreeMap::new(), &BTreeMap::new(), &cache);
    assert_eq!(check_spelling(word, &known_after, &BTreeSet::new()).len(), 0);
    let raw = match stored.get("docs2484:custom-words") { Some(value) => value.clone(), None => String::new() };
    let parsed: Value = match serde_json::from_str(&raw) { Ok(value) => value, Err(_) => json!(null) };
    match parsed {
        Value::Array(items) => assert!(items.contains(&json!(word))),
        _ => assert!(false, "custom words must persist as a JSON array"),
    }
}

#[test]
fn lang_15_thesaurus_lookup_returns_synonyms_and_defensive_copy() {
    let data = suite("docs/modules/25b_lang_data.js");
    require_match(&data, r#"NS\.THESAURUS = \{\s*"help": \["#, "thesaurus first key");
    let thesaurus = parse_thesaurus(&data);
    let key = "help".to_string();
    let source = suite("docs/modules/28_lang_thesaurus.js");
    require_text(&source, "return (table[clean] || []).slice();", "lookup returns a defensive copy");
    let expected = match thesaurus.get(&key) { Some(values) => values.clone(), None => Vec::new() };
    let mut synonyms = thesaurus_lookup(&format!("  {}  ", key.to_uppercase()), &thesaurus);
    assert_eq!(synonyms.len(), expected.len());
    assert_eq!(synonyms[0], expected[0]);
    synonyms.push("zzqsentinel".to_string());
    assert!(!matches!(
        thesaurus.get(&key).map(|values| values.contains(&"zzqsentinel".to_string())),
        Some(true)
    ));
}

#[test]
fn lang_16_thesaurus_lookup_returns_empty_for_unknown_or_blank() {
    let thesaurus = parse_thesaurus(&suite("docs/modules/25b_lang_data.js"));
    assert!(thesaurus_lookup("zzqunknown", &thesaurus).is_empty());
    assert!(thesaurus_lookup("", &thesaurus).is_empty());
}

#[test]
fn lang_17_thesaurus_set_results_applies_source_casing() {
    let source = suite("docs/modules/28_lang_thesaurus.js");
    require_text(&source, "NS.state.thesaurus = alternatives.map(function (candidate) {", "state stores thesaurus results");
    let thesaurus = parse_thesaurus(&suite("docs/modules/25b_lang_data.js"));
    let result = thesaurus_set_results("Help", &thesaurus);
    assert!(!result.is_empty());
    assert_eq!(result[0].chars().next(), result[0].chars().next().and_then(|c| c.to_uppercase().next()));
    assert_eq!(thesaurus_set_results("Help", &thesaurus), result);
}

#[test]
fn lang_18_autoformat_converts_quotes_and_double_hyphen() {
    let source = "He said \"hello\" -- then left.";
    let result = autoformat_text(source, true);
    assert_eq!(result.text, "He said \u{201C}hello\u{201D} \u{2014} then left.");
    assert_eq!(result.changes.len(), 3);
    let chars: Vec<char> = source.chars().collect();
    for change in &result.changes {
        let original: String = chars[change.start..change.end].iter().collect();
        assert!(original == "\"" || original == "--");
    }
}

#[test]
fn lang_19_autoformat_converts_apostrophes_and_list_markers() {
    let result = autoformat_text("don't\n- item", true);
    assert_eq!(result.text, "don\u{2019}t\n\u{2022} item");
    assert_eq!(result.changes.len(), 2);
    require_text(&suite("docs/modules/28_lang_thesaurus.js"), "ch === \"*\"", "list marker branch");
}

#[test]
fn lang_20_autoformat_leaves_correct_text_untouched() {
    let source = "He said \u{201C}hello\u{201D} \u{2014} then left.";
    let result = autoformat_text(source, true);
    assert!(result.changes.is_empty());
    assert_eq!(result.text, source);
}

#[test]
fn lang_21_count_syllables_handles_empty_and_simple_words() {
    for (word, expected) in [("", 0), ("cat", 1), ("machine", 2), ("education", 4)] {
        assert_eq!(count_syllables(word), expected);
    }
}

#[test]
fn lang_22_sentence_parts_split_on_terminal_punctuation() {
    assert_eq!(sentence_parts("One. Two! Three? Four.").join("|"), "One|Two|Three|Four");
    assert!(sentence_parts("   ").is_empty());
}

#[test]
fn lang_23_round_metric_rounds_deterministically() {
    assert_eq!(round_metric(1.23456, 2), 1.23);
    assert_eq!(round_metric(2.0, 0), 2.0);
}

#[test]
fn lang_24_build_report_returns_deterministic_flesch_fields() {
    let report = build_report("cat sat. dog ran.", "en", 2);
    assert_eq!((report.words, report.sentences, report.syllables), (4, 2, 4));
    assert_eq!(report.average_sentence, 2.0);
    assert_eq!(report.flesch, Some(120.2));
    assert_eq!(report.language, "en");
    assert_eq!(report.issues, 2);
    let empty = build_report("", "en", 0);
    assert_eq!(empty.words, 0);
    assert_eq!(empty.flesch, None);
}

#[test]
fn lang_25_language_name_maps_catalog_and_echoes_unknown() {
    let catalog = parse_languages(&suite("docs/modules/25b_lang_data.js"));
    for (code, _key, label) in &catalog {
        assert_eq!(language_name(&catalog, code), *label);
    }
    assert_eq!(language_name(&catalog, "zzq"), "zzq");
}

#[test]
fn lang_26_catalog_has_eight_languages_and_domain_lists() {
    let data = suite("docs/modules/25b_lang_data.js");
    let catalog = parse_languages(&data);
    assert_eq!(catalog.len(), 8);
    let mut seen = BTreeSet::new();
    let key_rx = match Regex::new(r"^docs-lang-lang-[a-z]+$") { Ok(rx) => rx, Err(_) => return };
    for (code, key, label) in &catalog {
        assert!(!code.is_empty());
        assert!(seen.insert(code.clone()), "duplicate language code {code}");
        assert!(key_rx.is_match(key), "bad catalog key {key}");
        assert!(!label.is_empty());
    }
    let domains = parse_domain_terms(&data);
    for domain in ["legal", "medical", "financial", "public"] {
        assert!(
            matches!(domains.get(domain).map(|terms| !terms.is_empty()), Some(true)),
            "{domain} domain list"
        );
    }
}

#[test]
fn lang_27_language_modules_have_no_network_or_cdn_references() {
    let fetch_rx = match Regex::new(r"\bfetch\s*\(") { Ok(rx) => rx, Err(_) => return };
    let url_rx = match Regex::new(r"https?://") { Ok(rx) => rx, Err(_) => return };
    for rel in SOURCES {
        let src = suite(rel);
        assert!(!fetch_rx.is_match(&src), "{rel} must not call fetch");
        assert!(!src.contains("XMLHttpRequest"), "{rel} must not use XMLHttpRequest");
        assert!(!src.contains("WebSocket"), "{rel} must not use WebSocket");
        assert!(!url_rx.is_match(&src), "{rel} must not embed a remote URL");
    }
}

#[test]
fn lang_28_autoformat_source_never_mutates_article() {
    let src = suite("docs/modules/28_lang_thesaurus.js");
    let start = match src.find("function autoformatText") { Some(value) => value, None => 0 };
    let end = match src[start..].find("NS.autoformatText") { Some(value) => start + value, None => 0 };
    assert!(src.contains("function autoformatText") && end > start);
    let body = &src[start..end];
    for symbol in ["getArticle", "innerHTML", "replaceRange", "applyChange"] {
        assert!(!body.contains(symbol), "autoformatText must not reference {symbol}");
    }
}

#[test]
fn lang_29_target_modules_are_iifes_bound_to_docs_lang() {
    let bind_rx = match Regex::new(r"var NS = window\.DocsLang") { Ok(rx) => rx, Err(_) => return };
    for rel in &SOURCES[1..] {
        let src = suite(rel);
        assert!(src.contains("(function () {"), "{rel} must be an IIFE");
        assert!(bind_rx.is_match(&src), "{rel} must bind to window.DocsLang");
    }
}

#[test]
fn lang_30_word_tokens_exclude_multiplication_and_division_symbols() {
    let words: Vec<String> = word_tokens("a×b÷c").into_iter().map(|token| token.word).collect();
    assert_eq!(words.join("|"), "a|b|c");
    let accents: Vec<String> = word_tokens("Café São").into_iter().map(|token| token.word).collect();
    assert_eq!(accents.join("|"), "Café|São");
}

#[test]
fn lang_31_comma_spacing_never_rewrites_thousands_separator() {
    let data = suite("docs/modules/25b_lang_data.js");
    require_text(&data, r#"pattern: /,([^\d\s])/g, replacement: ", $1""#, "comma spacing rule");
    let style = suite("docs/modules/27_lang_style.js");
    require_text(&style, "function checkStyle(text) {", "style checker present");
    require_text(&style, "NS.checkStyle = checkStyle;", "style checker exported");
    assert!(comma_spacing_issues("Cost is 1,000 dollars.").is_empty());
    let prose = comma_spacing_issues("hello,world");
    assert_eq!(prose.len(), 1);
    assert_eq!(prose[0].2, ", w");
}
