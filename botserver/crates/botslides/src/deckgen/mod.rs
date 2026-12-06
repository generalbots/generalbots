//! Prompt-to-deck and poster generation (#3095).
//!
//! One prompt produces a designed deck **and** a poster:
//!
//! ```text
//! prompt ─► parse ─► outline (DeckSpec) ─► layout (trusted components) ─► deck + poster
//!              ▲            ▲                                        │
//!              │            └── model answer (parse_model_outline)    │
//!              └──────────── refinement command ◄────────────────────┘
//! ```
//!
//! The pipeline is offline and deterministic: the same prompt (and, when the
//! request carries one, the same seed) always produces the same deck, and
//! nothing here calls a model. A model answer is *input data*: it is read by
//! [`parse_model_outline`] into the same [`DeckSpec`] the offline builder
//! produces, and an answer that cannot be read as slides is refused whole with
//! a [`DeckError`] — never a half-written deck.
//!
//! The outline is a spec of data — layout names, titles, bullets, a chart kind
//! and its numbers — and [`layout`] is the only thing that turns that spec into
//! elements. That is the security contract: a payload can choose which trusted
//! component is used and what words go inside it, and can never contribute
//! markup.
//!
//! Refinement commands are typed in [`parse::Refinement`], applied by
//! [`refine::apply_refinement`] and recorded by [`history`], so "make slide 3 a
//! chart" and "regenerate slide 5" change exactly one slide and stay in history.

pub mod generate;
pub mod history;
pub mod layout;
pub mod model_output;
pub mod outline;
pub mod parse;
mod prompt_scan;
pub mod refine;
pub mod refusal;
pub mod seed;
pub mod spec;
mod wire;

pub use generate::{generate_deck_and_poster, DeckArtifacts, DeckRequest};
pub use history::{
    append_history, deck_history_path, history_entry, load_history, HistoryEntry,
    MAX_HISTORY_ENTRIES,
};
pub use layout::{poster_slide_from_spec, slide_from_spec, slides_from_spec, theme_of};
pub use model_output::parse_model_outline;
pub use outline::build_outline;
pub use parse::{parse_prompt, parse_refinement, PromptBrief, Refinement};
pub use refine::{apply_refinement, RefineOutcome};
pub use refusal::{DeckError, DeckResult};
pub use seed::{seeded_id, seeded_time, stable_hash};
pub use spec::{
    validate_deck_spec, ChartKind, ChartSeriesSpec, ChartSpec, DeckSpec, PosterSpec, SlideLayout,
    SlideSpec, DEFAULT_PAGES, MAX_SLIDES, MIN_SLIDES,
};
pub use wire::{
    DeckHistoryQuery, DeckHistoryResponse, GenerateDeckRequest, GeneratedDeckResponse,
    RefineDeckRequest, RefineDeckResponse,
};
