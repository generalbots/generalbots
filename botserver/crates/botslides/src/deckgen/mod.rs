//! Prompt-to-deck and poster generation (#3095).
//!
//! One prompt produces a designed deck **and** a poster:
//!
//! ```text
//! prompt ─► parse ─► outline (DeckSpec) ─► layout (trusted components) ─► deck + poster
//!              ▲                                                     │
//!              └──────────── refinement command ◄─────────────────────┘
//! ```
//!
//! The outline builder is offline and deterministic: the same prompt always
//! produces the same deck, and nothing in the pipeline needs a model to answer
//! a request. The outline is a *spec* of data — layout names, titles, bullets,
//! a chart kind and its numbers — and the layout engine is the only thing that
//! turns that spec into elements. That is the whole security contract: a payload
//! can choose which trusted component is used and what words go inside it, and
//! can never contribute markup. A future model hook plugs in at
//! [`build_outline`], producing the same spec type.
//!
//! Refinement commands are typed in [`parse::Refinement`], applied by
//! [`refine::apply_refinement`] and recorded by [`history`], so "make slide 3 a
//! chart" and "regenerate slide 5" change exactly one slide and stay in history.

pub mod history;
pub mod layout;
pub mod outline;
pub mod parse;
mod prompt_scan;
pub mod refine;
pub mod spec;
mod wire;

pub use history::{
    append_history, deck_history_path, history_entry, load_history, HistoryEntry,
    MAX_HISTORY_ENTRIES,
};
pub use layout::{poster_slide_from_spec, slide_from_spec, slides_from_spec, theme_of};
pub use outline::build_outline;
pub use parse::{parse_prompt, parse_refinement, PromptBrief, Refinement};
pub use refine::{apply_refinement, RefineOutcome};
pub use spec::{
    validate_deck_spec, ChartKind, ChartSeriesSpec, ChartSpec, DeckSpec, PosterSpec, SlideLayout,
    SlideSpec, DEFAULT_PAGES, MAX_SLIDES, MIN_SLIDES,
};
pub use wire::{
    DeckHistoryQuery, DeckHistoryResponse, GenerateDeckRequest, GeneratedDeckResponse,
    RefineDeckRequest, RefineDeckResponse,
};

use self::spec::sanitize_text;
use crate::storage::generate_presentation_id;
use crate::types::{Presentation, PresentationTheme, Slide};
use chrono::Utc;

/// A generation request with the prompt's own constraints already resolved.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeckRequest {
    pub prompt: String,
    pub page_count: Option<usize>,
    pub audience: Option<String>,
    pub theme: Option<String>,
    pub name: Option<String>,
    pub poster: bool,
}

/// What one prompt produced.
#[derive(Debug, Clone)]
pub struct DeckArtifacts {
    pub deck: Presentation,
    pub poster: Presentation,
    pub spec: DeckSpec,
    pub brief: PromptBrief,
}

/// Resolves the prompt into the brief the outline builder works from.
///
/// An explicit request field wins over the sentence, so a structured call and a
/// typed sentence end up with the same deck.
fn resolve_brief(request: &DeckRequest) -> PromptBrief {
    let mut brief = parse_prompt(&request.prompt);
    if let Some(audience) = request.audience.as_deref() {
        let audience = sanitize_text(audience, 60);
        if !audience.is_empty() {
            brief.audience = audience;
        }
    }
    if let Some(page_count) = request.page_count {
        brief.page_count = Some(page_count.clamp(MIN_SLIDES, MAX_SLIDES));
    }
    brief
}

fn deck_name(spec: &DeckSpec, request: &DeckRequest) -> String {
    if let Some(name) = request
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        return name.to_string();
    }
    if spec.topic.is_empty() {
        "Generated deck".to_string()
    } else {
        spec.topic.clone()
    }
}

fn poster_name(spec: &DeckSpec) -> String {
    if spec.topic.is_empty() {
        "Generated poster".to_string()
    } else {
        format!("{} poster", spec.topic)
    }
}

fn presentation(
    owner_id: &str,
    name: &str,
    slides: Vec<Slide>,
    theme: PresentationTheme,
) -> Presentation {
    let now = Utc::now();
    Presentation {
        id: generate_presentation_id(),
        name: name.to_string(),
        owner_id: owner_id.to_string(),
        slides,
        theme,
        created_at: now,
        updated_at: now,
        source_bucket: None,
        source_path: None,
    }
}

