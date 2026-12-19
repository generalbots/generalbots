use super::*;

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
