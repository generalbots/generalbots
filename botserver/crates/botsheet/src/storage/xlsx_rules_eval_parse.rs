//! Formula tokenizer for validation list sources (#4262).

use super::xlsx_rules_eval::{Coord, Token};

struct Lexer<'a> {
    chars: &'a [char],
    pos: usize,
}

impl Lexer<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn next(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn skip_ws(&mut self) {
        while self.peek().is_some_and(|ch| ch.is_whitespace()) {
            self.pos += 1;
        }
    }

    fn read_string(&mut self) -> Option<String> {
        if self.next() != Some('"') {
            return None;
        }
        let mut out = String::new();
        loop {
            let ch = self.next()?;
            if ch == '"' {
                if self.peek() == Some('"') {
                    self.next();
                    out.push('"');
                } else {
                    return Some(out);
                }
            } else {
                out.push(ch);
            }
        }
    }

    fn read_quoted_sheet(&mut self) -> Option<String> {
        if self.next() != Some('\'') {
            return None;
        }
        let mut out = String::new();
        loop {
            let ch = self.next()?;
            if ch == '\'' {
                if self.peek() == Some('\'') {
                    self.next();
                    out.push('\'');
                } else {
                    return Some(out);
                }
            } else {
                out.push(ch);
            }
        }
    }

    fn read_number(&mut self) -> Option<f64> {
        let mut text = String::new();
        while self.peek().is_some_and(|ch| ch.is_ascii_digit() || ch == '.') {
            if let Some(ch) = self.next() {
                text.push(ch);
            }
        }
        if matches!(self.peek(), Some('e') | Some('E')) {
            let mut exponent = String::new();
            if let Some(ch) = self.next() {
                exponent.push(ch);
            }
            if matches!(self.peek(), Some('+') | Some('-')) {
                if let Some(ch) = self.next() {
                    exponent.push(ch);
                }
            }
            while self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                if let Some(ch) = self.next() {
                    exponent.push(ch);
                }
            }
            if exponent.len() > 1 {
                text.push_str(&exponent);
            }
        }
        text.parse::<f64>().ok().filter(|n| n.is_finite())
    }

    fn read_word(&mut self) -> String {
        let mut out = String::new();
        while self.peek().is_some_and(is_word_char) {
            if let Some(ch) = self.next() {
                out.push(ch);
            }
        }
        out
    }

    fn read_structured(&mut self, table: String) -> Option<Token> {
        if self.next() != Some('[') {
            return None;
        }
        let mut depth = 1usize;
        let mut inner = String::new();
        while let Some(ch) = self.next() {
            if ch == '\'' {
                if let Some(next) = self.next() {
                    inner.push(next);
                }
                continue;
            }
            if ch == '[' {
                depth += 1;
                inner.push(ch);
            } else if ch == ']' {
                depth -= 1;
                if depth == 0 {
                    let column = structured_column(&inner)?;
                    return Some(Token::Structured(table, column));
                }
                inner.push(ch);
            } else {
                inner.push(ch);
            }
        }
        None
    }

    fn read_reference(&mut self, sheet: String) -> Option<Token> {
        let word = self.read_word();
        if self.peek() == Some('[') {
            return self.read_structured(word);
        }
        let first = parse_coord(&word)?;
        if self.peek() == Some(':') {
            let save = self.pos;
            self.next();
            let second_word = self.read_word();
            if let Some(second) = parse_coord(&second_word) {
                return Some(Token::Range(Some(sheet), first, second));
            }
            self.pos = save;
        }
        Some(Token::Cell(Some(sheet), first))
    }
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '.' | '$' | '\\' | '?')
}

