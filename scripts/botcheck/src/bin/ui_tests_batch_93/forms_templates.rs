use super::forms_controls::{self, ControlOptions, OptionsInput};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateBlock {
    pub kind: &'static str,
    pub key: &'static str,
    pub fallback: &'static str,
    pub typ: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    pub id: &'static str,
    pub name_key: &'static str,
    pub name_fallback: &'static str,
    pub blocks: &'static [TemplateBlock],
}

static LETTER_BLOCKS: [TemplateBlock; 4] = [
    TemplateBlock {
        kind: "heading",
        key: "docs-forms-template-ph-heading",
        fallback: "Heading",
        typ: "text",
    },
    TemplateBlock {
        kind: "field",
        key: "docs-forms-template-ph-recipient",
        fallback: "Recipient",
        typ: "text",
    },
    TemplateBlock {
        kind: "paragraph",
        key: "docs-forms-template-ph-body",
        fallback: "Replace this text with your content.",
        typ: "text",
    },
    TemplateBlock {
        kind: "field",
        key: "docs-forms-template-ph-signature",
        fallback: "Signature",
        typ: "text",
    },
];

static MEETING_BLOCKS: [TemplateBlock; 4] = [
    TemplateBlock {
        kind: "heading",
        key: "docs-forms-template-ph-heading",
        fallback: "Heading",
        typ: "text",
    },
    TemplateBlock {
        kind: "field",
        key: "docs-forms-template-ph-subject",
        fallback: "Subject",
        typ: "text",
    },
    TemplateBlock {
        kind: "field",
        key: "docs-forms-template-ph-item",
        fallback: "Agenda item",
        typ: "text",
    },
    TemplateBlock {
        kind: "paragraph",
        key: "docs-forms-template-ph-body",
        fallback: "Replace this text with your content.",
        typ: "text",
    },
];

static REPORT_BLOCKS: [TemplateBlock; 4] = [
    TemplateBlock {
        kind: "heading",
        key: "docs-forms-template-ph-heading",
        fallback: "Heading",
        typ: "text",
    },
    TemplateBlock {
        kind: "field",
        key: "docs-forms-template-ph-subject",
        fallback: "Subject",
        typ: "text",
    },
    TemplateBlock {
        kind: "paragraph",
        key: "docs-forms-template-ph-body",
        fallback: "Replace this text with your content.",
        typ: "text",
    },
    TemplateBlock {
        kind: "field",
        key: "docs-forms-template-ph-signature",
        fallback: "Signature",
        typ: "text",
    },
];

static INVOICE_BLOCKS: [TemplateBlock; 4] = [
    TemplateBlock {
        kind: "heading",
        key: "docs-forms-template-ph-heading",
        fallback: "Heading",
        typ: "text",
    },
    TemplateBlock {
        kind: "field",
        key: "docs-forms-template-ph-recipient",
        fallback: "Recipient",
        typ: "text",
    },
    TemplateBlock {
        kind: "field",
        key: "docs-forms-template-ph-subject",
        fallback: "Subject",
        typ: "text",
    },
    TemplateBlock {
        kind: "paragraph",
        key: "docs-forms-template-ph-body",
        fallback: "Replace this text with your content.",
        typ: "text",
    },
];

static TEMPLATES: [Template; 5] = [
    Template {
        id: "blank",
        name_key: "docs-forms-template-blank",
        name_fallback: "Blank document",
        blocks: &[],
    },
    Template {
        id: "letter",
        name_key: "docs-forms-template-letter",
        name_fallback: "Formal letter",
        blocks: &LETTER_BLOCKS[..],
    },
    Template {
        id: "meeting",
        name_key: "docs-forms-template-meeting",
        name_fallback: "Meeting notes",
        blocks: &MEETING_BLOCKS[..],
    },
    Template {
        id: "report",
        name_key: "docs-forms-template-report",
        name_fallback: "Project report",
        blocks: &REPORT_BLOCKS[..],
    },
    Template {
        id: "invoice",
        name_key: "docs-forms-template-invoice",
        name_fallback: "Invoice",
        blocks: &INVOICE_BLOCKS[..],
    },
];

pub fn templates_all() -> Vec<Template> {
    TEMPLATES.to_vec()
}

pub fn template_name(template: &Template) -> String {
    template.name_fallback.to_string()
}

pub fn template_search(query: &str) -> Vec<Template> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return templates_all();
    }
    TEMPLATES
        .iter()
        .filter(|template| template_name(template).to_lowercase().contains(&needle))
        .cloned()
        .collect()
}

pub fn template_build_html(template: Option<&Template>) -> String {
    let template = match template {
        Some(template) => template,
        None => return "<p><br></p>".to_string(),
    };
    if template.blocks.is_empty() {
        return "<p><br></p>".to_string();
    }
    let mut out = String::new();
    for item in template.blocks {
        let text = item.fallback;
        if item.kind == "field" {
            let descriptor = forms_controls::create(
                Some(item.typ),
                ControlOptions {
                    label: Some(text.to_string()),
                    options: None::<OptionsInput>,
                    ..ControlOptions::default()
                },
            );
            out.push_str("<p>");
            out.push_str(&forms_controls::render(&descriptor));
            out.push_str("</p>");
        } else if item.kind == "heading" {
            out.push_str("<h2>");
            out.push_str(&forms_controls::esc(text));
            out.push_str("</h2>");
        } else {
            out.push_str("<p>");
            out.push_str(&forms_controls::esc(text));
            out.push_str("</p>");
        }
    }
    out
}
