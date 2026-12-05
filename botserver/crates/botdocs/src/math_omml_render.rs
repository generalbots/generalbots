//! #3195 — render and serialise the normalised math AST.
//!
//! Three directions share the same AST:
//! * OMML → AST happens in [`crate::math_omml`];
//! * AST → MathML/LaTeX is what the editor displays;
//! * AST → OMML writes an equation back into a DOCX, including equations that
//!   were created in the editor (their source is MathML, never OMML).
//!
//! Normalisation notes:
//! * An imported block exports its raw OMML, so nothing is rewritten.
//! * An editor block is rebuilt from MathML. Constructs MathML cannot express
//!   (and MathML elements this converter does not know) degrade to their text
//!   content — the text is never dropped.
//! * `m:limLoc`/`m:argPr` refinements are not generated; Word re-derives them
//!   when the equation is edited.

use crate::math_omml::{MathBlock, MathNode, EQ_CLASS, KIND_ATTR, OMML_ATTR, TEX_ATTR};
use crate::math_omml_scan::{next_tag, Tag};
use crate::storage_core::escape_html;

const MATHML_NS: &str = "http://www.w3.org/1998/Math/MathML";

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_latex(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(ch, '\\' | '{' | '}' | '_' | '^' | '&' | '%' | '#' | '$') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn find_closing<'a>(xml: &'a str, from: usize, local: &str) -> Option<Tag<'a>> {
    let mut pos = from;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.local == local && tag.closing {
            return Some(tag);
        }
        pos = tag.end;
    }
    None
}

/// Text of the `m:t` runs inside an unknown construct.
fn raw_text(omml: &str) -> String {
    let mut text = String::new();
    let mut pos = 0;
    while let Some(tag) = next_tag(omml, pos) {
        if tag.local == "t" && tag.opening {
            if let Some(close) = find_closing(omml, tag.end, "t") {
                text.push_str(&omml[tag.end..close.start]);
                pos = close.end;
                continue;
            }
        }
        pos = tag.end;
    }
    text
}

/// Concatenated run text of an AST.
pub fn nodes_to_text(nodes: &[MathNode]) -> String {
    let mut text = String::new();
    for node in nodes {
        text.push_str(&node_text(node));
    }
    text
}

fn node_text(node: &MathNode) -> String {
    match node {
        MathNode::Run { text, .. } => text.clone(),
        MathNode::Fraction {
            numerator,
            denominator,
        } => format!(
            "{}/{}",
            nodes_to_text(numerator),
            nodes_to_text(denominator)
        ),
        MathNode::Script { base, sub, sup } => {
            let mut text = nodes_to_text(base);
            if let Some(sub) = sub {
                text.push_str(&nodes_to_text(sub));
            }
            if let Some(sup) = sup {
                text.push_str(&nodes_to_text(sup));
            }
            text
        }
        MathNode::Radical { body, .. } => nodes_to_text(body),
        MathNode::Delimiter { body, .. } => nodes_to_text(body),
        MathNode::Nary { body, .. } => nodes_to_text(body),
        MathNode::Function { name, body } => {
            format!("{}{}", nodes_to_text(name), nodes_to_text(body))
        }
        MathNode::Matrix { rows } => rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|cell| nodes_to_text(cell))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("; "),
        MathNode::Raw { omml } => raw_text(omml),
    }
}

/// AST → OMML inner markup (`m:oMath` children).
pub fn nodes_to_omml(nodes: &[MathNode]) -> String {
    nodes.iter().map(node_to_omml).collect()
}

fn list_to_omml(nodes: &[MathNode]) -> String {
    nodes_to_omml(nodes)
}

fn option_to_omml(nodes: &Option<Vec<MathNode>>) -> String {
    nodes.as_deref().map(list_to_omml).unwrap_or_default()
}

