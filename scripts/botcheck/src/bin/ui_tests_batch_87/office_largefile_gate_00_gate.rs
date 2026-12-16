use super::support::{require_text, suite};

#[test]
fn edge_3700_office_largefile_gate_fail_closed_harness() {
    let gate_src = suite("tests/office_largefile_gate/00_gate.js");
    for token in [
        "var PASS = 0;",
        "var FAIL = 0;",
        "var EXPECTED = 0;",
        "var RESULTS = [];",
        "function test(name, fn)",
        "EXPECTED += 1;",
        "PASS += 1;",
        "RESULTS.push({ name: name, status: \"PASS\" });",
        "console.log(\"[PASS] \" + name);",
        "FAIL += 1;",
        "var detail = error && error.message ? error.message : String(error);",
        "RESULTS.push({ name: name, status: \"FAIL\", detail: detail });",
        "function assert(condition, message)",
        "if (!condition) throw new Error(message || \"Assertion failed\");",
        "function equal(actual, expected, label)",
        "actual === expected",
        "function atLeast(actual, minimum, label)",
        "typeof actual === \"number\" && actual >= minimum",
        "function atMost(actual, maximum, label)",
        "typeof actual === \"number\" && actual <= maximum",
        "function metric(caseId, values)",
        "console.log(\"METRIC \" + JSON.stringify(payload));",
        "function finish()",
        "var ran = PASS + FAIL;",
        "var complete = EXPECTED > 0 && ran === EXPECTED;",
        "gate did not run every declared assertion",
        "GATE: ",
        "process.exitCode = FAIL === 0 ? 0 : 1;",
        "module.exports = {",
        "test: test",
        "assert: assert",
        "equal: equal",
        "atLeast: atLeast",
        "atMost: atMost",
        "metric: metric",
        "finish: finish",
    ] {
        require_text(&gate_src, token, "office gate harness");
    }

    fn assert_ok(condition: bool, message: &str) -> Result<(), String> {
        if condition {
            Ok(())
        } else {
            Err(message.to_string())
        }
    }
    fn equal(actual: i64, expected: i64, label: &str) -> Result<(), String> {
        assert_ok(
            actual == expected,
            &format!("{label}: expected <{expected}>, got <{actual}>"),
        )
    }
    fn at_least(actual: i64, minimum: i64, label: &str) -> Result<(), String> {
        assert_ok(
            actual >= minimum,
            &format!("{label}: expected >= {minimum}, got {actual}"),
        )
    }
    fn at_most(actual: i64, maximum: i64, label: &str) -> Result<(), String> {
        assert_ok(
            actual <= maximum,
            &format!("{label}: expected <= {maximum}, got {actual}"),
        )
    }
    #[derive(Clone, Debug, PartialEq)]
    struct ResultRow {
        name: String,
        status: &'static str,
        detail: Option<String>,
    }
    #[derive(Default)]
    struct Gate {
        pass: usize,
        fail: usize,
        expected: usize,
        results: Vec<ResultRow>,
        metrics: Vec<serde_json::Value>,
    }
    impl Gate {
        fn test(&mut self, name: &str, outcome: Result<(), String>) {
            self.expected += 1;
            let row = match outcome {
                Ok(()) => {
                    self.pass += 1;
                    ResultRow {
                        name: name.to_string(),
                        status: "PASS",
                        detail: None,
                    }
                }
                Err(detail) => {
                    self.fail += 1;
                    ResultRow {
                        name: name.to_string(),
                        status: "FAIL",
                        detail: Some(detail),
                    }
                }
            };
            self.results.push(row);
        }
        fn metric(&mut self, case_id: &str, values: serde_json::Map<String, serde_json::Value>) {
            let mut payload = serde_json::Map::new();
            payload.insert("case".to_string(), serde_json::Value::String(case_id.to_string()));
            for (key, value) in values {
                payload.insert(key, value);
            }
            self.metrics
                .push(serde_json::Value::Object(payload));
        }
        fn finish(&mut self) -> bool {
            let ran = self.pass + self.fail;
            let complete = self.expected > 0 && ran == self.expected;
            if !complete {
                self.fail += 1;
                self.results.push(ResultRow {
                    name: "gate".to_string(),
                    status: "FAIL",
                    detail: Some(format!(
                        "gate did not run every declared assertion ({ran}/{})",
                        self.expected
                    )),
                });
            }
            self.fail == 0
        }
    }

    let mut empty = Gate::default();
    assert!(!empty.finish());
    assert_eq!(empty.fail, 1);
    assert_eq!(empty.results[0].status, "FAIL");

    let mut gate = Gate::default();
    gate.test(
        "equal passes",
        equal(2, 2, "cells").and_then(|_| at_least(2, 2, "min")).and_then(|_| at_most(2, 2, "max")),
    );
    let failure = equal(1, 2, "cells");
    assert!(failure.is_err());
    match failure {
        Ok(_) => assert!(false, "equal mismatch must be refused"),
        Err(message) => assert_eq!(message, "cells: expected <2>, got <1>"),
    }
    gate.test("equal fails", equal(1, 2, "cells"));
    assert_eq!(gate.expected, 2);
    assert_eq!(gate.pass, 1);
    assert_eq!(gate.fail, 1);
    assert_eq!(gate.results[1].status, "FAIL");
    assert_eq!(
        gate.results[1].detail.as_deref(),
        Some("cells: expected <2>, got <1>")
    );
    assert!(!gate.finish());
    assert_eq!(gate.fail, 1);

    let mut missing = Gate::default();
    missing.test("declared one", Ok(()));
    missing.expected += 1;
    assert!(!missing.finish());
    assert_eq!(missing.fail, 1);
    assert_eq!(missing.results.len(), 2);
    let detail_ok = match missing.results[1].detail.as_deref() {
        Some(detail) => detail.contains("did not run every declared assertion"),
        None => false,
    };
    assert!(detail_ok);

    let mut clean = Gate::default();
    clean.test("all good", Ok(()));
    let mut values = serde_json::Map::new();
    values.insert("bytes".to_string(), serde_json::json!(50000000i64));
    values.insert("cells".to_string(), serde_json::json!(250000i64));
    clean.metric("xlsx-50mb", values);
    assert!(clean.finish());
    assert_eq!(clean.pass, 1);
    assert_eq!(clean.fail, 0);
    assert_eq!(clean.metrics.len(), 1);
    let payload = &clean.metrics[0];
    assert_eq!(
        payload.get("case").and_then(|value| value.as_str()),
        Some("xlsx-50mb")
    );
    assert_eq!(
        payload.get("bytes").and_then(|value| value.as_i64()),
        Some(50_000_000)
    );
    assert_eq!(
        payload.get("cells").and_then(|value| value.as_i64()),
        Some(250_000)
    );
}
