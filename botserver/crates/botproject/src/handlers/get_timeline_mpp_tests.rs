use super::*;
use botsecurity_core::upload_policy::{
    self, MalwareScanDecision, UploadClass,
};
use std::sync::Once;

static MALWARE_SCANNER: Once = Once::new();

fn ensure_test_scanner() {
    MALWARE_SCANNER.call_once(|| {
        botsecurity_core::upload_policy::set_malware_scanner(Box::new(|_, _| {
            MalwareScanDecision::Clean {
                scanner: "mpp-offline-test".to_string(),
            }
        }));
    });
}

fn headers() -> axum::http::HeaderMap {
    axum::http::HeaderMap::new()
}

fn user(org: Uuid) -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "mpp-fixture".into()).with_organization(org)
}

fn error_text(error: ApiError) -> String {
    let (_, Json(body)) = error;
    body.get("error")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string()
}

#[tokio::test]
async fn public_handler_pipeline_imports_real_mpp14_fixture_and_persists_it() {
    ensure_test_scanner();
    let service = ProjectService::new();
    let org = Uuid::new_v4();
    let caller = user(org);
    let bytes = include_bytes!("../../tests/fixtures/mpp/mpp14-nested.mpp");

    let result = import_project_upload_durable(
        &service,
        &caller,
        &headers(),
        "nested.mpp",
        "application/vnd.ms-project",
        bytes,
        None,
        Some("mpp-fixture-key".to_string()),
    )
    .await
    .expect("the checked-in MPP14 fixture imports through the handler pipeline");

    assert_eq!(result.project.organization_id, org);
    assert_eq!(
        result.project.settings.import_key.as_deref(),
        Some("mpp-fixture-key")
    );
    assert_eq!(result.stats.tasks_imported, 4);
    assert_eq!(result.stats.resources_imported, 2);
    assert_eq!(result.stats.assignments_imported, 3);
    assert_eq!(result.stats.dependencies_imported, 3);
    assert_eq!(service.get_all_projects().await.len(), 1);
    let stored = service.get_tasks_for_project(result.project.id).await;
    assert_eq!(stored.len(), 4);

    // P01 — the real upload pipeline retains the exact source bytes bound to
    // this project, tenant and revision for an honest original download.
    let retained = service
        .authorized_retained_source(result.project.id, org)
        .await
        .expect("original MPP bytes retained");
    assert_eq!(retained.project_id, result.project.id);
    assert_eq!(retained.organization_id, org);
    assert_eq!(retained.revision, result.project.revision);
    assert_eq!(retained.source_kind, "ms_project_mpp");
    assert_eq!(retained.filename, "nested.mpp");
    assert_eq!(retained.content_type, "application/vnd.ms-project");
    assert_eq!(retained.byte_len, bytes.len());
    assert_eq!(
        retained.decode_bytes().expect("retained MPP bytes verify"),
        bytes.to_vec()
    );
    assert!(service
        .authorized_retained_source(result.project.id, Uuid::new_v4())
        .await
        .is_none());
}

#[tokio::test]
async fn refused_mpp_inputs_create_zero_projects_with_localized_recovery_route() {
    ensure_test_scanner();
    let service = ProjectService::new();
    let caller = user(Uuid::new_v4());
    let cases: [(&[u8], &str, &str); 4] = [
        (
            include_bytes!("../../tests/fixtures/mpp/legacy-mpp12.mpp"),
            "MPP12",
            "File > Save As > XML",
        ),
        (
            include_bytes!("../../tests/fixtures/mpp/protected-mpp14.mpp"),
            "password protected",
            "save it as XML",
        ),
        (
            include_bytes!("../../tests/fixtures/mpp/malformed-mpp14.mpp"),
            "could not be read",
            "File > Save As > XML",
        ),
        (
            include_bytes!("../../tests/fixtures/mpp/truncated-mpp14.mpp"),
            "truncated",
            "File > Save As > XML",
        ),
    ];

    for (bytes, message_fragment, recovery) in cases {
        let error = import_project_upload_durable(
            &service,
            &caller,
            &headers(),
            "renamed.mpp",
            "application/vnd.ms-project",
            bytes,
            None,
            None,
        )
        .await
        .expect_err("unreadable input must be refused");
        let text = error_text(error);
        assert!(
            text.to_lowercase()
                .contains(&message_fragment.to_lowercase()),
            "refusal should name the problem: {text}"
        );
        assert!(text.contains(recovery), "refusal names recovery route: {text}");
        assert!(text.contains("No project was created"), "{text}");
        assert!(
            service.get_all_projects().await.is_empty(),
            "a refused import must never store a project"
        );
    }

    // A renamed XML file and a text file fail the upload magic check before
    // reaching the decoder; neither creates a project or touches storage.
    let renamed = upload_policy::validate_upload(
        UploadClass::ProjectImport,
        "renamed.mpp",
        "application/vnd.ms-project",
        include_bytes!("../../tests/fixtures/mpp/renamed-xml-mpp.mpp"),
    );
    assert!(renamed.is_err());
    let text = upload_policy::validate_upload(
        UploadClass::ProjectImport,
        "not-compound.mpp",
        "application/vnd.ms-project",
        include_bytes!("../../tests/fixtures/mpp/not-compound.mpp"),
    );
    assert!(text.is_err());

    // Oversized uploads are refused by the upload-policy byte cap.
    let oversized = vec![0u8; upload_policy::max_bytes(UploadClass::ProjectImport) + 1];
    assert!(upload_policy::validate_upload(
        UploadClass::ProjectImport,
        "oversized.mpp",
        "application/vnd.ms-project",
        &oversized,
    )
    .is_err());
    assert!(service.get_all_projects().await.is_empty());
}
