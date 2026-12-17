use regex::Regex;

pub const MAX_TOKENS: usize = 1600;
pub const MAX_NODES: usize = 1200;
pub const MAX_DEPTH: usize = 32;
pub const MAX_RANGE: usize = 2000;

#[derive(Clone, Debug, PartialEq)]
pub enum EvalVal {
    Num(f64),
    Bool(bool),
    Text(String),
    Err(String),
    Array(Vec<EvalVal>),
}

#[derive(Clone, Debug)]
pub struct Token {
    pub kind: String,
    pub value: String,
    pub start: usize,
    pub end: usize,
    pub closed: bool,
}

#[derive(Clone, Debug)]
pub struct TokenizeResult {
    pub tokens: Vec<Token>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Ast {
    pub kind: String,
    pub op: String,
    pub name: String,
    pub value: Option<EvalVal>,
    pub left: Option<Box<Ast>>,
    pub right: Option<Box<Ast>>,
    pub inner: Option<Box<Ast>>,
    pub args: Vec<Ast>,
    pub sheet_name: String,
    pub row: i64,
    pub col: i64,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug)]
pub struct ParseResult {
    pub ast: Option<Ast>,
    pub error: Option<String>,
}

pub fn is_err(value: &EvalVal) -> bool {
    matches!(value, EvalVal::Err(_))
}

pub fn js_text_val(value: &EvalVal) -> String {
    match value {
        EvalVal::Num(number) => number.to_string(),
        EvalVal::Bool(flag) => flag.to_string(),
        EvalVal::Text(text) => text.clone(),
        EvalVal::Err(code) => code.clone(),
        EvalVal::Array(items) => items
            .iter()
            .map(js_text_val)
            .collect::<Vec<_>>()
            .join(","),
    }
}

pub fn display(value: &EvalVal) -> String {
    match value {
        EvalVal::Err(code) => code.clone(),
        EvalVal::Bool(flag) => {
            if *flag {
                "TRUE".to_string()
            } else {
                "FALSE".to_string()
            }
        }
        EvalVal::Num(number) => {
            if !number.is_finite() {
                return "#NUM!".to_string();
            }
            let rounded = (number * 1_000_000.0).round() / 1_000_000.0;
            rounded.to_string()
        }
        EvalVal::Array(items) => items
            .iter()
            .map(display)
            .collect::<Vec<_>>()
            .join(", "),
        EvalVal::Text(text) => text.clone(),
    }
}

pub fn numeric(value: &EvalVal) -> Option<f64> {
    match value {
        EvalVal::Err(_) => None,
        EvalVal::Num(number) => Some(*number),
        EvalVal::Bool(flag) => Some(if *flag { 1.0 } else { 0.0 }),
        EvalVal::Array(_) => None,
        EvalVal::Text(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return None;
            }
            trimmed.replace(',', "").parse::<f64>().ok()
        }
    }
}

pub fn truthy(value: &EvalVal) -> bool {
    if is_err(value) {
        return false;
    }
    if let Some(number) = numeric(value) {
        return number != 0.0;
    }
    let upper = js_text_val(value).trim().to_uppercase();
    upper == "TRUE" || upper == "YES"
}

fn op_prec(op: &str) -> Option<i64> {
    match op {
        "=" | "<>" | "!=" | "<" | ">" | "<=" | ">=" => Some(2),
        "&" | "+" | "-" => Some(3),
        "*" | "/" => Some(4),
        "^" => Some(5),
        _ => None,
    }
}

pub fn tokenize(source: &str) -> TokenizeResult {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens: Vec<Token> = Vec::new();
    let kw = |kind: &str, value: String, start: usize, end: usize| Token {
        kind: kind.to_string(),
        value,
        start,
        end,
        closed: false,
    };
    let mut i = 0;
    while i < chars.len() && tokens.len() < MAX_TOKENS {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        let rest: String = chars[i..].iter().collect();
        let num_rx = match Regex::new(r"^(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?") {
            Ok(rx) => rx,
            Err(error) => {
                assert!(false, "bad number regex: {error}");
                return TokenizeResult { tokens, error: Some("token".to_string()) };
            }
        };
        if let Some(m) = num_rx.find(&rest) {
            let len = m.as_str().chars().count();
            tokens.push(kw("number", m.as_str().to_string(), i, i + len));
            i += len;
            continue;
        }
        if ch == '"' {
            let mut j = i + 1;
            let mut value = String::new();
            let mut closed = false;
            while j < chars.len() {
                if chars[j] == '"' {
                    if j + 1 < chars.len() && chars[j + 1] == '"' {
                        value.push('"');
                        j += 2;
                        continue;
                    }
                    closed = true;
                    j += 1;
                    break;
                }
                value.push(chars[j]);
                j += 1;
            }
            let mut tok = kw("string", value, i, j);
            tok.closed = closed;
            tokens.push(tok);
            i = j;
            continue;
        }
        if ch == '\'' {
            let mut k = i + 1;
            while k < chars.len() && chars[k] != '\'' {
                k += 1;
            }
            if k >= chars.len() {
                return TokenizeResult { tokens, error: Some("quote".to_string()) };
            }
            let name: String = chars[i + 1..k].iter().collect();
            i = k + 1;
            if i >= chars.len() || chars[i] != '!' {
                return TokenizeResult { tokens, error: Some("sheet".to_string()) };
            }
            i += 1;
            tokens.push(kw("sheet", name, i, i));
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' || ch == '$' {
            let word_rx = match Regex::new(r"^[A-Za-z_$][A-Za-z0-9_.$]*") {
                Ok(rx) => rx,
                Err(error) => {
                    assert!(false, "bad word regex: {error}");
                    return TokenizeResult { tokens, error: Some("token".to_string()) };
                }
            };
            let word = match word_rx.find(&rest) {
                Some(m) => m.as_str().to_string(),
                None => break,
            };
            let len = word.chars().count();
            let start = i;
            i += len;
            if i < chars.len() && chars[i] == '!' {
                i += 1;
                tokens.push(kw("sheet", word, start, i));
            } else {
                tokens.push(kw("word", word, start, i));
            }
            continue;
        }
        let two: String = chars[i..(i + 2).min(chars.len())].iter().collect();
        if op_prec(&two).is_some() {
            tokens.push(kw("op", two, i, i + 2));
            i += 2;
            continue;
        }
        if op_prec(&ch.to_string()).is_some() || "(),:+-*/^".contains(ch) {
            tokens.push(kw("op", ch.to_string(), i, i + 1));
            i += 1;
            continue;
        }
        return TokenizeResult { tokens, error: Some("token".to_string()) };
    }
    let error = if tokens.len() >= MAX_TOKENS {
        Some("limit".to_string())
    } else {
        None
    };
    TokenizeResult { tokens, error }
}

pub(super) fn ref_parts(word: &str) -> Option<(i64, i64)> {
    let clean = word.replace('$', "");
    let rx = match Regex::new(r"^([A-Za-z]{1,3})([1-9][0-9]{0,6})$") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad ref regex: {error}");
            return None;
        }
    };
    let caps = rx.captures(&clean)?;
    let digits = caps.get(2)?.as_str().parse::<i64>().ok()?;
    let letters = caps.get(1)?.as_str().to_uppercase();
    let mut col = 0i64;
    for ch in letters.chars() {
        col = col * 26 + (ch as i64 - 64);
    }
    Some((digits - 1, col - 1))
}

