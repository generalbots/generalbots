use super::anchors::ensure_anchors;
use super::model::Model;

#[derive(Clone, Debug)]
pub struct Section {
    pub id: String,
    pub level: usize,
    pub text: String,
    pub page: usize,
    pub block_index: usize,
}

pub fn sections(model: &mut Model) -> Vec<Section> {
    ensure_anchors(model);
    let mut out = Vec::new();
    for (index, block) in model.blocks.iter().enumerate() {
        if !(block.kind.len() == 2
            && block.kind.starts_with('h')
            && matches!(block.kind.as_bytes()[1], b'1'..=b'6'))
        {
            continue;
        }
        let normalized = block.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let text = if normalized.is_empty() {
            block.anchor_id.clone()
        } else {
            normalized
        };
        let level = block.kind[1..].parse::<usize>().unwrap_or(1);
        out.push(Section {
            id: block.anchor_id.clone(),
            level,
            text,
            page: block.page,
            block_index: index,
        });
    }
    out
}

pub fn signature(sections: &[Section]) -> String {
    sections
        .iter()
        .map(|section| format!("{}:{}:{}", section.id, section.level, section.page))
        .collect::<Vec<_>>()
        .join("|")
}

pub fn section_at(sections: &[Section], index: usize) -> Option<Section> {
    let mut found: Option<&Section> = None;
    for section in sections {
        if section.block_index <= index {
            found = Some(section);
        } else {
            break;
        }
    }
    found.cloned().or_else(|| sections.first().cloned())
}

pub fn active_id(model: &mut Model, content_top: i64) -> Option<String> {
    let sections = sections(model);
    let index = model.block_at_y(content_top);
    section_at(&sections, index).map(|section| section.id)
}
