//! Tests for the prompt-to-deck handlers (#3095).

use super::*;
use crate::handlers::handle_get_presenter_notes;
use crate::storage::create_new_presentation;
use std::collections::HashMap;
use std::sync::Mutex;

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
        let mut objects = self.objects.lock().map_err(|e| e.to_string())?;
        objects.insert(format!("{bucket}/{key}"), body);
        Ok(())
    }

    async fn get_object(&self, bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        let objects = self.objects.lock().map_err(|e| e.to_string())?;
        objects
            .get(&format!("{bucket}/{key}"))
            .cloned()
            .ok_or_else(|| "404 Not Found".to_string())
    }

    async fn list_objects(&self, bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        let needle = format!("{bucket}/{prefix}");
        let objects = self.objects.lock().map_err(|e| e.to_string())?;
        Ok(objects
            .keys()
            .filter(|key| key.starts_with(&needle))
            .filter_map(|key| key.strip_prefix(&needle).map(str::to_string))
            .collect())
    }

    async fn delete_object(&self, bucket: &str, key: &str) -> Result<(), String> {
        let mut objects = self.objects.lock().map_err(|e| e.to_string())?;
        objects.remove(&format!("{bucket}/{key}"));
        Ok(())
    }
}

fn state(drive: MemoryDrive) -> Arc<SlidesState<MemoryDrive>> {
    let manager =
        diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new("postgres://localhost/unused");
    let conn = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build_unchecked(manager);
    Arc::new(SlidesState {
        drive: Some(drive),
        conn: Arc::new(conn),
        bucket_name: "test-bucket".to_string(),
        get_default_bot: Arc::new(|_conn: &mut diesel::PgConnection| {
            (uuid::Uuid::nil(), "deckgen-test-bot".to_string())
        }),
        revoke_links: None,
    })
}

#[tokio::test]
async fn a_generated_deck_and_poster_are_stored_with_history() {
    let drive = MemoryDrive::default();
    let user = SlidesUser::new("user-a", "Alice");
    let request = GenerateDeckRequest {
        prompt: "Create a deck about harbour logistics for the board, 6 slides".to_string(),
        page_count: None,
        audience: None,
        theme: None,
        name: None,
        poster: true,
        seed: None,
        model_outline: None,
        identity: None,
    };
    let Json(response) = handle_generate_deck(State(state(drive.clone())), user, Json(request))
        .await
        .expect("generation");
    assert_eq!(response.deck.slides.len(), 6);
    assert_eq!(response.poster.slides.len(), 1);
    assert_eq!(response.history.len(), 1);
    assert_eq!(response.history[0].action, "slides.generate");

    // Both artifacts are readable again from Drive.
    let stored = load_presentation_by_id(&drive, "user-a", &response.deck.id)
        .await
        .expect("deck stored");
    assert_eq!(stored.slides.len(), 6);
    let stored_poster = load_presentation_by_id(&drive, "user-a", &response.poster.id)
        .await
        .expect("poster stored");
    assert_eq!(stored_poster.slides.len(), 1);
}

#[tokio::test]
async fn a_refinement_is_applied_and_recorded() {
    let drive = MemoryDrive::default();
    let mut deck = create_new_presentation("user-a");
    deck.name = "Harbour".to_string();
    deck.slides[0].notes = Some("Open with the outcome".to_string());
    let deck_id = deck.id.clone();
    save_presentation_to_drive(&drive, "user-a", &deck)
        .await
        .expect("seed");
    let user = SlidesUser::new("user-a", "Alice");
    let request = RefineDeckRequest {
        presentation_id: deck_id.clone(),
        command: "make slide 1 a chart".to_string(),
        slide_index: None,
        identity: None,
    };
    let Json(response) = handle_refine_deck(State(state(drive.clone())), user, Json(request))
        .await
        .expect("refine");
    assert!(response.applied);
    assert_eq!(response.action, "slides.slide.chart");
    assert_eq!(response.deck.slides[0].layout, "chart");
    assert_eq!(response.history.len(), 1);

    // The change survives a reload, and the presenter can still open it.
    let stored = load_presentation_by_id(&drive, "user-a", &deck_id)
        .await
        .expect("deck stored");
    assert_eq!(stored.slides[0].layout, "chart");
    assert_eq!(
        stored.slides[0].notes.as_deref(),
        Some("Open with the outcome"),
        "a refinement keeps the speaker notes"
    );
}

