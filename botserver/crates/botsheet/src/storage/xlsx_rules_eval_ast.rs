//! Formula expression parser for validation list sources (#4262).

use super::xlsx_rules_eval::{Expr, Token};

pub(super) struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub(super) fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.pos).cloned()?;
        self.pos += 1;
        Some(token)
    }

    fn peek_op(&self, values: &[&str]) -> bool {
        matches!(self.peek(), Some(Token::Op(op)) if values.contains(&op.as_str()))
    }

    pub(super) fn parse(mut self) -> Option<Expr> {
        let expr = self.comparison()?;
        if self.pos == self.tokens.len() {
            Some(expr)
        } else {
            None
        }
    }

    fn comparison(&mut self) -> Option<Expr> {
        let mut left = self.concat()?;
        while self.peek_op(&["=", "<>", "<", ">", "<=", ">="]) {
            let operator = match self.next()? {
                Token::Op(op) => op,
                _ => return None,
            };
            let right = self.concat()?;
            left = Expr::Binary(operator, Box::new(left), Box::new(right));
        }
        Some(left)
    }

    fn concat(&mut self) -> Option<Expr> {
        let mut left = self.additive()?;
        while self.peek_op(&["&"]) {
            let operator = match self.next()? {
                Token::Op(op) => op,
                _ => return None,
            };
            let right = self.additive()?;
            left = Expr::Binary(operator, Box::new(left), Box::new(right));
        }
        Some(left)
    }

    fn additive(&mut self) -> Option<Expr> {
        let mut left = self.multiplicative()?;
        while self.peek_op(&["+", "-"]) {
            let operator = match self.next()? {
                Token::Op(op) => op,
                _ => return None,
            };
            let right = self.multiplicative()?;
            left = Expr::Binary(operator, Box::new(left), Box::new(right));
        }
        Some(left)
    }

    fn multiplicative(&mut self) -> Option<Expr> {
        let mut left = self.power()?;
        while self.peek_op(&["*", "/"]) {
            let operator = match self.next()? {
                Token::Op(op) => op,
                _ => return None,
            };
            let right = self.power()?;
            left = Expr::Binary(operator, Box::new(left), Box::new(right));
        }
        Some(left)
    }

    fn power(&mut self) -> Option<Expr> {
        let mut left = self.unary()?;
        while self.peek_op(&["^"]) {
            let operator = match self.next()? {
                Token::Op(op) => op,
                _ => return None,
            };
            let right = self.unary()?;
            left = Expr::Binary(operator, Box::new(left), Box::new(right));
        }
        Some(left)
    }

    fn unary(&mut self) -> Option<Expr> {
        if self.peek_op(&["-", "+"]) {
            let operator = match self.next()? {
                Token::Op(op) => op,
                _ => return None,
            };
            let value = self.unary()?;
            return Some(Expr::Unary(operator.chars().next()?, Box::new(value)));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Option<Expr> {
        let mut value = self.primary()?;
        while self.peek_op(&["%"]) {
            self.next();
            value = Expr::Unary('%', Box::new(value));
        }
        Some(value)
    }

    fn primary(&mut self) -> Option<Expr> {
        match self.next()? {
            Token::Num(number) => Some(Expr::Num(number)),
            Token::Text(text) => Some(Expr::Text(text)),
            Token::Bool(flag) => Some(Expr::Bool(flag)),
            Token::Cell(sheet, coord) => Some(Expr::Cell(sheet, coord)),
            Token::Range(sheet, from, to) => Some(Expr::Range(sheet, from, to)),
            Token::Structured(table, column) => Some(Expr::Structured(table, column)),
            Token::Ident(name) => {
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.next();
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        loop {
                            args.push(self.comparison()?);
                            if matches!(self.peek(), Some(Token::Comma)) {
                                self.next();
                            } else {
                                break;
                            }
                        }
                    }
                    if !matches!(self.next(), Some(Token::RParen)) {
                        return None;
                    }
                    Some(Expr::Call(name, args))
                } else {
                    Some(Expr::Ident(name))
                }
            }
            Token::LParen => {
                let inner = self.comparison()?;
                if !matches!(self.next(), Some(Token::RParen)) {
                    return None;
                }
                Some(inner)
            }
            _ => None,
        }
    }
}
