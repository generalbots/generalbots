//! Offline QuickJS regressions for the browser rule resolver/renderer (#4262).
//!
//! Executes the shipped sheet modules against a synthetic County Ranking
//! worksheet: five validation dropdowns, G5→G9 IF switching, scoped collision,
//! quoted literal and broken-name controls, plus formula conditional formats
//! with priorities 2/3/18, dxf styles, relative rows and stop-if-true.

use rquickjs::{Context, Runtime};

const PARSER_JS: &str = include_str!("../../../../../botui/ui/suite/sheet/js/modules-sheet-advanced/07b_rule_formula_parse.js"
);
const FORMULA_JS: &str = include_str!("../../../../../botui/ui/suite/sheet/js/modules-sheet-advanced/07b_rule_formula.js"
);
const RENDER_JS: &str = include_str!("../../../../../botui/ui/suite/sheet/js/modules-sheet-advanced/07_conditional_render.js"
);

const HARNESS_JS: &str = r#"
var window = globalThis;
window.setTimeout = function () { return 0; };
window.sessionStorage = { getItem: function () { return "0"; } };
window.SheetCore = {
  wsIndex: function () { return 0; },
  getGrid: function () { return null; }
};
globalThis.__checks = 0;
function check(condition, message) {
  if (!condition) throw new Error("check failed: " + message);
  globalThis.__checks += 1;
}
"#;

fn run_scenario(scenario: &str) -> String {
    let runtime = Runtime::new().expect("quickjs runtime");
    runtime.set_memory_limit(64 * 1024 * 1024);
    let context = Context::full(&runtime).expect("quickjs context");
    let script = format!(
        "try {{ (function () {{\n{scenario}\n}})(); globalThis.__RESULT__ = 'OK:' + globalThis.__checks; }} catch (error) {{ globalThis.__RESULT__ = 'FAIL:' + (error && error.stack ? error.stack : String(error)); }}"
    );
    context
        .with(|ctx| -> Result<(), String> {
            ctx.eval::<(), _>(HARNESS_JS)
                .map_err(|error| format!("load harness: {error}"))?;
            ctx.eval::<(), _>(PARSER_JS)
                .map_err(|error| format!("load parser: {error}"))?;
            ctx.eval::<(), _>(FORMULA_JS)
                .map_err(|error| format!("load formula: {error}"))?;
            ctx.eval::<(), _>(RENDER_JS)
                .map_err(|error| format!("load render: {error}"))?;
            ctx.eval::<(), _>(script.as_str())
                .map_err(|error| format!("load scenario: {error}"))?;
            Ok(())
        })
        .expect("quickjs setup");
    context
        .with(|ctx| ctx.eval::<String, _>("globalThis.__RESULT__ || ''"))
        .expect("read scenario result")
}

#[test]
fn browser_resolver_handles_five_county_ranking_dropdowns_and_controls() {
    let result = run_scenario(
        r##"
        var ws1 = { name: "County Ranking", data: { "4,6": { value: "StateCol" } }, tables: [] };
        var data2 = {
            "1,0": { value: "CA" }, "1,1": { value: "x" },
            "2,0": { value: "NY" }, "2,1": { value: "x" },
            "3,0": { value: "TX" }, "3,1": { value: "x" },
            "1,2": { value: "2024" }, "1,3": { value: "y" },
            "2,2": { value: "2025" }, "2,3": { value: "y" },
            "3,2": { value: "2026" }, "3,3": { value: "y" },
            "1,24": { value: "StateCol" }, "2,24": { value: "YearCol" }
        };
        for (var row = 3; row <= 16; row++) {
            var n = row - 2;
            data2[(row - 1) + ",9"] = { value: "Measure" + (n < 10 ? "0" : "") + n };
        }
        var ws2 = {
            name: "xdropdown",
            data: data2,
            tables: [
                { name: "Table_Query_from_RDS310", start_row: 0, start_col: 0, end_row: 3, end_col: 1,
                  has_header_row: true, columns: ["STATE", "Note"] },
                { name: "Table_Query_from_RDS_6", start_row: 0, start_col: 2, end_row: 3, end_col: 3,
                  has_header_row: true, columns: ["data_year", "Note"] }
            ]
        };
        window.__LOADED_SHEET = { worksheets: [ws1, ws2] };
        var F = window.SheetRuleFormula;
        function rule(value1, expression, allowed) {
            return { validation_type: "list", value1: value1, list_expression: expression, allowed_values: allowed };
        }
        function expectList(r, expected, label) {
            var got = F.resolveValidationList(r, 8, 6);
            check(JSON.stringify(got) === JSON.stringify(expected), label + ": " + JSON.stringify(got));
        }
        var measures = [];
        for (var m = 1; m <= 14; m++) measures.push("Measure" + (m < 10 ? "0" : "") + m);
        expectList(rule("states", "Table_Query_from_RDS310[STATE]", null), ["CA", "NY", "TX"], "states named structured");
        expectList(rule("years", "Table_Query_from_RDS_6[data_year]", null), ["2024", "2025", "2026"], "years named structured");
        expectList(rule("Measures", "xdropdown!$J$3:$J$16", null), measures, "Measures direct range");
        expectList(rule("highlight", "xdropdown!$Y$2:$Y$3", null), ["StateCol", "YearCol"], "highlight direct range");
        var ifExpr = 'IF($G$5="StateCol",Table_Query_from_RDS310[STATE],Table_Query_from_RDS_6[data_year])';
        var g9 = rule("highlight_list", ifExpr, ["CA", "NY", "TX"]);
        expectList(g9, ["CA", "NY", "TX"], "G9 with StateCol");
        ws1.data["4,6"].value = "YearCol";
        expectList(g9, ["2024", "2025", "2026"], "G9 switched with YearCol");
        expectList(rule("pick", "xdropdown!$A$2:$A$3", null), ["CA", "NY"], "sheet-local collision target");
        expectList(rule('"Alpha,Beta"', null, null), ["Alpha", "Beta"], "quoted literal list");
        check(F.resolveValidationList(rule("broken_name", null, null), 8, 6) === null, "broken name stays unresolved");
        expectList(rule("states", null, ["CA", "NY"]), ["CA", "NY"], "named rule uses resolved options, never token");
        check(g9.value1 === "highlight_list" && g9.list_expression === ifExpr, "raw token and expression unchanged");
        ws1.validations = {
            "4,1": { validation_type: "list", value1: "states", list_expression: "Table_Query_from_RDS310[STATE]",
                     allowed_values: ["CA", "NY", "TX"], allow_blank: true }
        };
        check(window.SheetCore.validateEdit(4, 1, "").valid === true, "allowBlank keeps a blank edit valid");
        ws1.validations["4,1"].allow_blank = false;
        check(window.SheetCore.validateEdit(4, 1, "").valid === false, "blank edit rejected without allowBlank");
        "##,
    );
    assert!(result.starts_with("OK:"), "{result}");
}