#[tokio::test]
async fn a_history_endpoint_returns_the_commands_in_order() {
    let drive = MemoryDrive::default();
    let deck = create_new_presentation("user-a");
    let deck_id = deck.id.clone();
    save_presentation_to_drive(&drive, "user-a", &deck)
        .await
        .expect("seed");
    let user = SlidesUser::new("user-a", "Alice");
    for command in ["add slide", "shorter title on slide 1"] {
        let request = RefineDeckRequest {
            presentation_id: deck_id.clone(),
            command: command.to_string(),
            slide_index: Some(0),
            identity: None,
        };
        let _ = handle_refine_deck(State(state(drive.clone())), user.clone(), Json(request))
            .await
            .expect("refine");
    }
    let Json(response) = handle_deck_history(
        State(state(drive.clone())),
        user,
        Query(DeckHistoryQuery {
            presentation_id: deck_id,
        }),
    )
    .await
    .expect("history");
    assert_eq!(response.history.len(), 2);
    assert_eq!(response.history[0].command, "add slide");
}

#[tokio::test]
async fn a_generated_deck_opens_in_presenter_mode() {
    let drive = MemoryDrive::default();
    let user = SlidesUser::new("user-a", "Alice");
    let request = GenerateDeckRequest {
        prompt: "Create a deck about harbour logistics for the board, 6 slides".to_string(),
        page_count: None,
        audience: None,
        theme: None,
        name: None,
        poster: true,
        seed: None,
        model_outline: None,
        identity: None,
    };
    let Json(response) =
        handle_generate_deck(State(state(drive.clone())), user.clone(), Json(request))
            .await
            .expect("generation");

    // The presenter reads the deck back through the notes endpoint, so this
    // is the evidence that presenter mode works on a generated deck.
    let mut params = HashMap::new();
    params.insert("presentation_id".to_string(), response.deck.id.clone());
    params.insert("slide_index".to_string(), "0".to_string());
    let Json(notes) = handle_get_presenter_notes(State(state(drive)), user, Query(params))
        .await
        .expect("presenter notes");
    assert!(notes.notes.is_some(), "a generated slide carries notes");
    assert!(
        notes.next_slide_notes.is_some(),
        "the presenter sees the next slide too"
    );
}

#[tokio::test]
async fn a_refinement_needs_a_real_deck_id() {
    let drive = MemoryDrive::default();
    let request = RefineDeckRequest {
        presentation_id: "current".to_string(),
        command: "make slide 1 a chart".to_string(),
        slide_index: None,
        identity: None,
    };
    let status = handle_refine_deck(
        State(state(drive)),
        SlidesUser::new("user-a", "Alice"),
        Json(request),
    )
    .await
    .err()
    .map(|(status, _)| status);
    assert_eq!(status, Some(StatusCode::BAD_REQUEST));
}

#[tokio::test]
async fn a_refinement_follows_the_identity_snapshot() {
    let drive = MemoryDrive::default();
    let deck = create_new_presentation("user-a");
    let deck_id = deck.id.clone();
    save_presentation_to_drive(&drive, "user-a", &deck)
        .await
        .expect("seed");
    let user = SlidesUser::new("user-a", "Alice");
    let request = RefineDeckRequest {
        presentation_id: deck_id.clone(),
        command: "make slide 1 a chart".to_string(),
        slide_index: None,
        identity: Some(crate::identity::DeckIdentity {
            accent: "#7c3aed".to_string(),
            ..crate::identity::DeckIdentity::default()
        }),
    };
    let response = match handle_refine_deck(State(state(drive.clone())), user, Json(request)).await
    {
        Ok(Json(response)) => response,
        Err((status, body)) => {
            assert!(false, "refine failed: {status} {body:?}");
            return;
        }
    };
    assert_eq!(response.deck.theme.colors.primary, "#7c3aed");
    let stored = match load_presentation_by_id(&drive, "user-a", &deck_id).await {
        Ok(stored) => stored,
        Err(error) => {
            assert!(false, "the refined deck must be stored: {error}");
            return;
        }
    };
    assert_eq!(
        stored.theme.colors.primary, "#7c3aed",
        "the refined deck keeps following the person's identity"
    );
    let chart = stored.slides[0]
        .elements
        .iter()
        .find(|element| element.element_type == "chart");
    let chart = match chart {
        Some(chart) => chart,
        None => {
            assert!(false, "slide 1 must be a chart");
            return;
        }
    };
    let datasets = chart
        .content
        .chart_data
        .as_ref()
        .map(|data| data.datasets.clone())
        .unwrap_or_default();
    assert_eq!(
        datasets.first().map(|dataset| dataset.color.clone()),
        Some("#7c3aed".to_string()),
        "a refined chart uses the identity accent"
    );
}

