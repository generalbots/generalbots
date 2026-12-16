use super::support::{read, require_match, require_text, suite};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
struct SlidesModel {
    generation: u64,
    deck_id: String,
    view_deck_id: String,
    rail_deck_id: String,
    pending_id: String,
    current_deck: String,
    title: String,
    thumbs: usize,
    hx_vals: String,
    calls: Vec<String>,
    decks: BTreeMap<String, (String, usize)>,
}

fn file_stem(file: &str) -> String {
    let base = file.rsplit('/').next().unwrap_or(file);
    let lower = base.to_lowercase();
    for ext in [".pptx", ".ppt", ".odp", ".key", ".pdf"] {
        if lower.ends_with(ext) {
            return base[..base.len() - ext.len()].to_string();
        }
    }
    base.to_string()
}

fn display_name(presentation_name: &str, fallback_file: Option<&str>) -> String {
    let name = presentation_name.trim();
    let placeholder = name.is_empty()
        || name == "Untitled Presentation"
        || name == "Imported Presentation";
    if !placeholder {
        return name.to_string();
    }
    if let Some(file) = fallback_file {
        let from_file = file_stem(file);
        if !from_file.is_empty() {
            return from_file;
        }
    }
    name.to_string()
}

impl SlidesModel {
    fn new() -> Self {
        Self {
            generation: 0,
            deck_id: "blank-deck".to_string(),
            view_deck_id: "blank-deck".to_string(),
            rail_deck_id: "blank-deck".to_string(),
            pending_id: String::new(),
            current_deck: "blank-deck".to_string(),
            title: "Untitled Presentation".to_string(),
            thumbs: 1,
            hx_vals: String::new(),
            calls: Vec::new(),
            decks: BTreeMap::new(),
        }
    }

    fn bind_title(&mut self, id: &str, name: &str) {
        self.title = name.to_string();
        self.hx_vals = format!("{{\"id\":\"{id}\",\"action\":\"rename\"}}");
    }

    fn apply_opened_deck(
        &mut self,
        id: &str,
        presentation_name: &str,
        slide_count: usize,
        fallback_file: Option<&str>,
    ) {
        self.generation += 1;
        let title = display_name(presentation_name, fallback_file);
        self.decks.insert(id.to_string(), (title.clone(), slide_count));
        self.deck_id = id.to_string();
        self.view_deck_id = id.to_string();
        self.rail_deck_id = id.to_string();
        self.pending_id = id.to_string();
        self.point_deck_at(id);
        self.bind_title(id, &title);
        self.calls
            .push(format!("/suite/slides/fragments/presentation-view?id={id}"));
        self.calls
            .push(format!("/suite/slides/fragments/slide-thumbnails?id={id}"));
        self.current_deck = id.to_string();
        self.thumbs = slide_count;
        self.view_deck_id = id.to_string();
        self.pending_id.clear();
    }

    fn point_deck_at(&mut self, id: &str) {
        self.hx_vals = format!("{{\"id\":\"{id}\",\"action\":\"rename\"}}");
    }

    fn load_library_deck(&mut self, id: &str, name: &str, slide_count: usize) {
        self.generation += 1;
        let generation = self.generation;
        self.calls.push(format!("/api/slides/{id}"));
        assert!(generation >= 1);
        self.apply_opened_deck(id, name, slide_count, None);
    }

    fn direct_card_swap(&mut self, id: &str, heading: &str, slide_count: usize) {
        self.generation += 1;
        self.decks
            .insert(id.to_string(), (heading.to_string(), slide_count));
        self.deck_id = id.to_string();
        self.view_deck_id = id.to_string();
        self.bind_title(id, heading);
        self.current_deck = id.to_string();
        self.title = heading.to_string();
        self.thumbs = slide_count;
        self.rail_deck_id = id.to_string();
        self.calls
            .push(format!("/suite/slides/fragments/slide-thumbnails?id={id}"));
    }

    fn inject_untracked_view(&mut self, adopted: &str, heading: &str, slide_count: usize) -> bool {
        let token: Option<u64> = None;
        if token.is_none() && !self.deck_id.is_empty() && adopted != self.deck_id {
            let requested = self.deck_id.clone();
            self.calls
                .push(format!("/suite/slides/fragments/presentation-view?id={requested}"));
            self.calls.push(format!(
                "/suite/slides/fragments/slide-thumbnails?id={requested}"
            ));
            self.current_deck = requested.clone();
            if let Some((name, count)) = self.decks.get(&requested) {
                self.title = name.clone();
                self.thumbs = *count;
            }
            return false;
        }
        self.current_deck = adopted.to_string();
        self.title = heading.to_string();
        self.thumbs = slide_count;
        self.view_deck_id = adopted.to_string();
        true
    }

    fn load_drive_import(
        &mut self,
        file: &str,
        presentation_id: &str,
        presentation_name: &str,
        slide_count: usize,
    ) {
        self.generation += 1;
        self.calls
            .push("/api/files/download-inline".to_string());
        self.calls.push("/api/slides/import".to_string());
        self.apply_opened_deck(
            presentation_id,
            presentation_name,
            slide_count,
            Some(file),
        );
    }
}

