//! Port of `botui/ui/suite/tests/issue_3774_slides_open_generation.js` (#3774).

#[cfg(test)]
mod tests {
    use crate::batch::common::read_repo;

    #[derive(Clone)]
    struct Deck {
        name: String,
        slides: usize,
    }

    #[derive(Clone)]
    struct Request {
        kind: &'static str,
        id: String,
        source: &'static str,
        generation: usize,
        released: bool,
    }

    struct SlidesOpen {
        decks: Vec<(String, Deck)>,
        queue_dispatch: bool,
        generation: usize,
        deck_id: String,
        view_deck_id: String,
        rail_deck_id: String,
        pending_id: String,
        title: String,
        hx_vals: String,
        presentation_id: String,
        collab: Vec<String>,
        status: String,
        canvas_epoch: usize,
        canvas_deck: Option<String>,
        rail: Option<(String, usize)>,
        scope_connected: bool,
        owner_closed: bool,
        calls: Vec<Request>,
        queued: Vec<Request>,
        in_flight: Vec<(&'static str, usize)>,
    }

    impl SlidesOpen {
        fn boot(decks: Vec<(&str, &str, usize)>, queue_dispatch: bool) -> Self {
            Self {
                decks: decks
                    .into_iter()
                    .map(|(id, name, slides)| {
                        (id.to_string(), Deck { name: name.to_string(), slides })
                    })
                    .collect(),
                queue_dispatch,
                generation: 0,
                deck_id: String::new(),
                view_deck_id: String::new(),
                rail_deck_id: String::new(),
                pending_id: String::new(),
                title: "Untitled Presentation".to_string(),
                hx_vals: String::new(),
                presentation_id: "blank-deck".to_string(),
                collab: Vec::new(),
                status: String::new(),
                canvas_epoch: 0,
                canvas_deck: None,
                rail: None,
                scope_connected: true,
                owner_closed: false,
                calls: Vec::new(),
                queued: Vec::new(),
                in_flight: Vec::new(),
            }
        }

        fn deck(&self, id: &str) -> Deck {
            self.decks
                .iter()
                .find(|(key, _)| key.as_str() == id)
                .map(|(_, deck)| deck.clone())
                .unwrap_or(Deck { name: String::new(), slides: 0 })
        }

        fn begin_open(&mut self) -> usize {
            self.generation += 1;
            self.pending_id.clear();
            self.generation
        }

        fn open_current(&self, generation: usize) -> bool {
            generation == self.generation && self.scope_connected && !self.owner_closed
        }

        fn point_deck_at(&mut self, id: &str) {
            if id.is_empty() || id == "current" || id == "new" {
                return;
            }
            self.presentation_id = id.to_string();
            self.hx_vals = format!("{{\"id\":\"{id}\",\"action\":\"rename\"}}");
            self.collab.push(self.presentation_id.clone());
        }

        fn bind_title(&mut self, id: &str, name: &str) {
            if !name.is_empty() {
                self.title = name.to_string();
            }
            self.hx_vals = format!("{{\"id\":\"{id}\",\"action\":\"rename\"}}");
        }

        fn request(&mut self, kind: &'static str, id: &str, generation: usize) {
            let source = if kind == "presentation-view" {
                "#slides-content"
            } else {
                "#sidebar-thumbs"
            };
            let request = Request {
                kind,
                id: id.to_string(),
                source,
                generation,
                released: false,
            };
            if self.queue_dispatch {
                if self.in_flight.iter().any(|(src, _)| *src == source) {
                    self.queued.retain(|item| item.source != source);
                    self.queued.push(request);
                    return;
                }
                let index = self.calls.len();
                self.calls.push(request);
                self.in_flight.push((source, index));
            } else {
                self.calls.push(request);
            }
        }

        fn settle(&mut self, source: &'static str) {
            if !self.queue_dispatch {
                return;
            }
            self.in_flight.retain(|(src, _)| *src != source);
            if let Some(pos) = self.queued.iter().position(|item| item.source == source) {
                let next = self.queued.remove(pos);
                let index = self.calls.len();
                self.calls.push(next);
                self.in_flight.push((source, index));
            }
        }

