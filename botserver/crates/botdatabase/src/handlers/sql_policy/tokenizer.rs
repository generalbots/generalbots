//! SQL lexer used by the statement policy (#3171).
//!
//! The policy must never be spoofed by text that only *looks* like a keyword.
//! Comments, string literals and dollar-quoted bodies carry arbitrary text,
//! and a quoted identifier may legitimately be named `delete`. Lexing once
//! means the policy only ever sees real keywords and function names, and the
//! statement splitter only sees real separators (a `;` inside `'a;b'` is part
//! of the literal, not a second statement).

/// One lexical unit of a SQL statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Token {
    /// Unquoted identifier or keyword, lowercased for comparison.
    Word(String),
    /// Double-quoted identifier, lowercased so `"pg_read_file"` matches the
    /// catalog function name it names.
    QuotedIdent(String),
    /// String literal, bit/hex string, number or bind parameter — the content
    /// is deliberately not kept: it can contain anything and is never a
    /// keyword.
    Literal,
    Symbol(char),
    /// Statement separator outside literals, comments and identifiers.
    Semicolon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::handlers) enum LexError {
    UnterminatedString,
    UnterminatedIdentifier,
    UnterminatedComment,
    UnterminatedDollarQuote,
}

impl LexError {
    pub(super) fn message(self) -> &'static str {
        match self {
            Self::UnterminatedString => "unterminated string literal",
            Self::UnterminatedIdentifier => "unterminated quoted identifier",
            Self::UnterminatedComment => "unterminated block comment",
            Self::UnterminatedDollarQuote => "unterminated dollar-quoted string",
        }
    }
}

/// Splits `sql` into tokens, refusing input whose literals never close. An
/// unterminated literal is refused instead of guessed at, so a payload cannot
/// hide a keyword behind an unterminated quote.
pub(super) fn tokenize(sql: &str) -> Result<Vec<Token>, LexError> {
    let chars: Vec<char> = sql.chars().collect();
    let mut tokens: Vec<Token> = Vec::new();
    let mut i = 0usize;

    while i < chars.len() {
        let current = chars[i];
        if current.is_whitespace() {
            i += 1;
            continue;
        }
        if current == '-' && chars.get(i + 1) == Some(&'-') {
            i = skip_line_comment(&chars, i);
            continue;
        }
        if current == '/' && chars.get(i + 1) == Some(&'*') {
            i = skip_block_comment(&chars, i)?;
            continue;
        }
        match current {
            '\'' => {
                i = skip_single_quoted(&chars, i, false)?;
                tokens.push(Token::Literal);
            }
            '"' => {
                let (ident, next) = read_double_quoted(&chars, i)?;
                tokens.push(Token::QuotedIdent(ident.to_lowercase()));
                i = next;
            }
            '$' => {
                if let Some(next) = skip_dollar_quoted(&chars, i)? {
                    tokens.push(Token::Literal);
                    i = next;
                } else if next_is_digit(&chars, i) {
                    i = skip_number(&chars, i + 1);
                    tokens.push(Token::Literal);
                } else {
                    tokens.push(Token::Symbol('$'));
                    i += 1;
                }
            }
            ';' => {
                tokens.push(Token::Semicolon);
                i += 1;
            }
            ':' if chars.get(i + 1) == Some(&':') => {
                tokens.push(Token::Symbol(':'));
                i += 2;
            }
            _ if current.is_ascii_digit() => {
                i = skip_number(&chars, i);
                tokens.push(Token::Literal);
            }
            _ if is_word_start(current) => {
                // `E'...'` is an escape string: backslash escapes the quote.
                if (current == 'e' || current == 'E') && chars.get(i + 1) == Some(&'\'') {
                    i = skip_single_quoted(&chars, i + 1, true)?;
                    tokens.push(Token::Literal);
                } else {
                    let (word, next) = read_word(&chars, i);
                    tokens.push(Token::Word(word.to_ascii_lowercase()));
                    i = next;
                }
            }
            other => {
                tokens.push(Token::Symbol(other));
                i += 1;
            }
        }
    }

    Ok(tokens)
}

fn next_is_digit(chars: &[char], at: usize) -> bool {
    chars.get(at + 1).is_some_and(|c| c.is_ascii_digit())
}

fn is_word_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn is_word_part(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// Dollar-quote tags are letters, digits and underscores only — the delimiter
/// `$` itself is not part of the tag.
fn is_tag_part(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn read_word(chars: &[char], start: usize) -> (String, usize) {
    let mut i = start;
    while i < chars.len() && is_word_part(chars[i]) {
        i += 1;
    }
    (chars[start..i].iter().collect(), i)
}

fn skip_number(chars: &[char], start: usize) -> usize {
    let mut i = start;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
            i += 1;
        } else if (c == '+' || c == '-') && i > 0 && matches!(chars[i - 1], 'e' | 'E') {
            i += 1;
        } else {
            break;
        }
    }
    i
}

fn skip_line_comment(chars: &[char], start: usize) -> usize {
    let mut i = start;
    while i < chars.len() && chars[i] != '\n' {
        i += 1;
    }
    i
}

/// PostgreSQL block comments nest, so the depth is tracked instead of stopping
/// at the first `*/` (which would let `/* /* */ DELETE ... */` leak text).
fn skip_block_comment(chars: &[char], start: usize) -> Result<usize, LexError> {
    let mut depth = 0usize;
    let mut i = start;
    while i < chars.len() {
        if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
            depth += 1;
            i += 2;
        } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
            depth = depth.saturating_sub(1);
            i += 2;
            if depth == 0 {
                return Ok(i);
            }
        } else {
            i += 1;
        }
    }
    Err(LexError::UnterminatedComment)
}

fn skip_single_quoted(chars: &[char], quote: usize, escapes: bool) -> Result<usize, LexError> {
    let mut i = quote + 1;
    while i < chars.len() {
        let c = chars[i];
        if escapes && c == '\\' {
            i += 2;
            continue;
        }
        if c == '\'' {
            // A doubled quote is an escaped quote, not the end of the literal.
            if chars.get(i + 1) == Some(&'\'') {
                i += 2;
                continue;
            }
            return Ok(i + 1);
        }
        i += 1;
    }
    Err(LexError::UnterminatedString)
}

fn read_double_quoted(chars: &[char], quote: usize) -> Result<(String, usize), LexError> {
    let mut ident = String::new();
    let mut i = quote + 1;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            if chars.get(i + 1) == Some(&'"') {
                ident.push('"');
                i += 2;
                continue;
            }
            return Ok((ident, i + 1));
        }
        ident.push(c);
        i += 1;
    }
    Err(LexError::UnterminatedIdentifier)
}

/// Recognises `$tag$ ... $tag$` and consumes it as a literal. Returns `None`
/// for a bind parameter (`$1`) or a lone `$`, which the caller handles.
fn skip_dollar_quoted(chars: &[char], start: usize) -> Result<Option<usize>, LexError> {
    let mut tag_end = start + 1;
    if next_is_digit(chars, start) {
        return Ok(None);
    }
    while tag_end < chars.len() && is_tag_part(chars[tag_end]) {
        tag_end += 1;
    }
    if chars.get(tag_end) != Some(&'$') {
        return Ok(None);
    }
    let tag: Vec<char> = chars[start..=tag_end].to_vec();
    let mut i = tag_end + 1;
    while i + tag.len() <= chars.len() {
        if chars[i..i + tag.len()] == tag[..] {
            return Ok(Some(i + tag.len()));
        }
        i += 1;
    }
    Err(LexError::UnterminatedDollarQuote)
}
