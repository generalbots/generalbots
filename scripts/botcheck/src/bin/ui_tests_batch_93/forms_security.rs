use std::collections::BTreeMap;

use super::forms_model::FormsModel;
use super::forms_state::{Banner, ProtectState, StatusRegion};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    pub is_form: bool,
    pub is_comment: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuardOutcome {
    pub prevented: bool,
}

pub fn signature_preview(name: &str) -> String {
    let label = "Signer name";
    format!(
        "<div class=\"gb-forms-signature gb-forms-preview-note\"><span class=\"gb-forms-signature-label\">{}: {}</span><span class=\"gb-forms-preview-note\">{}</span></div>",
        super::forms_state::esc(label),
        super::forms_state::esc(name),
        super::forms_state::esc(&FormsModel::new().preview_note())
    )
}

pub fn redaction_preview(text: &str) -> String {
    let original = text.to_string();
    let length = original.chars().count().max(1).min(16);
    let bars = "\u{2588}".repeat(length);
    format!(
        "<span class=\"gb-forms-redaction gb-forms-preview-note\" data-form-original=\"{}\">{}</span><span class=\"gb-forms-preview-note\">{}</span>",
        super::forms_state::esc(&original),
        bars,
        super::forms_state::esc(&FormsModel::new().preview_note())
    )
}

pub fn should_block(enabled: bool, context: Context) -> bool {
    enabled && !(context.is_form || context.is_comment)
}

pub fn context_of(attrs_map: &BTreeMap<String, String>, classes: &[&str]) -> Context {
    let is_form = attrs_map.contains_key("data-gb-form-control")
        || attrs_map.contains_key("data-gb-forms-signature");
    let is_comment = attrs_map.contains_key("data-gb-comment")
        || classes.iter().any(|class| {
            *class == "gb-comment"
                || *class == "gb-review-balloon"
                || *class == "dc-comment"
        });
    Context {
        is_form,
        is_comment,
    }
}

pub fn apply_protection_banner(model: &mut FormsModel) -> bool {
    if let Some(existing) = model.banner.take() {
        model.top_children.retain(|child| *child != existing.id);
    }
    if !model.state.protect.enabled || !model.article_exists {
        return false;
    }
    let banner = Banner {
        id: "docs-forms-protect-banner".to_string(),
        role: "status".to_string(),
        aria_live: "polite".to_string(),
        text: "Protected (preview) — editing limited to forms and comments".to_string(),
    };
    let position = match model
        .top_children
        .iter()
        .position(|child| child == "article")
    {
        Some(position) => position,
        None => model.top_children.len(),
    };
    model.top_children.insert(position, banner.id.clone());
    model.banner = Some(banner);
    true
}

pub fn protection_enable(model: &mut FormsModel, password: &str) {
    model.state.protect = ProtectState {
        enabled: true,
        password_preview: if password.is_empty() {
            String::new()
        } else {
            "set".to_string()
        },
    };
    model.persist();
    apply_protection_banner(model);
}

pub fn protection_disable(model: &mut FormsModel) {
    model.state.protect = ProtectState {
        enabled: false,
        password_preview: String::new(),
    };
    model.persist();
    apply_protection_banner(model);
}

pub fn protection_guard(model: &mut FormsModel, context: Context) -> GuardOutcome {
    if !model.state.protect.enabled {
        return GuardOutcome { prevented: false };
    }
    if !should_block(true, context) {
        return GuardOutcome { prevented: false };
    }
    let text = "Document is protected — only forms and comments can be edited".to_string();
    model.status_region = Some(StatusRegion {
        id: "docs-forms-status".to_string(),
        role: "status".to_string(),
        aria_live: "polite".to_string(),
        text: text.clone(),
    });
    model.statuses.push(text);
    GuardOutcome { prevented: true }
}