pub(super) fn tokenize(source: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = source.chars().collect();
    let mut lexer = Lexer {
        chars: &chars,
        pos: 0,
    };
    let mut tokens = Vec::new();
    loop {
        lexer.skip_ws();
        let Some(ch) = lexer.peek() else { break };
        if ch == '"' {
            tokens.push(Token::Text(lexer.read_string()?));
            continue;
        }
        if ch == '\'' {
            let sheet = lexer.read_quoted_sheet()?;
            if lexer.next() != Some('!') {
                return None;
            }
            tokens.push(lexer.read_reference(sheet)?);
            continue;
        }
        if ch.is_ascii_digit() || (ch == '.' && lexer.peek_at(1).is_some_and(|c| c.is_ascii_digit()))
        {
            tokens.push(Token::Num(lexer.read_number()?));
            continue;
        }
        if is_word_char(ch) {
            let word = lexer.read_word();
            if word.is_empty() {
                return None;
            }
            if lexer.peek() == Some('!') {
                lexer.next();
                tokens.push(lexer.read_reference(word)?);
                continue;
            }
            if lexer.peek() == Some('[') {
                tokens.push(lexer.read_structured(word)?);
                continue;
            }
            if let Some(first) = parse_coord(&word) {
                if lexer.peek() == Some(':') {
                    let save = lexer.pos;
                    lexer.next();
                    let second_word = lexer.read_word();
                    if let Some(second) = parse_coord(&second_word) {
                        tokens.push(Token::Range(None, first, second));
                        continue;
                    }
                    lexer.pos = save;
                } else if lexer.peek() != Some('(') {
                    tokens.push(Token::Cell(None, first));
                    continue;
                }
            }
            match word.to_ascii_uppercase().as_str() {
                "TRUE" => tokens.push(Token::Bool(true)),
                "FALSE" => tokens.push(Token::Bool(false)),
                _ => tokens.push(Token::Ident(word)),
            }
            continue;
        }
        match ch {
            '@' => {
                lexer.next();
            }
            '(' => {
                lexer.next();
                tokens.push(Token::LParen);
            }
            ')' => {
                lexer.next();
                tokens.push(Token::RParen);
            }
            ',' | ';' => {
                lexer.next();
                tokens.push(Token::Comma);
            }
            '<' | '>' => {
                let first = lexer.next()?;
                let next = lexer.peek();
                let operator = if next == Some('=')
                    || (first == '<' && next == Some('>'))
                {
                    let second = lexer.next()?;
                    format!("{first}{second}")
                } else {
                    first.to_string()
                };
                tokens.push(Token::Op(operator));
            }
            '+' | '-' | '*' | '/' | '^' | '&' | '=' | '%' => {
                lexer.next();
                tokens.push(Token::Op(ch.to_string()));
            }
            _ => return None,
        }
    }
    Some(tokens)
}

fn parse_coord(word: &str) -> Option<Coord> {
    let chars: Vec<char> = word.chars().collect();
    let mut index = 0usize;
    let col_abs = chars.get(index) == Some(&'$');
    if col_abs {
        index += 1;
    }
    let letter_start = index;
    while chars.get(index).is_some_and(|ch| ch.is_ascii_alphabetic()) {
        index += 1;
    }
    let letter_end = index;
    if letter_end == letter_start || letter_end - letter_start > 3 {
        return None;
    }
    let row_abs = chars.get(index) == Some(&'$');
    if row_abs {
        index += 1;
    }
    let digit_start = index;
    while chars.get(index).is_some_and(|ch| ch.is_ascii_digit()) {
        index += 1;
    }
    if digit_start == index || index != chars.len() {
        return None;
    }
    let col = chars[letter_start..letter_end]
        .iter()
        .try_fold(0u32, |acc, ch| {
            acc.checked_mul(26)?
                .checked_add((*ch).to_ascii_uppercase() as u32 - 'A' as u32 + 1)
        })?;
    let row_text: String = chars[digit_start..].iter().collect();
    let row: u32 = row_text.parse().ok()?;
    if row == 0 || col == 0 {
        return None;
    }
    Some(Coord {
        row: row - 1,
        col: col - 1,
        row_abs,
        col_abs,
    })
}

fn structured_column(inner: &str) -> Option<String> {
    let mut groups = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    for (index, ch) in inner.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                groups.push(&inner[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    groups.push(&inner[start..]);
    for group in groups.iter().rev() {
        let mut text = group.trim();
        while text.starts_with('[') && text.ends_with(']') && text.len() >= 2 {
            text = text[1..text.len() - 1].trim();
        }
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        return Some(text.to_string());
    }
    None
}

