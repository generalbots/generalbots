//! Port of `botui/ui/suite/tests/webtest-docs-model/11_invariants.js` (#2423).

use super::docs_model_core::*;
use super::support::{captures, forbid_match, read_repo, regex_is_match, require_text, suite};
use regex::escape;
use std::collections::BTreeSet;

fn pick_idx(next: &mut dyn FnMut() -> f64, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let value = (next() * len as f64).floor() as usize;
    if value >= len { len - 1 } else { value }
}

fn sources() -> Vec<(&'static str, String)> {
    MODEL_MODULES.iter().map(|rel| (*rel, suite(rel))).collect()
}

#[test]
fn model_20_runtime_fuzz_two_hundred_deterministic_ops_keep_schema_valid() {
    let mut model = Model::new();
    let mut seed: i64 = 2423;
    let mut next = || {
        seed = (seed.wrapping_mul(1103515245).wrapping_add(12345)) & 0x7fffffff;
        seed as f64 / 0x7fffffff as f64
    };
    for index in 0..200usize {
        let doc = model.get_doc();
        let block = if doc.blocks.is_empty() {
            None
        } else {
            let at = pick_idx(&mut next, doc.blocks.len());
            Some(doc.blocks[at].clone())
        };
        let span = match &block {
            Some(item) if !item.spans.is_empty() => {
                let at = pick_idx(&mut next, item.spans.len());
                Some(item.spans[at].clone())
            }
            _ => None,
        };
        let kind = index % 7;
        if kind == 0 {
            let after = block.as_ref().map(|item| item.id.clone());
            let new_block = model.create_block("paragraph", &format!("fuzz {index}"), &format!("b-fuzz-{index}"));
            model.insert(after.as_deref(), new_block, "Fuzzer");
        } else if kind == 1 && span.is_some() {
            if let Some(item) = span {
                let mark_kind = if next() < 0.5 { "bold" } else { "italic" };
                let use_format = next() < 0.5;
                if use_format {
                    model.format(vec![item.id.clone()], Mark::new(mark_kind), "Fuzzer");
                } else {
                    model.unformat(vec![item.id.clone()], Mark::new(mark_kind), "Fuzzer");
                }
            }
        } else if kind == 2 && block.is_some() {
            if let Some(item) = block.as_ref() {
                let before = if doc.blocks.is_empty() {
                    None
                } else {
                    let at = pick_idx(&mut next, doc.blocks.len());
                    Some(doc.blocks[at].id.clone())
                };
                model.move_block(&item.id, before.as_deref(), "Fuzzer");
            }
        } else if kind == 3 && block.is_some() {
            if let Some(item) = block.as_ref() {
                let text = format!("note {index}");
                let id = format!("c-fuzz-{index}");
                let comment = model.create_comment(&item.id, &text, "Fuzzer", &id);
                model.comment(comment, "Fuzzer");
            }
        } else if kind == 4 && !doc.comments.is_empty() {
            let at = pick_idx(&mut next, doc.comments.len());
            let id = doc.comments[at].id.clone();
            model.uncomment(&id, "Fuzzer");
        } else if kind == 5 && block.is_some() {
            if let Some(item) = block.as_ref() {
                let replacement =
                    model.create_block("paragraph", &format!("replaced {index}"), &format!("b-rep-{index}"));
                model.replace(&item.id, replacement, "Fuzzer");
            }
        } else {
            let table = model.create_block("table", "", &format!("b-tbl-{index}"));
            model.insert(None, table, "Fuzzer");
        }
        let (ok, errors) = model.validate_doc(&model.get_doc());
        assert!(ok, "fuzz step {index} produced {errors:?}");
    }
    assert_eq!(model.history().len(), 200);
}

#[test]
fn model_21_runtime_inverse_preview_is_pure_probe_of_pre_op_document() {
    let mut model = Model::new();
    model.state.doc.blocks[0].spans[0].text = "before".to_string();
    let root_id = model.state.doc.blocks[0].id.clone();
    let new_block = model.create_block("paragraph", "after", "b-probe");
    let doc = model.get_doc();
    let probe = match model.preview_replace_inverse(&doc, &root_id, &new_block.id) {
        Some(value) => value,
        None => {
            assert!(false, "expected replace inverse preview");
            return;
        }
    };
    assert_eq!(probe.kind_name(), "replace");
    let restored = match &probe {
        Command::Replace { block, .. } => block,
        _ => {
            assert!(false, "expected replace command");
            return;
        }
    };
    assert_eq!(restored.id, root_id);
    assert_eq!(plain_text(restored), "before");
    let current = match find_block(&model.get_doc(), &root_id) {
        Some(value) => value.clone(),
        None => {
            assert!(false, "root block missing");
            return;
        }
    };
    assert_eq!(plain_text(&current), "before");
    assert_eq!(model.state.ops.len(), 0);
}

