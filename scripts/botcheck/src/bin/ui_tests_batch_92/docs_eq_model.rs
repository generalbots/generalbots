use super::docs_eq_parser::{
    chars_of, env_at, parse_matrix, parse_sequence, read_arg, slice_text, strip_tags,
    Parsed, State,
};
// Minimal Rust port of botui/ui/suite/docs/modules/38_equations_latex.js,
// matching the shipped parser's behavior for the offline #2483 assertions.

pub const LIMIT_INPUT: usize = 2000;
pub const LIMIT_DEPTH: usize = 12;
pub const LIMIT_NODES: usize = 400;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    pub input: usize,
    pub depth: usize,
    pub nodes: usize,
}

pub fn limits() -> Limits {
    Limits {
        input: LIMIT_INPUT,
        depth: LIMIT_DEPTH,
        nodes: LIMIT_NODES,
    }
}

pub fn palette() -> &'static [(&'static str, &'static str)] {
    &[
        ("\\times", "×"),
        ("\\pm", "±"),
        ("\\mp", "∓"),
        ("\\le", "≤"),
        ("\\ge", "≥"),
        ("\\ne", "≠"),
        ("\\approx", "≈"),
        ("\\infty", "∞"),
        ("\\cdot", "·"),
        ("\\sum", "∑"),
        ("\\prod", "∏"),
        ("\\int", "∫"),
        ("\\partial", "∂"),
        ("\\nabla", "∇"),
        ("\\to", "→"),
        ("\\forall", "∀"),
        ("\\in", "∈"),
        ("\\emptyset", "∅"),
        ("\\alpha", "α"),
        ("\\beta", "β"),
        ("\\gamma", "γ"),
        ("\\delta", "δ"),
        ("\\pi", "π"),
        ("\\sigma", "σ"),
        ("\\Omega", "Ω"),
        ("\\degree", "°"),
    ]
}

pub fn templates() -> &'static [(&'static str, &'static str)] {
    &[
        ("fraction", "\\frac{a}{b}"),
        ("root", "\\sqrt{x}"),
        ("integral", "\\int_{a}^{b} f(x)\\,dx"),
        ("sum", "\\sum_{i=1}^{n} i^2"),
        ("matrix", "\\begin{matrix}a & b \\\\ c & d\\end{matrix}"),
        ("cases", "\\begin{cases}x & x\\ge 0 \\\\ -x & x<0\\end{cases}"),
    ]
}

pub fn esc(value: Option<&str>) -> String {
    let src = value.unwrap_or("");
    let mut out = String::new();
    for ch in src.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

pub(super) fn esc_s(value: &str) -> String {
    esc(Some(value))
}

pub fn math_wrap(content: &str, display: bool, label: Option<&str>) -> String {
    let mut attr = format!(
        " xmlns=\"http://www.w3.org/1998/Math/MathML\" display=\"{}\"",
        if display { "block" } else { "inline" }
    );
    if let Some(label) = label {
        if !label.is_empty() {
            attr.push_str(&format!(" aria-label=\"{}\"", esc_s(label)));
        }
    }
    format!("<math{attr}>{content}</math>")
}

fn symbol(name: &str) -> Option<(&'static str, bool)> {
    let entry = match name {
        "times" => ("×", false),
        "pm" => ("±", false),
        "mp" => ("∓", false),
        "le" | "leq" => ("≤", false),
        "ge" | "geq" => ("≥", false),
        "neq" | "ne" => ("≠", false),
        "approx" => ("≈", false),
        "infty" => ("∞", false),
        "cdot" => ("·", false),
        "prod" => ("∏", false),
        "partial" => ("∂", false),
        "nabla" => ("∇", false),
        "propto" => ("∝", false),
        "to" | "rightarrow" => ("→", false),
        "leftarrow" => ("←", false),
        "leftrightarrow" => ("↔", false),
        "forall" => ("∀", false),
        "exists" => ("∃", false),
        "in" => ("∈", false),
        "notin" => ("∉", false),
        "subset" => ("⊂", false),
        "subseteq" => ("⊆", false),
        "cup" => ("∪", false),
        "cap" => ("∩", false),
        "emptyset" => ("∅", false),
        "degree" => ("°", false),
        "div" => ("÷", false),
        "alpha" => ("α", true),
        "beta" => ("β", true),
        "gamma" => ("γ", true),
        "delta" => ("δ", true),
        "Delta" => ("Δ", true),
        "epsilon" | "varepsilon" => ("ε", true),
        "theta" => ("θ", true),
        "Theta" => ("Θ", true),
        "lambda" => ("λ", true),
        "Lambda" => ("Λ", true),
        "mu" => ("μ", true),
        "pi" => ("π", true),
        "Pi" => ("Π", true),
        "sigma" => ("σ", true),
        "Sigma" => ("Σ", true),
        "phi" | "varphi" => ("φ", true),
        "Phi" => ("Φ", true),
        "psi" => ("ψ", true),
        "omega" => ("ω", true),
        "Omega" => ("Ω", true),
        _ => return None,
    };
    Some(entry)
}

fn large_op(name: &str) -> Option<&'static str> {
    match name {
        "sum" => Some("∑"),
        "prod" => Some("∏"),
        "int" => Some("∫"),
        "iint" => Some("∬"),
        "oint" => Some("∮"),
        "lim" => Some("lim"),
        "limsup" => Some("lim sup"),
        "liminf" => Some("lim inf"),
        _ => None,
    }
}


