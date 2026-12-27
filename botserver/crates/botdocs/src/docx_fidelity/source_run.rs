//! Run builder for the source paragraph model (#4682 / D04).
//!
//! Split from `source.rs` so the parser stays under the 450-line limit. It
//! resolves explicit bold/italic/underline toggles against `styles.xml`.

use super::{RunToken, SourceRun, TextSpan};
use crate::docx_fidelity::fields::{
    parse_rpr_properties, rpr_toggle_state, validate_rpr_toggles, ToggleState,
};
use crate::docx_fidelity::styles::StyleTable;
use crate::math_omml_scan::{next_tag, tag_attr};

fn read_toggle_state(
    rpr: &str,
    property: &str,
    rpr_error: &mut Option<String>,
) -> ToggleState {
    match rpr_toggle_state(rpr, property) {
        Ok(state) => state,
        Err(error) => {
            if rpr_error.is_none() {
                *rpr_error = Some(error);
            }
            ToggleState::Missing
        }
    }
}

pub(super) struct RunBuilder {
    pub(super) start: usize,
    pub(super) open_end: usize,
    pub(super) open_tag: String,
    pub(super) rpr: Option<String>,
    pub(super) protected: bool,
    pub(super) has_other_children: bool,
    pub(super) text_spans: Vec<TextSpan>,
    pub(super) tokens: Vec<RunToken>,
}

impl RunBuilder {
    pub(super) fn finish(
        self,
        xml: &str,
        close_start: usize,
        close_end: usize,
        paragraph_style: Option<&str>,
        styles: Option<&StyleTable>,
    ) -> SourceRun {
        let display_text = tokens_text(&self.tokens, &self.text_spans);
        let (mut style, hidden) = self
            .rpr
            .as_deref()
            .map(parse_rpr_properties)
            .unwrap_or_default();
        let mut bold_state = ToggleState::Missing;
        let mut italic_state = ToggleState::Missing;
        let mut underline_state = ToggleState::Missing;
        let mut rpr_error = None;
        if let Some(rpr) = self.rpr.as_deref() {
            if let Err(error) = validate_rpr_toggles(rpr) {
                rpr_error = Some(error);
            }
            bold_state = read_toggle_state(rpr, "w:b", &mut rpr_error);
            italic_state = read_toggle_state(rpr, "w:i", &mut rpr_error);
            underline_state = read_toggle_state(rpr, "w:u", &mut rpr_error);
        }
        let run_style_id = self
            .rpr
            .as_deref()
            .and_then(run_style_id)
            .map(str::to_string);
        let inherited_bold = styles
            .map(|table| table.resolve_bold(paragraph_style, run_style_id.as_deref()))
            .unwrap_or(false);
        let inherited_italic = styles
            .map(|table| table.resolve_italic(paragraph_style, run_style_id.as_deref()))
            .unwrap_or(false);
        let inherited_underline = styles
            .map(|table| table.resolve_underline(paragraph_style, run_style_id.as_deref()))
            .unwrap_or(false);
        style.bold = bold_state.apply(inherited_bold);
        style.italic = italic_state.apply(inherited_italic);
        style.underline = underline_state.apply(inherited_underline);
        let has_special = self
            .tokens
            .iter()
            .any(|token| matches!(token, RunToken::Literal(_)));
        let simple = !self.has_other_children
            && !has_special
            && !self.text_spans.is_empty()
            && self.open_end <= close_start
            && self.start < close_end
            && self.open_tag.starts_with("<w:r");
        let _ = xml;
        SourceRun {
            run_start: self.start,
            run_end: close_end,
            open_tag: self.open_tag,
            rpr: self.rpr,
            style,
            bold_state,
            italic_state,
            underline_state,
            rpr_error,
            protected: self.protected || hidden,
            hidden,
            simple,
            text_spans: self.text_spans,
            tokens: self.tokens,
            display_text,
        }
    }
}

fn run_style_id(rpr: &str) -> Option<&str> {
    let mut pos = 0usize;
    while let Some(tag) = next_tag(rpr, pos) {
        pos = tag.end;
        if !tag.closing && tag.local == "rStyle" {
            return tag_attr(tag.body, "w:val");
        }
    }
    None
}

fn tokens_text(tokens: &[RunToken], spans: &[TextSpan]) -> String {
    let mut out = String::new();
    for token in tokens {
        match token {
            RunToken::Text(index) => {
                if let Some(span) = spans.get(*index) {
                    out.push_str(&span.text);
                }
            }
            RunToken::Literal(text) => out.push_str(text),
        }
    }
    out
}
