//! Built-in standalone Project XML self-test controls for A04 (#4667).

use super::project_xml::{apply_allowed_deltas, compare_project_xml_bytes};

fn tag_count(xml: &str, tag: &str) -> usize {
    xml.matches(&format!("<{tag}>")).count() + xml.matches(&format!("<{tag} ")).count()
}

const CONTROL_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Rust Office Oracle</Name>
  <StartDate>2026-09-01T09:00:00</StartDate>
  <FinishDate>2026-09-04T17:00:00</FinishDate>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task><UID>1</UID><Name>Design</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-01T09:00:00</Start><Finish>2026-09-02T17:00:00</Finish><Duration>PT16H</Duration></Task>
    <Task><UID>2</UID><Name>Build</Name><WBS>2</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-03T09:00:00</Start><Finish>2026-09-04T17:00:00</Finish><Duration>PT16H</Duration><PredecessorLink><PredecessorUID>1</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink></Task>
  </Tasks>
  <Resources>
    <Resource><UID>10</UID><Name>Ana</Name><Type>1</Type></Resource>
    <Resource><UID>11</UID><Name>Beto</Name><Type>1</Type></Resource>
  </Resources>
  <Assignments>
    <Assignment><UID>1</UID><TaskUID>1</TaskUID><ResourceUID>10</ResourceUID><Units>1</Units><Work>PT16H</Work><Start>2026-09-01T09:00:00</Start><Finish>2026-09-02T17:00:00</Finish></Assignment>
    <Assignment><UID>2</UID><TaskUID>2</TaskUID><ResourceUID>11</ResourceUID><Units>1</Units><Work>PT16H</Work><Start>2026-09-03T09:00:00</Start><Finish>2026-09-04T17:00:00</Finish></Assignment>
  </Assignments>
</Project>"#;

pub fn self_test() -> bool {
    let mut checks: Vec<bool> = Vec::new();
    let report = |name: &str, passed: bool, detail: &str, checks: &mut Vec<bool>| {
        println!(
            "[{}] {} - {}",
            if passed { "PASS" } else { "FAIL" },
            name,
            detail
        );
        checks.push(passed);
    };

    let identical = compare_project_xml_bytes(CONTROL_XML.as_bytes(), CONTROL_XML.as_bytes());
    let (passed, detail) = match &identical {
        Ok(deltas) => (
            deltas.is_empty(),
            format!("{} delta(s)", deltas.len()),
        ),
        Err(error) => (false, error.clone()),
    };
    report("identical project xml control pair", passed, &detail, &mut checks);

    let allowance = serde_json::json!({
        "allowed_deltas": [{
            "kind": "text_token_replacement",
            "part": "project.xml",
            "from": "Design",
            "to": "Design v2",
            "count": 1
        }]
    });
    let allowed_detail = match apply_allowed_deltas(CONTROL_XML.as_bytes(), &allowance) {
        Ok(patched) => match compare_project_xml_bytes(CONTROL_XML.as_bytes(), &patched) {
            Ok(deltas) => {
                let ok = deltas.len() == 1
                    && deltas[0].path == "task[1].Name"
                    && deltas[0].before == "Design"
                    && deltas[0].after == "Design v2";
                (
                    ok,
                    deltas
                        .first()
                        .map(|delta| format!("{}: {} -> {}", delta.path, delta.before, delta.after))
                        .unwrap_or_else(|| "no delta".to_string()),
                )
            }
            Err(error) => (false, error),
        },
        Err(error) => (false, error),
    };
    report(
        "exact allowed project edit",
        allowed_detail.0,
        &allowed_detail.1,
        &mut checks,
    );

    let redirected = CONTROL_XML.replacen("<TaskUID>2</TaskUID>", "<TaskUID>1</TaskUID>", 1);
    let redirect_detail = match compare_project_xml_bytes(CONTROL_XML.as_bytes(), redirected.as_bytes()) {
        Ok(deltas) => {
            let counts_equal = ["Assignment", "UID", "TaskUID", "ResourceUID"]
                .iter()
                .all(|tag| tag_count(CONTROL_XML, tag) == tag_count(&redirected, tag));
            let ok = counts_equal
                && deltas
                    .iter()
                    .any(|delta| delta.path == "assignment[2].TaskUID");
            (
                ok,
                deltas
                    .first()
                    .map(|delta| format!("{} [{}]", delta.path, delta.category))
                    .unwrap_or_else(|| "no delta".to_string()),
            )
        }
        Err(error) => (false, error),
    };
    report(
        "assignment UID redirect rejected with identical counts",
        redirect_detail.0,
        &redirect_detail.1,
        &mut checks,
    );

    let dangling = CONTROL_XML.replacen(
        "<ResourceUID>11</ResourceUID>",
        "<ResourceUID>99</ResourceUID>",
        1,
    );
    let dangling_detail =
        match compare_project_xml_bytes(CONTROL_XML.as_bytes(), dangling.as_bytes()) {
            Ok(deltas) => {
                let ok = deltas.iter().any(|delta| {
                    delta.path == "integrity.assignment[2].ResourceUID"
                        && delta.after.contains("99")
                });
                (
                    ok,
                    deltas
                        .first()
                        .map(|delta| delta.path.clone())
                        .unwrap_or_else(|| "no delta".to_string()),
                )
            }
            Err(error) => (false, error),
        };
    report(
        "dangling assignment resource UID rejected",
        dangling_detail.0,
        &dangling_detail.1,
        &mut checks,
    );

    let malformed = compare_project_xml_bytes(CONTROL_XML.as_bytes(), b"not xml");
    report(
        "malformed standalone project xml rejected",
        malformed.is_err(),
        &malformed
            .err()
            .unwrap_or_else(|| "accepted malformed xml".to_string()),
        &mut checks,
    );

    checks.iter().all(|passed| *passed)
}
