//! Deterministic Slides MVP sample deck and idempotent tenant fixture (#4776).
//!
//! The fixture is a four-slide deck with a title, bullets, an image and a
//! table, plus speaker notes on every slide. Its identity is derived from the
//! sample branch and owner (UUID-shaped FNV seed), its timestamps are fixed and
//! its ids are content-deterministic, so repeated seeding writes nothing new.
//! All text comes from the localized copy table and contains no PII or secrets.

use crate::storage::{
    create_new_presentation, load_presentation_by_id, save_presentation_pptx,
    save_presentation_to_drive, DriveOps, PRESENTATION_NOT_FOUND,
};
use crate::types::{
    ElementContent, ElementStyle, Presentation, SlideElement, TableCell, TableData,
};
use crate::utils::{create_content_slide, create_default_theme, create_title_slide};
use crate::layouts::create_image_slide;
use serde::Serialize;

pub use crate::mvp_fixture_locales::{
    normalized_locale, sample_deck_copy, SampleDeckCopy, SAMPLE_LOCALE_CODES,
};

const SAMPLE_SEED: u64 = 0x4776_0000_0000_0001;
const SAMPLE_SALT: &str = "slides-mvp-sample-deck";

/// Stable fixture version returned by the release-safe live seed endpoint.
pub const FIXTURE_VERSION: &str = "slides-mvp-v1";

/// A tiny synthetic 1x1 PNG used as the fixture image (data URI, offline).
pub const SAMPLE_IMAGE_DATA_URI: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";

/// Serializable result of the idempotent sample-deck seed endpoint.
#[derive(Debug, Clone, Serialize)]
pub struct FixtureSeedOutcome {
    pub fixture: String,
    pub id: String,
    pub name: String,
    pub created: bool,
    pub branch_id: String,
    pub locale: String,
    pub slides: usize,
    pub notes: usize,
}

/// Result of seeding the sample deck into one verified owner namespace.
#[derive(Debug)]
pub enum SeedSampleOutcome {
    /// The deck did not exist and was written (with its `.pptx` package).
    Created(Presentation),
    /// The deck already existed; nothing was overwritten.
    Existing(Presentation),
}

fn escape_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn set_text(element: &mut SlideElement, text: &str, html: String) {
    element.content.text = Some(text.to_string());
    element.content.html = Some(html);
}

fn table_element(copy: &SampleDeckCopy) -> SlideElement {
    let row = |cells: [&str; 2]| {
        cells
            .iter()
            .map(|content| TableCell {
                content: (*content).to_string(),
                ..Default::default()
            })
            .collect::<Vec<_>>()
    };
    SlideElement {
        id: uuid::Uuid::new_v4().to_string(),
        element_type: "table".to_string(),
        x: 60.0,
        y: 140.0,
        width: 760.0,
        height: 300.0,
        rotation: 0.0,
        content: ElementContent {
            table_data: Some(TableData {
                rows: 3,
                cols: 2,
                cells: vec![
                    row(copy.table_header),
                    row(copy.table_rows[0]),
                    row(copy.table_rows[1]),
                ],
                col_widths: vec![420.0, 340.0],
                row_heights: vec![80.0, 110.0, 110.0],
            }),
            ..Default::default()
        },
        style: ElementStyle {
            font_size: Some(14.0),
            ..Default::default()
        },
        animations: Vec::new(),
        z_index: 2,
        locked: false,
    }
}

fn image_element(copy: &SampleDeckCopy) -> SlideElement {
    SlideElement {
        id: uuid::Uuid::new_v4().to_string(),
        element_type: "image".to_string(),
        x: 130.0,
        y: 130.0,
        width: 700.0,
        height: 380.0,
        rotation: 0.0,
        content: ElementContent {
            text: Some(copy.media_caption.to_string()),
            src: Some(SAMPLE_IMAGE_DATA_URI.to_string()),
            ..Default::default()
        },
        style: ElementStyle::default(),
        animations: Vec::new(),
        z_index: 2,
        locked: false,
    }
}

