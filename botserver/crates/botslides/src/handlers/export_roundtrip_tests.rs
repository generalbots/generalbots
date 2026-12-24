//! #4700 — handler-level save/cold-reopen/export roundtrip for a multi-slide
//! deck with a changed shape, preserved media and a pure slide reorder.

use super::handle_export_presentation;
use crate::auth::SlidesUser;
use crate::handlers::presentations::{handle_load_presentation, handle_save_presentation};
use crate::ooxml::{load_pptx_preserving, part_names, read_part_bytes};
use crate::storage::{
    content_digest, create_new_presentation, get_user_presentations_path,
    save_presentation_pptx, save_presentation_to_drive, save_source_binding,
    ConditionalWriteError, DriveOps,
};
use crate::types::{
    presentation_revision, ElementContent, ElementStyle, Presentation, SlideElement,
    SourceBinding, SourceVersion,
};
use crate::utils::create_content_slide;
use crate::SlidesState;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use axum::routing::{get, post};
use axum::Router;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

const PIXEL_PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";

#[derive(Clone, Default)]
struct MemoryDrive {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl MemoryDrive {
    async fn get(&self, bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.get_object(bucket, key).await
    }
}

impl DriveOps for MemoryDrive {
    async fn put_object(
        &self,
        bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
    ) -> Result<(), String> {
        let mut objects = self.objects.lock().map_err(|error| error.to_string())?;
        objects.insert(format!("{bucket}/{key}"), body);
        Ok(())
    }

    async fn get_object(&self, bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        let objects = self.objects.lock().map_err(|error| error.to_string())?;
        objects
            .get(&format!("{bucket}/{key}"))
            .cloned()
            .ok_or_else(|| "404 Not Found".to_string())
    }

    async fn list_objects(&self, _bucket: &str, _prefix: &str) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }

    async fn delete_object(&self, _bucket: &str, _key: &str) -> Result<(), String> {
        Ok(())
    }

    async fn put_object_if_match(
        &self,
        bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
        expected: Option<&SourceVersion>,
    ) -> Result<SourceVersion, ConditionalWriteError> {
        let mut objects = self
            .objects
            .lock()
            .map_err(|error| ConditionalWriteError::Failed(error.to_string()))?;
        let full = format!("{bucket}/{key}");
        let current_bytes = objects.get(&full).cloned();
        let current = current_bytes
            .as_deref()
            .map(|bytes| SourceVersion {
                version: None,
                etag: None,
                digest: Some(content_digest(bytes)),
            })
            .unwrap_or_default();
        match expected {
            None if current_bytes.is_some() => {
                return Err(ConditionalWriteError::Conflict { current });
            }
            Some(expected) if current_bytes.is_none() || !expected.matches(&current) => {
                return Err(ConditionalWriteError::Conflict { current });
            }
            _ => {}
        }
        let digest = content_digest(&body);
        objects.insert(full, body);
        Ok(SourceVersion {
            version: None,
            etag: None,
            digest: Some(digest),
        })
    }
}

fn state(drive: MemoryDrive) -> Arc<SlidesState<MemoryDrive>> {
    let manager =
        diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new("postgres://localhost/unused");
    let conn = diesel::r2d2::Pool::builder()
        .max_size(1)
        .connection_timeout(std::time::Duration::from_millis(100))
        .build_unchecked(manager);
    Arc::new(SlidesState {
        drive: Some(drive),
        conn: Arc::new(conn),
        bucket_name: "test-bucket".to_string(),
        get_default_bot: Arc::new(|_conn: &mut diesel::PgConnection| {
            (uuid::Uuid::nil(), "test-bot".to_string())
        }),
        revoke_links: Some(Arc::new(|_: &str, _: &str| -> Result<(), String> { Ok(()) })),
    })
}

async fn as_user(
    mut request: Request<Body>,
    next: axum::middleware::Next,
) -> axum::response::Response {
    request
        .extensions_mut()
        .insert(SlidesUser::new("user-a", "Alice"));
    next.run(request).await
}

fn app(state: Arc<SlidesState<MemoryDrive>>) -> Router {
    Router::new()
        .route(
            "/api/slides/save",
            post(handle_save_presentation::<MemoryDrive>),
        )
        .route(
            "/api/slides/load",
            get(handle_load_presentation::<MemoryDrive>),
        )
        .route(
            "/api/slides/export",
            post(handle_export_presentation::<MemoryDrive>),
        )
        .with_state(state)
        .layer(axum::middleware::from_fn(as_user))
}

async fn response_parts(
    response: axum::response::Response,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), 16 * 1024 * 1024)
        .await
        .expect("response body");
    (status, headers, bytes.to_vec())
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

