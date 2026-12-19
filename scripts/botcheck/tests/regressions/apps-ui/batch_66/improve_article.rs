use super::support::regex;

#[derive(Clone, Debug)]
pub struct Anchor {
    pub id: String,
    pub doc_id: String,
    pub revision: String,
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub operation: String,
}

#[derive(Clone, Debug)]
pub(crate) struct Article {
    pub(crate) doc_id: String,
    pub(crate) revision: String,
    pub(crate) paragraphs: Vec<String>,
    pub(crate) read_only: bool,
}

impl Article {
    pub(crate) fn new(doc_id: &str, revision: &str, paragraphs: Vec<String>) -> Self {
        Self {
            doc_id: doc_id.to_string(),
            revision: revision.to_string(),
            paragraphs,
            read_only: false,
        }
    }

    pub(crate) fn text(&self) -> String {
        self.paragraphs.join("")
    }

    pub(crate) fn markup(&self) -> String {
        self.paragraphs
            .iter()
            .map(|part| format!("<p>{part}</p>"))
            .collect::<Vec<_>>()
            .join("")
    }

    pub(crate) fn replace_range(&mut self, start: usize, end: usize, replacement: &str) -> bool {
        let total = self.text().len();
        if start > end || end > total {
            return false;
        }
        let mut cursor = 0usize;
        let mut start_at = None;
        let mut end_at = None;
        for (index, paragraph) in self.paragraphs.iter().enumerate() {
            let next = cursor + paragraph.len();
            if start_at.is_none() && start <= next {
                start_at = Some((index, start - cursor));
            }
            if end <= next {
                end_at = Some((index, end - cursor));
                break;
            }
            cursor = next;
        }
        let (start_index, start_offset) = match start_at {
            Some(value) => value,
            None => return false,
        };
        let (end_index, end_offset) = match end_at {
            Some(value) => value,
            None => return false,
        };
        if start_index == end_index {
            let paragraph = &mut self.paragraphs[start_index];
            if !paragraph.is_char_boundary(start_offset) || !paragraph.is_char_boundary(end_offset) {
                return false;
            }
            let prefix = paragraph[..start_offset].to_string();
            let suffix = paragraph[end_offset..].to_string();
            *paragraph = format!("{prefix}{replacement}{suffix}");
            return true;
        }
        let start_prefix = match self.paragraphs[start_index].get(..start_offset) {
            Some(value) => value.to_string(),
            None => return false,
        };
        self.paragraphs[start_index] = format!("{start_prefix}{replacement}");
        for item in self.paragraphs.iter_mut().take(end_index).skip(start_index + 1) {
            item.clear();
        }
        self.paragraphs[end_index] = match self.paragraphs[end_index].get(end_offset..) {
            Some(value) => value.to_string(),
            None => return false,
        };
        true
    }
}

#[derive(Clone, Debug)]
pub struct Panel {
    pub original: String,
    pub proposed: String,
    pub data_view: String,
    pub replace_label: String,
    pub insert_label: String,
    pub copy_label: String,
    pub discard_label: String,
    pub status: String,
    pub replace_disabled: bool,
    pub insert_disabled: bool,
}

#[derive(Clone, Debug)]
pub struct SaveCall {
    pub id: String,
    pub markup: String,
}

#[derive(Clone, Debug)]
pub struct UndoCall {
    pub command: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct ApplyResult {
    pub ok: bool,
    pub reason: String,
}

pub(crate) fn operation_for(value: &str) -> String {
    let text = value.to_lowercase();
    let expand = match regex(r"expand|expanda|ampli|desenvol|elabor|développ|erweiter|расшир|拡張|확장|展开") {
        Ok(re) => re.is_match(&text),
        Err(_) => false,
    };
    if expand {
        return "expand".to_string();
    }
    let simplify = match regex(r"simplif|resum|summar|encurt|shorten|упрощ|сокращ|要約|간단|概括|简化") {
        Ok(re) => re.is_match(&text),
        Err(_) => false,
    };
    if simplify {
        return "simplify".to_string();
    }
    let improve = match regex(r"rewrite|reescrev|revis|improve|melhor|amélior|verbesser|улучш|改善|개선|改进") {
        Ok(re) => re.is_match(&text),
        Err(_) => false,
    };
    if improve {
        return "improve".to_string();
    }
    "discuss".to_string()
}

pub(crate) fn block_index_for(paragraphs: &[String], offset: usize) -> Option<usize> {
    let mut cursor = 0usize;
    for (index, paragraph) in paragraphs.iter().enumerate() {
        let next = cursor + paragraph.len();
        if offset <= next {
            return Some(index);
        }
        cursor = next;
    }
    if paragraphs.is_empty() {
        None
    } else {
        Some(paragraphs.len() - 1)
    }
}
