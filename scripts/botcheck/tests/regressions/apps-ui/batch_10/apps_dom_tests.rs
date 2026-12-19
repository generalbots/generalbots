use crate::apps_ui::batch_10::batch_common::apps_dom::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn listener(calls: Rc<RefCell<Vec<String>>>, label: &'static str) -> Listener {
        let boxed: Box<dyn FnMut(&Event)> = Box::new(move |_event: &Event| {
            calls.borrow_mut().push(label.to_string());
        });
        Rc::new(RefCell::new(boxed))
    }

    #[test]
    fn selector_matches_id_class_attr_and_tag() {
        let element = make_element("button");
        element.set_attribute("id", "save");
        element.class_add("primary");
        element.class_add("big");
        element.set_attribute("data-kind", "action");
        assert!(matches_selector(&element, "#save"));
        assert!(matches_selector(&element, ".primary"));
        assert!(matches_selector(&element, "[data-kind]"));
        assert!(matches_selector(&element, "[data-kind=\"action\"]"));
        assert!(matches_selector(&element, "button"));
        assert!(matches_selector(&element, "BUTTON"));
        assert!(!matches_selector(&element, "#other"));
        assert!(!matches_selector(&element, ".missing"));
        assert!(!matches_selector(&element, "[data-kind=\"other\"]"));
        assert!(!matches_selector(&element, "div"));
        assert!(!matches_selector(&element, "   "));
    }

    #[test]
    fn class_list_and_attributes_match_js_semantics() {
        let element = make_element("div");
        assert!(!element.class_contains("a"));
        assert!(element.class_toggle("a", None));
        assert!(element.class_contains("a"));
        assert!(!element.class_toggle("a", Some(false)));
        assert!(!element.class_contains("a"));
        assert!(element.class_toggle("a", Some(true)));
        assert!(element.class_toggle("a", Some(true)));
        assert_eq!(element.class_name(), "a");
        element.set_class_name("x y");
        element.class_remove("x");
        assert_eq!(element.class_name(), "y");
        element.set_attribute("id", "root");
        assert_eq!(element.id(), "root");
        assert_eq!(element.get_attribute("id"), Some("root".to_string()));
        element.set_attribute("aria-label", "Save");
        assert_eq!(element.get_attribute("aria-label"), Some("Save".to_string()));
        element.remove_attribute("aria-label");
        assert_eq!(element.get_attribute("aria-label"), None);
        assert_eq!(element.tag_name(), "DIV");
    }

    #[test]
    fn children_inner_html_and_queries_walk_descendants() {
        let root = make_element("div");
        let child = make_element("span");
        child.set_attribute("id", "one");
        child.class_add("row");
        let grandchild = make_element("button");
        grandchild.set_attribute("data-role", "edit");
        child.append_child(&grandchild);
        root.append_child(&child);
        assert_eq!(root.children().len(), 1);
        assert_eq!(root.query_selector_all(".row").len(), 1);
        assert!(same_node(
            &root.query_selector("#one").unwrap_or_else(|| make_element("none")),
            &child
        ));
        assert!(same_node(
            &root.query_selector("[data-role=\"edit\"]").unwrap_or_else(|| make_element("none")),
            &grandchild
        ));
        assert!(root.query_selector(".missing").is_none());
        root.set_inner_html("<b>hello</b>");
        assert_eq!(root.inner_html(), "<b>hello</b>");
        assert_eq!(root.children().len(), 1);
        root.set_inner_html("");
        assert_eq!(root.inner_html(), "");
        assert!(root.children().is_empty());
        root.remove_child(&child);
        assert!(root.children().is_empty());
    }

    #[test]
    fn events_click_focus_and_bounding_rect_match_sandbox() {
        let element = make_element("button");
        let calls = Rc::new(RefCell::new(Vec::new()));
        let first = listener(Rc::clone(&calls), "first");
        let second = listener(Rc::clone(&calls), "second");
        element.add_event_listener("click", first.clone());
        element.add_event_listener("click", second.clone());
        assert!(element.click());
        assert_eq!(*calls.borrow(), vec!["first", "second"]);
        element.remove_event_listener("click", &first);
        element.click();
        assert_eq!(*calls.borrow(), vec!["first", "second", "second"]);
        let event = Event::new("custom", Some(element.clone()), Some(element.clone()));
        event.prevent_default();
        event.stop_propagation();
        assert!(event.default_prevented());
        assert!(event.propagation_stopped());
        assert!(event.target.is_some());
        assert!(event.current_target.is_some());
        element.focus();
        assert!(element.is_focused());
        assert!(element.closest().is_none());
        element.set_pointer_capture();
        let rect = element.bounding_rect();
        assert_eq!(rect.width, 100);
        assert_eq!(rect.height, 40);
        assert_eq!(rect.bottom, 40);
        element.set_style("display", "none");
        assert_eq!(element.style_value("display"), Some("none".to_string()));
        element.set_dataset("path", "a/mix.mp3");
        assert_eq!(element.dataset_value("path"), Some("a/mix.mp3".to_string()));
    }

    #[test]
    fn document_register_queries_and_document_events() {
        let document = Document::new(Some("loading"));
        assert_eq!(document.ready_state(), "loading");
        let body = document.body();
        let field = document.register("file-list", Some("div"));
        field.set_text_content("ready");
        assert_eq!(document.get_element_by_id("file-list").map(|node| node.text_content()), Some("ready".to_string()));
        assert!(same_node(
            &document.query_selector("#file-list").unwrap_or_else(|| make_element("none")),
            &field
        ));
        assert!(document.get_element_by_id("missing").is_none());
        assert!(document.query_selector(".anything").is_none());
        assert!(document.query_selector_all("div").is_empty());
        let text = document.create_text_node("hello");
        assert_eq!(text.node_type, 3);
        assert_eq!(text.text_content, "hello");
        let created = document.create_element("input");
        assert_eq!(created.tag_name(), "INPUT");
        body.append_child(&field);
        assert_eq!(body.children().len(), 1);
        let calls = Rc::new(RefCell::new(Vec::new()));
        let handler = listener(Rc::clone(&calls), "doc-ready");
        document.add_event_listener("ready", handler.clone());
        let event = Event::new("ready", None, None);
        assert!(document.dispatch_event(&event));
        assert_eq!(*calls.borrow(), vec!["doc-ready"]);
        document.remove_event_listener("ready", &handler);
        document.dispatch_event(&event);
        assert_eq!(*calls.borrow(), vec!["doc-ready"]);
        document.set_hidden(true);
        assert!(document.hidden());
        assert_eq!(document.document_element().tag_name(), "HTML");
    }

    #[test]
    fn memory_storage_and_flush_rounds() {
        let mut storage = memory_storage(&[("a", "1")]);
        assert_eq!(storage.get_item("a"), Some("1".to_string()));
        assert_eq!(storage.get_item("missing"), None);
        storage.set_item("b", "2");
        storage.set_item("a", "3");
        assert_eq!(storage.get_item("a"), Some("3".to_string()));
        storage.remove_item("a");
        assert_eq!(storage.get_item("a"), None);
        assert_eq!(flush(None), 16);
        assert_eq!(flush(Some(4)), 4);
        let mut seen = Vec::new();
        let count = flush_rounds(Some(3), |round| seen.push(round));
        assert_eq!(count, 3);
        assert_eq!(seen, vec![0, 1, 2]);
        let mut total = 0;
        flush_rounds(None, |_| total += 1);
        assert_eq!(total, 16);
    }

    #[test]
    fn read_suite_reads_shipped_campaigns_module() {
        let source = read_suite("campaigns/campaigns-recovery.js").unwrap_or_default();
        assert!(source.contains("studio-monitor-body"));
        assert!(source.contains("__gbRecovery"));
        assert!(read_suite("missing/does-not-exist.js").is_err());
    }

    #[test]
    fn event_reentrant_dom_mutation_does_not_panic() {
        let element = make_element("div");
        let calls = Rc::new(RefCell::new(Vec::new()));
        let target = element.clone();
        let calls_in = calls.clone();
        let boxed: Box<dyn FnMut(&Event)> = Box::new(move |_event: &Event| {
            target.set_attribute("data-clicked", "yes");
            calls_in.borrow_mut().push("clicked".to_string());
        });
        let handler: Listener = Rc::new(RefCell::new(boxed));
        element.add_event_listener("click", handler);
        element.click();
        assert_eq!(element.get_attribute("data-clicked"), Some("yes".to_string()));
        assert_eq!(*calls.borrow(), vec!["clicked"]);
    }
