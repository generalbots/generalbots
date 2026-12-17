use super::audit_eval_engine::{evaluate, make_eval_context, CellData, EvalResult};
use super::audit_eval_parse::{parse, slice_js, Ast};
use super::audit_eval_value::{display, numeric, tokenize, truthy, EvalVal};
use super::audit_graph_model::normalize_snapshot;
use super::support::{require_text, suite};
use serde_json::{json, Value};

fn ast_of(source: &str) -> Ast {
    match parse(source).ast {
        Some(ast) => ast,
        None => {
            assert!(false, "expected parse success for {source:?}");
            Ast::default()
        }
    }
}

fn make_book() -> Value {
    json!({
        "name": "audit-book",
        "calculation": {},
        "worksheets": [
            { "name": "Sheet1", "data": {} },
            { "name": "Sheet2", "data": {} }
        ]
    })
}

fn grid_context() -> super::audit_eval_engine::EvalCtx {
    let book = json!({
        "name": "audit-book",
        "calculation": {},
        "worksheets": [
            { "name": "Sheet1", "data": {
                "0,0": { "value": 1, "formula": "" },
                "1,0": { "value": 2, "formula": "" },
                "2,0": { "value": 3, "formula": "" },
                "0,1": { "value": 2, "formula": "" },
                "1,1": { "value": 3, "formula": "" },
                "2,1": { "value": 4, "formula": "" }
            } },
            { "name": "Sheet2", "data": {} }
        ]
    });
    let snapshot = normalize_snapshot(&book, 0, None);
    make_eval_context(&snapshot, 0)
}

fn assert_eval(formula: &str, expected: &str) {
    let result = evaluate(formula, None);
    assert_eq!(result.error, "", "{formula} should evaluate without error");
    assert_eq!(result.value, expected, "{formula} value");
}

#[test]
fn tokenizer_emits_typed_tokens_with_stable_offsets() {
    let result = tokenize("SUM(A1,2)+\"x\"");
    assert!(result.error.is_none(), "tokenizer error: {:?}", result.error);
    let kinds: Vec<&str> = result.tokens.iter().map(|t| t.kind.as_str()).collect();
    assert_eq!(
        kinds,
        vec!["word", "op", "word", "op", "number", "op", "op", "string"]
    );
    let reference = result
        .tokens
        .iter()
        .find(|token| token.value == "A1")
        .map(|token| (token.start, token.end));
    assert_eq!(reference, Some((4, 6)), "reference offsets");
    let last = result.tokens.last();
    assert_eq!(last.map(|token| token.closed), Some(true), "string literal closed");
}

#[test]
fn tokenizer_rejects_unterminated_quoted_sheet_name() {
    let result = tokenize("'Sheet1!A1");
    assert_eq!(result.error.as_deref(), Some("quote"));
}

#[test]
fn parser_honours_precedence_groups_and_unary_ops() {
    let ast = ast_of("1+2*3");
    assert_eq!(ast.kind, "binary");
    assert_eq!(ast.op, "+");
    assert_eq!(ast.right.as_ref().map(|node| node.op.as_str()), Some("*"));
    let grouped = ast_of("(1+2)*3");
    assert_eq!(
        grouped.left.as_ref().map(|node| node.kind.as_str()),
        Some("group")
    );
    assert_eq!(ast_of("-A1").kind, "unary");
}

#[test]
fn parser_models_calls_ranges_and_boolean_literals() {
    let call = ast_of("SUM(A1:B2,TRUE)");
    assert_eq!(call.kind, "call");
    assert_eq!(call.name, "SUM");
    assert_eq!(
        call.args.first().map(|arg| arg.kind.as_str()),
        Some("range")
    );
    assert_eq!(
        call.args.get(1).and_then(|arg| arg.value.clone()),
        Some(EvalVal::Bool(true))
    );
}

#[test]
fn parser_reports_empty_end_paren_and_trailing_syntax_errors() {
    for source in ["", "1+", "(1+2", "1 2"] {
        assert!(parse(source).error.is_some(), "expected parse error for {source:?}");
    }
    assert!(parse("SUM(1,2)").error.is_none(), "well-formed call parses");
}

