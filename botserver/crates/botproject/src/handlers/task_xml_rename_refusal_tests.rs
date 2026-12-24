//! Refusal and capability-manifest tests for byte-preserving Project XML renames.

use super::super::*;
use super::{caller, error_json, export_bytes, import_fixture, store_with_source, task_with_uid, FIXTURE};

#[tokio::test]
async fn xml_rename_route_refuses_unsupported_missing_and_stale_sources_without_mutation() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let user = caller(org);
    let bytes = FIXTURE.as_bytes().to_vec();

    let result = import_fixture(&bytes, org, owner);
    let mpp_task = task_with_uid(&result.tasks, 7);
    let mpp_project = store_with_source(&service, result, "ms_project_mpp", "plan.mpp", b"not xml").await;
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user.clone()),
            Path((mpp_project.id, mpp_task.id)),
            Json(RenameTaskXmlRequest {
                name: "New".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("MPP must be refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("byte_preserving_rename_unavailable"));
    assert_eq!(body["reason"], serde_json::json!("unsupported_source_kind"));
    assert_eq!(service.get_task(mpp_task.id).await.expect("task").name, "Survey");
    assert_eq!(service.get_project(mpp_project.id).await.expect("project").revision, 1);

    let result = import_fixture(&bytes, org, owner);
    let missing_task = task_with_uid(&result.tasks, 7);
    let missing_project = service
        .import_data_durable(result)
        .await
        .expect("plain import")
        .project;
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user.clone()),
            Path((missing_project.id, missing_task.id)),
            Json(RenameTaskXmlRequest {
                name: "New".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("missing source must be refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("byte_preserving_rename_unavailable"));
    assert_eq!(body["reason"], serde_json::json!("missing_source"));

    let result = import_fixture(&bytes, org, owner);
    let stale_task = task_with_uid(&result.tasks, 7);
    let stale_project = store_with_source(&service, result, "ms_project_xml", "plan.xml", &bytes).await;
    let mut bumped = service.get_task(stale_task.id).await.expect("task");
    bumped.percent_complete = 10;
    service
        .update_task_durable(bumped, Some(1))
        .await
        .expect("bump")
        .expect("updated");
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user.clone()),
            Path((stale_project.id, stale_task.id)),
            Json(RenameTaskXmlRequest {
                name: "New".to_string(),
                base_revision: Some(2),
            }),
        )
        .await
        .expect_err("stale retained source must be refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("xml_source_stale"));
    assert_eq!(body["reason"], serde_json::json!("stale_source"));
    assert_eq!(body["project_revision"], serde_json::json!(2));
    assert_eq!(body["source_revision"], serde_json::json!(1));
    assert_eq!(service.get_task(stale_task.id).await.expect("task").name, "Survey");
    let retained = service
        .authorized_retained_source(stale_project.id, org)
        .await
        .expect("retained");
    assert_eq!(retained.decode_bytes().expect("original"), bytes);
    assert_eq!(retained.candidate_bytes().expect("candidate"), None);

    // Cross-tenant and base_revision conflicts keep the existing auth/conflict
    // behavior and never mutate the task.
    let result = import_fixture(&bytes, org, owner);
    let guarded_task = task_with_uid(&result.tasks, 7);
    let guarded_project = store_with_source(&service, result, "ms_project_xml", "plan.xml", &bytes).await;
    let other_tenant = caller(Uuid::new_v4());
    let (status, _) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(other_tenant),
            Path((guarded_project.id, guarded_task.id)),
            Json(RenameTaskXmlRequest {
                name: "New".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("cross tenant must be refused"),
    );
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user.clone()),
            Path((guarded_project.id, guarded_task.id)),
            Json(RenameTaskXmlRequest {
                name: "New".to_string(),
                base_revision: Some(99),
            }),
        )
        .await
        .expect_err("stale base revision must conflict"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("revision_conflict"));
    assert_eq!(service.get_task(guarded_task.id).await.expect("task").name, "Survey");
    assert_eq!(service.get_project(guarded_project.id).await.expect("project").revision, 1);
}

#[tokio::test]
async fn xml_rename_route_refuses_ambiguous_missing_uid_mismatch_and_empty_name() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let user = caller(org);
    let bytes = FIXTURE.as_bytes().to_vec();

    let duplicate_uid_xml = FIXTURE.replace("<UID>1</UID>", "<UID>7</UID>");
    let duplicate_bytes = duplicate_uid_xml.as_bytes().to_vec();
    let result = import_fixture(&duplicate_bytes, org, owner);
    let duplicate_task = task_with_uid(&result.tasks, 7);
    assert_eq!(duplicate_task.name, "Prepare");
    let duplicate_project = store_with_source(
        &service,
        result,
        "ms_project_xml",
        "duplicate.xml",
        &duplicate_bytes,
    )
    .await;
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user.clone()),
            Path((duplicate_project.id, duplicate_task.id)),
            Json(RenameTaskXmlRequest {
                name: "Renamed".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("ambiguous task UID must be refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("xml_patch_refused"));
    assert_eq!(body["reason"], serde_json::json!("ambiguous_task_uid"));
    assert_eq!(body["task_uid"], serde_json::json!(7));
    assert_eq!(service.get_task(duplicate_task.id).await.expect("task").name, "Prepare");

    let result = import_fixture(&bytes, org, owner);
    let mut local_task = task_with_uid(&result.tasks, 7);
    local_task.id = Uuid::new_v4();
    local_task.meta.source.source_uid = None;
    local_task.name = "Local task".to_string();
    let mut local_result = result;
    local_result.tasks.push(local_task.clone());
    let local_project = store_with_source(
        &service,
        local_result,
        "ms_project_xml",
        "local.xml",
        &bytes,
    )
    .await;
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user.clone()),
            Path((local_project.id, local_task.id)),
            Json(RenameTaskXmlRequest {
                name: "Renamed".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("missing source UID must be refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("byte_preserving_rename_unavailable"));
    assert_eq!(body["reason"], serde_json::json!("missing_task_source_uid"));

    let result = import_fixture(&bytes, org, owner);
    let mut mismatch_task = task_with_uid(&result.tasks, 7);
    mismatch_task.name = "Survey old".to_string();
    let mismatch_id = mismatch_task.id;
    let mut mismatch_result = result;
    for task in mismatch_result.tasks.iter_mut() {
        if task.id == mismatch_id {
            task.name = "Survey old".to_string();
        }
    }
    let mismatch_project = store_with_source(
        &service,
        mismatch_result,
        "ms_project_xml",
        "mismatch.xml",
        &bytes,
    )
    .await;
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user.clone()),
            Path((mismatch_project.id, mismatch_id)),
            Json(RenameTaskXmlRequest {
                name: "Renamed".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("current name mismatch must be refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("xml_patch_refused"));
    assert_eq!(body["reason"], serde_json::json!("current_name_mismatch"));
    assert_eq!(body["expected_name"], serde_json::json!("Survey old"));
    assert_eq!(body["found_name"], serde_json::json!("Survey"));
    assert_eq!(service.get_task(mismatch_id).await.expect("task").name, "Survey old");
    assert_eq!(
        service
            .authorized_retained_source(mismatch_project.id, org)
            .await
            .expect("retained")
            .candidate_bytes()
            .expect("candidate"),
        None
    );

    let result = import_fixture(&bytes, org, owner);
    let empty_task = task_with_uid(&result.tasks, 7);
    let empty_project = store_with_source(&service, result, "ms_project_xml", "empty.xml", &bytes).await;
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user),
            Path((empty_project.id, empty_task.id)),
            Json(RenameTaskXmlRequest {
                name: "   ".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("empty name must be refused"),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], serde_json::json!("task_name_required"));
    assert_eq!(service.get_task(empty_task.id).await.expect("task").name, "Survey");
}

#[tokio::test]
async fn xml_rename_refusals_for_unknown_nil_and_cross_tenant_never_write() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let user = caller(org);
    let bytes = FIXTURE.as_bytes().to_vec();
    let result = import_fixture(&bytes, org, owner);
    let task = task_with_uid(&result.tasks, 7);
    let project = store_with_source(
        &service,
        result,
        "ms_project_xml",
        "plan.xml",
        &bytes,
    )
    .await;
    let before_project = service.get_project(project.id).await.expect("project");
    let before_task = service.get_task(task.id).await.expect("task");
    let retained_before = service
        .authorized_retained_source(project.id, org)
        .await
        .expect("retained source");
    assert_eq!(retained_before.decode_bytes().expect("original"), bytes);
    assert_eq!(retained_before.candidate_bytes().expect("candidate"), None);

    let unknown_project = Uuid::new_v4();
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user.clone()),
            Path((unknown_project, task.id)),
            Json(RenameTaskXmlRequest {
                name: "Should not apply".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("unknown project must be refused"),
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], serde_json::json!("Project not found"));

    let anonymous = AuthenticatedUser::new(Uuid::nil(), "anonymous".into());
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(anonymous),
            Path((project.id, task.id)),
            Json(RenameTaskXmlRequest {
                name: "Should not apply".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("nil user must be refused"),
    );
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], serde_json::json!("Forbidden"));

    let intruder = caller(Uuid::new_v4());
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(intruder),
            Path((project.id, task.id)),
            Json(RenameTaskXmlRequest {
                name: "Should not apply".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("cross-tenant rename must be refused"),
    );
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], serde_json::json!("Forbidden"));

    let after_project = service.get_project(project.id).await.expect("project");
    let after_task = service.get_task(task.id).await.expect("task");
    assert_eq!(after_project.revision, before_project.revision);
    assert_eq!(after_project.name, before_project.name);
    assert_eq!(after_task.name, before_task.name);
    assert_eq!(after_task.name, "Survey");
    let retained_after = service
        .authorized_retained_source(project.id, org)
        .await
        .expect("retained source");
    assert_eq!(retained_after.decode_bytes().expect("original"), bytes);
    assert_eq!(retained_after.candidate_bytes().expect("candidate"), None);
}

#[test]
fn capability_manifest_documents_byte_preserving_rename_and_preserved_download() {
    let caps = crate::export::mpp::capabilities_json();
    assert_eq!(caps["export"]["preserved"]["byte_preserving"], serde_json::json!(true));
    assert_eq!(
        caps["export"]["preserved"]["available"],
        serde_json::json!("when_preserved_candidate_matches_revision")
    );
    assert_eq!(
        caps["export"]["preserved"]["regenerated_fallback_format"],
        serde_json::json!("xml")
    );
    let rename = &caps["source_retention"]["byte_preserving_task_rename"];
    assert_eq!(
        rename["route"],
        serde_json::json!("/api/projects/{project_id}/tasks/{task_id}/rename-xml")
    );
    assert_eq!(rename["method"], serde_json::json!("PUT"));
    assert_eq!(
        rename["preserved_download_format"],
        serde_json::json!("preserved")
    );
    assert_eq!(rename["regenerated_fallback_format"], serde_json::json!("xml"));
    let refuses = rename["refuses"]
        .as_array()
        .map(|values| values.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>())
        .unwrap_or_default();
    for expected in [
        "mpp_or_non_xml",
        "missing_source",
        "stale_source",
        "missing_task_source_uid",
        "ambiguous_task_uid",
        "ambiguous_name_node",
        "current_name_mismatch",
    ] {
        assert!(refuses.contains(&expected), "manifest must disclose {expected}");
    }
}
