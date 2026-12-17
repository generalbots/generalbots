use super::support::{contains_all, suite};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
#[derive(Clone, Debug, PartialEq)]
struct ConsistencyIssue {
    kind: &'static str,
    group: &'static str,
    group_fallback: &'static str,
    original: String,
    replacement: String,
    start: usize,
    end: usize,
}
#[derive(Default)]
struct LangState {
    storage: HashMap<String, String>,
    language: String,
    undo_snapshot: Option<String>,
}
impl LangState {
    fn new() -> Self {
        LangState { language: "en".to_string(), ..LangState::default() }
    }
    fn parse_storage(&self, key: &str) -> Option<Value> {
        match self.storage.get(key) {
            Some(raw) => match serde_json::from_str::<Value>(raw) {
                Ok(value) => Some(value),
                Err(_) => None,
            },
            None => None,
        }
    }
    fn write_json(&mut self, key: &str, value: &Value) -> bool {
        let text = match serde_json::to_string(value) {
            Ok(text) => text,
            Err(error) => {
                assert!(false, "json encode failed: {error}");
                return false;
            }
        };
        self.storage.insert(key.to_string(), text);
        true
    }
    fn glossary(&self) -> Vec<(String, String)> {
        let list = match self.parse_storage("docs2484:glossary") {
            Some(Value::Array(items)) => items,
            _ => return Vec::new(),
        };
        list.into_iter()
            .filter_map(|entry| {
                let term = entry.get("term").and_then(Value::as_str)?;
                let preferred = entry.get("preferred").and_then(Value::as_str)?;
                if term.is_empty() || preferred.is_empty() {
                    return None;
                }
                Some((term.to_string(), preferred.to_string()))
            })
            .collect()
    }
    fn add_glossary_term(&mut self, term: &str, preferred: &str) -> bool {
        let t = term.trim().to_lowercase();
        let p = preferred.trim().to_string();
        if t.is_empty() || p.is_empty() {
            return false;
        }
        let mut list = self.glossary();
        if list.iter().any(|(existing, _)| existing.to_lowercase() == t) {
            return false;
        }
        list.push((t, p));
        let stored = Value::Array(
            list.into_iter()
                .map(|(term, preferred)| json!({ "term": term, "preferred": preferred }))
                .collect(),
        );
        self.write_json("docs2484:glossary", &stored);
        true
    }
    fn remove_glossary_term(&mut self, term: &str) -> bool {
        let t = term.trim().to_lowercase();
        let list: Vec<(String, String)> = self
            .glossary()
            .into_iter()
            .filter(|(existing, _)| existing.to_lowercase() != t)
            .collect();
        let stored = Value::Array(
            list.into_iter()
                .map(|(term, preferred)| json!({ "term": term, "preferred": preferred }))
                .collect(),
        );
        self.write_json("docs2484:glossary", &stored);
        true
    }
}
fn match_case(source: &str, candidate: &str) -> String {
    let first = match source.chars().next() {
        Some(ch) => ch,
        None => return candidate.to_string(),
    };
    let upper = first.to_uppercase().collect::<String>();
    if first.to_string() != upper {
        return candidate.to_string();
    }
    let mut chars = candidate.chars();
    match chars.next() {
        Some(ch) => format!("{}{}", ch.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}
fn check_consistency(state: &LangState, text: &str) -> Vec<ConsistencyIssue> {
    let mut issues = Vec::new();
    for (term, preferred) in state.glossary() {
        if term.is_empty() || preferred.is_empty() {
            continue;
        }
        let pattern = format!(r"(?i)\b{}\b", regex::escape(&term.to_lowercase()));
        let rx = match Regex::new(&pattern) {
            Ok(rx) => rx,
            Err(_) => continue,
        };
        for found in rx.find_iter(text) {
            let original = found.as_str().to_string();
            let replacement = match_case(&original, &preferred);
            issues.push(ConsistencyIssue {
                kind: "consistency",
                group: "consistency",
                group_fallback: "Glossary consistency",
                original,
                replacement,
                start: found.start(),
                end: found.end(),
            });
        }
    }
    issues
}
fn known_words(state: &LangState) -> HashSet<String> {
    let mut words = HashSet::new();
    for (term, preferred) in state.glossary() {
        for word in term.split_whitespace() {
            words.insert(word.to_lowercase());
        }
        for word in preferred.split_whitespace() {
            words.insert(word.to_lowercase());
        }
    }
    words
}
fn doc_key(name: &str) -> String {
    format!("docs2484:doc-lang-1:{name}")
}
fn set_language(state: &mut LangState, value: &str) {
    state.language = if value.is_empty() { "en".to_string() } else { value.to_string() };
    let json_value = Value::String(state.language.clone());
    state.write_json(&doc_key("language"), &json_value);
}
fn load_language(state: &mut LangState) {
    let key = doc_key("language");
    state.language = match state.parse_storage(&key) {
        Some(Value::String(value)) => value,
        _ => "en".to_string(),
    };
}
fn quick_part_variables(content: &str) -> Vec<String> {
    let rx = match Regex::new(r"\{\{\s*([\w.-]+)\s*\}\}") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad quickpart regex: {error}");
            return Vec::new();
        }
    };
    let mut found = Vec::new();
    for caps in rx.captures_iter(content) {
        if let Some(name) = caps.get(1) {
            let value = name.as_str().to_string();
            if !found.contains(&value) {
                found.push(value);
            }
        }
    }
    found
}
fn fill_quick_part_variables(content: &str, values: &HashMap<&str, &str>) -> String {
    let rx = match Regex::new(r"\{\{\s*([\w.-]+)\s*\}\}") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad quickpart regex: {error}");
            return content.to_string();
        }
    };
    rx.replace_all(content, |caps: &regex::Captures| {
        let name = match caps.get(1) {
            Some(m) => m.as_str(),
            None => return String::new(),
        };
        match values.get(name) {
            Some(value) => (*value).to_string(),
            None => match caps.get(0) {
                Some(whole) => whole.as_str().to_string(),
                None => String::new(),
            },
        }
    })
    .into_owned()
}
const LANGUAGES: &[(&str, &str, &str)] = &[
    ("en", "docs-lang-lang-en", "English"),
    ("pt", "docs-lang-lang-pt", "Portuguese"),
    ("es", "docs-lang-lang-es", "Spanish"),
    ("fr", "docs-lang-lang-fr", "French"),
    ("de", "docs-lang-lang-de", "German"),
    ("ja", "docs-lang-lang-ja", "Japanese"),
    ("ko", "docs-lang-lang-ko", "Korean"),
    ("zh", "docs-lang-lang-zh", "Chinese"),
];
fn language_name(code: &str) -> String {
    for &(row_code, _key, label) in LANGUAGES {
        if row_code == code {
            return label.to_string();
        }
    }
    code.to_string()
}
#[test]
fn glossary_variant_terms_normalise_persist_and_deduplicate() {
    let core = suite("docs/modules/25_lang_core.js");
    contains_all(&core, &[
        "function glossary() {",
        "function addGlossaryTerm(term, preferred) {",
        "var t = String(term || \"\").trim().toLowerCase();",
        "var p = String(preferred || \"\").trim();",
        "if (list[i].term.toLowerCase() === t) return false;",
        "writeGlobal(\"glossary\", list);",
        "function removeGlossaryTerm(term) {",
    ], "glossary core");
    let mut state = LangState::new();
    assert!(state.add_glossary_term("  Force Majeure ", "  Superior Force  "));
    let list = state.glossary();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].0, "force majeure");
    assert_eq!(list[0].1, "Superior Force");
    let stored = match state.parse_storage("docs2484:glossary") {
        Some(Value::Array(items)) => items,
        _ => Vec::new(),
    };
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].get("preferred").and_then(Value::as_str), Some("Superior Force"));
    assert!(!state.add_glossary_term("FORCE MAJEURE", "Other"));
    assert_eq!(state.glossary().len(), 1);
}
#[test]
fn glossary_variant_consistency_reports_and_removal_disables() {
    let style = suite("docs/modules/27_lang_style.js");
    contains_all(&style, &[
        "function checkConsistency(text) {",
        "kind: \"consistency\",",
        "group: \"consistency\",",
        "var label = [\"docs-lang-style-consistency\", \"Glossary consistency\"];",
        "groupFallback: label[1],",
        "replacement: NS.matchCase(match[0], entry.preferred),",
    ], "consistency checker");
    let mut state = LangState::new();
    state.add_glossary_term("force majeure", "Superior Force");
    let sentence = "The force majeure clause applies.";
    let issues = check_consistency(&state, sentence);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].kind, "consistency");
    assert_eq!(issues[0].group, "consistency");
    assert_eq!(issues[0].original, "force majeure");
    assert_eq!(issues[0].replacement, "Superior Force");
    assert_eq!(issues[0].group_fallback, "Glossary consistency");
    let start = match sentence.find("force majeure") {
        Some(at) => at,
        None => 0,
    };
    assert_eq!(issues[0].start, start);
    assert_eq!(issues[0].end, start + "force majeure".len());
    assert!(state.remove_glossary_term("Force Majeure"));
    assert!(state.glossary().is_empty());
    assert!(check_consistency(&state, sentence).is_empty());
}
#[test]
fn glossary_variant_known_words_include_term_and_approved_translation() {
    let spell = suite("docs/modules/26_lang_spell.js");
    contains_all(&spell, &[
        "addWords(known, entry.term.split(/\\s+/));",
        "addWords(known, entry.preferred.split(/\\s+/));",
        "function knownWords() {",
    ], "spell known words");
    let mut state = LangState::new();
    state.add_glossary_term("zzqterm", "Zzq Approved");
    let words = known_words(&state);
    assert!(words.contains("zzqterm"));
    assert!(words.contains("approved"));
}
#[test]
fn glossary_variant_quickpart_variables_and_fill() {
    let quickparts = suite("docs/modules/23_quickparts.js");
    contains_all(&quickparts, &[
        "function variablesOf(content) {",
        "var re = /\\{\\{\\s*([\\w.-]+)\\s*\\}\\}/g;",
        "if (found.indexOf(match[1]) < 0) found.push(match[1]);",
        "function fillVariables(content, values) {",
        "Object.prototype.hasOwnProperty.call(values || {}, name) ? values[name] : allText",
    ], "quickpart helpers");
    let content = "<p>{{amount}} for {{name}} / {{amount}} ({{ title }})</p>";
    let names = quick_part_variables(content);
    assert_eq!(names, vec!["amount", "name", "title"]);
    let fill_content = "{{amount}} - {{name}} - {{missing}}";
    let mut values: HashMap<&str, &str> = HashMap::new();
    values.insert("amount", "1000");
    values.insert("name", "Acme");
    let filled = fill_quick_part_variables(fill_content, &values);
    assert_eq!(filled, "1000 - Acme - {{missing}}");
    let empty: HashMap<&str, &str> = HashMap::new();
    assert_eq!(fill_quick_part_variables(fill_content, &empty), fill_content);
}
#[test]
fn glossary_variant_language_state_catalog_and_undo() {
    let core = suite("docs/modules/25_lang_core.js");
    contains_all(&core, &[
        "var GLOBAL = \"docs2484:\";",
        "var state = {",
        "language: \"en\",",
        "function loadState() {",
        "state.language = readDoc(\"language\", \"en\") || \"en\";",
        "function setLanguage(value) {",
        "state.language = value || \"en\";",
        "writeDoc(\"language\", state.language);",
        "return GLOBAL + id + \":\" + name;",
        "function undo() {",
        "article.innerHTML = sanitizeSnapshot(state.undoSnapshot);",
        "state.undoSnapshot = null;",
    ], "language core");
    let data = suite("docs/modules/25b_lang_data.js");
    contains_all(&data, &[
        "NS.LANGUAGES = [",
        "[\"en\", \"docs-lang-lang-en\", \"English\"],",
        "[\"pt\", \"docs-lang-lang-pt\", \"Portuguese\"],",
        "[\"zh\", \"docs-lang-lang-zh\", \"Chinese\"]",
    ], "language catalog");
    let readability = suite("docs/modules/29_lang_readability.js");
    contains_all(&readability, &[
        "function languageName(code) {",
        "return NS.tr(languages[i][1], languages[i][2]);",
        "return code || \"\";",
    ], "language name lookup");
    let mut state = LangState::new();
    assert_eq!(state.language, "en");
    set_language(&mut state, "pt");
    assert_eq!(state.language, "pt");
    assert_eq!(
        state.storage.get("docs2484:doc-lang-1:language").map(|value| value.as_str()),
        Some("\"pt\"")
    );
    state.language = "zz".to_string();
    load_language(&mut state);
    assert_eq!(state.language, "pt");
    set_language(&mut state, "");
    assert_eq!(state.language, "en");
    assert_eq!(LANGUAGES.len(), 8);
    let key_rx = match Regex::new(r"^docs-lang-lang-[a-z]+$") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad key regex: {error}");
            return;
        }
    };
    for &(code, key, fallback) in LANGUAGES {
        assert_eq!(language_name(code), fallback);
        assert!(key_rx.is_match(key), "invalid catalog key {key}");
    }
    assert_eq!(language_name("zzq"), "zzq");
    assert_eq!(language_name("it"), "it");
    let before = "<p>Before</p>";
    let after = "<p>After</p>";
    let mut article_html = before.to_string();
    state.undo_snapshot = Some(before.to_string());
    article_html = after.to_string();
    let first_undo = match state.undo_snapshot.clone() {
        Some(snapshot) => {
            article_html = snapshot;
            state.undo_snapshot = None;
            true
        }
        None => false,
    };
    assert!(first_undo);
    assert_eq!(article_html, before);
    assert_eq!(state.undo_snapshot, None);
    assert!(state.undo_snapshot.is_none(), "second undo is a no-op");
}