/// Builds the deterministic, localized four-slide sample deck for one scope.
///
/// `branch_id` and `owner_id` scope the stable deck id and timestamps; a fresh
/// sample tenant/branch therefore gets its own deck and reruns resolve to the
/// same id. The returned deck has four slides:
/// 1. title + subtitle, 2. three agenda bullets, 3. image, 4. 3x2 table, and
/// every slide carries speaker notes.
pub fn sample_mvp_deck(owner_id: &str, branch_id: &str, locale: &str) -> Presentation {
    let copy = sample_deck_copy(locale);
    let theme = create_default_theme();
    let mut deck = create_new_presentation(owner_id);
    deck.name = copy.deck_name.to_string();

    let mut title = create_title_slide(&theme);
    set_text(
        &mut title.elements[0],
        copy.title,
        format!("<h1>{}</h1>", escape_text(copy.title)),
    );
    set_text(
        &mut title.elements[1],
        copy.subtitle,
        format!("<p>{}</p>", escape_text(copy.subtitle)),
    );
    title.notes = Some(copy.notes[0].to_string());

    let mut bullets = create_content_slide(&theme);
    set_text(
        &mut bullets.elements[0],
        copy.agenda_title,
        format!("<h2>{}</h2>", escape_text(copy.agenda_title)),
    );
    let agenda_text = copy.agenda_items.join("\n");
    let agenda_html = format!(
        "<ul>{}</ul>",
        copy.agenda_items
            .iter()
            .map(|item| format!("<li>{}</li>", escape_text(item)))
            .collect::<String>()
    );
    let body = &mut bullets.elements[1];
    set_text(body, &agenda_text, agenda_html);
    body.style.bullet = Some("\u{2022}".to_string());
    bullets.notes = Some(copy.notes[1].to_string());

    let mut media = create_image_slide(&theme);
    set_text(
        &mut media.elements[0],
        copy.media_title,
        format!("<h2>{}</h2>", escape_text(copy.media_title)),
    );
    if let Some(placeholder) = media.elements.get_mut(1) {
        *placeholder = image_element(copy);
    }
    media.notes = Some(copy.notes[2].to_string());

    let mut table_slide = create_content_slide(&theme);
    set_text(
        &mut table_slide.elements[0],
        copy.table_title,
        format!("<h2>{}</h2>", escape_text(copy.table_title)),
    );
    if let Some(placeholder) = table_slide.elements.get_mut(1) {
        *placeholder = table_element(copy);
    }
    table_slide.notes = Some(copy.notes[3].to_string());

    deck.slides = vec![title, bullets, media, table_slide];
    let scope = format!("{branch_id}:{owner_id}");
    crate::deckgen::seed::stamp_presentation(&mut deck, SAMPLE_SEED, &scope, SAMPLE_SALT);
    deck
}

/// Stable deck id for one branch/owner scope and locale-independent seed.
pub fn sample_mvp_deck_id(owner_id: &str, branch_id: &str) -> String {
    sample_mvp_deck(owner_id, branch_id, "en").id
}

/// Seeds the sample deck and its PPTX copy into the owner's namespace once.
///
/// A second call for the same scope reads the stored deck and returns
/// [`SeedSampleOutcome::Existing`] without rewriting the JSON or package.
pub async fn seed_sample_deck<D: DriveOps>(
    drive: &D,
    owner_id: &str,
    branch_id: &str,
    locale: &str,
) -> Result<SeedSampleOutcome, String> {
    let deck = sample_mvp_deck(owner_id, branch_id, locale);
    match load_presentation_by_id(drive, owner_id, &deck.id).await {
        Ok(existing) => Ok(SeedSampleOutcome::Existing(existing)),
        Err(error) if error == PRESENTATION_NOT_FOUND => {
            let pptx = crate::pptx::export_to_pptx(&deck)?;
            save_presentation_to_drive(drive, owner_id, &deck).await?;
            save_presentation_pptx(drive, owner_id, &deck.id, &pptx).await?;
            Ok(SeedSampleOutcome::Created(deck))
        }
        Err(error) => Err(error),
    }
}

/// Release-safe idempotent seed entry used by `POST /api/slides/fixture`.
///
/// Unlike the demo-boot hook in `botserver`, this path is always compiled and
/// writes only into the verified caller's own `users/{owner}` namespace with a
/// deterministic branch/owner-scoped id. A rerun returns `created: false` and
/// leaves the stored JSON and PPTX untouched, so operator edits are preserved.
pub async fn ensure_slides_fixture<D: DriveOps>(
    drive: &D,
    owner_id: &str,
    branch_id: &str,
    locale: &str,
) -> Result<FixtureSeedOutcome, String> {
    let locale = normalized_locale(locale);
    let outcome = seed_sample_deck(drive, owner_id, branch_id, locale).await?;
    let (created, deck) = match outcome {
        SeedSampleOutcome::Created(deck) => (true, deck),
        SeedSampleOutcome::Existing(deck) => (false, deck),
    };
    let notes = deck
        .slides
        .iter()
        .filter(|slide| slide.notes.as_deref().is_some_and(|text| !text.trim().is_empty()))
        .count();
    Ok(FixtureSeedOutcome {
        fixture: FIXTURE_VERSION.to_string(),
        id: deck.id,
        name: deck.name,
        created,
        branch_id: branch_id.to_string(),
        locale: locale.to_string(),
        slides: deck.slides.len(),
        notes,
    })
}