#[test]
fn display_and_numeric_helpers_are_deterministic() {
    assert_eq!(display(&EvalVal::Num(1.23456789)), "1.234568");
    assert_eq!(display(&EvalVal::Bool(true)), "TRUE");
    assert_eq!(
        display(&EvalVal::Array(vec![EvalVal::Num(1.0), EvalVal::Num(2.0)])),
        "1, 2"
    );
    assert_eq!(display(&EvalVal::Err("#DIV/0!".to_string())), "#DIV/0!");
    assert_eq!(numeric(&EvalVal::Text("1,234".to_string())), Some(1234.0));
    assert_eq!(numeric(&EvalVal::Bool(true)), Some(1.0));
    assert_eq!(numeric(&EvalVal::Text("x".to_string())), None);
    assert!(truthy(&EvalVal::Text("YES".to_string())));
    assert!(!truthy(&EvalVal::Text(String::new())));
}

#[test]
fn arithmetic_and_comparisons_evaluate_over_in_memory_values() {
    assert_eval("=1+2*3", "7");
    assert_eval("=(1+2)*3", "9");
    assert_eval("=7/2", "3.5");
    assert_eval("=2^3", "8");
    assert_eval("=\"a\"&\"b\"", "ab");
    assert_eval("=3>2", "TRUE");
    assert_eq!(evaluate("=1/0", None).error, "#DIV/0!");
}

#[test]
fn supported_function_catalog_evaluates_with_local_semantics() {
    assert_eval("=SUM(1,2,3)", "6");
    assert_eval("=AVERAGE(2,4)", "3");
    assert_eval("=MAX(1,9,3)", "9");
    assert_eval("=MIN(1,9,3)", "1");
    assert_eval("=COUNT(1,\"x\",3)", "2");
    assert_eval("=UPPER(\"ok\")", "OK");
    assert_eval("=ROUND(1.234,2)", "1.23");
    assert_eval("=AND(TRUE,FALSE)", "FALSE");
    assert_eval("=IFERROR(1/0,9)", "9");
    assert_eq!(evaluate("=NOPE(1)", None).error, "#NAME?");
}

#[test]
fn nested_if_sumif_exposes_intermediate_values_with_offsets() {
    let ctx = grid_context();
    let formula = "=IF(SUMIF(A1:A3,\">2\",B1:B3)>5,\"HIGH\",\"LOW\")";
    let stripped = formula.strip_prefix('=').unwrap_or(formula);
    let result = evaluate(formula, Some(&ctx));
    assert_eq!(result.error, "");
    assert_eq!(result.value, "LOW");
    assert!(
        result.steps.len() >= 8,
        "expected at least eight sub-expression steps, got {}",
        result.steps.len()
    );
    let values: Vec<&str> = result.steps.iter().map(|step| step.value.as_str()).collect();
    assert!(values.contains(&"1, 2, 3"), "A1:A3 intermediate range");
    assert!(values.contains(&"4"), "SUMIF intermediate value");
    assert!(values.contains(&"FALSE"), "comparison intermediate");
    for step in &result.steps {
        assert_eq!(
            slice_js(stripped, step.start, step.end),
            step.expr,
            "step offsets address highlighted expression: {}",
            step.expr
        );
    }
    let last = result.steps.last();
    assert_eq!(last.map(|step| step.expr.as_str()), Some(stripped));
}

#[test]
fn if_branch_selection_changes_with_same_formula_shape() {
    let ctx = grid_context();
    let formula = "=IF(SUMIF(A1:A3,\">=2\",B1:B3)>5,\"HIGH\",\"LOW\")";
    let result = evaluate(formula, Some(&ctx));
    assert_eq!(result.value, "HIGH");
    assert!(
        result.steps.iter().any(|step| step.expr.contains("HIGH")),
        "selected branch appears in step trace"
    );
}

#[test]
fn parse_failures_produce_structured_result() {
    let result = evaluate("=1+", None);
    assert_eq!(result.value, "");
    assert_eq!(result.error, "#NAME?");
    assert!(result.parse_error.is_some(), "parseError populated");
    assert!(result.steps.is_empty(), "no steps on parse failure");
}

