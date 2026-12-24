//! P07/P08 — project-scoped authorization refusals for the revision preview,
//! apply and restore handlers. Every refusal returns before any durable write.
use super::*;

#[tokio::test]
async fn revision_routes_refuse_cross_tenant_and_missing_projects_before_writing() {
    let service = Arc::new(ProjectService::new());
    let owner_org = Uuid::new_v4();
    let owner = caller(owner_org);
    let (project, _) = stored_plan(&service, owner_org, owner.user_id).await;
    let before_source = service
        .authorized_retained_source(project.id, owner_org)
        .await
        .expect("retained source")
        .decode_bytes()
        .expect("source bytes");

    let intruder = caller(Uuid::new_v4());
    let (status, body) = error_json(
        preview_json(
            &service,
            &intruder,
            upload(REV_XML.as_bytes(), "revision.xml", project.id, Some(1), None, vec![]),
        )
        .await
        .expect_err("cross-tenant preview is refused"),
    );
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], serde_json::json!("Forbidden"));

    let (status, body) = error_json(
        compare_result(
            &service,
            &intruder,
            upload(
                REV_XML.as_bytes(),
                "revision.xml",
                project.id,
                Some(1),
                Some("presented-token"),
                vec![],
            ),
        )
        .await
        .expect_err("cross-tenant apply is refused"),
    );
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], serde_json::json!("Forbidden"));

    let rollback_id = Uuid::new_v4();
    let (status, body) = error_json(
        restore_project_revision(
            State(service.clone()),
            Extension(intruder),
            Path((project.id, rollback_id)),
            Json(RestoreRollbackRequest { base_revision: Some(1) }),
        )
        .await
        .expect_err("cross-tenant restore is refused"),
    );
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], serde_json::json!("Forbidden"));

    let anonymous = AuthenticatedUser::new(Uuid::nil(), "anonymous".into());
    let (status, body) = error_json(
        restore_project_revision(
            State(service.clone()),
            Extension(anonymous),
            Path((project.id, rollback_id)),
            Json(RestoreRollbackRequest { base_revision: Some(1) }),
        )
        .await
        .expect_err("nil user is refused"),
    );
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], serde_json::json!("Forbidden"));

    let missing_id = Uuid::new_v4();
    for (label, result) in [
        (
            "preview",
            preview_json(
                &service,
                &owner,
                upload(REV_XML.as_bytes(), "revision.xml", missing_id, Some(1), None, vec![]),
            )
            .await
            .map(|_| ()),
        ),
        (
            "apply",
            compare_result(
                &service,
                &owner,
                upload(
                    REV_XML.as_bytes(),
                    "revision.xml",
                    missing_id,
                    Some(1),
                    Some("presented-token"),
                    vec![],
                ),
            )
            .await
            .map(|_| ()),
        ),
    ] {
        let (status, body) = error_json(result.expect_err(label));
        assert_eq!(status, StatusCode::NOT_FOUND, "{label}");
        assert_eq!(body["error"], serde_json::json!("Project not found"), "{label}");
    }
    let (status, body) = error_json(
        restore_project_revision(
            State(service.clone()),
            Extension(owner.clone()),
            Path((missing_id, rollback_id)),
            Json(RestoreRollbackRequest { base_revision: Some(1) }),
        )
        .await
        .expect_err("restore unknown project"),
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], serde_json::json!("Project not found"));

    let unchanged = service.get_project(project.id).await.expect("project");
    assert_eq!(unchanged.revision, 1);
    assert_eq!(unchanged.name, "P07 Plan");
    let after_source = service
        .authorized_retained_source(project.id, owner_org)
        .await
        .expect("retained source")
        .decode_bytes()
        .expect("source bytes");
    assert_eq!(after_source, before_source);
}