fn image_element() -> SlideElement {
    SlideElement {
        id: "seed-image".to_string(),
        element_type: "image".to_string(),
        x: 620.0,
        y: 140.0,
        width: 96.0,
        height: 96.0,
        rotation: 0.0,
        content: ElementContent {
            src: Some(format!("data:image/png;base64,{PIXEL_PNG}")),
            ..Default::default()
        },
        style: ElementStyle::default(),
        animations: Vec::new(),
        z_index: 10,
        locked: false,
    }
}

fn valid_shape_ids(package: Vec<u8>) -> Vec<u8> {
    let targets: Vec<String> = part_names(&package)
        .expect("parts")
        .into_iter()
        .filter(|name| name.starts_with("ppt/slides/slide") && name.ends_with(".xml"))
        .collect();
    crate::ooxml::rewrite_package(&package, &targets, |_, content| {
        let original = String::from_utf8_lossy(content);
        let original: &str = original.as_ref();
        let updated = original.replace(
            "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/></p:nvGrpSpPr>",
            "<p:nvGrpSpPr><p:cNvPr id=\"99\" name=\"\"/></p:nvGrpSpPr>",
        );
        if updated.as_str() == original {
            Ok(None)
        } else {
            Ok(Some(updated.into_bytes()))
        }
    })
    .expect("normalize generated shape ids")
}

fn source_deck() -> (Presentation, Vec<u8>, Vec<String>, String) {
    let mut seed = create_new_presentation("user-a");
    seed.slides = vec![
        create_content_slide(&seed.theme),
        create_content_slide(&seed.theme),
        create_content_slide(&seed.theme),
    ];
    for (index, title) in ["Slide A", "Slide B", "Slide C"].iter().enumerate() {
        seed.slides[index].elements[0].content.text = Some((*title).to_string());
    }
    seed.slides[1].elements.push(image_element());
    let package = valid_shape_ids(crate::pptx::export_to_pptx(&seed).expect("seed package"));
    let mut deck = crate::pptx::load_pptx(&package).expect("reimport seed package");
    deck.id = seed.id.clone();
    deck.owner_id = "user-a".to_string();
    deck.name = "S07 roundtrip".to_string();
    deck.classification = Some(json!({
        "level": "internal",
        "label": "Internal",
        "exportAuthorized": true,
        "shareable": false
    }));
    let source_path = format!("users/user-a/{}.pptx", deck.id);
    deck.source_bucket = Some("test-bucket".to_string());
    deck.source_path = Some(source_path.clone());
    let slide_ids = deck.slides.iter().map(|slide| slide.id.clone()).collect();
    (deck, package, slide_ids, source_path)
}

fn media_part(package: &[u8]) -> (String, Vec<u8>) {
    let names = part_names(package).expect("package parts");
    let name = names
        .into_iter()
        .find(|name| name.starts_with("ppt/media/"))
        .expect("media part");
    let bytes = read_part_bytes(package, &name)
        .expect("read media")
        .expect("media bytes");
    (name, bytes)
}

fn source_ids(package: &[u8]) -> Vec<String> {
    load_pptx_preserving(package)
        .expect("parse package order")
        .slides
        .into_iter()
        .map(|slide| slide.source_id)
        .collect()
}