pub(super) fn parse_command(tex: &[char], i: usize, depth: usize, state: &mut State) -> Parsed {
    if i + 1 >= tex.len() {
        return Parsed {
            xml: String::new(),
            next: tex.len(),
            large: false,
        };
    }
    let next_ch = tex[i + 1];
    if !next_ch.is_ascii_alphabetic() {
        let xml = match next_ch {
            ',' | ';' => "<mspace width=\"0.3em\"/>".to_string(),
            '!' => "<mspace width=\"-0.2em\"/>".to_string(),
            '\\' => "<mo>&#8203;</mo>".to_string(),
            other => format!("<mo>{}</mo>", esc_s(&other.to_string())),
        };
        return Parsed {
            xml,
            next: i + 2,
            large: false,
        };
    }
    let mut k = i + 1;
    while k < tex.len() && tex[k].is_ascii_alphabetic() {
        k += 1;
    }
    let name = slice_text(tex, i + 1, k);
    let after = k;
    if matches!(name.as_str(), "frac" | "dfrac" | "tfrac" | "binom") {
        let a = read_arg(tex, after, depth, state);
        let b = read_arg(tex, a.next, depth, state);
        let xml = if name == "binom" {
            format!(
                "<mo>(</mo><mrow><mfrac linethickness=\"0\">{}{}</mfrac></mrow><mo>)</mo>",
                a.xml, b.xml
            )
        } else {
            format!("<mfrac>{}{}</mfrac>", a.xml, b.xml)
        };
        return Parsed {
            xml,
            next: b.next,
            large: false,
        };
    }
    if name == "sqrt" {
        let mut idx = after;
        let mut root_index: Option<String> = None;
        if tex.get(idx) == Some(&'[') {
            let search_start = idx + 1;
            let mut close = search_start;
            while close < tex.len() && tex[close] != ']' {
                close += 1;
            }
            if close < tex.len() && close > idx && close - idx < 32 {
                let inner_chars: Vec<char> = tex[search_start..close].to_vec();
                let inner = parse_sequence(&inner_chars, 0, depth + 1, state, None);
                root_index = Some(format!("<mrow>{}</mrow>", inner.xml));
                idx = close + 1;
            }
        }
        let rad = read_arg(tex, idx, depth, state);
        let xml = match root_index {
            Some(index) => format!("<mroot>{}{}</mroot>", rad.xml, index),
            None => format!("<msqrt>{}</msqrt>", rad.xml),
        };
        return Parsed {
            xml,
            next: rad.next,
            large: false,
        };
    }
    if matches!(name.as_str(), "text" | "mathrm" | "mathbf") {
        let txt = read_arg(tex, after, depth, state);
        let variant = if name == "mathbf" {
            " mathvariant=\"bold\""
        } else {
            ""
        };
        let tag = if name == "text" { "mtext" } else { "mi" };
        let xml = format!(
            "<{tag}{variant}>{}</{tag}>",
            strip_tags(&txt.xml)
        );
        return Parsed {
            xml,
            next: txt.next,
            large: false,
        };
    }
    if matches!(
        name.as_str(),
        "overline" | "bar" | "hat" | "vec" | "tilde"
    ) {
        let base = read_arg(tex, after, depth, state);
        let accent = match name.as_str() {
            "overline" => "‾",
            "bar" => "¯",
            "hat" => "^",
            "vec" => "→",
            _ => "~",
        };
        return Parsed {
            xml: format!(
                "<mover>{}<mo>{}</mo></mover>",
                base.xml,
                esc_s(accent)
            ),
            next: base.next,
            large: false,
        };
    }
    if name == "left" || name == "right" {
        let bare = tex.get(after).copied();
        let escaped = match (bare, tex.get(after + 1).copied()) {
            (Some('\\'), Some(next)) if !next.is_ascii_alphabetic() => Some(next),
            _ => bare,
        };
        let invisible = bare == Some('.');
        let xml = match escaped {
            Some(ch) if !invisible => format!(
                "<mo stretchy=\"true\">{}</mo>",
                esc_s(&ch.to_string())
            ),
            _ => String::new(),
        };
        let advance = if escaped != bare { 2 } else { 1 };
        return Parsed {
            xml,
            next: std::cmp::min(tex.len(), after + advance),
            large: false,
        };
    }
    if name == "begin" {
        if tex.get(after) == Some(&'{') {
            let mut k = after + 1;
            while k < tex.len() && tex[k].is_ascii_lowercase() {
                k += 1;
            }
            if k < tex.len() && tex[k] == '}' {
                let env = slice_text(tex, after + 1, k);
                return parse_matrix(tex, k + 1, &env, depth, state);
            }
        }
        return Parsed {
            xml: String::new(),
            next: after,
            large: false,
        };
    }
    if let Some(glyph) = large_op(&name) {
        return Parsed {
            xml: format!("<mo largeop=\"true\">{}</mo>", esc_s(glyph)),
            next: after,
            large: true,
        };
    }
    if let Some((glyph, greek)) = symbol(&name) {
        let xml = if greek {
            format!("<mi>{}</mi>", esc_s(glyph))
        } else {
            format!("<mo>{}</mo>", esc_s(glyph))
        };
        return Parsed {
            xml,
            next: after,
            large: false,
        };
    }
    Parsed {
        xml: format!("<mi>{}</mi>", esc_s(&name)),
        next: after,
        large: false,
    }
}