#[test]
fn browser_renderer_honors_priorities_dxf_stop_if_true_and_relative_rows() {
    let result = run_scenario(
        r##"
        var data = {
            "3,7": { value: "DEC" },
            "8,1": { value: "CA" }, "8,2": { value: "10" }, "8,4": { value: "1" }, "8,7": { value: "x" },
            "9,1": { value: "NY" }, "9,2": { value: "20" }, "9,4": { value: "2" }, "9,7": { value: "y" }
        };
        var ws = { name: "County Ranking", data: data, conditional_formats: [] };
        window.__LOADED_SHEET = { worksheets: [ws] };
        var red = { background: "#FFC7CE", color: "#9C0006" };
        var green = { background: "#C6EFCE", color: "#006100" };
        var amber = { background: "#FFEB9C", color: "#9C6500", font_weight: "bold", font_family: "Aptos", font_size: 11 };
        var counter = 0;
        function cf(sr, sc, er, ec, priority, stop, condition, style) {
            return { id: "r" + (++counter), start_row: sr, start_col: sc, end_row: er, end_col: ec,
                     rule_type: "expression", condition: condition, style: style,
                     priority: priority, stop_if_true: stop };
        }
        var ranges = [[8, 7, 8, 7], [8, 2, 45, 2], [8, 4, 45, 4], [7, 11, 9, 11]];
        ranges.forEach(function (rg) {
            ws.conditional_formats.push(cf(rg[0], rg[1], rg[2], rg[3], 2, true, 'AND($E9<>"",$H$4="DEC")', red));
            ws.conditional_formats.push(cf(rg[0], rg[1], rg[2], rg[3], 3, false, 'AND($E9<>"",$H$4="PERC")', green));
        });
        ws.conditional_formats.push(cf(8, 1, 45, 4, 18, false, 'AND($E9<>"",$H$4="MONEY")', amber));
        var R = window.SheetConditionalRender;
        function style(row, col) { return R.styleForCell(row, col, { value: "x" }); }
        var h9 = style(8, 7);
        check(!!h9 && h9.background === "#FFC7CE" && h9.color === "#9C0006", "priority 2 dxf 9 red: " + JSON.stringify(h9));
        var c9 = style(8, 2);
        check(!!c9 && c9.background === "#FFC7CE", "C9 relative E9 matches");
        check(style(8, 1) === null, "B9 has no priority-18 match for DEC");
        data["3,7"].value = "PERC";
        var h9per = style(8, 7);
        check(!!h9per && h9per.background === "#C6EFCE" && h9per.color === "#006100", "priority 3 dxf 8 green: " + JSON.stringify(h9per));
        check(style(8, 1) === null, "B9 has no MONEY match for PERC");
        data["3,7"].value = "MONEY";
        var b9 = style(8, 1);
        check(!!b9 && b9.background === "#FFEB9C" && b9.color === "#9C6500" && b9.font_weight === "bold" &&
              b9.font_family === "Aptos" && b9.font_size === 11, "priority 18 dxf 7 amber: " + JSON.stringify(b9));
        check(style(8, 7) === null, "H9 is outside B9:E46 for MONEY");
        data["3,7"].value = "DEC";
        data["8,4"].value = "";
        check(style(8, 2) === null, "C9 with empty E9 does not highlight");
        var c10 = style(9, 2);
        check(!!c10 && c10.background === "#FFC7CE", "C10 relative E10 still highlights: " + JSON.stringify(c10));
        data["8,4"].value = "1";
        ws.conditional_formats.push(cf(8, 2, 45, 2, 20, false, 'AND($E9<>"",$H$4="DEC")', { font_style: "italic" }));
        var stopped = style(8, 2);
        check(!!stopped && stopped.background === "#FFC7CE" && stopped.font_style === undefined,
              "stop-if-true blocks lower priority style: " + JSON.stringify(stopped));
        var p2 = ws.conditional_formats.filter(function (r) {
            return r.priority === 2 && r.start_row === 8 && r.start_col === 2;
        })[0];
        p2.stop_if_true = false;
        var merged = style(8, 2);
        check(!!merged && merged.background === "#FFC7CE" && merged.font_style === "italic",
              "without stop-if-true lower priority style merges: " + JSON.stringify(merged));
        "##,
    );
    assert!(result.starts_with("OK:"), "{result}");
}
