use super::scan_job_model::{
    is_terminal, normalize_job, progress, reply, summary_status, Controller, MemStorage, Timer,
};
use super::scan_job_ui::{render_job, RenderState};
use super::support::{require_text, suite};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

const JOB_A: &str = "11111111-1111-4111-8111-111111111111";
const JOB_B: &str = "22222222-2222-4222-8222-222222222222";
const STORAGE_KEY: &str = "gbVisionScanJob";

fn job(id: &str, overrides: &[(&str, Value)]) -> Value {
    let mut value = json!({
        "id": id,
        "branch_id": "00000000-0000-0000-0000-000000000000",
        "document_id": format!("scan-{id}"),
        "file_name": "scan.pdf",
        "status": "running",
        "page_count": 3,
        "pages": [{"page": 1, "status": "completed", "blocks": 4, "error": null}],
        "error": null,
        "created_at": "2026-12-15T12:00:00Z",
        "updated_at": "2026-12-15T12:00:01Z"
    });
    if let Some(object) = value.as_object_mut() {
        for (key, replacement) in overrides {
            object.insert((*key).to_string(), replacement.clone());
        }
    }
    value
}

fn counter() -> Rc<RefCell<usize>> {
    Rc::new(RefCell::new(0))
}

fn count(cell: &Rc<RefCell<usize>>) -> usize {
    *cell.borrow()
}

fn stored_job_id(storage: &MemStorage) -> Option<String> {
    storage
        .raw(STORAGE_KEY)
        .and_then(|value| value.get("job_id").and_then(|v| v.as_str()).map(|s| s.to_string()))
}

#[test]
fn partial_job_is_not_complete() {
    let parsed = normalize_job(&job(
        JOB_A,
        &[
            ("status", json!("completed")),
            ("page_count", json!(3)),
            (
                "pages",
                json!([
                    {"page": 3, "status": "completed", "blocks": 2, "error": null},
                    {"page": 1, "status": "completed", "blocks": 4, "error": null},
                    {"page": 2, "status": "failed", "blocks": 0, "error": "page 2 is encrypted"}
                ]),
            ),
            (
                "outputs",
                json!({"searchable_text": "text", "markdown": "md", "json": {"pages": []}}),
            ),
        ],
    ));
    let pages: Vec<String> = parsed.pages.iter().map(|page| page.page.to_string()).collect();
    assert_eq!(pages.join(","), "1,2,3");
    assert_eq!(parsed.failed_pages, 1);
    assert_eq!(parsed.failed_page_numbers.first().copied(), Some(2));
    assert!(!parsed.complete && parsed.partial);
    assert_eq!(summary_status(&parsed), "completed_with_failures");
    assert_eq!(parsed.available_outputs.join(","), "text,markdown,json");
    let empty_md = normalize_job(&json!({"status": "completed", "outputs": {"markdown": ""}}));
    assert_eq!(empty_md.available_outputs.len(), 0);
    let (reported, total) = progress(&parsed);
    assert_eq!((reported, total), (3, 3));
    let summary = normalize_job(&json!({
        "id": JOB_B, "file_name": "scan.pdf", "status": "completed",
        "page_count": 4, "failed_pages": 1
    }));
    assert_eq!(summary.failed_pages, 1);
    assert_eq!(summary_status(&summary), "completed_with_failures");
    assert!(!is_terminal("running"));
}

#[test]
fn one_submission_across_duplicate_clicks() {
    let posts = counter();
    let gets = counter();
    let posts_c = posts.clone();
    let gets_c = gets.clone();
    let controller = Controller::create(
        MemStorage::new(),
        Timer::new(),
        move |method, _url| {
            if method == "POST" {
                *posts_c.borrow_mut() += 1;
                reply(202, json!({"job_id": JOB_A, "status": "queued"}))
            } else {
                *gets_c.borrow_mut() += 1;
                reply(
                    200,
                    job(JOB_A, &[("status", json!("queued")), ("page_count", json!(0)), ("pages", json!([]))]),
                )
            }
        },
        1000,
        0.5,
        false,
    );
    let mut controller = controller;
    let prepared = json!({"file_name": "scan.pdf", "mime_type": "application/pdf", "data_base64": "AAAA"});
    controller.hold_pending = true;
    controller.submit(&prepared);
    controller.submit(&prepared);
    controller.hold_pending = false;
    controller.finish_submit();
    assert_eq!(count(&posts), 1);
    assert_eq!(stored_job_id(&controller.storage).as_deref(), Some(JOB_A));
    assert_eq!(controller.active_job_id, JOB_A);
    match controller.job.as_ref() {
        Some(job) => assert_eq!(job.status, "queued"),
        None => assert!(false, "accepted job missing"),
    }
    let gets_before = count(&gets);
    controller.resume();
    assert_eq!(count(&posts), 1);
    assert!(count(&gets) > gets_before);
}

#[test]
fn reopen_uses_get_only() {
    let storage = MemStorage::from_record(Some(json!({
        "document_id": "scan-reopen",
        "job_id": JOB_A,
        "file_name": "scan.pdf",
        "submitted_at": 1000
    })));
    let posts = counter();
    let gets = counter();
    let posts_c = posts.clone();
    let gets_c = gets.clone();
    let mut controller = Controller::create(
        storage,
        Timer::new(),
        move |method, _url| {
            if method == "POST" {
                *posts_c.borrow_mut() += 1;
                return reply(202, json!({"job_id": JOB_B}));
            }
            *gets_c.borrow_mut() += 1;
            reply(200, job(JOB_A, &[
                ("status", json!("completed")),
                ("pages", json!([{"page": 1, "status": "completed", "blocks": 1, "error": null}])),
            ]))
        },
        2000,
        0.5,
        false,
    );
    controller.resume();
    assert_eq!(count(&posts), 0);
    assert_eq!(count(&gets), 1);
    match controller.job.as_ref() {
        Some(job) => assert_eq!(job.id, JOB_A),
        None => assert!(false, "reopened job missing"),
    }
    controller.refresh();
    assert_eq!(count(&posts), 0);
    assert_eq!(count(&gets), 2);
    controller.resume();
    assert_eq!(count(&posts), 0);
}

#[test]
fn intent_adopts_recent_job() {
    let storage = MemStorage::from_record(Some(json!({
        "document_id": "scan-abc",
        "file_name": "scan.pdf",
        "submitted_at": 1000
    })));
    let posts = counter();
    let lists = counter();
    let posts_c = posts.clone();
    let lists_c = lists.clone();
    let mut controller = Controller::create(
        storage,
        Timer::new(),
        move |method, url| {
            if method == "POST" {
                *posts_c.borrow_mut() += 1;
                return reply(202, json!({"job_id": JOB_A}));
            }
            if url == "/api/vision/layout/jobs" {
                *lists_c.borrow_mut() += 1;
                return reply(
                    200,
                    json!({"items": [job(JOB_B, &[
                        ("document_id", json!("scan-abc")),
                        ("status", json!("running")),
                        ("page_count", json!(3))
                    ])]}),
                );
            }
            reply(
                200,
                job(JOB_B, &[
                    ("document_id", json!("scan-abc")),
                    ("status", json!("running")),
                ]),
            )
        },
        2000,
        0.5,
        false,
    );
    controller.resume();
    assert_eq!(count(&posts), 0);
    assert!(count(&lists) >= 1);
    assert_eq!(controller.active_job_id, JOB_B);
    let posts_before = count(&posts);
    controller.resume();
    assert_eq!(count(&posts), posts_before);
}


#[path = "choosing_a_file_is_one_new_submission.rs"]
mod choosing_a_file_is_one_new_submission;
