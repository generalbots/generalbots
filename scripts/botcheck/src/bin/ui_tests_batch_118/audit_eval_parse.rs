use super::audit_eval_value::{
    ref_parts, tokenize, EvalVal, ParseResult, Token, MAX_DEPTH, MAX_NODES,
};
pub use super::audit_eval_value::Ast;
use regex::Regex;

fn op_prec(op: &str) -> Option<i64> {
    match op {
        "=" | "<>" | "!=" | "<" | ">" | "<=" | ">=" => Some(2),
        "&" | "+" | "-" => Some(3),
        "*" | "/" => Some(4),
        "^" => Some(5),
        _ => None,
    }
}

struct Parser {
    tokens: Vec<Token>,
    i: usize,
    depth: usize,
    nodes: usize,
    error: Option<String>,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.i)
    }
    fn take(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.i).cloned();
        if token.is_some() {
            self.i += 1;
        }
        token
    }
    fn node(&mut self, ast: Ast) -> Option<Ast> {
        self.nodes += 1;
        if self.nodes > MAX_NODES || self.depth > MAX_DEPTH {
            self.error = Some("limit".to_string());
            return None;
        }
        Some(ast)
    }
    fn primary(&mut self) -> Option<Ast> {
        let mut token = match self.peek().cloned() {
            Some(token) => token,
            None => {
                self.error = Some("end".to_string());
                return None;
            }
        };
        if token.kind == "number" || token.kind == "string" {
            self.take();
            let value = if token.kind == "number" {
                EvalVal::Num(token.value.parse::<f64>().unwrap_or(0.0))
            } else {
                EvalVal::Text(token.value.clone())
            };
            return self.node(Ast {
                kind: "literal".to_string(),
                value: Some(value),
                start: token.start,
                end: token.end,
                ..Ast::default()
            });
        }
        if token.kind == "op" && token.value == "(" {
            self.take();
            let inner = match self.expression(0) {
                Some(inner) => inner,
                None => return None,
            };
            let close = match self.peek().cloned() {
                Some(close) if close.value == ")" => close,
                _ => {
                    self.error = Some("paren".to_string());
                    return None;
                }
            };
            self.take();
            return self.node(Ast {
                kind: "group".to_string(),
                inner: Some(Box::new(inner)),
                start: token.start,
                end: close.end,
                ..Ast::default()
            });
        }
        if token.kind == "op" && (token.value == "-" || token.value == "+") {
            self.take();
            let arg = match self.expression(5) {
                Some(arg) => arg,
                None => return None,
            };
            return self.node(Ast {
                kind: "unary".to_string(),
                op: token.value.clone(),
                left: Some(Box::new(arg)),
                start: token.start,
                end: token.end,
                ..Ast::default()
            });
        }
        let mut sheet_name = String::new();
        if token.kind == "sheet" {
            sheet_name = self.take().map(|t| t.value).unwrap_or_default();
            token = match self.peek().cloned() {
                Some(next) if next.kind == "word" => next,
                _ => {
                    self.error = Some("sheet".to_string());
                    return None;
                }
            };
        }
        if token.kind == "word" {
            let word = match self.take() {
                Some(word) => word,
                None => return None,
            };
            let upper = word.value.to_uppercase();
            if self.peek().map(|t| t.value.as_str()) == Some("(") {
                self.take();
                let mut args = Vec::new();
                if self.peek().map(|t| t.value.as_str()) != Some(")") {
                    while self.i < self.tokens.len() {
                        let arg = match self.expression(0) {
                            Some(arg) => arg,
                            None => return None,
                        };
                        args.push(arg);
                        if self.peek().map(|t| t.value.as_str()) == Some(",") {
                            self.take();
                            continue;
                        }
                        break;
                    }
                }
                let closing = match self.peek().cloned() {
                    Some(close) if close.value == ")" => close,
                    _ => {
                        self.error = Some("args".to_string());
                        return None;
                    }
                };
                self.take();
                return self.node(Ast {
                    kind: "call".to_string(),
                    name: upper,
                    args,
                    start: word.start,
                    end: closing.end,
                    ..Ast::default()
                });
            }
            if let Some((row, col)) = ref_parts(&word.value) {
                let ref_start = if sheet_name.is_empty() {
                    word.start
                } else {
                    word.start.saturating_sub(sheet_name.chars().count() + 2)
                };
                let ref_node = self.node(Ast {
                    kind: "ref".to_string(),
                    sheet_name: sheet_name.clone(),
                    row,
                    col,
                    start: ref_start,
                    end: word.end,
                    ..Ast::default()
                });
                let ref_node = match ref_node {
                    Some(node) => node,
                    None => return None,
                };
                if self.peek().map(|t| t.value.as_str()) == Some(":") {
                    self.take();
                    let mut sheet2 = String::new();
                    if self.peek().map(|t| t.kind.as_str()) == Some("sheet") {
                        sheet2 = self.take().map(|t| t.value).unwrap_or_default();
                    }
                    let next = match self.peek().cloned() {
                        Some(next) if next.kind == "word" => next,
                        _ => {
                            self.error = Some("range".to_string());
                            return None;
                        }
                    };
                    let end_part = match ref_parts(&next.value) {
                        Some((row, col)) => (row, col),
                        None => {
                            self.error = Some("range".to_string());
                            return None;
                        }
                    };
                    let end_word = self.take().unwrap_or(next);
                    let range_sheet = if sheet2.is_empty() { sheet_name } else { sheet2 };
                    return self.node(Ast {
                        kind: "range".to_string(),
                        sheet_name: range_sheet,
                        left: Some(Box::new(ref_node.clone())),
                        row: end_part.0,
                        col: end_part.1,
                        start: ref_node.start,
                        end: end_word.end,
                        ..Ast::default()
                    });
                }
                return Some(ref_node);
            }
            if upper == "TRUE" || upper == "FALSE" {
                return self.node(Ast {
                    kind: "literal".to_string(),
                    value: Some(EvalVal::Bool(upper == "TRUE")),
                    start: word.start,
                    end: word.end,
                    ..Ast::default()
                });
            }
            if upper == "#N/A" {
                return self.node(Ast {
                    kind: "literal".to_string(),
                    value: Some(EvalVal::Err(upper)),
                    start: word.start,
                    end: word.end,
                    ..Ast::default()
                });
            }
            return self.node(Ast {
                kind: "name".to_string(),
                name: word.value.clone(),
                value: Some(EvalVal::Text(word.value)),
                start: word.start,
                end: word.end,
                ..Ast::default()
            });
        }
        self.error = Some("primary".to_string());
        None
    }
    fn expression(&mut self, min_prec: i64) -> Option<Ast> {
        self.depth += 1;
        let mut left = match self.primary() {
            Some(left) => left,
            None => {
                self.depth -= 1;
                return None;
            }
        };
        while self.i < self.tokens.len() && self.error.is_none() {
            let op = match self.peek().cloned() {
                Some(token) if token.kind == "op" => token,
                _ => break,
            };
            let prec = match op_prec(&op.value) {
                Some(prec) => prec,
                None => break,
            };
            if prec < min_prec {
                break;
            }
            self.take();
            let right_min = if op.value == "^" { prec } else { prec + 1 };
            let right = match self.expression(right_min) {
                Some(right) => right,
                None => break,
            };
            let start = left.start;
            let end = right.end;
            let op_value = op.value.clone();
            let combined = self.node(Ast {
                kind: "binary".to_string(),
                op: op_value,
                left: Some(Box::new(left.clone())),
                right: Some(Box::new(right)),
                start,
                end,
                ..Ast::default()
            });
            left = match combined {
                Some(node) => node,
                None => break,
            };
        }
        self.depth -= 1;
        Some(left)
    }
}

pub fn parse(source: &str) -> ParseResult {
    let stripped = source.strip_prefix('=').unwrap_or(source);
    let tk = tokenize(stripped);
    if let Some(error) = tk.error {
        return ParseResult { ast: None, error: Some(error) };
    }
    if tk.tokens.is_empty() {
        return ParseResult { ast: None, error: Some("empty".to_string()) };
    }
    let mut parser = Parser {
        tokens: tk.tokens,
        i: 0,
        depth: 0,
        nodes: 0,
        error: None,
    };
    let ast = parser.expression(0);
    if parser.error.is_some() || ast.is_none() {
        let error = parser.error.unwrap_or_else(|| "syntax".to_string());
        return ParseResult { ast: None, error: Some(error) };
    }
    if parser.i < parser.tokens.len() {
        return ParseResult { ast: None, error: Some("trailing".to_string()) };
    }
    ParseResult { ast, error: None }
}

pub fn slice_js(source: &str, start: usize, end: usize) -> String {
    if end <= start {
        return String::new();
    }
    source
        .chars()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect()
}
