//! Proves every advertised spelling reaches a parser and a dispatch target.
//!
//! `basic_binding_fixtures.json` is generated from the real registration arrays
//! by `scripts/gen_basic_reference.py`. Each fixture is run through the same
//! syntax transforms `preprocess_basic.rs` uses (the DB and network callbacks
//! are not part of a fixture), compiled by a real `rhai::Engine`, and executed
//! against a test adapter registered with the binding's exact form. A missing
//! binding or a wrong argument count fails here, not in a user's bot.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use super::super::compiler;
use rhai::{Dynamic, Engine};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct BindingFixture {
    name: String,
    kind: String,
    #[serde(default)]
    parts: Vec<String>,
    target: String,
    arity: usize,
    fixture: String,
}

fn fixtures() -> Vec<BindingFixture> {
    serde_json::from_str(include_str!("basic_binding_fixtures.json"))
        .expect("basic_binding_fixtures.json must be valid")
}

fn preprocess(source: &str) -> String {
    // The literal rewrites from `preprocess_basic.rs` (line loop). They are
    // declared there because the runtime syntax is `GROUP_BY`/`FOR_EACH`, not
    // the space spelling the model writes.
    let mut source = source
        .lines()
        .map(|line| {
            line.replace("FOR EACH", "FOR_EACH")
                .replace("EXIT FOR", "EXIT_FOR")
                .replace("GROUP BY", "GROUP_BY")
                .replace("ADD SUGGESTION TOOL", "ADD_SUGGESTION_TOOL")
                .replace("ADD SUGGESTION TEXT", "ADD_SUGGESTION_TEXT")
                .replace("ADD SUGGESTION", "ADD_SUGGESTION")
                .replace("ADD SWITCHER", "ADD_SWITCHER")
        })
        .collect::<Vec<_>>()
        .join("\n");
    source = compiler::syntax_transforms::preprocess_llm_keyword(&source);
    source = compiler::blocks::convert_begin_blocks(&source);
    source = compiler::syntax_transforms::convert_multiword_keywords(&source);
    source = compiler::syntax_transforms::convert_while_wend_syntax(&source);
    source = compiler::syntax_transforms::predeclare_variables(&source);
    source = compiler::syntax_transforms::convert_if_then_syntax(&source);
    source = compiler::syntax_transforms::convert_select_case_syntax(&source);
    compiler::syntax_transforms::convert_keywords_to_lowercase(&source)
}

fn hit(hits: &Arc<AtomicUsize>) -> Dynamic {
    hits.fetch_add(1, Ordering::SeqCst);
    Dynamic::UNIT
}

fn register_adapter(engine: &mut Engine, name: &str, arity: usize, hits: Arc<AtomicUsize>) {
    match arity {
        0 => {
            let h = Arc::clone(&hits);
            engine.register_fn(name, move || hit(&h));
        }
        1 => {
            let h = Arc::clone(&hits);
            engine.register_fn(name, move |_a: Dynamic| hit(&h));
        }
        2 => {
            let h = Arc::clone(&hits);
            engine.register_fn(name, move |_a: Dynamic, _b: Dynamic| hit(&h));
        }
        3 => {
            let h = Arc::clone(&hits);
            engine.register_fn(name, move |_a: Dynamic, _b: Dynamic, _c: Dynamic| hit(&h));
        }
        4 => {
            let h = Arc::clone(&hits);
            engine.register_fn(
                name,
                move |_a: Dynamic, _b: Dynamic, _c: Dynamic, _d: Dynamic| hit(&h),
            );
        }
        5 => {
            let h = Arc::clone(&hits);
            engine.register_fn(
                name,
                move |_a: Dynamic, _b: Dynamic, _c: Dynamic, _d: Dynamic, _e: Dynamic| hit(&h),
            );
        }
        other => panic!("no adapter for arity {other}"),
    }
}

#[test]
fn every_advertised_fixture_reaches_its_adapter() {
    for binding in fixtures() {
        if binding.kind == "directive" || binding.kind == "builtin" {
            continue;
        }
        let mut engine = Engine::new();
        let hits = Arc::new(AtomicUsize::new(0));
        match binding.kind.as_str() {
            "syntax" | "preprocess-alias" => {
                let parts: Vec<&str> = binding.parts.iter().map(String::as_str).collect();
                let h = Arc::clone(&hits);
                engine
                    .register_custom_syntax(parts, false, move |_context, _inputs| {
                        Ok(hit(&h))
                    })
                    .unwrap_or_else(|error| {
                        panic!("{}: adapter rejected the syntax: {error}", binding.name)
                    });
            }
            "function" | "alias" => {
                register_adapter(&mut engine, &binding.target, binding.arity, Arc::clone(&hits));
            }
            other => panic!("{}: unknown binding kind {other}", binding.name),
        }
        let source = preprocess(&binding.fixture);
        let ast = engine
            .compile(&source)
            .unwrap_or_else(|error| panic!("{}: does not compile: {error}\n{source}", binding.name));
        let _ = engine
            .eval_ast::<Dynamic>(&ast)
            .unwrap_or_else(|error| panic!("{}: does not dispatch: {error}\n{source}", binding.name));
        assert!(
            hits.load(Ordering::SeqCst) > 0,
            "{}: compiled but never reached its adapter\n{source}",
            binding.name
        );
    }
}