        fn apply_opened_deck(&mut self, id: &str, generation: usize) -> bool {
            if !self.open_current(generation) {
                return false;
            }
            let deck = self.deck(id);
            self.deck_id = id.to_string();
            self.view_deck_id = id.to_string();
            self.rail_deck_id = id.to_string();
            self.pending_id = id.to_string();
            self.point_deck_at(id);
            self.bind_title(id, &deck.name);
            self.status = "Opened deck".to_string();
            self.request("presentation-view", id, generation);
            self.request("slide-thumbnails", id, generation);
            true
        }

        fn begin_load(&mut self, id: &str) -> (String, usize) {
            if id.is_empty() || id == "current" || id == "new" {
                return (id.to_string(), 0);
            }
            let generation = self.begin_open();
            let has_rendered = self.canvas_deck.is_some();
            if !has_rendered {
                self.point_deck_at(id);
            }
            self.status = "Opening deck…".to_string();
            (id.to_string(), generation)
        }

        fn load_ok(&mut self, id: &str, generation: usize) {
            if !self.open_current(generation) {
                return;
            }
            let has_rendered = self.canvas_deck.is_some();
            if has_rendered {
                self.point_deck_at(id);
            }
            self.apply_opened_deck(id, generation);
        }

        fn load_fail(&mut self, generation: usize, retryable: bool) {
            if !self.open_current(generation) {
                return;
            }
            if retryable {
                self.status =
                    "Could not read the presentation. Your current deck was not changed — try again."
                        .to_string();
            } else {
                self.status = "Deck not found".to_string();
            }
            if self.canvas_deck.is_some() {
                return;
            }
            self.title = "Deck not found".to_string();
        }

        fn release(&mut self, kind: &'static str, id: &str, generation: Option<usize>) -> bool {
            let Some(pos) = self.calls.iter().position(|request| {
                !request.released
                    && request.kind == kind
                    && request.id == id
                    && generation.map_or(true, |gen| request.generation == gen)
            }) else {
                panic!("a pending {kind} request exists for {id}");
            };
            self.calls[pos].released = true;
            let token = self.calls[pos].generation;
            let source = self.calls[pos].source;
            if !self.open_current(token) {
                self.settle(source);
                return false;
            }
            let deck = self.deck(id);
            if kind == "presentation-view" {
                self.canvas_epoch += 1;
                self.canvas_deck = Some(id.to_string());
                if self.pending_id == id {
                    self.pending_id.clear();
                }
                if self.pending_id.is_empty() {
                    self.deck_id = id.to_string();
                }
                let first_view = self.view_deck_id != id;
                if !deck.name.is_empty()
                    && (first_view || self.title.is_empty() || self.title == "Untitled Presentation")
                {
                    self.bind_title(id, &deck.name);
                }
                self.view_deck_id = id.to_string();
                self.point_deck_at(id);
            } else {
                self.rail_deck_id = id.to_string();
                self.rail = Some((id.to_string(), deck.slides));
            }
            self.settle(source);
            true
        }

        fn explicit_view_generation(&mut self) -> usize {
            self.begin_open()
        }

        fn adopt_tracked_view(&mut self, id: &str, generation: usize) {
            if !self.open_current(generation) {
                return;
            }
            let deck = self.deck(id);
            let first_view = self.view_deck_id != id;
            if self.pending_id == id {
                self.pending_id.clear();
            }
            if self.pending_id.is_empty() {
                self.deck_id = id.to_string();
            }
            if first_view {
                self.bind_title(id, &deck.name);
            }
            self.view_deck_id = id.to_string();
            self.point_deck_at(id);
        }

        fn adopt_untracked_view(&mut self, id: &str) {
            if !self.deck_id.is_empty() && id != self.deck_id {
                // An untracked fragment is not a selection; ask for the open deck again.
                let deck = self.deck_id.clone();
                let generation = self.generation;
                self.request("presentation-view", &deck, generation);
                self.request("slide-thumbnails", &deck, generation);
            }
        }