#[tokio::test]
async fn a_refinement_keeps_a_designed_theme() {
    let drive = MemoryDrive::default();
    let mut deck = create_new_presentation("user-a");
    deck.theme = crate::utils::theme_from_name("dark");
    let deck_id = deck.id.clone();
    save_presentation_to_drive(&drive, "user-a", &deck)
        .await
        .expect("seed");
    let user = SlidesUser::new("user-a", "Alice");
    let request = RefineDeckRequest {
        presentation_id: deck_id.clone(),
        command: "make slide 1 a chart".to_string(),
        slide_index: None,
        identity: Some(crate::identity::DeckIdentity {
            accent: "#7c3aed".to_string(),
            ..crate::identity::DeckIdentity::default()
        }),
    };
    let response = match handle_refine_deck(State(state(drive.clone())), user, Json(request)).await
    {
        Ok(Json(response)) => response,
        Err((status, body)) => {
            assert!(false, "refine failed: {status} {body:?}");
            return;
        }
    };
    assert_eq!(
        response.deck.theme.name, "dark",
        "a deck with a designed theme is not re-themed by a snapshot"
    );
    assert_ne!(response.deck.theme.colors.primary, "#7c3aed");
}

#[test]
fn a_fresh_deck_id_is_unique() {
    assert_ne!(fresh_deck_id(), fresh_deck_id());
}

#[tokio::test]
async fn an_unparseable_model_outline_is_refused_and_nothing_is_stored() {
    let drive = MemoryDrive::default();
    let request = GenerateDeckRequest {
        prompt: "a deck about our results".to_string(),
        page_count: None,
        audience: None,
        theme: None,
        name: None,
        poster: true,
        seed: None,
        model_outline: Some("this is not an outline".to_string()),
        identity: None,
    };
    let error = handle_generate_deck(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(request),
    )
    .await
    .err();
    let (status, Json(body)) = match error {
        Some(error) => error,
        None => {
            assert!(false, "a broken outline must be refused");
            return;
        }
    };
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body.get("code").and_then(|code| code.as_str()),
        Some("slides.deck.unparseable_model_output")
    );
    assert!(
        body.get("error").and_then(|error| error.as_str()).is_some(),
        "the refusal carries a message"
    );
    let stored = drive
        .objects
        .lock()
        .map(|objects| objects.len())
        .unwrap_or(0);
    assert_eq!(stored, 0, "a refused request writes no deck");
}

#[tokio::test]
async fn a_seeded_request_is_repeatable_over_the_wire() {
    let drive = MemoryDrive::default();
    let request = GenerateDeckRequest {
        prompt: "Create a deck about harbour logistics for the board, 6 slides".to_string(),
        page_count: None,
        audience: None,
        theme: None,
        name: None,
        poster: true,
        seed: Some(99),
        model_outline: None,
        identity: None,
    };
    let first = match handle_generate_deck(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(request.clone()),
    )
    .await
    {
        Ok(Json(response)) => response,
        Err((status, body)) => {
            assert!(false, "generation failed: {status} {body:?}");
            return;
        }
    };
    let second = match handle_generate_deck(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(request),
    )
    .await
    {
        Ok(Json(response)) => response,
        Err((status, body)) => {
            assert!(false, "generation failed: {status} {body:?}");
            return;
        }
    };
    assert_eq!(first.deck.id, second.deck.id, "the seed survives the wire");
    assert_eq!(first.deck.slides.len(), second.deck.slides.len());
}
