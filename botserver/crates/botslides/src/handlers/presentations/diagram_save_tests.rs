//! #4850 — diagram saves round-trip through the real save handler and reject
//! invalid graphs without writing a partial deck.

use super::handle_save_presentation;
use crate::auth::SlidesUser;
use crate::storage::{create_new_presentation, load_presentation_by_id, save_presentation_to_drive, DriveOps};
use crate::types::{
    DiagramConnector, DiagramNode, DiagramOrigin, Presentation, ProcessDiagram,
    SavePresentationRequest, SlideDiagramsUpdate,
};
use crate::diagram::DIAGRAM_VERSION;
use crate::SlidesState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct MemoryDrive {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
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
        revoke_links: None,
    })
}

fn diagram(middle: &str, moved_y: f64, dangling: bool) -> ProcessDiagram {
    let node = |id: &str, text: &str, x: f64, y: f64| DiagramNode {
        id: id.to_string(),
        text: text.to_string(),
        title: None,
        x: Some(x),
        y: Some(y),
        w: 150.0,
        h: 68.0,
        color: String::new(),
        icon: String::new(),
        level: 0,
        parent_id: None,
    };
    let mut to = "n2";
    if dangling {
        to = "missing";
    }
    ProcessDiagram {
        version: DIAGRAM_VERSION,
        id: "d1".to_string(),
        preset: "process".to_string(),
        flow_mode: true,
        grouped: false,
        slide_index: Some(0),
        origin: Some(DiagramOrigin { x: 0.0, y: 0.0 }),
        nodes: vec![
            node("n1", "Draft", 40.0, 56.0),
            node("n2", middle, 224.0, moved_y),
            node("n3", "Publish", 408.0, 56.0),
        ],
        connectors: vec![
            DiagramConnector {
                id: "c1".to_string(),
                from: "n1".to_string(),
                to: to.to_string(),
                from_port: Some("e".to_string()),
                to_port: Some("w".to_string()),
            },
            DiagramConnector {
                id: "c2".to_string(),
                from: "n2".to_string(),
                to: "n3".to_string(),
                from_port: Some("e".to_string()),
                to_port: Some("w".to_string()),
            },
        ],
    }
}

#[tokio::test]
async fn diagram_update_persists_and_reloads_from_deck_model() {
    let drive = MemoryDrive::default();
    let deck = create_new_presentation("user-a");
    save_presentation_to_drive(&drive, "user-a", &deck)
        .await
        .expect("seed deck");
    let result = handle_save_presentation(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(SavePresentationRequest {
            id: Some(deck.id.clone()),
            name: None,
            slides: None,
            theme: None,
            revision: None,
            new_blank: None,
            diagram_updates: Some(vec![SlideDiagramsUpdate {
                slide_index: 0,
                diagrams: vec![diagram("Check", 220.0, false)],
            }]),
            sections: None,
        }),
    )
    .await;
    let Json(body) = result.expect("valid diagram saves");
    assert!(body.success);
    let loaded = load_presentation_by_id(&drive, "user-a", &deck.id)
        .await
        .expect("reload deck");
    assert_eq!(loaded.slides[0].diagrams.len(), 1);
    let saved = &loaded.slides[0].diagrams[0];
    assert_eq!(saved.nodes[1].text, "Check");
    assert_eq!(saved.nodes[1].y, Some(220.0));
    let scene = saved.layout_scene().expect("reloaded diagram is valid");
    assert_eq!(scene.edges.len(), 2);
    assert_eq!(scene.edges[0].end, (224.0, 254.0));
    assert_eq!(scene.edges[1].start, (374.0, 254.0));
}

#[tokio::test]
async fn invalid_diagram_update_is_refused_without_partial_save() {
    let drive = MemoryDrive::default();
    let deck = create_new_presentation("user-a");
    save_presentation_to_drive(&drive, "user-a", &deck)
        .await
        .expect("seed deck");
    let before = drive
        .get_object(
            "gbo",
            &format!(
                "{}/{}.json",
                crate::storage::get_user_presentations_path("user-a"),
                deck.id
            ),
        )
        .await
        .expect("seed bytes");

    for broken in [
        diagram("Check", 220.0, true),
        {
            let mut duplicate = diagram("Check", 220.0, false);
            duplicate.nodes[1].id = "n1".to_string();
            duplicate
        },
    ] {
        let result = handle_save_presentation(
            State(state(drive.clone())),
            SlidesUser::new("user-a", "Alice"),
            Json(SavePresentationRequest {
                id: Some(deck.id.clone()),
                name: Some("Should not change".to_string()),
                slides: None,
                theme: None,
                revision: None,
                new_blank: None,
                diagram_updates: Some(vec![SlideDiagramsUpdate {
                    slide_index: 0,
                    diagrams: vec![diagram("Draft", 56.0, false), broken],
                }]),
                sections: None,
            }),
        )
        .await;
        let (status, Json(body)) = match result {
            Ok(_) => panic!("invalid diagram save must be refused"),
            Err(error) => error,
        };
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(
            body["code"] == "dangling-edge" || body["code"] == "duplicate-node-id",
            "unexpected refusal: {body}"
        );
        assert_eq!(body["retryable"], false);
        let after = drive
            .get_object(
                "gbo",
                &format!(
                    "{}/{}.json",
                    crate::storage::get_user_presentations_path("user-a"),
                    deck.id
                ),
            )
            .await
            .expect("stored bytes");
        assert_eq!(after, before, "refused save must not touch the stored deck");
    }
}

#[tokio::test]
async fn full_slide_save_with_invalid_diagram_is_atomically_refused() {
    let drive = MemoryDrive::default();
    let deck = create_new_presentation("user-a");
    save_presentation_to_drive(&drive, "user-a", &deck)
        .await
        .expect("seed deck");
    let mut slides = deck.slides.clone();
    let mut bad = diagram("Check", 220.0, false);
    bad.version = 7;
    slides[0].diagrams = vec![bad];
    let result = handle_save_presentation(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(SavePresentationRequest {
            id: Some(deck.id.clone()),
            name: Some("Never saved".to_string()),
            slides: Some(slides),
            theme: None,
            revision: None,
            new_blank: None,
            diagram_updates: None,
            sections: None,
        }),
    )
    .await;
    let (status, Json(body)) = match result {
        Ok(_) => panic!("invalid full-save diagram must not persist"),
        Err(error) => error,
    };
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["code"], "unsupported-diagram-version");
    let loaded: Presentation = load_presentation_by_id(&drive, "user-a", &deck.id)
        .await
        .expect("stored deck still valid");
    assert_eq!(loaded.name, deck.name);
    assert!(loaded.slides[0].diagrams.is_empty());
}