        fn show_title(&self) -> &str {
            &self.title
        }

        fn shown_deck(&self) -> Option<&str> {
            self.canvas_deck.as_deref()
        }

        fn rail_deck(&self) -> Option<&str> {
            self.rail.as_ref().map(|(id, _)| id.as_str())
        }

        fn thumb_count(&self) -> usize {
            self.rail.as_ref().map(|(_, slides)| *slides).unwrap_or(0)
        }

        fn requests_for<'a>(&self, list: &'a [Request], kind: &str, id: &str) -> Vec<&'a Request> {
            list.iter()
                .filter(|request| request.kind == kind && request.id == id)
                .collect()
        }
    }

    fn three_decks() -> Vec<(&'static str, &'static str, usize)> {
        vec![
            ("A", "QA Deck A", 2),
            ("B", "QA Deck B", 3),
            ("C", "QA Deck C", 4),
        ]
    }

    #[test]
    fn reversed_delivery_keeps_c() {
        let mut app = SlidesOpen::boot(three_decks(), false);
        for id in ["A", "B", "C"] {
            let (_, gen) = app.begin_load(id);
            app.load_ok(id, gen);
        }
        assert!(app.release("presentation-view", "C", None));
        assert!(app.release("slide-thumbnails", "C", None));
        let canvas = app.canvas_epoch;
        let base_collab = app.collab.len();
        assert_eq!(app.show_title(), "QA Deck C");
        assert_eq!(app.shown_deck(), Some("C"));
        assert_eq!(app.rail_deck(), Some("C"));
        assert_eq!(app.thumb_count(), 4);
        assert!(app.hx_vals.contains("\"id\":\"C\""));
        assert_eq!(app.presentation_id, "C");

        for (kind, id) in [
            ("presentation-view", "B"),
            ("slide-thumbnails", "B"),
            ("presentation-view", "A"),
            ("slide-thumbnails", "A"),
        ] {
            assert!(!app.release(kind, id, None), "{kind} {id} late response cancelled");
        }
        assert_eq!(app.canvas_epoch, canvas, "stale response causes no canvas flash");
        assert_eq!(app.show_title(), "QA Deck C");
        assert_eq!(app.shown_deck(), Some("C"));
        assert_eq!(app.rail_deck(), Some("C"));
        assert_eq!(app.thumb_count(), 4);
        assert!(app.hx_vals.contains("\"id\":\"C\""));
        assert_eq!(app.presentation_id, "C");
        assert_eq!(app.collab.len(), base_collab, "stale response does not rebind collaboration");
        assert_eq!(app.deck_id, "C");
    }

    #[test]
    fn rapid_dispatch_keeps_view_and_filmstrip_queues_apart() {
        let mut app = SlidesOpen::boot(three_decks(), true);
        for id in ["A", "B", "C"] {
            let (_, gen) = app.begin_load(id);
            app.load_ok(id, gen);
        }
        assert_eq!(app.requests_for(&app.calls, "presentation-view", "A").len(), 1);
        assert_eq!(app.requests_for(&app.calls, "presentation-view", "C").len(), 0);
        assert_eq!(app.requests_for(&app.queued, "presentation-view", "C").len(), 1);
        assert_eq!(app.requests_for(&app.queued, "slide-thumbnails", "C").len(), 1);
        assert_eq!(app.requests_for(&app.calls, "slide-thumbnails", "A").len(), 1);
        assert_eq!(app.requests_for(&app.queued, "presentation-view", "B").len(), 0);
        assert_eq!(app.requests_for(&app.queued, "slide-thumbnails", "B").len(), 0);

        assert!(!app.release("presentation-view", "A", None));
        assert_eq!(app.requests_for(&app.calls, "presentation-view", "C").len(), 1);
        assert_eq!(
            app.requests_for(&app.calls, "presentation-view", "C")[0].source,
            "#slides-content"
        );
        assert!(app.release("presentation-view", "C", None));
        assert_eq!(app.shown_deck(), Some("C"));
        assert_eq!(app.show_title(), "QA Deck C");

        assert!(!app.release("slide-thumbnails", "A", None));
        assert_eq!(app.requests_for(&app.calls, "slide-thumbnails", "C").len(), 1);
        assert_eq!(
            app.requests_for(&app.calls, "slide-thumbnails", "C")[0].source,
            "#sidebar-thumbs"
        );
        assert!(app.release("slide-thumbnails", "C", None));
        assert_eq!(app.rail_deck(), Some("C"));
        assert_eq!(app.thumb_count(), 4);
        assert_eq!(app.requests_for(&app.calls, "presentation-view", "B").len(), 0);
        assert_eq!(app.requests_for(&app.calls, "slide-thumbnails", "B").len(), 0);
        assert_eq!(app.deck_id, "C");
    }

    #[test]
    fn same_deck_id_guards_generations() {
        let mut app = SlidesOpen::boot(
            vec![("A", "QA Deck A stale", 2), ("B", "QA Deck B", 3)],
            false,
        );
        let (_, first_a) = app.begin_load("A");
        app.load_ok("A", first_a);
        let first_a = app.generation;
        let (_, gen_b) = app.begin_load("B");
        app.load_ok("B", gen_b);
        let first_b = app.generation;
        app.decks[0].1.name = "QA Deck A latest".to_string();
        let (_, gen_a2) = app.begin_load("A");
        app.load_ok("A", gen_a2);
        let second_a = app.generation;
        assert!(second_a > first_a && second_a > first_b);
        assert!(app.release("presentation-view", "A", Some(second_a)));
        assert!(app.release("slide-thumbnails", "A", Some(second_a)));
        let canvas = app.canvas_epoch;
        assert_eq!(app.show_title(), "QA Deck A latest");
        assert!(!app.release("presentation-view", "B", Some(first_b)));
        assert!(!app.release("slide-thumbnails", "B", Some(first_b)));
        assert!(!app.release("presentation-view", "A", Some(first_a)));
        assert!(!app.release("slide-thumbnails", "A", Some(first_a)));
        assert_eq!(app.canvas_epoch, canvas);
        assert_eq!(app.show_title(), "QA Deck A latest");
        assert!(app.hx_vals.contains("\"id\":\"A\""));
        assert_eq!(app.shown_deck(), Some("A"));
        assert_eq!(app.rail_deck(), Some("A"));
    }

    #[test]
    fn failed_latest_load_and_closed_window() {
        let mut app = SlidesOpen::boot(three_decks(), false);
        let (_, gen_a) = app.begin_load("A");
        app.load_ok("A", gen_a);
        assert!(app.release("presentation-view", "A", None));
        assert!(app.release("slide-thumbnails", "A", None));
        let canvas = app.canvas_epoch;

        let (_, gen_b) = app.begin_load("B");
        app.load_fail(gen_b, true);
        assert_eq!(app.deck_id, "A");
        assert_eq!(app.show_title(), "QA Deck A");
        assert_eq!(app.canvas_epoch, canvas);
        assert!(app.hx_vals.contains("\"id\":\"A\""));
        assert_eq!(app.presentation_id, "A");
        assert!(app.status.contains("Could not read"));
        let pending_after_fail = app.calls.iter().filter(|r| !r.released).count();
        assert_eq!(pending_after_fail, 0);

        // Closed owner window ignores the read.
        let mut closed = SlidesOpen::boot(
            vec![("A", "QA Deck A", 2)],
            false,
        );
        closed.canvas_deck = Some("blank-deck".to_string());
        closed.canvas_epoch = 1;
        let (_, gen_closed) = closed.begin_load("A");
        closed.scope_connected = false;
        closed.load_ok("A", gen_closed);
        assert_eq!(closed.calls.len(), 0);
        assert_eq!(closed.presentation_id, "blank-deck");
        assert_eq!(closed.show_title(), "Untitled Presentation");
        assert_eq!(closed.deck_id, "");
    }

    #[test]
    fn fallback_is_tagged_but_untracked_fragments_are_not() {
        let mut app = SlidesOpen::boot(
            vec![("A", "QA Deck A", 2), ("C", "QA Deck C", 4)],
            false,
        );
        let (_, gen_c) = app.begin_load("C");
        app.load_ok("C", gen_c);
        assert!(app.release("presentation-view", "C", None));
        assert!(app.release("slide-thumbnails", "C", None));

        let generation = app.generation;
        app.adopt_untracked_view("A");
        assert_eq!(app.generation, generation);
        assert_eq!(app.deck_id, "C");
        assert_eq!(app.show_title(), "QA Deck C");
        assert!(app.hx_vals.contains("\"id\":\"C\""));
        assert!(app.release("presentation-view", "C", Some(generation)));
        assert!(app.release("slide-thumbnails", "C", Some(generation)));

        let fresh = app.explicit_view_generation();
        assert!(fresh > generation);
        assert!(app.open_current(fresh));
        app.adopt_tracked_view("A", fresh);
        assert_eq!(app.deck_id, "A");
        assert_eq!(app.show_title(), "QA Deck A");
        assert!(app.hx_vals.contains("\"id\":\"A\""));
    }

    #[test]
    fn open_generation_source_contract() {
        let guard = read_repo("botui/ui/suite/slides/modules/98_open_guard.js");
        for needle in [
            "window.__gbSlidesOpenState",
            "generation: 0",
            "deckId: ''",
            "viewDeckId: ''",
            "railDeckId: ''",
            "pendingId: ''",
            "function beginDeckOpen()",
            "slidesOpenState.generation += 1;",
            "function deckOpenIsCurrent(generation)",
            "if (generation !== slidesOpenState.generation) return false;",
            "if (scope && scope.isConnected === false) return false;",
            "if (owner && owner.closed) return false;",
            "headers[\"X-GB-Slides-Open\"] = String(token);",
            "source: '#sidebar-thumbs'",
            "target: '#sidebar-thumbs'",
            "source: '#slides-content'",
            "target: '#slides-content'",
            "'/suite/slides/fragments/slide-thumbnails?id='",
            "'/suite/slides/fragments/presentation-view?id='",
            "function slidesSwapGeneration(view)",
            "document.addEventListener(\"htmx:configRequest\"",
            "path.indexOf('/suite/slides/fragments/view') !== -1",
            "detail.gbSlidesOpenGeneration = generation;",
            "document.addEventListener(\"htmx:beforeSwap\"",
            "if (!deckOpenIsCurrent(token)) detail.shouldSwap = false;",
        ] {
            assert!(guard.contains(needle), "missing open guard contract: {needle}");
        }

        let init = read_repo("botui/ui/suite/slides/modules/99_init.js");
        for needle in [
            "function pointDeckAt(id)",
            "window.__SLIDES_PRESENTATION_ID = id;",
            "function bindDeckTitle(id, name, scope)",
            "function applyOpenedDeck(presentation, id, options)",
            "if (!deckOpenIsCurrent(generation)) return false;",
            "function syncOpenedDeckView(view, requestGeneration)",
            "An untracked fragment is not a new user selection.",
            "function loadDeckById(id)",
            "var generation = beginDeckOpen();",
            "var hasRenderedDeck = !!renderedDeckView(scope);",
            "if (hasRenderedDeck) pointDeckAt(id);",
            "Could not read the presentation. Your current deck was not changed — try again.",
            "if (renderedDeckView(scope)) return;",
            "requestDeckView(id, generation);",
            "requestDeckThumbnails(id, generation);",
        ] {
            assert!(init.contains(needle), "missing slides init contract: {needle}");
        }

        let events = read_repo("botui/ui/suite/slides/modules/04_events.js");
        assert!(events.contains("window.gbSlidesSyncOpenedView(view);"));
        assert!(events.contains("view.dataset.presentationId"));
    }
}
