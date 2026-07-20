// SPDX-License-Identifier: GPL-3.0-only
//! GML lexer - tokenizes GML source code into tokens.

use std::fmt;

/// A span in the source code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub line: usize,
}

impl Span {
    pub const fn new(start: usize, end: usize, line: usize) -> Self {
        Self { start, end, line }
    }
}

/// Token kinds produced by the lexer.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Literals
    IntLiteral(i64),
    FloatLiteral(f64),
    StringLiteral(String),

    // Identifiers and keywords
    Identifier(String),

    // Keywords
    If,
    Else,
    While,
    For,
    Do,
    Until,
    With,
    Switch,
    Case,
    Default,
    Break,
    Continue,
    Return,
    Exit,
    Var,
    Globalvar,
    Repeat,
    Enum,
    Function,
    Div,    // div keyword
    Mod,    // mod keyword
    And,    // && keyword alias
    Or,     // || keyword alias
    Xor,    // ^^ keyword alias
    Not,    // ! keyword alias
    True,
    False,
    Undefined,
    Noone,
    Self_,
    Other,
    All,
    Global,

    // Operators
    Plus,        // +
    Minus,       // -
    Star,        // *
    Slash,       // /
    Percent,     // %
    Ampersand,   // &
    Pipe,        // |
    Caret,       // ^
    Less,        // <
    Greater,     // >
    LessEqual,   // <=
    GreaterEqual, // >=
    Equal,       // ==
    NotEqual,    // !=
    Assign,      // =
    PlusAssign,  // +=
    MinusAssign, // -=
    StarAssign,  // *=
    SlashAssign, // /=
    PercentAssign, // %=
    AmpAssign,   // &=
    PipeAssign,  // |=
    CaretAssign, // ^=
    ShiftLeft,   // <<
    ShiftRight,  // >>
    AndAnd,      // &&
    OrOr,        // ||
    CaretCaret,  // ^^
    Bang,        // !
    Tilde,       // ~
    PlusPlus,    // ++
    MinusMinus,  // --
    Question,    // ?
    Colon,       // :

    // Punctuation
    LParen,      // (
    RParen,      // )
    LBrace,      // {
    RBrace,      // }
    LBracket,    // [
    RBracket,    // ]
    Comma,       // ,
    Dot,         // .
    Semicolon,   // ;

    // Special
    DocComment(String), // /// function_name
    Comment(String),    // // comment
    Eof,
}

/// A token with its kind and span.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl Token {
    pub const fn new(kind: TokenKind, span: Span) -> Self {
        Self { kind, span }
    }
}

impl fmt::Display for TokenKind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::IntLiteral(v) => write!(f, "{v}"),
            Self::FloatLiteral(v) => write!(f, "{v}"),
            Self::StringLiteral(v) => write!(f, "\"{v}\""),
            Self::Identifier(v) => write!(f, "{v}"),
            Self::If => write!(f, "if"),
            Self::Else => write!(f, "else"),
            Self::While => write!(f, "while"),
            Self::For => write!(f, "for"),
            Self::Do => write!(f, "do"),
            Self::Until => write!(f, "until"),
            Self::With => write!(f, "with"),
            Self::Switch => write!(f, "switch"),
            Self::Case => write!(f, "case"),
            Self::Default => write!(f, "default"),
            Self::Break => write!(f, "break"),
            Self::Continue => write!(f, "continue"),
            Self::Return => write!(f, "return"),
            Self::Exit => write!(f, "exit"),
            Self::Var => write!(f, "var"),
            Self::Globalvar => write!(f, "globalvar"),
            Self::Repeat => write!(f, "repeat"),
            Self::Enum => write!(f, "enum"),
            Self::Function => write!(f, "function"),
            Self::Div => write!(f, "div"),
            Self::Mod => write!(f, "mod"),
            Self::And => write!(f, "and"),
            Self::Or => write!(f, "or"),
            Self::Xor => write!(f, "xor"),
            Self::Not => write!(f, "not"),
            Self::True => write!(f, "true"),
            Self::False => write!(f, "false"),
            Self::Undefined => write!(f, "undefined"),
            Self::Noone => write!(f, "noone"),
            Self::Self_ => write!(f, "self"),
            Self::Other => write!(f, "other"),
            Self::All => write!(f, "all"),
            Self::Global => write!(f, "global"),
            Self::Plus => write!(f, "+"),
            Self::Minus => write!(f, "-"),
            Self::Star => write!(f, "*"),
            Self::Slash => write!(f, "/"),
            Self::Percent => write!(f, "%"),
            Self::Ampersand => write!(f, "&"),
            Self::Pipe => write!(f, "|"),
            Self::Caret => write!(f, "^"),
            Self::Less => write!(f, "<"),
            Self::Greater => write!(f, ">"),
            Self::LessEqual => write!(f, "<="),
            Self::GreaterEqual => write!(f, ">="),
            Self::Equal => write!(f, "=="),
            Self::NotEqual => write!(f, "!="),
            Self::Assign => write!(f, "="),
            Self::PlusAssign => write!(f, "+="),
            Self::MinusAssign => write!(f, "-="),
            Self::StarAssign => write!(f, "*="),
            Self::SlashAssign => write!(f, "/="),
            Self::PercentAssign => write!(f, "%="),
            Self::AmpAssign => write!(f, "&="),
            Self::PipeAssign => write!(f, "|="),
            Self::CaretAssign => write!(f, "^="),
            Self::ShiftLeft => write!(f, "<<"),
            Self::ShiftRight => write!(f, ">>"),
            Self::AndAnd => write!(f, "&&"),
            Self::OrOr => write!(f, "||"),
            Self::CaretCaret => write!(f, "^^"),
            Self::Bang => write!(f, "!"),
            Self::Tilde => write!(f, "~"),
            Self::PlusPlus => write!(f, "++"),
            Self::MinusMinus => write!(f, "--"),
            Self::Question => write!(f, "?"),
            Self::Colon => write!(f, ":"),
            Self::LParen => write!(f, "("),
            Self::RParen => write!(f, ")"),
            Self::LBrace => write!(f, "{{"),
            Self::RBrace => write!(f, "}}"),
            Self::LBracket => write!(f, "["),
            Self::RBracket => write!(f, "]"),
            Self::Comma => write!(f, ","),
            Self::Dot => write!(f, "."),
            Self::Semicolon => write!(f, ";"),
            Self::DocComment(v) => write!(f, "///{v}"),
            Self::Comment(v) => write!(f, "//{v}"),
            Self::Eof => write!(f, "<eof>"),
        }
    }
}

