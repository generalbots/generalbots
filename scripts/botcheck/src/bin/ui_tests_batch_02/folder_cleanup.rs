use regex::Regex;

use super::dom::Dom;

fn text_node(dom: &mut Dom, value: &str) -> usize {
    let paragraph = dom.create("p");
    let text = dom.create("#text");
    dom.set_text(text, value);
    dom.append(paragraph, text);
    paragraph
}

fn message_with_files(dom: &mut Dom, heading: &str) -> (usize, usize) {
    let content = dom.create_class("div", "message-content bot-message");
    let heading_node = text_node(dom, heading);
    dom.append(content, heading_node);
    let list = dom.create("ul");
    let first = dom.create("li");
    let second = dom.create("li");
    dom.append(list, first);
    dom.append(list, second);
    dom.append(content, list);
    (content, list)
}

fn vm_drop_orphan_file_list(dom: &mut Dom, content: usize) {
    let lists = dom.query_selector_all(content, "ul, ol");
    for list in lists {
        let items = dom.query_selector_all(list, "li");
        for item in items {
            if dom.query_selector(item, ".gb-attachment").is_some() {
                continue;
            }
            if dom.text_content(item).trim().is_empty() {
                dom.remove(item);
            }
        }
        if dom.query_selector(list, "li").is_some() {
            continue;
        }
        let heading = dom.previous_element_sibling(list);
        dom.remove(list);
        if let Some(heading_node) = heading {
            let text = dom.text_content(heading_node).trim().to_lowercase();
            let is_heading = Regex::new(r"^(files|arquivos)\s*:?$")
                .map(|re| re.is_match(&text))
                .unwrap_or(false);
            if is_heading {
                dom.remove(heading_node);
            }
        }
    }
}

fn count(dom: &Dom, root: usize, selector: &str) -> usize {
    dom.query_selector_all(root, selector).len()
}

#[test]
fn chat_file_list_cleanup_matches_the_browser_regression() {
    {
        let mut dom = Dom::new();
        let (content, _) = message_with_files(&mut dom, "Files");
        vm_drop_orphan_file_list(&mut dom, content);
        assert_eq!(count(&dom, content, "li"), 0, "empty bullets removed");
        assert_eq!(count(&dom, content, "ul"), 0, "empty list removed");
        assert_eq!(count(&dom, content, "p"), 0, "Files heading removed");
    }
    {
        let mut dom = Dom::new();
        let (content, _) = message_with_files(&mut dom, "Arquivos");
        vm_drop_orphan_file_list(&mut dom, content);
        assert_eq!(count(&dom, content, "ul"), 0, "Arquivos list removed");
        assert_eq!(count(&dom, content, "p"), 0, "Arquivos heading removed");
    }
    {
        let mut dom = Dom::new();
        let content = dom.create_class("div", "message-content bot-message");
        let heading = text_node(&mut dom, "Files");
        dom.append(content, heading);
        let list = dom.create("ul");
        let item = dom.create("li");
        let item_text = text_node(&mut dom, "report.pdf");
        dom.append(item, item_text);
        dom.append(list, item);
        dom.append(content, list);
        vm_drop_orphan_file_list(&mut dom, content);
        assert_eq!(count(&dom, content, "li"), 1, "real bullet kept");
        assert_eq!(count(&dom, content, "ul"), 1, "real list kept");
        let headings = dom.nodes[content]
            .children
            .iter()
            .filter(|child| dom.nodes[**child].tag == "P")
            .count();
        assert_eq!(headings, 1, "heading kept with a real list");
    }
    {
        let mut dom = Dom::new();
        let content = dom.create_class("div", "message-content bot-message");
        let list = dom.create("ul");
        let item = dom.create("li");
        let span = dom.create_class("span", "gb-attachment");
        dom.append(item, span);
        dom.append(list, item);
        dom.append(content, list);
        vm_drop_orphan_file_list(&mut dom, content);
        assert_eq!(count(&dom, content, "li"), 1, "card item kept");
    }
    {
        let mut dom = Dom::new();
        let content = dom.create_class("div", "message-content bot-message");
        let paragraph = text_node(&mut dom, "All good.");
        dom.append(content, paragraph);
        vm_drop_orphan_file_list(&mut dom, content);
        assert_eq!(count(&dom, content, "p"), 1, "plain paragraph kept");
    }
}