/// Builds the deck and the poster for one prompt.
///
/// Returns an error only when the produced spec does not validate, which would
/// mean the outline builder drifted from [`validate_deck_spec`].
pub fn generate_deck_and_poster(
    owner_id: &str,
    request: &DeckRequest,
) -> Result<DeckArtifacts, String> {
    let brief = resolve_brief(request);
    let pages = brief
        .page_count
        .unwrap_or(DEFAULT_PAGES)
        .clamp(MIN_SLIDES, MAX_SLIDES);
    let mut spec = build_outline(&brief, pages);
    if let Some(theme) = request
        .theme
        .as_deref()
        .map(str::trim)
        .filter(|theme| !theme.is_empty())
    {
        spec.theme = theme.to_string();
    }
    validate_deck_spec(&spec)?;
    let theme = theme_of(&spec);
    let deck = presentation(
        owner_id,
        &deck_name(&spec, request),
        slides_from_spec(&spec, &theme),
        theme.clone(),
    );
    let poster = if request.poster {
        let poster_slides = vec![poster_slide_from_spec(&spec, &theme)];
        presentation(owner_id, &poster_name(&spec), poster_slides, theme)
    } else {
        presentation(owner_id, &poster_name(&spec), Vec::new(), theme)
    };
    Ok(DeckArtifacts {
        deck,
        poster,
        spec,
        brief,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(prompt: &str) -> DeckRequest {
        DeckRequest {
            prompt: prompt.to_string(),
            poster: true,
            ..DeckRequest::default()
        }
    }

    #[test]
    fn one_prompt_yields_a_deck_and_a_poster() {
        let artifacts = generate_deck_and_poster(
            "owner-1",
            &request("Create a deck about harbour logistics for the board, 6 slides"),
        )
        .expect("generation");
        assert_eq!(artifacts.deck.slides.len(), 6);
        assert_eq!(artifacts.poster.slides.len(), 1);
        assert_eq!(artifacts.poster.slides[0].layout, "poster");
        assert_eq!(artifacts.deck.owner_id, "owner-1");
        assert_ne!(artifacts.deck.id, artifacts.poster.id);
        assert!(artifacts
            .deck
            .slides
            .iter()
            .any(|slide| slide.layout == "chart"));
        assert!(validate_deck_spec(&artifacts.spec).is_ok());
    }

    #[test]
    fn the_requested_page_count_wins_over_the_prompt() {
        let mut ask = request("Create a deck about freight");
        ask.page_count = Some(9);
        let artifacts = generate_deck_and_poster("owner-1", &ask).expect("generation");
        assert_eq!(artifacts.deck.slides.len(), 9);
    }

    #[test]
    fn the_prompt_page_count_is_honoured_without_a_request_field() {
        let artifacts = generate_deck_and_poster(
            "owner-1",
            &request("Create a deck about freight in 12 pages"),
        )
        .expect("generation");
        assert_eq!(artifacts.deck.slides.len(), 12);
    }

    #[test]
    fn the_default_page_count_is_six() {
        let artifacts =
            generate_deck_and_poster("owner-1", &request("Create a deck about freight"))
                .expect("generation");
        assert_eq!(artifacts.deck.slides.len(), DEFAULT_PAGES);
    }

    #[test]
    fn a_poster_can_be_skipped() {
        let mut ask = request("Create a deck about freight");
        ask.poster = false;
        let artifacts = generate_deck_and_poster("owner-1", &ask).expect("generation");
        assert!(artifacts.poster.slides.is_empty());
    }

    #[test]
    fn the_audience_field_overrides_the_prompt() {
        let mut ask = request("Create a deck about freight");
        ask.audience = Some("students".to_string());
        let artifacts = generate_deck_and_poster("owner-1", &ask).expect("generation");
        assert_eq!(artifacts.brief.audience, "students");
        assert!(artifacts.spec.poster.subhead.contains("students"));
    }

    #[test]
    fn a_generated_deck_is_persistable_json() {
        let artifacts = generate_deck_and_poster(
            "owner-1",
            &request("Create a deck about freight for the team"),
        )
        .expect("generation");
        let json = serde_json::to_string(&artifacts.deck).expect("deck json");
        let back: Presentation = serde_json::from_str(&json).expect("deck round trip");
        assert_eq!(back.slides.len(), artifacts.deck.slides.len());
    }
}