pub fn latex_to_mathml(latex: Option<&str>, display: bool, label: Option<&str>) -> String {
    let src: String = latex.unwrap_or("").chars().take(LIMIT_INPUT).collect();
    let src_chars = chars_of(&src);
    let mut state = State { count: 0 };
    let parsed = parse_sequence(&src_chars, 0, 0, &mut state, None);
    let content = if parsed.xml.is_empty() {
        format!("<mtext>{}</mtext>", esc_s(&src))
    } else {
        format!("<mrow>{}</mrow>", parsed.xml)
    };
    math_wrap(&content, display, label)
}

pub fn is_balanced(latex: Option<&str>) -> bool {
    let raw = chars_of(latex.unwrap_or(""));
    let mut filtered = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == '\\' && i + 1 < raw.len() && !raw[i + 1].is_ascii_alphabetic() {
            i += 2;
        } else {
            filtered.push(raw[i]);
            i += 1;
        }
    }
    let mut stack: Vec<String> = Vec::new();
    let mut idx = 0;
    while idx < filtered.len() {
        if filtered[idx] == '{' {
            stack.push("{".to_string());
        }
        if filtered[idx] == '}' {
            if stack.pop().as_deref() != Some("{") {
                return false;
            }
        }
        if filtered[idx] == '\\' {
            let begin = env_at(&filtered, idx, "begin");
            let matched = match begin {
                Some((env, length)) => {
                    stack.push(env);
                    Some(length)
                }
                None => match env_at(&filtered, idx, "end") {
                    Some((env, length)) => {
                        if stack.pop().as_deref() != Some(env.as_str()) {
                            return false;
                        }
                        Some(length)
                    }
                    None => None,
                },
            };
            if let Some(length) = matched {
                idx += length - 1;
            }
        }
        idx += 1;
    }
    stack.is_empty()
}

pub fn describe(latex: Option<&str>) -> String {
    let term = "Equation";
    let trimmed = latex.unwrap_or("").trim();
    let src: String = trimmed.chars().take(240).collect();
    if src.is_empty() {
        term.to_string()
    } else {
        format!("{term}: {src}")
    }
}
