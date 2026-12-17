use std::cell::RefCell;
use std::rc::Rc;

use super::*;

fn build_doc() -> (Document, TNode) {
    let doc = create_document();
    let body = doc.body();
    (doc, body)
}

#[test]
fn text_dom_elements_attributes_queries_and_events() {
    let (doc, body) = build_doc();
    let root = doc.create_element("div");
    root.set_attribute("id", "root");
    root.set_attribute("data-doc-id", "a");
    root.dataset_set("docId", "a");
    body.append_child(&root);
    let p = doc.create_element("p");
    p.set_attribute("data-key", "k");
    let strong = doc.create_element("strong");
    let text = doc.create_text_node("Bold");
    strong.append_child(&text);
    p.append_child(&strong);
    root.append_child(&p);
    assert_eq!(root.text_content(), "Bold");
    assert_eq!(doc.get_element_by_id("root").map(|n| n.ptr_eq(&root)), Some(true));
    assert_eq!(doc.query_selector_all("p[data-key=\"k\"]").len(), 1);
    assert!(strong.matches("strong"));
    assert!(p.matches("p[data-key]"));
    assert_eq!(root.dataset_get("docId").as_deref(), Some("a"));
    assert_eq!(root.child_nodes()[0].ptr_eq(&p), true);
    assert!(p.next_sibling().is_none());
    let later = doc.create_element("span");
    root.append_child(&later);
    assert_eq!(p.next_sibling().map(|n| n.ptr_eq(&later)), Some(true));
    let log = Rc::new(RefCell::new(Vec::new()));
    let log_clone = Rc::clone(&log);
    root.add_event_listener(
        "click",
        Rc::new(move |event: &TextEvent| {
            log_clone.borrow_mut().push(format!("{}", event.event_type));
        }),
    );
    let child = doc.create_element("span");
    root.append_child(&child);
    child.dispatch_event("click");
    assert_eq!(*log.borrow(), vec!["click"]);
    p.set_text_content("Plain");
    assert_eq!(p.text_content(), "Plain");
    assert_eq!(p.child_nodes().len(), 1);
    root.remove_child(&p);
    assert_eq!(root.child_nodes().len(), 2);
    assert!(p.parent_node().is_none());
}

#[test]
fn text_dom_walker_ranges_and_offsets() {
    let (doc, body) = build_doc();
    let article = doc.create_element("article");
    body.append_child(&article);
    let a = doc.create_text_node("Hello ");
    let b = doc.create_element("strong");
    let b_text = doc.create_text_node("bold");
    b.append_child(&b_text);
    let c = doc.create_text_node(" world");
    article.append_child(&a);
    article.append_child(&b);
    article.append_child(&c);
    assert_eq!(text_of(&article), "Hello bold world");
    let nodes = text_nodes(&article);
    assert_eq!(nodes.len(), 3);
    let node_refs: Vec<TNode> = nodes
        .iter()
        .map(|n| TNode::Text(Rc::clone(n)))
        .collect();
    assert_eq!(global_offset(&article, &node_refs[1], 2), 8);
    let (located, local) = locate(&article, 8);
    assert_eq!(located.map(|n| n.borrow().data.clone()).as_deref(), Some("bold"));
    assert_eq!(local, 2);
    assert!(top_ancestor(&a).ptr_eq(&doc.document_element()));
    let mut walker = doc.create_tree_walker(article.clone());
    assert_eq!(
        walker.next_node().map(|n| n.text_content()).as_deref(),
        Some("Hello ")
    );
    assert_eq!(
        walker.next_node().map(|n| n.text_content()).as_deref(),
        Some("bold")
    );
    assert_eq!(
        walker.next_node().map(|n| n.text_content()).as_deref(),
        Some(" world")
    );
    assert!(walker.next_node().is_none());
    assert!(walker.current_node.is_none());

    let mut range = doc.create_range();
    range.select_node_contents(&article);
    assert_eq!(range.to_string(), "Hello bold world");
    range.set_start(&node_refs[1], 1);
    range.set_end(&node_refs[2], 3);
    assert_eq!(range.to_string(), "old wo");
    let mut collapsed = range.clone_range();
    collapsed.collapse(true);
    assert_eq!(collapsed.to_string(), "");
    let mut fragment_range = doc.create_range();
    fragment_range.set_start(&node_refs[0], 6);
    fragment_range.set_end(&node_refs[1], 4);
    assert_eq!(fragment_range.to_string(), "bold");

    let mut deletion = doc.create_range();
    deletion.select_node_contents(&article);
    deletion.set_start(&node_refs[0], 3);
    deletion.set_end(&node_refs[2], 2);
    deletion.delete_contents();
    assert_eq!(text_of(&article), "Helorld");
    assert_eq!(deletion.to_string(), "");
}

#[test]
fn text_dom_split_insert_and_delete_operations() {
    let (doc, body) = build_doc();
    let host = doc.create_element("div");
    body.append_child(&host);
    let text_node = match doc.create_text_node("abcdef") {
        TNode::Text(data) => data,
        _ => {
            assert!(false, "expected text node");
            return;
        }
    };
    let host_ref = TNode::Text(Rc::clone(&text_node));
    host.append_child(&host_ref);
    let tail = split_text(&text_node, 2);
    assert_eq!(text_node.borrow().data, "ab");
    assert_eq!(tail.borrow().data, "cdef");
    assert_eq!(host.child_nodes().len(), 2);
    assert_eq!(host.text_content(), "abcdef");
    delete_data(&tail, 1, 2);
    assert_eq!(tail.borrow().data, "cf");
    insert_data(&tail, 1, "XY");
    assert_eq!(tail.borrow().data, "cXYf");
    assert_eq!(host.text_content(), "abcXYf");

    let inner = doc.create_element("em");
    inner.set_text_content("Z");
    let mut range = doc.create_range();
    range.set_start(&TNode::Text(Rc::clone(&tail)), 2);
    range.set_end(&TNode::Text(Rc::clone(&tail)), 2);
    range.insert_node(&inner);
    assert_eq!(host.text_content(), "abcXZYf");
    assert_eq!(
        host.query_selector("em").map(|n| n.text_content()).as_deref(),
        Some("Z")
    );

    let fragment = doc.create_document_fragment();
    let x = doc.create_element("i");
    x.set_text_content("x");
    let y = doc.create_element("i");
    y.set_text_content("y");
    fragment.append_child(&x);
    fragment.append_child(&y);
    let last_text = match host.child_nodes().last() {
        Some(TNode::Text(text)) => TNode::Text(Rc::clone(text)),
        _ => {
            assert!(false, "expected trailing text node");
            return;
        }
    };
    let mut insert_at = doc.create_range();
    let offset = char_len(&last_text.text_content());
    insert_at.set_start(&last_text, offset);
    insert_at.set_end(&last_text, offset);
    insert_at.insert_node(&fragment);
    assert_eq!(host.text_content(), "abcXZYfxy");
    assert_eq!(doc.query_selector_all("i").len(), 2);
}
