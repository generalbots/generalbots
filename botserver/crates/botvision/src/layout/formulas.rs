//! Formula detection for the layout parser (#3091).
//!
//! A line is a formula when its symbol density says so; the normalisation is a
//! readable transliteration (Greek names, `^`/`_` for super/subscripts,
//! `\sqrt` and friends), not a full LaTeX conversion. The verbatim text always
//! stays in `Block::text`, so search never depends on the transliteration.

/// Characters that only appear in mathematics, super/subscripts included.
const MATH_CHARS: &[char] = &[
    '±', '×', '÷', '≠', '≤', '≥', '≈', '∑', '∫', '√', '∞', '∂', '∇', '∆', 'Ω', '∈', '∉', '∪', '∩',
    '⊂', '⊆', '→', '←', '↔', '∀', '∃', '¬', '∧', '∨', '‰', '⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷',
    '⁸', '⁹', '⁺', '⁻', 'ⁿ', '₀', '₁', '₂', '₃', '₄', '₅', '₆', '₇', '₈', '₉',
];

/// Greek letters commonly used as variables.
const GREEK: &[char] = &[
    'α', 'β', 'γ', 'δ', 'ε', 'ζ', 'η', 'θ', 'ι', 'κ', 'λ', 'μ', 'ν', 'ξ', 'π', 'ρ', 'σ', 'τ', 'υ',
    'φ', 'χ', 'ψ', 'ω', 'Δ', 'Θ', 'Λ', 'Σ', 'Φ', 'Ψ',
];

/// Operators that make a line a formula rather than prose.
const OPERATORS: &[char] = &['=', '+', '<', '>', '~', '|'];

/// Superscript digits and signs.
const SUPERSCRIPTS: &[(char, &str)] = &[
    ('⁰', "0"),
    ('¹', "1"),
    ('²', "2"),
    ('³', "3"),
    ('⁴', "4"),
    ('⁵', "5"),
    ('⁶', "6"),
    ('⁷', "7"),
    ('⁸', "8"),
    ('⁹', "9"),
    ('⁺', "+"),
    ('⁻', "-"),
    ('ⁿ', "n"),
];

/// Subscript digits.
const SUBSCRIPTS: &[(char, &str)] = &[
    ('₀', "0"),
    ('₁', "1"),
    ('₂', "2"),
    ('₃', "3"),
    ('₄', "4"),
    ('₅', "5"),
    ('₆', "6"),
    ('₇', "7"),
    ('₈', "8"),
    ('₉', "9"),
];

/// Symbol substitutions applied by [`normalize`].
const SUBSTITUTIONS: &[(char, &str)] = &[
    ('±', "\\pm"),
    ('×', "\\times"),
    ('÷', "\\div"),
    ('≠', "\\ne"),
    ('≤', "\\le"),
    ('≥', "\\ge"),
    ('≈', "\\approx"),
    ('∑', "\\sum"),
    ('∫', "\\int"),
    ('√', "\\sqrt"),
    ('∞', "\\infty"),
    ('∈', "\\in"),
    ('∉', "\\notin"),
    ('∪', "\\cup"),
    ('∩', "\\cap"),
    ('⊂', "\\subset"),
    ('→', "\\to"),
    ('←', "\\leftarrow"),
    ('↔', "\\leftrightarrow"),
    ('∀', "\\forall"),
    ('∃', "\\exists"),
    ('¬', "\\neg"),
    ('∧', "\\land"),
    ('∨', "\\lor"),
    ('∆', "\\Delta"),
    ('Ω', "\\Omega"),
];

/// Greek letter names used by [`normalize`].
const GREEK_NAMES: &[(char, &str)] = &[
    ('α', "\\alpha"),
    ('β', "\\beta"),
    ('γ', "\\gamma"),
    ('δ', "\\delta"),
    ('ε', "\\epsilon"),
    ('ζ', "\\zeta"),
    ('η', "\\eta"),
    ('θ', "\\theta"),
    ('ι', "\\iota"),
    ('κ', "\\kappa"),
    ('λ', "\\lambda"),
    ('μ', "\\mu"),
    ('ν', "\\nu"),
    ('ξ', "\\xi"),
    ('π', "\\pi"),
    ('ρ', "\\rho"),
    ('σ', "\\sigma"),
    ('τ', "\\tau"),
    ('υ', "\\upsilon"),
    ('φ', "\\phi"),
    ('χ', "\\chi"),
    ('ψ', "\\psi"),
    ('ω', "\\omega"),
    ('Δ', "\\Delta"),
    ('Θ', "\\Theta"),
    ('Λ', "\\Lambda"),
    ('Σ', "\\Sigma"),
    ('Φ', "\\Phi"),
    ('Ψ', "\\Psi"),
];

/// True when the text reads as a formula instead of prose.
pub fn looks_like_formula(text: &str) -> bool {
    let mut total = 0usize;
    let mut symbols = 0usize;
    let mut operators = 0usize;
    let mut alphanumeric = 0usize;
    for character in text.chars() {
        if character.is_whitespace() {
            continue;
        }
        total += 1;
        if MATH_CHARS.contains(&character) || GREEK.contains(&character) {
            symbols += 1;
        }
        if OPERATORS.contains(&character) {
            operators += 1;
        }
        if character.is_alphanumeric() {
            alphanumeric += 1;
        }
    }
    if total < 3 || alphanumeric == 0 {
        return false;
    }
    let density = symbols as f32 / total as f32;
    if density >= 0.12 && operators + symbols > 0 {
        return true;
    }
    // A dense operator run with parentheses is a formula even without Greek.
    operators >= 3 && text.contains('(') && text.chars().any(|c| c.is_ascii_digit())
}

/// Transliterates a formula into a readable LaTeX-ish form.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for character in text.chars() {
        if let Some((_, replacement)) = SUPERSCRIPTS.iter().find(|(c, _)| *c == character) {
            out.push('^');
            out.push_str(replacement);
            continue;
        }
        if let Some((_, replacement)) = SUBSCRIPTS.iter().find(|(c, _)| *c == character) {
            out.push('_');
            out.push_str(replacement);
            continue;
        }
        if let Some((_, replacement)) = SUBSTITUTIONS.iter().find(|(c, _)| *c == character) {
            out.push_str(replacement);
            continue;
        }
        if let Some((_, name)) = GREEK_NAMES.iter().find(|(c, _)| *c == character) {
            out.push_str(name);
            continue;
        }
        out.push(character);
    }
    out
}
