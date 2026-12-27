//! #4776 — offline regressions for the deterministic Slides MVP fixture.

use super::mvp_fixture::{
    sample_deck_copy, sample_mvp_deck, sample_mvp_deck_id, seed_sample_deck, SeedSampleOutcome,
    SAMPLE_IMAGE_DATA_URI, SAMPLE_LOCALE_CODES,
};
use crate::storage::{
    list_presentations_from_drive, load_presentation_by_id, DriveOps, PRESENTATION_NOT_FOUND,
};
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

    async fn list_objects(&self, bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        let needle = format!("{bucket}/{prefix}");
        let objects = self.objects.lock().map_err(|error| error.to_string())?;
        let mut keys: Vec<String> = objects
            .keys()
            .filter(|key| key.starts_with(&needle))
            .map(|key| key[needle.len()..].to_string())
            .collect();
        keys.sort();
        Ok(keys)
    }

    async fn delete_object(&self, bucket: &str, key: &str) -> Result<(), String> {
        let mut objects = self.objects.lock().map_err(|error| error.to_string())?;
        objects.remove(&format!("{bucket}/{key}"));
        Ok(())
    }
}

#[test]
fn sample_deck_is_a_deterministic_localized_four_slide_fixture() {
    let owner = "sample-user";
    let branch = "sample-branch";
    let deck = sample_mvp_deck(owner, branch, "en");
    assert_eq!(deck.owner_id, owner);
    assert_eq!(deck.slides.len(), 4, "fixture must have four slides");
    assert_eq!(deck.slides[0].layout, "title");
    assert_eq!(deck.slides[1].layout, "content");
    assert_eq!(deck.slides[2].layout, "image");
    assert_eq!(deck.slides[3].layout, "content");

    let copy = sample_deck_copy("en");
    assert_eq!(deck.name, copy.deck_name);
    let first_text = deck.slides[0]
        .elements
        .first()
        .and_then(|element| element.content.text.as_deref());
    assert_eq!(first_text, Some(copy.title));
    let agenda = deck.slides[1]
        .elements
        .get(1)
        .and_then(|element| element.content.html.as_deref())
        .unwrap_or("");
    assert!(agenda.contains("<ul>") && agenda.contains(copy.agenda_items[0]));
    assert!(deck.slides[1]
        .elements
        .iter()
        .any(|element| element.style.bullet.is_some()));

    let image = deck.slides[2]
        .elements
        .iter()
        .find(|element| element.element_type == "image")
        .expect("image element on slide 3");
    assert_eq!(image.content.src.as_deref(), Some(SAMPLE_IMAGE_DATA_URI));

    let table = deck.slides[3]
        .elements
        .iter()
        .find(|element| element.element_type == "table")
        .and_then(|element| element.content.table_data.as_ref())
        .expect("table data on slide 4");
    assert_eq!(table.rows, 3);
    assert_eq!(table.cols, 2);
    assert_eq!(table.cells[0][0].content, copy.table_header[0]);
    assert_eq!(table.cells[0][1].content, copy.table_header[1]);
    assert_eq!(table.cells[2][1].content, copy.table_rows[1][1]);

    for (index, slide) in deck.slides.iter().enumerate() {
        assert_eq!(slide.notes.as_deref(), Some(copy.notes[index]));
        assert!(!slide.notes.as_deref().unwrap_or("").trim().is_empty());
    }

    let first_json = serde_json::to_string(&deck).expect("serialize fixture");
    let second = sample_mvp_deck(owner, branch, "en");
    assert_eq!(
        first_json,
        serde_json::to_string(&second).expect("serialize rerun"),
        "fixture must be byte-for-byte deterministic"
    );
    assert_eq!(deck.id, sample_mvp_deck_id(owner, branch));
    assert_eq!(deck.id.len(), 36);
    assert_ne!(deck.id, sample_mvp_deck("other-user", branch, "en").id);
    assert_ne!(deck.id, sample_mvp_deck(owner, "other-branch", "en").id);
    assert_eq!(deck.created_at, second.created_at);
    assert_eq!(deck.updated_at, second.updated_at);
}

#[test]
fn sample_deck_copy_covers_all_ten_locales_with_safe_synthetic_text() {
    let english = sample_deck_copy("en");
    for locale in SAMPLE_LOCALE_CODES {
        let copy = sample_deck_copy(locale);
        for value in [
            copy.deck_name,
            copy.title,
            copy.subtitle,
            copy.agenda_title,
            copy.media_title,
            copy.media_caption,
            copy.table_title,
            copy.table_header[0],
            copy.table_header[1],
            copy.table_rows[0][0],
            copy.table_rows[0][1],
            copy.table_rows[1][0],
            copy.table_rows[1][1],
            copy.notes[0],
            copy.notes[1],
            copy.notes[2],
            copy.notes[3],
        ] {
            assert!(!value.trim().is_empty(), "{locale} has empty sample text");
        }
        for item in copy.agenda_items {
            assert!(!item.trim().is_empty(), "{locale} has an empty agenda item");
        }
        let deck = sample_mvp_deck("sample-user", "sample-branch", locale);
        assert_eq!(deck.name, copy.deck_name);
        assert_eq!(deck.slides.len(), 4);
    }
    assert_ne!(sample_deck_copy("pt-BR").deck_name, english.deck_name);
    assert_ne!(sample_deck_copy("ja").deck_name, english.deck_name);
    assert_eq!(sample_deck_copy("pt-br").deck_name, sample_deck_copy("pt-BR").deck_name);
    assert_eq!(sample_deck_copy("unknown").deck_name, english.deck_name);

    let json = serde_json::to_string(&sample_mvp_deck("sample-user", "sample-branch", "en"))
        .expect("serialize fixture");
    let lowered = json.to_ascii_lowercase();
    for marker in [
        "@",
        "http://",
        "https://",
        "password",
        "secret",
        "api_key",
        "bearer",
    ] {
        assert!(
            !lowered.contains(marker),
            "sample fixture must stay free of PII/secrets marker {marker}"
        );
    }
}

