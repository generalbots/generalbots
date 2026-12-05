//! #3195 — OMML equations as a first-class Docs block.
//!
//! Before this module, `botdocs` had no OMML handling at all: a Word-authored
//! `<m:oMath>` run was dropped on import (`run_html`'s catch-all arm) and never
//! written on export. An equation is now kept as a [`MathBlock`]:
//!
//! * `omml` holds the inner markup of the `m:oMath` element verbatim, so an
//!   export writes the same equation back (normalisation: none on the import →
//!   export path; the editor's MathML is converted, see `math_omml_render`);
//! * `nodes` is a small normalised AST used to render MathML and LaTeX in the
//!   editor and to classify constructs;
//! * anything the AST does not model stays as [`MathNode::Raw`] carrying its
//!   original markup, so an unknown construct is never lost.
//!
//! The block is placed in the editor HTML as the same `span.docs-eq` the
//! frontend equation feature already uses, so no new editor UI is needed.

/// Office math namespace, the one Word writes on `m:oMath`.
pub const MATH_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
/// Class of the editor's equation span (frontend `38_equations_latex.js`).
pub const EQ_CLASS: &str = "docs-eq";
pub const KIND_ATTR: &str = "data-docs-eq-kind";
pub const OMML_ATTR: &str = "data-docs-eq-omml";
pub const TEX_ATTR: &str = "data-docs-eq-tex";
/// Object-replacement character used inside paragraph text to mark an equation.
pub const MATH_MARK: char = '\u{FFFC}';
/// Raw OMML copied into the structured AST read; keeps that payload bounded.
pub const MAX_AST_OMML_CHARS: usize = 4096;

/// Whether the equation is inline (`m:oMath`) or a display paragraph
/// (`m:oMathPara`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathKind {
    Inline,
    Display,
}

impl MathKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Inline => "inline",
            Self::Display => "display",
        }
    }

    pub fn from_str(value: &str) -> Self {
        if value.eq_ignore_ascii_case("display") {
            Self::Display
        } else {
            Self::Inline
        }
    }
}

/// Normalised math AST.
///
/// `Run` is a literal text/operator run; the other variants are the OMML
/// constructs Word emits for formulas. `Raw` keeps an unrecognised element's
/// OMML markup so it can be written back unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MathNode {
    Run {
        text: String,
        bold: bool,
        italic: bool,
    },
    Fraction {
        numerator: Vec<MathNode>,
        denominator: Vec<MathNode>,
    },
    Script {
        base: Vec<MathNode>,
        sub: Option<Vec<MathNode>>,
        sup: Option<Vec<MathNode>>,
    },
    Radical {
        degree: Option<Vec<MathNode>>,
        body: Vec<MathNode>,
    },
    Delimiter {
        begin: String,
        end: String,
        body: Vec<MathNode>,
    },
    Nary {
        chr: String,
        sub: Option<Vec<MathNode>>,
        sup: Option<Vec<MathNode>>,
        body: Vec<MathNode>,
    },
    Function {
        name: Vec<MathNode>,
        body: Vec<MathNode>,
    },
    Matrix {
        rows: Vec<Vec<Vec<MathNode>>>,
    },
    Raw {
        omml: String,
    },
}

/// One equation block: the raw OMML plus its normalised AST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MathBlock {
    pub kind: MathKind,
    /// Inner markup of `m:oMath`, byte for byte as it appears in the package.
    pub omml: String,
    pub nodes: Vec<MathNode>,
    /// Best-effort LaTeX for the editor; absent when the AST holds a raw
    /// construct that has no LaTeX spelling in this converter.
    pub latex: Option<String>,
}

impl MathBlock {
    /// Parses OMML inner markup (`m:oMath` children). Never fails: malformed or
    /// unknown elements become [`MathNode::Raw`].
    pub fn from_omml(omml: &str, kind: MathKind) -> Self {
        let nodes = crate::math_omml_parse::parse_nodes(omml);
        let latex = crate::math_omml_render::nodes_to_latex(&nodes);
        Self {
            kind,
            omml: omml.to_string(),
            nodes,
            latex,
        }
    }

    /// Builds a block from an AST, serialising it to OMML (used for equations
    /// created in the editor, whose source is MathML/LaTeX, not OMML).
    pub fn from_nodes(nodes: Vec<MathNode>, kind: MathKind, latex: Option<String>) -> Self {
        let omml = crate::math_omml_render::nodes_to_omml(&nodes);
        let latex = latex.or_else(|| crate::math_omml_render::nodes_to_latex(&nodes));
        Self {
            kind,
            omml,
            nodes,
            latex,
        }
    }

    /// Last-resort block for a span that carries only LaTeX source.
    pub fn from_text(text: &str, kind: MathKind) -> Self {
        let nodes = vec![MathNode::Run {
            text: text.to_string(),
            bold: false,
            italic: false,
        }];
        Self::from_nodes(nodes, kind, Some(text.to_string()))
    }

    /// The OMML element Word expects: `m:oMathPara` wraps a display equation,
    /// `m:oMath` is the inline form inside a `w:p`.
    pub fn to_docx_xml(&self) -> String {
        match self.kind {
            MathKind::Inline => format!("<m:oMath>{}</m:oMath>", self.omml),
            MathKind::Display => format!(
                "<m:oMathPara><m:oMath>{}</m:oMath></m:oMathPara>",
                self.omml
            ),
        }
    }

    /// MathML for the editor (browsers render native MathML).
    pub fn to_mathml(&self) -> String {
        crate::math_omml_render::nodes_to_mathml(&self.nodes)
    }

    /// The `span.docs-eq` the editor already understands.
    pub fn span_html(&self) -> String {
        crate::math_omml_render::span_html(self)
    }

    /// Plain text of the equation (all run text concatenated).
    pub fn plain_text(&self) -> String {
        crate::math_omml_render::nodes_to_text(&self.nodes)
    }
}

/// Scanner and importer helpers live in `math_omml_scan`; the public surface is
/// re-exported here so callers keep using `math_omml::…`.
pub use crate::math_omml_scan::{
    block_from_span, document_paragraph_math, extract_equation_spans, paragraph_inline_html,
    parse_document_math,
};

#[cfg(test)]
#[path = "math_omml_tests.rs"]
mod tests;