#[tokio::test]
async fn save_cold_reopen_preserves_shape_order_media_and_export_revision() {
    let drive = MemoryDrive::default();
    let (mut deck, package, original_ids, source_path) = source_deck();
    let old_revision = presentation_revision(&deck);
    let (media_name, original_media) = media_part(&package);
    assert!(!original_media.is_empty());

    save_presentation_to_drive(&drive, "user-a", &deck)
        .await
        .expect("seed deck");
    save_presentation_pptx(&drive, "user-a", &deck.id, &package)
        .await
        .expect("seed internal source package");
    drive
        .put_object("test-bucket", &source_path, package.clone(), "application/pptx")
        .await
        .expect("seed source object");
    let binding = SourceBinding {
        bucket: "test-bucket".to_string(),
        path: source_path.clone(),
        digest: Some(content_digest(&package)),
        model_revision: Some(old_revision),
        baseline_revision: Some(old_revision),
        ..Default::default()
    };
    save_source_binding(&drive, "user-a", &deck.id, &binding)
        .await
        .expect("seed source binding");

    let title = deck.slides[1]
        .elements
        .iter_mut()
        .find(|element| element.content.text.as_deref() == Some("Slide B"))
        .expect("Slide B shape");
    title.content.text = Some("Edited B".to_string());
    let slides = std::mem::take(&mut deck.slides);
    deck.slides = vec![slides[2].clone(), slides[0].clone(), slides[1].clone()];
    let expected_ids = vec![original_ids[2].clone(), original_ids[0].clone(), original_ids[1].clone()];

    let save_body = json!({
        "id": deck.id,
        "name": "S07 roundtrip edited",
        "slides": deck.slides,
        "revision": old_revision
    });
    let response = app(state(drive.clone()))
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/slides/save")
                .header("content-type", "application/json")
                .body(Body::from(save_body.to_string()))
                .expect("save request"),
        )
        .await
        .expect("save response");
    let (status, _, bytes) = response_parts(response).await;
    assert_eq!(status, StatusCode::OK);
    let saved: Value = serde_json::from_slice(&bytes).expect("save JSON");
    assert_eq!(saved["success"], true);
    let saved_revision = saved["model_revision"].as_u64().expect("save publishes revision");
    assert!(saved_revision > old_revision);
    assert_eq!(saved["fidelity"], "preserved");
    assert_eq!(saved["target"]["bucket"], "test-bucket");
    assert_eq!(saved["target"]["path"], source_path.as_str());
    assert_eq!(saved["target"]["in_place"], true);
    assert_eq!(saved["patch"]["re_emitted"].as_u64(), Some(1));
    assert_eq!(saved["patch"]["preserved"].as_u64(), Some(5));
    assert!(
        saved["patch"]
            .get("warnings")
            .and_then(Value::as_array)
            .map_or(true, |warnings| warnings.is_empty()),
        "{saved}"
    );

    let stored_json = format!(
        "{}/{}.json",
        get_user_presentations_path("user-a"),
        deck.id
    );
    assert!(drive.get("gbo", &stored_json).await.is_ok(), "deck JSON is persisted");

    let response = app(state(drive.clone()))
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/api/slides/load?id={}", deck.id))
                .body(Body::empty())
                .expect("load request"),
        )
        .await
        .expect("cold reopen response");
    let (status, _, bytes) = response_parts(response).await;
    assert_eq!(status, StatusCode::OK);
    let reopened: Presentation = serde_json::from_slice(&bytes).expect("reopened deck");
    assert_eq!(presentation_revision(&reopened), saved_revision);
    assert_eq!(
        reopened.slides.iter().map(|slide| slide.id.clone()).collect::<Vec<_>>(),
        expected_ids,
        "persisted slide order and IDs survive cold reopen"
    );
    assert!(reopened.slides[2]
        .elements
        .iter()
        .any(|element| element.content.text.as_deref() == Some("Edited B")));
    assert!(!reopened.slides.iter().any(|slide| slide
        .elements
        .iter()
        .any(|element| element.content.text.as_deref() == Some("Slide B"))));
    assert!(reopened.slides[2]
        .elements
        .iter()
        .any(|element| element.element_type == "image"),
        "the image travels with its reordered slide"
    );

    let stored_source = drive
        .get("test-bucket", &source_path)
        .await
        .expect("source object remains readable");
    assert_eq!(
        media_part(&stored_source),
        (media_name.clone(), original_media.clone()),
        "the stored source object keeps the untouched media bytes"
    );

    let export_body = json!({
        "id": reopened.id,
        "format": "pptx",
        "revision": saved_revision
    });
    let response = app(state(drive.clone()))
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/slides/export")
                .header("content-type", "application/json")
                .body(Body::from(export_body.to_string()))
                .expect("export request"),
        )
        .await
        .expect("export response");
    let (status, headers, exported) = response_parts(response).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "x-gb-pptx-fidelity"), Some("preserved"));
    assert_eq!(header(&headers, "x-gb-pptx-fidelity-reason"), Some("none"));
    assert_eq!(header(&headers, "x-gb-pptx-warning-codes"), Some("none"));
    assert_eq!(header(&headers, "x-gb-pptx-re-emitted"), Some("1"));
    assert_eq!(header(&headers, "x-gb-pptx-preserved"), Some("5"));
    assert!(exported.starts_with(b"PK"));
    assert_eq!(
        media_part(&exported),
        (media_name, original_media.clone()),
        "export preserves the untouched media bytes"
    );
    assert_eq!(source_ids(&exported), expected_ids);

    let stale_body = json!({
        "id": reopened.id,
        "format": "pptx",
        "revision": old_revision
    });
    let response = app(state(drive))
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/slides/export")
                .header("content-type", "application/json")
                .body(Body::from(stale_body.to_string()))
                .expect("stale export request"),
        )
        .await
        .expect("stale export response");
    let (status, _, bytes) = response_parts(response).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let body: Value = serde_json::from_slice(&bytes).expect("stale JSON");
    assert_eq!(body["code"], "stale_revision");
    assert_eq!(body["revision"].as_u64(), Some(old_revision));
    assert_eq!(body["current_revision"].as_u64(), Some(saved_revision));
}
