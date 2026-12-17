use super::*;

#[test]
fn choosing_a_file_is_one_new_submission() {
    let storage = MemStorage::from_record(Some(json!({
        "job_id": JOB_A, "document_id": "scan-a", "submitted_at": 1
    })));
    let posts = counter();
    let posts_c = posts.clone();
    let mut controller = Controller::create(
        storage,
        Timer::new(),
        move |method, _url| {
            if method == "POST" {
                *posts_c.borrow_mut() += 1;
                return reply(202, json!({"job_id": JOB_B, "status": "queued"}));
            }
            reply(
                200,
                job(JOB_B, &[("status", json!("queued")), ("page_count", json!(0)), ("pages", json!([]))]),
            )
        },
        2000,
        0.5,
        false,
    );
    controller.submit(&json!({"file_name": "scan.pdf", "data_base64": "AAAA"}));
    assert_eq!(count(&posts), 1);
    assert_eq!(stored_job_id(&controller.storage).as_deref(), Some(JOB_B));
}

#[test]
fn missing_job_offers_retry_only() {
    let storage = MemStorage::from_record(Some(json!({
        "job_id": JOB_A, "document_id": "scan-a", "submitted_at": 1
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
            reply(404, json!({"error": "not found"}))
        },
        2000,
        0.5,
        false,
    );
    controller.resume();
    assert_eq!(controller.status, "expired");
    assert!(controller.job.is_none());
    controller.retry_status();
    assert_eq!(count(&gets), 2);
    assert_eq!(count(&posts), 0);
    assert_eq!(stored_job_id(&controller.storage).as_deref(), Some(JOB_A));
}

#[test]
fn failed_read_stops_polling() {
    let storage = MemStorage::from_record(Some(json!({
        "job_id": JOB_A, "document_id": "scan-a", "submitted_at": 1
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
            reply(503, json!({"error": "unavailable"}))
        },
        2000,
        0.5,
        false,
    );
    controller.resume();
    assert_eq!(controller.status, "read_failed");
    assert_eq!(controller.timer.pending(), 0);
    controller.retry_status();
    assert_eq!(count(&gets), 2);
    assert_eq!(count(&posts), 0);
}

#[test]
fn stale_answer_loses_to_selected_job() {
    let mut controller = Controller::create(
        MemStorage::new(),
        Timer::new(),
        |method, url| {
            if method == "GET" && url.is_empty() {
                reply(200, json!({}))
            } else {
                reply(200, json!({}))
            }
        },
        2000,
        0.5,
        false,
    );
    let pending_a = controller.reattach_pending(JOB_A);
    let pending_b = controller.reattach_pending(JOB_B);
    controller.resolve_pending(
        pending_b,
        reply(200, job(JOB_B, &[("file_name", json!("same-name.pdf")), ("page_count", json!(5))])),
    );
    controller.resolve_pending(
        pending_a,
        reply(200, job(JOB_A, &[("file_name", json!("same-name.pdf")), ("page_count", json!(1))])),
    );
    assert_eq!(controller.active_job_id, JOB_B);
    match controller.job.as_ref() {
        Some(job) => {
            assert_eq!(job.id, JOB_B);
            assert_eq!(job.page_count, 5);
        }
        None => assert!(false, "selected job missing"),
    }
}

#[test]
fn hidden_page_and_terminal_stop_polling() {
    let storage = MemStorage::from_record(Some(json!({
        "job_id": JOB_A, "document_id": "scan-a", "submitted_at": 1
    })));
    let gets = counter();
    let gets_c = gets.clone();
    let mut controller = Controller::create(
        storage,
        Timer::new(),
        move |_method, _url| {
            *gets_c.borrow_mut() += 1;
            reply(200, job(JOB_A, &[("status", json!("running")), ("page_count", json!(3))]))
        },
        2000,
        0.5,
        true,
    );
    controller.resume();
    assert_eq!(count(&gets), 1);
    assert_eq!(controller.timer.pending(), 0);
    controller.hidden = false;
    controller.on_visible();
    assert_eq!(count(&gets), 2);

    let storage = MemStorage::from_record(Some(json!({
        "job_id": JOB_B, "document_id": "scan-b", "submitted_at": 1
    })));
    let mut completed = Controller::create(
        storage,
        Timer::new(),
        |_method, _url| reply(200, job(JOB_B, &[("status", json!("completed"))])),
        2000,
        0.5,
        false,
    );
    completed.resume();
    assert_eq!(completed.status, "completed");
    let terminal_job = job(JOB_B, &[
        ("status", json!("completed")),
        ("outputs", json!({"searchable_text": "done"})),
    ]);
    assert!(normalize_job(&terminal_job).complete);
}

#[test]
fn new_scan_clears_intent() {
    let storage = MemStorage::from_record(Some(json!({
        "job_id": JOB_A, "document_id": "scan-a", "submitted_at": 1
    })));
    let mut controller = Controller::create(
        storage,
        Timer::new(),
        |_method, _url| reply(200, job(JOB_A, &[])),
        2000,
        0.5,
        false,
    );
    controller.resume();
    controller.new_scan();
    assert!(controller.storage.raw(STORAGE_KEY).is_none());
    assert!(controller.active_job_id.is_empty());
    assert_eq!(controller.status, "idle");
}

#[test]
fn rendered_copy_reports_honestly() {
    let ui_source = suite("vision/modules/25_scan_jobs_ui.js");
    require_text(&ui_source, "renderJob", "UI exports renderJob");
    require_text(&ui_source, "renderEntries", "UI exports renderEntries");
    require_text(&ui_source, "global.GBVisionScanJobs", "UI namespace exported");

    let partial = normalize_job(&job(
        JOB_A,
        &[
            ("status", json!("completed")),
            ("file_name", json!("scan.pdf")),
            ("page_count", json!(3)),
            (
                "pages",
                json!([
                    {"page": 1, "status": "completed", "blocks": 4, "error": null},
                    {"page": 2, "status": "failed", "blocks": 0, "error": "page 2 is encrypted"},
                    {"page": 3, "status": "ocr_completed", "blocks": 2, "error": null}
                ]),
            ),
            ("outputs", json!({"searchable_text": "text", "markdown": "md"})),
        ],
    ));
    let html = render_job(&RenderState {
        job: Some(&partial),
        status: "completed",
        active_job_id: &partial.id,
    });
    for needle in [
        "Failed pages: 2",
        "Page 2",
        "Completed with failed pages",
        "this document is not complete",
        "data-output=\"markdown\"",
    ] {
        assert!(html.contains(needle), "missing {needle}");
    }
    assert!(!html.contains("data-output=\"json\""));

    let expired = render_job(&RenderState {
        job: None,
        status: "expired",
        active_job_id: JOB_A,
    });
    assert!(expired.contains("no longer available"));
    assert!(expired.contains("Nothing was reprocessed automatically"));

    let empty = normalize_job(&job(
        JOB_B,
        &[("status", json!("running")), ("page_count", json!(0)), ("pages", json!([]))],
    ));
    let running = render_job(&RenderState {
        job: Some(&empty),
        status: "running",
        active_job_id: JOB_B,
    });
    assert!(!running.contains("data-output"));
}
