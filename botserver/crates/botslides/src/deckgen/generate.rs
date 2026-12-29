//! Building the deck and the poster for one request (#3095).
//!
//! The generator is offline and deterministic. The outline comes from the
//! prompt itself ([`build_outline`]) or, when a model authored the content, from
//! the typed answer ([`parse_model_outline`]); in both cases the result is a
//! [`DeckSpec`] of plain data. The layout engine is the only thing that turns
//! that data into slides, so a payload can never contribute markup.
//!
//! The whole request is resolved before anything is built: a refused outline
//! produces [`DeckError`] and no [`DeckArtifacts`], so a caller can never save a
//! half-written deck. A request that carries `seed` gets reproducible ids and
//! timestamps ([`super::seed`]).

use super::model_output::parse_model_outline;
use super::outline::build_outline;
use super::parse::{parse_prompt, PromptBrief};
use super::refusal::{DeckError, DeckResult};
use super::seed;
use super::spec::{
    sanitize_text, validate_deck_spec, DeckSpec, DEFAULT_PAGES, MAX_SLIDES, MIN_SLIDES,
};
use crate::identity::{scale_slide_type, DeckIdentity};
use crate::storage::generate_presentation_id;
use crate::types::{Presentation, PresentationTheme, Slide};
use crate::utils::theme_from_name;
use chrono::Utc;

/// A generation request with the prompt's own constraints already resolved.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DeckRequest {
    pub prompt: String,
    pub page_count: Option<usize>,
    pub audience: Option<String>,
    pub theme: Option<String>,
    pub name: Option<String>,
    pub poster: bool,
    /// Deterministic seed: the same request and seed produce the same ids and
    /// timestamps, so a re-run is byte-identical.
    pub seed: Option<u64>,
    /// The model's own outline, as JSON. When present it replaces the offline
    /// outline; an answer that cannot be read as slides refuses the whole
    /// request instead of producing part of a deck.
    pub model_outline: Option<String>,
    /// Active `--id-*` identity from the Slides shell (#3169). `None` means the
    /// requested snapshot is missing, not "no theme": the documented identity
    /// defaults are used then.
    pub identity: Option<DeckIdentity>,
}

/// What one request produced.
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

/// The model answer, when the request carries one.
fn model_outline_of(request: &DeckRequest) -> Option<&str> {
    request
        .model_outline
        .as_deref()
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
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
        slide_size: None,
        classification: None,
        sections: Vec::new(),
    }
}

/// The theme a request resolves to: an explicit picker preset first, then the
/// identity snapshot, then the outline's own theme through the trusted preset
/// table, then the documented identity defaults (#3169). The words in the
/// prompt never pick a palette.
fn resolve_theme(request: &DeckRequest, spec: &DeckSpec) -> PresentationTheme {
    if let Some(preset) = request
        .theme
        .as_deref()
        .map(str::trim)
        .filter(|theme| !theme.is_empty())
    {
        return theme_from_name(preset);
    }
    if let Some(identity) = request.identity.as_ref() {
        return identity.theme();
    }
    let named = spec.theme.trim();
    if !named.is_empty() && !crate::identity::is_identity_theme(named) {
        return theme_from_name(named);
    }
    DeckIdentity::default().theme()
}

/// What a seeded id is derived from: the prompt, plus the model answer when one
/// authored the content, so two different answers never share an id.
fn seed_subject(request: &DeckRequest) -> String {
    match model_outline_of(request) {
        Some(outline) => format!("{}\n{outline}", request.prompt),
        None => request.prompt.clone(),
    }
}

/// Builds the deck and the poster for one request.
///
/// Returns a typed refusal and builds nothing when the prompt is empty, when the
/// model outline cannot be read as slides, or when the outline does not validate.
pub fn generate_deck_and_poster(
    owner_id: &str,
    request: &DeckRequest,
) -> DeckResult<DeckArtifacts> {
    let brief = resolve_brief(request);
    let mut spec = match model_outline_of(request) {
        Some(outline) => parse_model_outline(outline)?,
        None => {
            if request.prompt.trim().is_empty() {
                return Err(DeckError::EmptyPrompt);
            }
            let pages = brief
                .page_count
                .unwrap_or(DEFAULT_PAGES)
                .clamp(MIN_SLIDES, MAX_SLIDES);
            build_outline(&brief, pages)
        }
    };
    let theme = resolve_theme(request, &spec);
    spec.theme = theme.name.clone();
    validate_deck_spec(&spec).map_err(|detail| DeckError::invalid_spec(&detail))?;
    // The person's text-size preference scales the generated type; a request
    // without a snapshot keeps the layout's own sizes.
    let scale = request
        .identity
        .as_ref()
        .map(DeckIdentity::type_scale)
        .unwrap_or(1.0);
    let mut slides = super::layout::slides_from_spec(&spec, &theme);
    for slide in &mut slides {
        scale_slide_type(slide, scale);
    }
    let poster_slides = if request.poster {
        let mut poster = vec![super::layout::poster_slide_from_spec(&spec, &theme)];
        for slide in &mut poster {
            scale_slide_type(slide, scale);
        }
        poster
    } else {
        Vec::new()
    };
    let mut deck = presentation(owner_id, &deck_name(&spec, request), slides, theme.clone());
    let mut poster = presentation(owner_id, &poster_name(&spec), poster_slides, theme);
    if let Some(seed) = request.seed {
        let subject = seed_subject(request);
        seed::stamp_presentation(&mut deck, seed, &subject, "deck");
        seed::stamp_presentation(&mut poster, seed, &subject, "poster");
    }
    Ok(DeckArtifacts {
        deck,
        poster,
        spec,
        brief,
    })
}

#[cfg(test)]
#[path = "generate_tests.rs"]
mod tests;
