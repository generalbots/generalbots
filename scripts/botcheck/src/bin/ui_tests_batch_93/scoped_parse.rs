#[derive(Clone, Debug)]
pub struct Node {
    pub tag: Option<String>,
    pub text: String,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

pub fn parse_into(nodes: &mut Vec<Node>, root: usize, html: &str) {
    let bytes = html.as_bytes();
    let mut stack = vec![root];
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            match html[i..].find('>') {
                Some(offset) => {
                    let end = i + offset;
                    let inside = html[i + 1..end].trim();
                    if inside.starts_with('/') {
                        if stack.len() > 1 {
                            stack.pop();
                        }
                    } else if !inside.starts_with('!') {
                        let raw_tag = match inside.split_whitespace().next() {
                            Some(part) => part,
                            None => "",
                        };
                        let tag = raw_tag.trim_end_matches('/').to_ascii_lowercase();
                        let node = nodes.len();
                        nodes.push(Node {
                            tag: Some(tag.clone()),
                            text: String::new(),
                            parent: None,
                            children: Vec::new(),
                        });
                        let parent = match stack.last() {
                            Some(parent) => *parent,
                            None => root,
                        };
                        nodes[node].parent = Some(parent);
                        nodes[parent].children.push(node);
                        if !inside.ends_with('/') && tag != "br" && tag != "img" {
                            stack.push(node);
                        }
                    }
                    i = end + 1;
                }
                None => {
                    let node = nodes.len();
                    nodes.push(Node {
                        tag: None,
                        text: html[i..].to_string(),
                        parent: Some(root),
                        children: Vec::new(),
                    });
                    nodes[root].children.push(node);
                    break;
                }
            }
        } else {
            let next = match html[i..].find('<') {
                Some(offset) => i + offset,
                None => bytes.len(),
            };
            if next > i {
                let node = nodes.len();
                nodes.push(Node {
                    tag: None,
                    text: html[i..next].to_string(),
                    parent: None,
                    children: Vec::new(),
                });
                let parent = match stack.last() {
                    Some(parent) => *parent,
                    None => root,
                };
                nodes[node].parent = Some(parent);
                nodes[parent].children.push(node);
            }
            i = next;
        }
    }
}