#[test]
fn model_22_static_source_all_seven_modules_exist_and_bind_docs_model() {
    let src = sources();
    assert_eq!(src.len(), 7);
    for (rel, text) in src {
        assert!(!text.trim().is_empty(), "{rel} must not be empty");
        require_text(&text, "window.DocsModel", rel);
    }
    let state = suite("docs/modules/68_model_state.js");
    require_text(&state, "NS.PREFIX = PREFIX", "storage prefix exported");
    let init = suite("docs/modules/74_model_init.js");
    require_text(&init, "DOMContentLoaded", "boot handles loading state");
}

#[test]
fn model_23_static_source_modules_write_no_innerhtml_and_call_no_native_dialogs() {
    let forbidden = r"\.innerHTML\b|outerHTML|insertAdjacentHTML|document\.write|\b(?:alert|confirm|prompt)\s*\(";
    for (rel, text) in sources() {
        forbid_match(&text, forbidden, rel);
    }
    let dialog = suite("docs/modules/72_model_dialog.js");
    require_text(&dialog, "role\", \"dialog", "dialog role set via setAttribute");
    let inspector = suite("docs/modules/73_model_inspector.js");
    require_text(&inspector, "textContent", "inspector uses textContent");
}

#[test]
fn model_24_static_source_dispatch_is_only_exported_document_write_path() {
    let ops = suite("docs/modules/70_model_ops.js");
    require_text(&ops, "NS.dispatch = dispatch", "dispatch exported");
    require_text(&ops, "NS.applyOpInternal = apply", "single reducer exported for inverses");
    require_text(&ops, "NS.undo = undo", "undo exported");
    require_text(&ops, "NS.redo = redo", "redo exported");
    for name in ["71_model_projections.js", "72_model_dialog.js", "73_model_inspector.js", "74_model_init.js"] {
        let source = suite(&format!("docs/modules/{name}"));
        assert!(!source.contains("NS.state.doc ="), "{name} never writes the document directly");
    }
    assert!(!ops.contains("NS.state.doc ="), "ops module never replaces the document directly");
}

#[test]
fn model_25_static_source_backend_and_scale_work_is_declared_deferred() {
    let all = sources()
        .into_iter()
        .map(|(_, text)| text)
        .collect::<Vec<_>>()
        .join("\n");
    for token in ["DOCX/ODT", "server validation", "HTML migration", "100k-word", "co-editing"] {
        require_text(&all, token, "deferred scope token");
    }
    let inspector = suite("docs/modules/73_model_inspector.js");
    require_text(&inspector, "docs-model-deferred", "deferred-copy label is a catalog key");
}

#[test]
fn model_26_static_i18n_every_docs_model_key_exists_in_all_catalogs() {
    let dialog = suite("docs/modules/72_model_dialog.js");
    let inspector = suite("docs/modules/73_model_inspector.js");
    let ui = format!("{dialog}{inspector}");
    let mut keys: BTreeSet<String> = BTreeSet::new();
    for row in captures(&ui, r#"["'](docs-model-[a-z-]+)["']"#) {
        if let Some(key) = row.get(1) {
            keys.insert(key.clone());
        }
    }
    assert!(keys.len() >= 30, "inspector/dialog reference catalog keys: {}", keys.len());
    let locales = ["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    for key in &keys {
        assert!(!key.contains("auto-"), "no machine-generated keys");
        if key == "docs-model-status" {
            continue;
        }
        for locale in locales {
            let text = read_repo(&format!("botlib/locales/{locale}/docs-model.ftl"));
            let pattern = format!(r"(?m)^{}\s*=", escape(key));
            assert!(regex_is_match(&text, &pattern), "{locale} missing {key}");
        }
    }
    assert_eq!(locales.len(), 8);
}