/// The GML lexer/tokenizer.
pub struct Lexer<'a> {
    source: &'a str,
    chars: Vec<char>,
    pos: usize,
    line: usize,
}

impl<'a> Lexer<'a> {
    pub fn new(source: &'a str) -> Self {
        Self {
            source,
            chars: source.chars().collect(),
            pos: 0,
            line: 1,
        }
    }

    pub fn tokenize(&mut self) -> Result<Vec<Token>, String> {
        let mut tokens = Vec::new();
        loop {
            let token = self.next_token()?;
            let is_eof = matches!(token.kind, TokenKind::Eof);
            tokens.push(token);
            if is_eof {
                break;
            }
        }
        Ok(tokens)
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_ahead(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.chars.get(self.pos).copied();
        if ch == Some('\n') {
            self.line += 1;
        }
        self.pos += 1;
        ch
    }

    fn skip_whitespace(&mut self) {
        while let Some(ch) = self.peek() {
            if ch.is_whitespace() {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn current_span(&self, start: usize) -> Span {
        Span::new(start, self.pos, self.line)
    }

    fn next_token(&mut self) -> Result<Token, String> {
        self.skip_whitespace();

        let start = self.pos;
        let line = self.line;

        let Some(ch) = self.peek() else {
            return Ok(Token::new(TokenKind::Eof, Span::new(start, start, line)));
        };

        // Comments
        if ch == '/' {
            if self.peek_ahead(1) == Some('/') {
                return self.read_comment(start, line);
            }
            if self.peek_ahead(1) == Some('*') {
                return self.read_block_comment(start, line);
            }
        }

        // Numbers
        if ch.is_ascii_digit() {
            return self.read_number(start, line);
        }

        // Strings
        if ch == '"' || ch == '\'' {
            return self.read_string(start, line);
        }

        // Identifiers and keywords
        if ch.is_ascii_alphabetic() || ch == '_' {
            return self.read_identifier(start, line);
        }

        // Operators and punctuation
        self.read_operator_or_punct(start, line)
    }

    fn read_block_comment(&mut self, start: usize, _line: usize) -> Result<Token, String> {
        // Skip /*
        self.advance();
        self.advance();

        let mut content = String::new();
        loop {
            let ch = self.peek();
            match ch {
                Some('*') => {
                    if self.peek_ahead(1) == Some('/') {
                        self.advance(); // *
                        self.advance(); // /
                        break;
                    }
                    self.advance();
                    content.push('*');
                }
                Some(c) => {
                    self.advance();
                    content.push(c);
                }
                None => {
                    return Err(format!(
                        "Unterminated block comment starting at position {start}"
                    ));
                }
            }
        }

        let content = content.trim().to_string();
        let span = self.current_span(start);
        Ok(Token::new(TokenKind::Comment(content), span))
    }

    fn read_comment(&mut self, start: usize, _line: usize) -> Result<Token, String> {
        // Skip //
        self.advance();
        self.advance();

        let is_doc = self.peek() == Some('/');
        if is_doc {
            self.advance();
        }

        let mut content = String::new();
        while let Some(ch) = self.peek() {
            if ch == '\n' {
                break;
            }
            content.push(ch);
            self.advance();
        }

        let content = content.trim().to_string();
        let span = self.current_span(start);

        if is_doc {
            Ok(Token::new(TokenKind::DocComment(content), span))
        } else {
            Ok(Token::new(TokenKind::Comment(content), span))
        }
    }

    fn read_number(&mut self, start: usize, _line: usize) -> Result<Token, String> {
        let mut num_str = String::new();

        // Check for hex
        if self.peek() == Some('0') && self.peek_ahead(1) == Some('x') {
            self.advance(); // 0
            self.advance(); // x
            while let Some(ch) = self.peek() {
                if ch.is_ascii_hexdigit() {
                    num_str.push(ch);
                    self.advance();
                } else {
                    break;
                }
            }
            let value = i64::from_str_radix(&num_str, 16)
                .map_err(|e| format!("Invalid hex literal 0x{num_str}: {e}"))?;
            return Ok(Token::new(
                TokenKind::IntLiteral(value),
                self.current_span(start),
            ));
        }

        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() {
                num_str.push(ch);
                self.advance();
            } else {
                break;
            }
        }

        // Check for scientific notation without decimal point (e.g. 1e-05)
        if self.peek() == Some('e') || self.peek() == Some('E') {
            num_str.push(self.advance().unwrap());
            if self.peek() == Some('+') || self.peek() == Some('-') {
                num_str.push(self.advance().unwrap());
            }
            while let Some(ch) = self.peek() {
                if ch.is_ascii_digit() {
                    num_str.push(ch);
                    self.advance();
                } else {
                    break;
                }
            }
            let value: f64 = num_str
                .parse()
                .map_err(|e| format!("Invalid float literal {num_str}: {e}"))?;
            return Ok(Token::new(
                TokenKind::FloatLiteral(value),
                self.current_span(start),
            ));
        }

        // Check for float
        if self.peek() == Some('.') && self.peek_ahead(1).is_some_and(|c| c.is_ascii_digit()) {
            num_str.push('.');
            self.advance();
            while let Some(ch) = self.peek() {
                if ch.is_ascii_digit() {
                    num_str.push(ch);
                    self.advance();
                } else {
                    break;
                }
            }
            // Exponent
            if self.peek() == Some('e') || self.peek() == Some('E') {
                num_str.push(self.advance().unwrap());
                if self.peek() == Some('+') || self.peek() == Some('-') {
                    num_str.push(self.advance().unwrap());
                }
                while let Some(ch) = self.peek() {
                    if ch.is_ascii_digit() {
                        num_str.push(ch);
                        self.advance();
                    } else {
                        break;
                    }
                }
            }
            let value: f64 = num_str
                .parse()
                .map_err(|e| format!("Invalid float literal {num_str}: {e}"))?;
            return Ok(Token::new(
                TokenKind::FloatLiteral(value),
                self.current_span(start),
            ));
        }

        let value: i64 = num_str
            .parse()
            .map_err(|e| format!("Invalid integer literal {num_str}: {e}"))?;
        Ok(Token::new(
            TokenKind::IntLiteral(value),
            self.current_span(start),
        ))
    }

    fn read_string(&mut self, start: usize, _line: usize) -> Result<Token, String> {
        let quote = self.advance().unwrap(); // opening quote
        let mut result = String::new();

        loop {
            let ch = self.advance().ok_or_else(|| {
                format!("Unterminated string literal starting at position {start}")
            })?;

            if ch == quote {
                break;
            }

            if ch == '\\' {
                let escaped = self.advance().ok_or("Unexpected end of string after backslash")?;
                match escaped {
                    'n' => result.push('\n'),
                    'r' => result.push('\r'),
                    't' => result.push('\t'),
                    '\\' => result.push('\\'),
                    '"' => result.push('"'),
                    '\'' => result.push('\''),
                    '0' => result.push('\0'),
                    _ => {
                        result.push('\\');
                        result.push(escaped);
                    }
                }
            } else {
                result.push(ch);
            }
        }

        Ok(Token::new(
            TokenKind::StringLiteral(result),
            self.current_span(start),
        ))
    }

    fn read_identifier(&mut self, start: usize, _line: usize) -> Result<Token, String> {
        let mut ident = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ident.push(ch);
                self.advance();
            } else {
                break;
            }
        }

        let kind = match ident.as_str() {
            "if" => TokenKind::If,
            "else" => TokenKind::Else,
            "while" => TokenKind::While,
            "for" => TokenKind::For,
            "do" => TokenKind::Do,
            "until" => TokenKind::Until,
            "with" => TokenKind::With,
            "switch" => TokenKind::Switch,
            "case" => TokenKind::Case,
            "default" => TokenKind::Default,
            "break" => TokenKind::Break,
            "continue" => TokenKind::Continue,
            "return" => TokenKind::Return,
            "exit" => TokenKind::Exit,
            "var" => TokenKind::Var,
            "globalvar" => TokenKind::Globalvar,
            "repeat" => TokenKind::Repeat,
            "enum" => TokenKind::Enum,
            "function" => TokenKind::Function,
            "div" => TokenKind::Div,
            "mod" => TokenKind::Mod,
            "and" => TokenKind::And,
            "or" => TokenKind::Or,
            "xor" => TokenKind::Xor,
            "not" => TokenKind::Not,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "undefined" => TokenKind::Undefined,
            "noone" => TokenKind::Noone,
            "self" => TokenKind::Self_,
            "other" => TokenKind::Other,
            "all" => TokenKind::All,
            "global" => TokenKind::Global,
            _ => TokenKind::Identifier(ident),
        };

        Ok(Token::new(kind, self.current_span(start)))
    }

    fn read_operator_or_punct(&mut self, start: usize, line: usize) -> Result<Token, String> {
        let ch = self.advance().unwrap();
        let next = self.peek();

        let kind = match ch {
            '+' => match next {
                Some('=') => { self.advance(); TokenKind::PlusAssign }
                Some('+') => { self.advance(); TokenKind::PlusPlus }
                _ => TokenKind::Plus,
            },
            '-' => match next {
                Some('=') => { self.advance(); TokenKind::MinusAssign }
                Some('-') => { self.advance(); TokenKind::MinusMinus }
                _ => TokenKind::Minus,
            },
            '*' => match next {
                Some('=') => { self.advance(); TokenKind::StarAssign }
                _ => TokenKind::Star,
            },
            '/' => match next {
                Some('=') => { self.advance(); TokenKind::SlashAssign }
                _ => TokenKind::Slash,
            },
            '%' => match next {
                Some('=') => { self.advance(); TokenKind::PercentAssign }
                _ => TokenKind::Percent,
            },
            '&' => match next {
                Some('=') => { self.advance(); TokenKind::AmpAssign }
                Some('&') => { self.advance(); TokenKind::AndAnd }
                _ => TokenKind::Ampersand,
            },
            '|' => match next {
                Some('=') => { self.advance(); TokenKind::PipeAssign }
                Some('|') => { self.advance(); TokenKind::OrOr }
                _ => TokenKind::Pipe,
            },
            '^' => match next {
                Some('=') => { self.advance(); TokenKind::CaretAssign }
                Some('^') => { self.advance(); TokenKind::CaretCaret }
                _ => TokenKind::Caret,
            },
            '<' => match next {
                Some('=') => { self.advance(); TokenKind::LessEqual }
                Some('<') => { self.advance(); TokenKind::ShiftLeft }
                _ => TokenKind::Less,
            },
            '>' => match next {
                Some('=') => { self.advance(); TokenKind::GreaterEqual }
                Some('>') => { self.advance(); TokenKind::ShiftRight }
                _ => TokenKind::Greater,
            },
            '=' => match next {
                Some('=') => { self.advance(); TokenKind::Equal }
                _ => TokenKind::Assign,
            },
            '!' => match next {
                Some('=') => { self.advance(); TokenKind::NotEqual }
                _ => TokenKind::Bang,
            },
            '~' => TokenKind::Tilde,
            '?' => TokenKind::Question,
            ':' => TokenKind::Colon,
            '(' => TokenKind::LParen,
            ')' => TokenKind::RParen,
            '{' => TokenKind::LBrace,
            '}' => TokenKind::RBrace,
            '[' => TokenKind::LBracket,
            ']' => TokenKind::RBracket,
            ',' => TokenKind::Comma,
            '.' => TokenKind::Dot,
            ';' => TokenKind::Semicolon,
            _ => return Err(format!("Unexpected character '{ch}' at position {start} (line {line})")),
        };

        Ok(Token::new(kind, self.current_span(start)))
    }
}

/// Convenience function to tokenize GML source.
pub fn tokenize(source: &str) -> Result<Vec<Token>, String> {
    Lexer::new(source).tokenize()
}
