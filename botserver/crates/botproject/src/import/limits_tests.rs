use super::*;

#[test]
fn a_normal_plan_is_admitted() {
    assert!(enforce_counts(120, 8, 240, 1).is_ok());
}

#[test]
fn every_collection_has_a_ceiling() {
    let cases = [
        (MAX_IMPORT_TASKS + 1, 0, 0, 0, "tasks"),
        (0, MAX_IMPORT_RESOURCES + 1, 0, 0, "resources"),
        (0, 0, MAX_IMPORT_ASSIGNMENTS + 1, 0, "assignments"),
        (0, 0, 0, MAX_IMPORT_WARNINGS + 1, "warnings"),
    ];
    for (tasks, resources, assignments, warnings, expected) in cases {
        let error = enforce_counts(tasks, resources, assignments, warnings)
            .expect_err("over-limit input must be refused");
        assert_eq!(error.what, expected);
        assert_eq!(error.found, 1 + error.limit);
    }
}

#[test]
fn exactly_at_the_limit_is_allowed() {
    assert!(enforce_counts(
        MAX_IMPORT_TASKS,
        MAX_IMPORT_RESOURCES,
        MAX_IMPORT_ASSIGNMENTS,
        MAX_IMPORT_WARNINGS
    )
    .is_ok());
}

#[test]
fn the_refusal_is_content_free() {
    let error = enforce_counts(MAX_IMPORT_TASKS + 1, 0, 0, 0).expect_err("refused");
    let message = error.message();
    assert!(message.contains("tasks"), "{message}");
    assert!(message.contains(&MAX_IMPORT_TASKS.to_string()), "{message}");
    assert!(!message.contains("secret"), "{message}");
    assert_eq!(error.code(), "project_import_tasks_limit");
}

#[test]
fn xml_preflight_counts_task_elements_without_allocating_a_tree() {
    let under = format!("<Tasks>{}</Tasks>", "<Task></Task>".repeat(10));
    assert!(preflight_ms_project_xml(&under).is_ok());

    let over = format!(
        "<Tasks>{}</Tasks>",
        "<Task></Task>".repeat(MAX_IMPORT_TASKS + 1)
    );
    let error = preflight_ms_project_xml(&over).expect_err("over-limit XML is refused");
    assert_eq!(error.what, "tasks");
    assert_eq!(error.found, MAX_IMPORT_TASKS + 1);
}

#[test]
fn xml_preflight_does_not_mistake_the_container_for_a_task() {
    let document = "<Project><Tasks></Tasks></Project>";
    assert!(preflight_ms_project_xml(document).is_ok());
}

#[test]
fn every_limit_has_a_distinct_code() {
    let codes = [
        enforce_counts(MAX_IMPORT_TASKS + 1, 0, 0, 0)
            .expect_err("tasks")
            .code(),
        enforce_counts(0, MAX_IMPORT_RESOURCES + 1, 0, 0)
            .expect_err("resources")
            .code(),
        enforce_counts(0, 0, MAX_IMPORT_ASSIGNMENTS + 1, 0)
            .expect_err("assignments")
            .code(),
        enforce_counts(0, 0, 0, MAX_IMPORT_WARNINGS + 1)
            .expect_err("warnings")
            .code(),
    ];
    let unique: std::collections::HashSet<_> = codes.into_iter().collect();
    assert_eq!(unique.len(), 4, "codes must identify the collection");
}

#[test]
fn xml_preflight_counts_records_and_ignores_markup_in_text() {
    for (element, limit, kind) in [
        ("<p:Task/>", MAX_IMPORT_TASKS, "tasks"),
        ("<Resource\n/>", MAX_IMPORT_RESOURCES, "resources"),
        ("<Assignment/>", MAX_IMPORT_ASSIGNMENTS, "assignments"),
    ] {
        let xml = format!("<Project xmlns:p='urn:test'>{}</Project>", element.repeat(limit + 1));
        let error = preflight_ms_project_xml(&xml).expect_err("over limit");
        assert_eq!((error.what, error.found), (kind, limit + 1));
    }
    let text = "<Task>".repeat(MAX_IMPORT_TASKS + 1);
    let xml = format!("<Project><!--{text}--><Name><![CDATA[{text}]]></Name></Project>");
    assert!(preflight_ms_project_xml(&xml).is_ok());
}

#[test]
fn xml_preflight_accepts_exactly_ten_thousand_tasks_and_refuses_one_more() {
    let at_limit = format!("<Tasks>{}</Tasks>", "<Task/>".repeat(MAX_IMPORT_TASKS));
    assert!(preflight_ms_project_xml(&at_limit).is_ok());

    let over_limit = format!("<Tasks>{}</Tasks>", "<Task/>".repeat(MAX_IMPORT_TASKS + 1));
    let error = preflight_ms_project_xml(&over_limit)
        .expect_err("10,001 tasks must fail before decoding");
    assert_eq!((error.what, error.limit, error.found), ("tasks", MAX_IMPORT_TASKS, MAX_IMPORT_TASKS + 1));
    assert_eq!(error.code(), "project_import_tasks_limit");
}