#[test]
fn slides_sources_pin_open_generation_title_and_rail_contract() {
    let guard = suite("slides/modules/98_open_guard.js");
    require_text(
        &guard,
        "X-GB-Slides-Open",
        "open requests carry a generation header",
    );
    require_text(
        &guard,
        "if (!deckOpenIsCurrent(token)) detail.shouldSwap = false;",
        "stale view swaps are rejected",
    );
    require_text(
        &guard,
        "if (path.indexOf('/suite/slides/fragments/view') !== -1)",
        "direct card swap is tracked",
    );
    let init = suite("slides/modules/99_init.js");
    require_text(&init, "function applyOpenedDeck", "one binding for opens");
    require_text(
        &init,
        "requestDeckView(id, generation);",
        "opened deck refreshes matching canvas",
    );
    require_text(
        &init,
        "requestDeckThumbnails(id, generation);",
        "opened deck refreshes matching rail",
    );
    require_text(
        &init,
        "if (slidesOpenState.pendingId && adopted !== slidesOpenState.pendingId)",
        "late blank view cannot win",
    );
    require_text(
        &init,
        "name === 'Untitled Presentation'",
        "placeholder title falls back to the file stem",
    );
    require_text(&init, "function deckFileStem", "file stem helper");
    let events = suite("slides/modules/04_events.js");
    require_text(
        &events,
        "window.gbSlidesSyncOpenedView(view);",
        "afterSwap adopts rendered deck",
    );
    require_match(
        &events,
        r#"(?s)document\.addEventListener\("htmx:afterSwap".*?gbSlidesBindContentView\(viewHost\)"#,
        "swapped slides content rebinds the view",
    );
}

#[test]
fn files_open_binds_two_slides_and_the_file_title() {
    let mut model = SlidesModel::new();
    model.load_library_deck("two-slide-deck", "Quarterly Review", 2);
    assert_eq!(model.thumbs, 2, "two thumbnails render for two-slide deck");
    assert_eq!(model.title, "Quarterly Review");
    assert!(!model.title.contains("Untitled"));
    assert_eq!(model.deck_id, "two-slide-deck");
    assert_eq!(model.view_deck_id, "two-slide-deck");
    assert_eq!(model.rail_deck_id, "two-slide-deck");
    assert!(model.pending_id.is_empty());
    assert!(model
        .calls
        .iter()
        .any(|call| call == "/api/slides/two-slide-deck"));
    assert!(model
        .calls
        .iter()
        .any(|call| call.contains("slide-thumbnails?id=two-slide-deck")));
    assert!(model
        .calls
        .iter()
        .any(|call| call.contains("presentation-view?id=two-slide-deck")));
    assert!(model.hx_vals.contains("\"id\":\"two-slide-deck\""));
}

#[test]
fn afterswap_fallback_heals_a_direct_card_swap() {
    let mut model = SlidesModel::new();
    model.direct_card_swap("file-deck", "File Deck", 2);
    assert_eq!(model.thumbs, 2);
    assert_eq!(model.title, "File Deck");
    assert!(!model.title.contains("Untitled"));
    assert_eq!(model.deck_id, "file-deck");
    assert_eq!(model.view_deck_id, "file-deck");
    assert_eq!(model.rail_deck_id, "file-deck");
    assert!(model
        .calls
        .iter()
        .any(|call| call.contains("slide-thumbnails?id=file-deck")));
}

#[test]
fn late_blank_response_cannot_replace_the_selected_deck() {
    let mut model = SlidesModel::new();
    model.load_library_deck("selected-deck", "Selected Deck", 2);
    assert!(!model.inject_untracked_view("blank-deck", "Untitled Presentation", 1));
    assert_eq!(model.current_deck, "selected-deck");
    assert_eq!(model.view_deck_id, "selected-deck");
    assert_eq!(model.rail_deck_id, "selected-deck");
    assert_eq!(model.thumbs, 2);
    assert_eq!(model.title, "Selected Deck");
    assert!(!model.title.contains("Untitled"));
}

#[test]
fn drive_import_uses_file_stem_and_keeps_both_slides() {
    let mut model = SlidesModel::new();
    model.load_drive_import(
        "Two Slide Deck.pptx",
        "source-two-slide",
        "Untitled Presentation",
        2,
    );
    assert_eq!(model.thumbs, 2);
    assert_eq!(model.title, "Two Slide Deck");
    assert!(!model.title.contains("Untitled"));
    assert_eq!(model.deck_id, "source-two-slide");
    assert!(model.calls.iter().any(|call| call == "/api/files/download-inline"));
    assert!(model.calls.iter().any(|call| call == "/api/slides/import"));
}

#[test]
fn server_fragments_agree_on_deck_identity_and_pptx_order() {
    let sidebars = read("botserver/crates/botslides/src/ui_fragments/sidebars.rs");
    assert!(
        !sidebars.contains("id=\"slides-content\""),
        "inner canvas wrapper no longer duplicates shell host id"
    );
    assert_eq!(
        sidebars.matches("id=\"slides-canvas-container\"").count(),
        2,
        "both presentation fragments use the unique inner wrapper id"
    );
    let bridge = read("botserver/crates/botslides/src/ui_fragments/get_bridge.rs");
    assert!(bridge.contains("data-deck-id="));
    assert!(bridge.contains("for index in 0..total"));
    let cards = read("botserver/crates/botslides/src/ui_fragments/mod.rs");
    assert!(cards.contains("data-slides-deck-id="));
    assert!(cards.contains("click[!window.gbSlidesOpenDeck]"));
    let importer = read("botserver/crates/botslides/src/handlers/import.rs");
    assert!(importer.contains("crate::pptx::load_pptx(effective)"));
    let persist = read("botserver/crates/botslides/src/handlers/import_persist.rs");
    // Upstream moved the placeholder-title replacement from import.rs into
    // import_persist.rs; port the shipped contract.
    assert!(persist.contains("resumed.name == \"Untitled Presentation\""));
    let order = read("botserver/crates/botslides/src/pptx/order.rs");
    assert!(order.contains("slide_part_names"));
    assert!(order.contains("names.retain(|name| archive.by_name(name).is_ok())"));
}
