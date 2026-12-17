use std::cell::RefCell;
use std::rc::Rc;

use super::*;

fn el(doc: &Document, tag: &str) -> NodeRef {
    let node = doc.create_element(tag);
    doc.body().append_child(&node);
    node
}

#[test]
fn mini_dom_document_and_parsing_fixture() {
    let doc = create_document();
    assert_eq!(doc.ready_state, "complete");
    assert_eq!(doc.document_element().tag_name(), "HTML");
    assert_eq!(doc.body().parent_element().map(|p| p.tag_name()).as_deref(), Some("HTML"));
    let host = el(&doc, "div");
    host.set_attribute("id", "board");
    host.set_attribute("data-room", "a&b");
    host.set_inner_html(
        "<!-- hidden --><p class=\"lead first\" data-x='a b'>Hello &amp; <b>world</b></p><img src=\"x\"><br/>text",
    );
    assert_eq!(host.children().len(), 4);
    let Some(p) = host.query_selector("p.lead.first[data-x=\"a b\"]") else {
        assert!(false, "paragraph");
        return;
    };
    assert_eq!(p.text_content(), "Hello & world");
    assert_eq!(host.inner_html().contains("<!--"), false);
    assert_eq!(host.inner_html().contains("<img src=\"x\">"), true);
    assert_eq!(decode("&lt;a&gt;&quot;b&#39;&amp;"), "<a>\"b'&");
    let attrs = parse_attributes(" id=\"x\" disabled data-v='1 2' ");
    assert_eq!(attrs, vec![
        ("id".to_string(), "x".to_string()),
        ("disabled".to_string(), String::new()),
        ("data-v".to_string(), "1 2".to_string()),
    ]);
    assert_eq!(doc.get_element_by_id("board").map(|n| n.node_type()), Some(1));
}

#[test]
fn mini_dom_selectors_and_queries_fixture() {
    let doc = create_document();
    let list = el(&doc, "ul");
    list.set_attribute("id", "notes");
    let one = doc.create_element("li");
    one.class_add(&["note", "hot"]);
    one.set_attribute("data-key", "a");
    let two = doc.create_element("li");
    two.class_add(&["note"]);
    list.append_child(&one);
    list.append_child(&two);
    assert_eq!(parse_selector("ul li.note, #notes > [data-key=\"a\"]").len(), 2);
    assert_eq!(parse_complex("ul li").len(), 2);
    assert_eq!(doc.query_selector_all("li.note").len(), 2);
    assert!(one.matches("ul li.hot[data-key]"));
    assert_eq!(one.closest("ul#notes").map(|n| n.tag_name()).as_deref(), Some("UL"));
    assert!(list.contains(&one));
    assert!(!one.contains(&list));
    assert_eq!(one.parent_element().map(|n| n.tag_name()).as_deref(), Some("UL"));
    assert_eq!(one.next_element_sibling().map(|n| n.tag_name()).as_deref(), Some("LI"));
    assert!(doc.contains(&one));
}

#[test]
fn mini_dom_attributes_classes_dataset_and_style() {
    let doc = create_document();
    let node = el(&doc, "button");
    node.set_attribute("CLASS", "a b");
    node.class_add(&["c"]);
    assert!(node.class_contains("a"));
    assert!(node.class_contains("c"));
    node.class_remove(&["b", "missing"]);
    assert_eq!(node.class_contains("b"), false);
    assert_eq!(node.class_toggle("on", None), true);
    assert_eq!(node.class_toggle("on", Some(false)), false);
    node.dataset_set("inviteId", "42");
    assert_eq!(node.get_attribute("data-invite-id").as_deref(), Some("42"));
    assert_eq!(node.dataset_get("inviteId").as_deref(), Some("42"));
    assert!(node.dataset_has("inviteId"));
    node.dataset_remove("inviteId");
    assert!(!node.dataset_has("inviteId"));
    node.set_style("position", "relative");
    assert_eq!(node.style("position"), "relative");
    node.remove_style("position");
    assert_eq!(node.style("position"), "");
    node.set_attribute("required", "required");
    node.set_attribute("type", "submit");
    assert_eq!(node.borrow().required, true);
    assert_eq!(node.borrow().input_type, "submit");
    node.remove_attribute("required");
    assert_eq!(node.borrow().required, false);
}