#[test]
fn bounded_range_evaluation_flags_truncation() {
    let book = make_book();
    let snapshot = normalize_snapshot(&book, 0, None);
    let ctx = make_eval_context(&snapshot, 0);
    let result = evaluate("=SUM(A1:HA100)", Some(&ctx));
    assert!(result.truncated, "range over MAX_RANGE must be bounded");
}

#[test]
fn make_eval_context_resolves_local_and_cross_sheet_without_mutation() {
    let book = json!({
        "name": "audit-book",
        "calculation": {},
        "worksheets": [
            { "name": "Sheet1", "data": { "0,0": { "value": 3, "formula": "" } } },
            { "name": "Sheet2", "data": { "1,2": { "value": 8, "formula": "" } } }
        ]
    });
    let snapshot = normalize_snapshot(&book, 0, None);
    let before = snapshot.to_string();
    let ctx = make_eval_context(&snapshot, 0);
    assert_eq!(
        ctx.resolve("", 0, 0),
        Some(CellData {
            value: EvalVal::Num(3.0),
            formula: String::new()
        })
    );
    assert_eq!(
        ctx.resolve("Sheet2", 1, 2),
        Some(CellData {
            value: EvalVal::Num(8.0),
            formula: String::new()
        })
    );
    assert!(ctx.resolve("Missing", 0, 0).is_none());
    assert_eq!(snapshot.to_string(), before, "context resolution is read-only");
}

#[test]
fn formula_cells_without_cached_value_are_evaluated_recursively() {
    let book = json!({
        "name": "audit-book",
        "calculation": {},
        "worksheets": [
            { "name": "Sheet1", "data": { "0,0": { "value": "", "formula": "=2+3" } } },
            { "name": "Sheet2", "data": {} }
        ]
    });
    let snapshot = normalize_snapshot(&book, 0, None);
    let ctx = make_eval_context(&snapshot, 0);
    let result = evaluate("=A1", Some(&ctx));
    assert_eq!(result.value, "5", "nested formula result");
}

#[test]
fn circular_reference_returns_value_instead_of_hanging() {
    let book = json!({
        "name": "audit-book",
        "calculation": {},
        "worksheets": [
            { "name": "Sheet1", "data": {
                "0,0": { "value": "", "formula": "=B1" },
                "0,1": { "value": "", "formula": "=A1" }
            } },
            { "name": "Sheet2", "data": {} }
        ]
    });
    let snapshot = normalize_snapshot(&book, 0, None);
    let ctx = make_eval_context(&snapshot, 0);
    let result = evaluate("=A1", Some(&ctx));
    assert_eq!(result.error, "", "visiting guard prevents recursion failure");
    assert_eq!(result.value, "0");
    assert!(!result.steps.is_empty(), "evaluation produced a trace");
}

#[test]
fn known_bug_error_literals_are_rejected_by_tokenizer() {
    assert_eq!(parse("#DIV/0!").error.as_deref(), Some("token"));
    let result: EvalResult = evaluate("#DIV/0!", None);
    assert_eq!(result.parse_error.as_deref(), Some("token"));
    let source = suite("sheet/js/modules-sheet-advanced/26_audit_eval.js");
    require_text(&source, "upper === \"#N/A\"", "dead parser branch still shipped");
}

#[test]
fn known_bug_nested_formula_step_offsets_use_unstripped_source() {
    let book = json!({
        "name": "audit-book",
        "calculation": {},
        "worksheets": [
            { "name": "Sheet1", "data": { "0,0": { "value": "", "formula": "=2+3" } } },
            { "name": "Sheet2", "data": {} }
        ]
    });
    let snapshot = normalize_snapshot(&book, 0, None);
    let ctx = make_eval_context(&snapshot, 0);
    let result = evaluate("=A1", Some(&ctx));
    let nested: Vec<_> = result
        .steps
        .iter()
        .filter(|step| step.depth > 1)
        .collect();
    assert!(!nested.is_empty(), "nested steps exist");
    let misaligned = nested
        .iter()
        .filter(|step| slice_js("A1", step.start, step.end) != step.expr)
        .count();
    assert!(
        misaligned > 0,
        "characterize defect: nested offsets do not address top-level source"
    );
}