#[tokio::test]
async fn seeding_sample_deck_is_idempotent_and_owner_scoped() {
    let drive = MemoryDrive::default();
    let first = seed_sample_deck(&drive, "sample-user", "sample-branch", "en")
        .await
        .expect("first seed");
    let deck = match first {
        SeedSampleOutcome::Created(deck) => deck,
        SeedSampleOutcome::Existing(_) => panic!("first seed must create the deck"),
    };
    let json_key = format!("gbo/users/sample-user/presentations/{}.json", deck.id);
    let pptx_key = format!("gbo/users/sample-user/presentations/{}.pptx", deck.id);
    let json_before = {
        let objects = drive.objects.lock().expect("objects");
        assert_eq!(objects.len(), 2, "deck JSON and preserved PPTX are written");
        assert!(objects.contains_key(&json_key));
        assert!(
            objects
                .get(&pptx_key)
                .is_some_and(|bytes| bytes.starts_with(b"PK")),
            "the seeded copy is a real PPTX package"
        );
        objects.get(&json_key).cloned().unwrap_or_default()
    };

    let second = seed_sample_deck(&drive, "sample-user", "sample-branch", "en")
        .await
        .expect("second seed");
    match second {
        SeedSampleOutcome::Existing(existing) => assert_eq!(existing.id, deck.id),
        SeedSampleOutcome::Created(_) => panic!("rerun must not create a second deck"),
    }
    let json_after = {
        let objects = drive.objects.lock().expect("objects");
        assert_eq!(objects.len(), 2, "rerun must not duplicate rows or objects");
        objects.get(&json_key).cloned().unwrap_or_default()
    };
    assert_eq!(json_before, json_after, "rerun keeps the stored bytes");

    let listed = list_presentations_from_drive(&drive, "sample-user")
        .await
        .expect("list sample decks");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, deck.id);
    assert_eq!(listed[0].slide_count, 4);

    let other = seed_sample_deck(&drive, "other-user", "sample-branch", "en")
        .await
        .expect("other owner seed");
    match other {
        SeedSampleOutcome::Created(other_deck) => {
            assert_ne!(other_deck.id, deck.id);
            assert_eq!(other_deck.owner_id, "other-user");
        }
        SeedSampleOutcome::Existing(_) => panic!("another owner has its own namespace"),
    }
    match load_presentation_by_id(&drive, "other-user", &deck.id).await {
        Err(error) => assert_eq!(error, PRESENTATION_NOT_FOUND),
        Ok(_) => panic!("a foreign owner must never read the sample deck"),
    }
}

#[test]
fn sample_deck_round_trips_pptx_with_notes_table_and_image() {
    let deck = sample_mvp_deck("sample-user", "sample-branch", "en");
    let bytes = crate::pptx::export_to_pptx(&deck).expect("export sample deck");
    let rerun = crate::pptx::export_to_pptx(&sample_mvp_deck(
        "sample-user",
        "sample-branch",
        "en",
    ))
    .expect("export sample deck again");
    assert_eq!(bytes, rerun, "PPTX export is deterministic");

    let imported = crate::pptx::load_pptx(&bytes).expect("import exported sample deck");
    assert_eq!(imported.slides.len(), 4);
    for (original, reopened) in deck.slides.iter().zip(imported.slides.iter()) {
        assert_eq!(
            reopened.notes.as_deref(),
            original.notes.as_deref(),
            "speaker notes survive export and re-import"
        );
    }
    assert!(
        imported.slides[2]
            .elements
            .iter()
            .any(|element| element.element_type == "image"),
        "the image slide exports and re-imports a picture"
    );
    let reopened_table = imported.slides[3]
        .elements
        .iter()
        .find(|element| element.element_type == "table")
        .and_then(|element| element.content.table_data.as_ref())
        .expect("table re-imported on slide 4");
    let copy = sample_deck_copy("en");
    assert_eq!(reopened_table.rows, 3);
    assert_eq!(reopened_table.cols, 2);
    assert_eq!(reopened_table.cells[0][0].content, copy.table_header[0]);
    assert_eq!(reopened_table.cells[1][0].content, copy.table_rows[0][0]);
}

#[test]
fn botsampledocs_sample_pptx_imports_offline() {
    let bytes = include_bytes!("../../../../botsampledocs/cases/PPTX-BOARD-01.pptx");
    let deck = crate::pptx::load_pptx(bytes).expect("sample PPTX from botsampledocs imports");
    assert!(!deck.slides.is_empty(), "sample PPTX has slides");
}