#[test]
fn mini_dom_events_bubble_click_and_removal() {
    let doc = create_document();
    let parent = el(&doc, "div");
    let child = doc.create_element("button");
    parent.append_child(&child);
    let log = Rc::new(RefCell::new(Vec::<String>::new()));
    let parent_log = Rc::clone(&log);
    parent.add_event_listener(
        "click",
        Rc::new(move |_: &Event, node: &NodeRef| {
            parent_log.borrow_mut().push(format!("parent:{}", node.tag_name()));
        }),
    );
    let child_log = Rc::clone(&log);
    let child_listener: Listener = Rc::new(move |event: &Event, node: &NodeRef| {
        child_log.borrow_mut().push(format!("child:{}", node.tag_name()));
        event.prevent_default();
    });
    child.add_event_listener("click", Rc::clone(&child_listener));
    assert_eq!(child.click(), false);
    assert_eq!(*log.borrow(), vec!["child:BUTTON", "parent:DIV"]);
    child.remove_event_listener("click", &child_listener);
    log.borrow_mut().clear();
    assert_eq!(child.click(), true);
    let stop = Rc::new(move |event: &Event, _: &NodeRef| event.stop_propagation());
    child.add_event_listener("click", stop);
    assert_eq!(child.click(), true);
    assert_eq!(*log.borrow(), vec!["parent:DIV"]);
}

#[test]
fn mini_dom_focus_inert_and_blur() {
    let doc = create_document();
    let field = el(&doc, "input");
    assert!(field.focus());
    assert!(doc.active_element().map(|n| Rc::ptr_eq(&n, &field)).unwrap_or(false));
    field.blur();
    assert!(doc.active_element().is_none());
    let group = el(&doc, "div");
    group.set_attribute("inert", "");
    let nested = doc.create_element("button");
    group.append_child(&nested);
    assert!(nested.is_inert());
    assert_eq!(nested.focus(), false);
    assert!(doc.active_element().is_none());
}

#[test]
fn mini_dom_tree_mutation_clone_and_insert_adjacent() {
    let doc = create_document();
    let parent = el(&doc, "div");
    let a = doc.create_element("span");
    a.set_attribute("id", "a");
    let b = doc.create_element("span");
    b.set_attribute("id", "b");
    parent.append_child(&a);
    parent.insert_before(&b, Some(&a));
    assert_eq!(parent.children()[0].id(), "b");
    assert!(b.is_connected());
    let moved = doc.create_element("p");
    b.append_child(&moved);
    assert_eq!(b.children().len(), 1);
    parent.insert_adjacent_element("afterbegin", &moved);
    assert_eq!(parent.children()[0].tag_name(), "P");
    assert_eq!(parent.children().len(), 3);
    let after = doc.create_element("em");
    parent.insert_adjacent_element("beforeend", &after);
    let after_b = doc.create_element("i");
    b.insert_adjacent_element("afterend", &after_b);
    let before_b = doc.create_element("u");
    b.insert_adjacent_element("beforebegin", &before_b);
    assert_eq!(parent.children().len(), 5);
    let clone = parent.clone_node(false);
    assert_eq!(clone.children().len(), 0);
    let deep = parent.clone_node(true);
    assert_eq!(deep.children().len(), parent.children().len());
    let imported = doc.import_node(&a, true);
    assert_eq!(imported.id(), "a");
    a.set_text_content("hi");
    assert_eq!(a.text_content(), "hi");
    parent.replace_children(&[doc.create_text_node("only")]);
    assert_eq!(parent.text_content(), "only");
    let Some(old) = parent.first_child() else {
        assert!(false, "text");
        return;
    };
    let replacement = doc.create_element("b");
    old.replace_with(&replacement);
    assert_eq!(parent.first_child().map(|n| n.tag_name()).as_deref(), Some("B"));
    replacement.remove();
    assert_eq!(parent.children().len(), 0);
}

#[test]
fn mini_dom_labels_tables_and_rect() {
    let doc = create_document();
    let wrap = el(&doc, "div");
    wrap.set_inner_html(
        "<label for=\"pick\">Pick</label><label><input id=\"pick\"><span>inner</span></label>",
    );
    let Some(input) = doc.get_element_by_id("pick") else {
        assert!(false, "input");
        return;
    };
    let found = input.labels();
    assert_eq!(found.len(), 2);
    let table_host = el(&doc, "div");
    table_host.set_inner_html(
        "<table><tbody><tr><td>A</td><th>B</th></tr><tr><td>C</td></tr></tbody></table>",
    );
    let Some(table) = table_host.query_selector("table") else {
        assert!(false, "table");
        return;
    };
    assert_eq!(table.t_bodies().len(), 1);
    let rows = table.rows();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].cells().len(), 2);
    assert_eq!(rows[0].cells()[1].cell_index(), 1);
    assert_eq!(rows[1].section_row_index(), 1);
    let node = el(&doc, "canvas");
    node.set_rect(Rect {
        top: 10.0,
        bottom: 90.0,
        left: 20.0,
        right: 240.0,
        width: 220.0,
        height: 80.0,
    });
    assert_eq!(node.get_bounding_rect().width, 220.0);
    assert_eq!(node.get_bounding_rect().left, 20.0);
}