fn node_to_omml(node: &MathNode) -> String {
    match node {
        MathNode::Run {
            text,
            bold,
            italic,
        } => {
            let style = match (bold, italic) {
                (true, true) => "bi",
                (true, false) => "b",
                (false, true) => "i",
                (false, false) => "",
            };
            let mut omml = String::from("<m:r>");
            if !style.is_empty() {
                omml.push_str(&format!(r#"<m:rPr><m:sty m:val="{style}"/></m:rPr>"#));
            }
            omml.push_str(&format!(
                r#"<m:t xml:space="preserve">{}</m:t></m:r>"#,
                escape_xml(text)
            ));
            omml
        }
        MathNode::Fraction {
            numerator,
            denominator,
        } => format!(
            "<m:f><m:num>{}</m:num><m:den>{}</m:den></m:f>",
            list_to_omml(numerator),
            list_to_omml(denominator)
        ),
        MathNode::Script { base, sub, sup } => {
            let base = list_to_omml(base);
            match (sub, sup) {
                (Some(sub), Some(sup)) => format!(
                    "<m:sSubSup><m:e>{base}</m:e><m:sub>{}</m:sub><m:sup>{}</m:sup></m:sSubSup>",
                    list_to_omml(sub),
                    list_to_omml(sup)
                ),
                (Some(sub), None) => format!(
                    "<m:sSub><m:e>{base}</m:e><m:sub>{}</m:sub></m:sSub>",
                    list_to_omml(sub)
                ),
                (None, Some(sup)) => format!(
                    "<m:sSup><m:e>{base}</m:e><m:sup>{}</m:sup></m:sSup>",
                    list_to_omml(sup)
                ),
                (None, None) => format!("<m:e>{base}</m:e>"),
            }
        }
        MathNode::Radical { degree, body } => match degree {
            Some(degree) => format!(
                "<m:rad><m:deg>{}</m:deg><m:e>{}</m:e></m:rad>",
                list_to_omml(degree),
                list_to_omml(body)
            ),
            None => format!(
                r#"<m:rad><m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/><m:e>{}</m:e></m:rad>"#,
                list_to_omml(body)
            ),
        },
        MathNode::Delimiter { begin, end, body } => format!(
            r#"<m:d><m:dPr><m:begChr m:val="{}"/><m:endChr m:val="{}"/></m:dPr><m:e>{}</m:e></m:d>"#,
            escape_xml(begin),
            escape_xml(end),
            list_to_omml(body)
        ),
        MathNode::Nary {
            chr,
            sub,
            sup,
            body,
        } => format!(
            r#"<m:nary><m:naryPr><m:chr m:val="{}"/><m:limLoc m:val="undOvr"/></m:naryPr><m:sub>{}</m:sub><m:sup>{}</m:sup><m:e>{}</m:e></m:nary>"#,
            escape_xml(chr),
            option_to_omml(sub),
            option_to_omml(sup),
            list_to_omml(body)
        ),
        MathNode::Function { name, body } => format!(
            "<m:func><m:fName>{}</m:fName><m:e>{}</m:e></m:func>",
            list_to_omml(name),
            list_to_omml(body)
        ),
        MathNode::Matrix { rows } => {
            let mut omml = String::from("<m:m>");
            for row in rows {
                omml.push_str("<m:mr>");
                for cell in row {
                    omml.push_str(&format!("<m:e>{}</m:e>", list_to_omml(cell)));
                }
                omml.push_str("</m:mr>");
            }
            omml.push_str("</m:m>");
            omml
        }
        MathNode::Raw { omml } => omml.clone(),
    }
}

/// AST → MathML for the editor.
pub fn nodes_to_mathml(nodes: &[MathNode]) -> String {
    let mut mathml = format!(r#"<math xmlns="{MATHML_NS}">"#);
    mathml.push_str(&mathml_list(nodes));
    mathml.push_str("</math>");
    mathml
}

fn mathml_list(nodes: &[MathNode]) -> String {
    nodes.iter().map(mathml_node).collect()
}

fn token_mathml(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let trimmed = text.trim();
    let element = if !trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_digit() || c == '.') {
        "mn"
    } else if text.chars().count() == 1 && text.chars().all(char::is_alphabetic) {
        "mi"
    } else if text.chars().all(|c| !c.is_alphabetic() && !c.is_whitespace()) {
        "mo"
    } else {
        "mtext"
    };
    format!("<{element}>{}</{element}>", escape_xml(text))
}

fn mathml_node(node: &MathNode) -> String {
    match node {
        MathNode::Run { text, .. } => token_mathml(text),
        MathNode::Fraction {
            numerator,
            denominator,
        } => format!(
            "<mfrac>{}{}</mfrac>",
            mathml_list(numerator),
            mathml_list(denominator)
        ),
        MathNode::Script { base, sub, sup } => {
            let base = mathml_list(base);
            match (sub, sup) {
                (Some(sub), Some(sup)) => format!(
                    "<msubsup>{base}{}{}</msubsup>",
                    mathml_list(sub),
                    mathml_list(sup)
                ),
                (Some(sub), None) => format!("<msub>{base}{}</msub>", mathml_list(sub)),
                (None, Some(sup)) => format!("<msup>{base}{}</msup>", mathml_list(sup)),
                (None, None) => format!("<mrow>{base}</mrow>"),
            }
        }
        MathNode::Radical { degree, body } => match degree {
            Some(degree) => format!(
                "<mroot>{}{}</mroot>",
                mathml_list(body),
                mathml_list(degree)
            ),
            None => format!("<msqrt>{}</msqrt>", mathml_list(body)),
        },
        MathNode::Delimiter { begin, end, body } => format!(
            "<mrow><mo>{}</mo>{}<mo>{}</mo></mrow>",
            escape_xml(begin),
            mathml_list(body),
            escape_xml(end)
        ),
        MathNode::Nary {
            chr,
            sub,
            sup,
            body,
        } => {
            let mut mathml = format!("<mrow><mo>{}</mo>", escape_xml(chr));
            if let Some(sub) = sub {
                mathml.push_str(&format!("<msub><mo>◻</mo>{}</msub>", mathml_list(sub)));
            }
            mathml.push_str(&mathml_list(body));
            if let Some(sup) = sup {
                mathml.push_str(&format!("<msup><mo>◻</mo>{}</msup>", mathml_list(sup)));
            }
            mathml.push_str("</mrow>");
            mathml
        }
        MathNode::Function { name, body } => format!(
            "<mrow>{}{}</mrow>",
            mathml_list(name),
            mathml_list(body)
        ),
        MathNode::Matrix { rows } => {
            let mut mathml = String::from("<mtable>");
            for row in rows {
                mathml.push_str("<mtr>");
                for cell in row {
                    mathml.push_str(&format!("<mtd>{}</mtd>", mathml_list(cell)));
                }
                mathml.push_str("</mtr>");
            }
            mathml.push_str("</mtable>");
            mathml
        }
        MathNode::Raw { omml } => token_mathml(&raw_text(omml)),
    }
}

/// AST → LaTeX. Returns `None` when a raw/unknown construct is present, which
/// keeps the editor from silently rewriting it as a simplified formula.
pub fn nodes_to_latex(nodes: &[MathNode]) -> Option<String> {
    let mut latex = String::new();
    for node in nodes {
        latex.push_str(&node_to_latex(node)?);
    }
    Some(latex)
}

fn node_to_latex(node: &MathNode) -> Option<String> {
    Some(match node {
        MathNode::Run { text, .. } => escape_latex(text),
        MathNode::Fraction {
            numerator,
            denominator,
        } => format!(
            "\\frac{{{}}}{{{}}}",
            nodes_to_latex(numerator)?,
            nodes_to_latex(denominator)?
        ),
        MathNode::Script { base, sub, sup } => {
            let mut latex = format!("{{{}}}", nodes_to_latex(base)?);
            if let Some(sub) = sub {
                latex.push_str(&format!("_{{{}}}", nodes_to_latex(sub)?));
            }
            if let Some(sup) = sup {
                latex.push_str(&format!("^{{{}}}", nodes_to_latex(sup)?));
            }
            latex
        }
        MathNode::Radical { degree, body } => match degree {
            Some(degree) => format!(
                "\\sqrt[{}]{{{}}}",
                nodes_to_latex(degree)?,
                nodes_to_latex(body)?
            ),
            None => format!("\\sqrt{{{}}}", nodes_to_latex(body)?),
        },
        MathNode::Delimiter { begin, end, body } => format!(
            "\\left{}{}\\right{}",
            escape_latex(begin),
            nodes_to_latex(body)?,
            escape_latex(end)
        ),
        MathNode::Nary {
            chr,
            sub,
            sup,
            body,
        } => {
            let mut latex = escape_latex(chr);
            if let Some(sub) = sub {
                latex.push_str(&format!("_{{{}}}", nodes_to_latex(sub)?));
            }
            if let Some(sup) = sup {
                latex.push_str(&format!("^{{{}}}", nodes_to_latex(sup)?));
            }
            latex.push_str(&nodes_to_latex(body)?);
            latex
        }
        MathNode::Function { name, body } => {
            format!("{}{}", nodes_to_latex(name)?, nodes_to_latex(body)?)
        }
        MathNode::Matrix { rows } => {
            let mut latex = String::from("\\begin{matrix}");
            for (index, row) in rows.iter().enumerate() {
                if index > 0 {
                    latex.push_str(" \\\\ ");
                }
                for (cell_index, cell) in row.iter().enumerate() {
                    if cell_index > 0 {
                        latex.push_str(" & ");
                    }
                    latex.push_str(&nodes_to_latex(cell)?);
                }
            }
            latex.push_str("\\end{matrix}");
            latex
        }
        MathNode::Raw { .. } => return None,
    })
}

/// The editor `span.docs-eq` for a block.
pub fn span_html(block: &MathBlock) -> String {
    let kind = block.kind.as_str();
    let mut tag = format!(
        r#"<span class="{EQ_CLASS} {EQ_CLASS}-{kind}" contenteditable="false" role="math" {KIND_ATTR}="{kind}" {OMML_ATTR}="{}""#,
        escape_html(&block.omml)
    );
    if let Some(latex) = &block.latex {
        tag.push_str(&format!(r#" {TEX_ATTR}="{}""#, escape_html(latex)));
    }
    format!("{tag}>{}</span>", block.to_mathml())
}
