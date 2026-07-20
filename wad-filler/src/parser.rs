// SPDX-License-Identifier: GPL-3.0-only
//! Recursive descent parser: GML source → AST.

use crate::ast::*;
use crate::lexer::{Token, TokenKind};

/// Parser error.
#[derive(Debug)]
pub struct ParseError {
    pub message: String,
    pub line: usize,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

/// The recursive descent parser.
pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    /// Parse the token stream into a Program.
    pub fn parse(&mut self) -> Result<Program, ParseError> {
        let mut stmts = Vec::new();
        while !self.is_at_end() {
            // Skip comments
            if matches!(self.peek_kind(), TokenKind::Comment(_) | TokenKind::DocComment(_)) {
                self.advance();
                continue;
            }
            if let Some(stmt) = self.parse_stmt()? {
                stmts.push(stmt);
            }
        }
        Ok(Program { stmts })
    }

    fn peek(&self) -> &Token {
        self.tokens.get(self.pos).unwrap_or_else(|| {
            static EOF: Token = Token {
                kind: TokenKind::Eof,
                span: crate::lexer::Span::new(0, 0, 0),
            };
            &EOF
        })
    }

    fn peek_kind(&self) -> &TokenKind {
        &self.peek().kind
    }

    fn peek_line(&self) -> usize {
        self.peek().span.line
    }

    fn advance(&mut self) -> &Token {
        let tok = self.tokens.get(self.pos).unwrap_or_else(|| {
            static EOF: Token = Token {
                kind: TokenKind::Eof,
                span: crate::lexer::Span::new(0, 0, 0),
            };
            &EOF
        });
        if self.pos < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn is_at_end(&self) -> bool {
        matches!(self.peek_kind(), TokenKind::Eof)
    }

    fn expect(&mut self, expected: &TokenKind) -> Result<(), ParseError> {
        if std::mem::discriminant(&self.peek().kind) == std::mem::discriminant(expected) {
            self.advance();
            Ok(())
        } else {
            Err(ParseError {
                message: format!("Expected {}, got {}", expected, self.peek().kind),
                line: self.peek_line(),
            })
        }
    }

    fn expect_identifier(&mut self) -> Result<String, ParseError> {
        match &self.peek().kind {
            TokenKind::Identifier(name) => {
                let name = name.clone();
                self.advance();
                Ok(name)
            }
            _ => Err(ParseError {
                message: format!("Expected identifier, got {}", self.peek().kind),
                line: self.peek_line(),
            }),
        }
    }

    fn skip_semicolons(&mut self) {
        while matches!(self.peek_kind(), TokenKind::Semicolon) {
            self.advance();
        }
    }

    fn skip_comments(&mut self) {
        while matches!(self.peek_kind(), TokenKind::Comment(_) | TokenKind::DocComment(_)) {
            self.advance();
        }
    }

    // ===== Statement parsing =====

    fn parse_stmt(&mut self) -> Result<Option<Stmt>, ParseError> {
        self.skip_comments();

        let kind = self.peek().kind.clone();
        let stmt = match kind {
            TokenKind::Var => self.parse_var_decl()?,
            TokenKind::Globalvar => self.parse_globalvar_decl()?,
            TokenKind::If => self.parse_if()?,
            TokenKind::While => self.parse_while()?,
            TokenKind::For => self.parse_for()?,
            TokenKind::Repeat => self.parse_repeat()?,
            TokenKind::Do => self.parse_do_until()?,
            TokenKind::With => self.parse_with()?,
            TokenKind::Switch => self.parse_switch()?,
            TokenKind::Break => {
                self.advance();
                self.skip_semicolons();
                Stmt::Break
            }
            TokenKind::Continue => {
                self.advance();
                self.skip_semicolons();
                Stmt::Continue
            }
            TokenKind::Return => self.parse_return()?,
            TokenKind::Exit => {
                self.advance();
                self.skip_semicolons();
                Stmt::Exit
            }
            TokenKind::Enum => self.parse_enum_decl()?,
            TokenKind::Function => self.parse_func_decl()?,
            TokenKind::LBrace => self.parse_block()?,
            TokenKind::Semicolon => {
                self.advance();
                return Ok(None);
            }
            _ => {
                // Expression statement or assignment
                let expr = self.parse_expr()?;
                if matches!(
                    self.peek_kind(),
                    TokenKind::Assign
                        | TokenKind::PlusAssign
                        | TokenKind::MinusAssign
                        | TokenKind::StarAssign
                        | TokenKind::SlashAssign
                        | TokenKind::PercentAssign
                        | TokenKind::AmpAssign
                        | TokenKind::PipeAssign
                        | TokenKind::CaretAssign
                ) {
                    let op = self.parse_assign_op()?;
                    let value = self.parse_expr()?;
                    self.skip_semicolons();
                    Stmt::Assign {
                        target: expr,
                        op,
                        value,
                    }
                } else {
                    self.skip_semicolons();
                    Stmt::ExprStmt { expr }
                }
            }
        };
        Ok(Some(stmt))
    }

    fn parse_var_decl(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // skip 'var'
        let mut names = Vec::new();
        // Parse first variable
        let name = self.expect_identifier()?;
        let init = if matches!(self.peek_kind(), TokenKind::Assign) {
            self.advance();
            Some(self.parse_expr()?)
        } else {
            None
        };
        names.push((name, init));
        // Parse remaining variables
        while matches!(self.peek_kind(), TokenKind::Comma) {
            self.advance();
            let name = self.expect_identifier()?;
            let init = if matches!(self.peek_kind(), TokenKind::Assign) {
                self.advance();
                Some(self.parse_expr()?)
            } else {
                None
            };
            names.push((name, init));
        }
        self.skip_semicolons();
        Ok(Stmt::VarDecl { names })
    }

    fn parse_globalvar_decl(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // skip 'globalvar'
        let mut names = vec![self.expect_identifier()?];
        while matches!(self.peek_kind(), TokenKind::Comma) {
            self.advance();
            names.push(self.expect_identifier()?);
        }
        self.skip_semicolons();
        Ok(Stmt::GlobalvarDecl { names })
    }

    fn parse_if(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // skip 'if'
        let cond = self.parse_expr()?;
        let then_branch = self.parse_stmt_or_block()?;
        self.skip_comments(); // skip comments between } and else
        let else_branch = if matches!(self.peek_kind(), TokenKind::Else) {
            self.advance();
            // Handle decompiled output where else has no body (else followed by })
            if matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Semicolon) {
                Some(Box::new(Stmt::Empty))
            } else {
                Some(Box::new(self.parse_stmt_or_block()?))
            }
        } else {
            None
        };
        Ok(Stmt::If {
            cond,
            then_branch: Box::new(then_branch),
            else_branch,
        })
    }

    fn parse_while(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // skip 'while'
        let cond = self.parse_expr()?;
        let body = self.parse_stmt_or_block()?;
        Ok(Stmt::While {
            cond,
            body: Box::new(body),
        })
    }

    fn parse_for(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // skip 'for'
        self.expect(&TokenKind::LParen)?;
        let init = if matches!(self.peek_kind(), TokenKind::Semicolon) {
            self.advance();
            None
        } else {
            let stmt = self.parse_stmt()?;
            // The statement may have already consumed the semicolon
            if !matches!(self.peek_kind(), TokenKind::Semicolon) {
                // already consumed
            } else {
                self.advance(); // skip ;
            }
            stmt.map(Box::new)
        };
        let cond = if matches!(self.peek_kind(), TokenKind::Semicolon) {
            None
        } else {
            Some(self.parse_expr()?)
        };
        self.expect(&TokenKind::Semicolon)?;
        let update = if matches!(self.peek_kind(), TokenKind::RParen) {
            None
        } else {
            let expr = self.parse_expr()?;
            if matches!(
                self.peek_kind(),
                TokenKind::Assign
                    | TokenKind::PlusAssign
                    | TokenKind::MinusAssign
                    | TokenKind::StarAssign
                    | TokenKind::SlashAssign
                    | TokenKind::PercentAssign
                    | TokenKind::AmpAssign
                    | TokenKind::PipeAssign
                    | TokenKind::CaretAssign
            ) {
                let op = self.parse_assign_op()?;
                let value = self.parse_expr()?;
                Some(Box::new(Stmt::Assign {
                    target: expr,
                    op,
                    value,
                }))
            } else {
                Some(Box::new(Stmt::ExprStmt { expr }))
            }
        };
        self.expect(&TokenKind::RParen)?;
        let body = self.parse_stmt_or_block()?;
        Ok(Stmt::For {
            init,
            cond,
            update,
            body: Box::new(body),
        })
    }

    fn parse_repeat(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // skip 'repeat'
        let count = self.parse_expr()?;
        let body = self.parse_stmt_or_block()?;
        Ok(Stmt::Repeat {
            count,
            body: Box::new(body),
        })
    }

    fn parse_do_until(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // skip 'do'
        let body = self.parse_stmt_or_block()?;
        self.expect(&TokenKind::Until)?;
        let cond = self.parse_expr()?;
        self.skip_semicolons();
        Ok(Stmt::DoUntil {
            body: Box::new(body),
            cond,
        })
    }

    fn parse_with(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // skip 'with'
        let expr = self.parse_expr()?;
        let body = self.parse_stmt_or_block()?;
        Ok(Stmt::With {
            expr,
            body: Box::new(body),
        })
    }

    fn parse_switch(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // skip 'switch'
        let expr = self.parse_expr()?;
        self.expect(&TokenKind::LBrace)?;
        let mut cases = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            self.skip_comments();
            let case = if matches!(self.peek_kind(), TokenKind::Case) {
                self.advance();
                let value = Some(self.parse_expr()?);
                self.expect(&TokenKind::Colon)?;
                value
            } else if matches!(self.peek_kind(), TokenKind::Default) {
                self.advance();
                self.expect(&TokenKind::Colon)?;
                None
            } else {
                break;
            };
            let mut body = Vec::new();
            while !matches!(
                self.peek_kind(),
                TokenKind::Case | TokenKind::Default | TokenKind::RBrace | TokenKind::Eof
            ) {
                self.skip_comments();
                if matches!(
                    self.peek_kind(),
                    TokenKind::Case | TokenKind::Default | TokenKind::RBrace | TokenKind::Eof
                ) {
                    break;
                }
                if let Some(stmt) = self.parse_stmt()? {
                    body.push(stmt);
                }
            }
            cases.push(SwitchCase { value: case, body });
        }
        self.expect(&TokenKind::RBrace)?;
        Ok(Stmt::Switch { expr, cases })
    }

    fn parse_return(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // skip 'return'
        let value = if matches!(
            self.peek_kind(),
            TokenKind::Semicolon
                | TokenKind::RBrace
                | TokenKind::Eof
                | TokenKind::Comment(_)
        ) {
            self.skip_semicolons();
            None
        } else {
            let expr = self.parse_expr()?;
            self.skip_semicolons();
            Some(expr)
        };
        Ok(Stmt::Return { value })
    }

    fn parse_enum_decl(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // skip 'enum'
        let name = self.expect_identifier()?;
        self.expect(&TokenKind::LBrace)?;
        let mut members = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            self.skip_comments();
            if matches!(self.peek_kind(), TokenKind::RBrace) {
                break;
            }
            let member = self.expect_identifier()?;
            members.push(member);
            // Skip optional = value assignment (e.g., enum { a = 0, b = 1 })
            if matches!(self.peek_kind(), TokenKind::Assign) {
                self.advance();
                self.parse_expr()?; // consume the value expression but discard it
            }
            if matches!(self.peek_kind(), TokenKind::Comma) {
                self.advance();
            }
        }
        self.expect(&TokenKind::RBrace)?;
        self.skip_semicolons();
        Ok(Stmt::EnumDecl { name, members })
    }

    fn parse_func_decl(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // skip 'function'
        let name = self.expect_identifier()?;
        // Skip parameter list: (...) or ()
        if matches!(self.peek_kind(), TokenKind::LParen) {
            self.advance();
            let mut depth = 1;
            while depth > 0 && !self.is_at_end() {
                match self.peek_kind() {
                    TokenKind::LParen => { self.advance(); depth += 1; }
                    TokenKind::RParen => { self.advance(); depth -= 1; }
                    _ => { self.advance(); }
                }
            }
        }
        let body = self.parse_stmt_or_block()?;
        Ok(Stmt::FuncDecl {
            name,
            body: Box::new(body),
        })
    }

    fn parse_block(&mut self) -> Result<Stmt, ParseError> {
        self.expect(&TokenKind::LBrace)?;
        let mut stmts = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            self.skip_comments();
            if matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
                break;
            }
            if let Some(stmt) = self.parse_stmt()? {
                stmts.push(stmt);
            }
        }
        self.expect(&TokenKind::RBrace)?;
        Ok(Stmt::Block { stmts })
    }

    fn parse_stmt_or_block(&mut self) -> Result<Stmt, ParseError> {
        self.skip_comments();
        if matches!(self.peek_kind(), TokenKind::LBrace) {
            self.parse_block()
        } else {
            match self.parse_stmt()? {
                Some(stmt) => Ok(stmt),
                None => Ok(Stmt::Empty),
            }
        }
    }

    fn parse_assign_op(&mut self) -> Result<AssignOp, ParseError> {
        let op = match &self.peek().kind {
            TokenKind::Assign => AssignOp::Assign,
            TokenKind::PlusAssign => AssignOp::PlusAssign,
            TokenKind::MinusAssign => AssignOp::MinusAssign,
            TokenKind::StarAssign => AssignOp::StarAssign,
            TokenKind::SlashAssign => AssignOp::SlashAssign,
            TokenKind::PercentAssign => AssignOp::PercentAssign,
            TokenKind::AmpAssign => AssignOp::AmpAssign,
            TokenKind::PipeAssign => AssignOp::PipeAssign,
            TokenKind::CaretAssign => AssignOp::CaretAssign,
            _ => {
                return Err(ParseError {
                    message: format!("Expected assignment operator, got {}", self.peek().kind),
                    line: self.peek_line(),
                })
            }
        };
        self.advance();
        Ok(op)
    }

    // ===== Expression parsing (precedence climbing) =====

    fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        self.parse_ternary()
    }

    fn parse_ternary(&mut self) -> Result<Expr, ParseError> {
        let expr = self.parse_or()?;
        if matches!(self.peek_kind(), TokenKind::Question) {
            self.advance();
            let then_expr = self.parse_expr()?;
            self.expect(&TokenKind::Colon)?;
            let else_expr = self.parse_ternary()?;
            return Ok(Expr::Ternary {
                cond: Box::new(expr),
                then_expr: Box::new(then_expr),
                else_expr: Box::new(else_expr),
            });
        }
        Ok(expr)
    }

    fn parse_or(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_and()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::OrOr => BinaryOp::LogicalOr,
                TokenKind::Or => BinaryOp::LogicalOr,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_and()?;
            expr = Expr::Binary {
                op,
                lhs: Box::new(expr),
                rhs: Box::new(rhs),
            };
        }
        Ok(expr)
    }

    fn parse_and(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_xor()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::AndAnd => BinaryOp::LogicalAnd,
                TokenKind::And => BinaryOp::LogicalAnd,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_xor()?;
            expr = Expr::Binary {
                op,
                lhs: Box::new(expr),
                rhs: Box::new(rhs),
            };
        }
        Ok(expr)
    }

    fn parse_xor(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_comparison()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::CaretCaret => BinaryOp::LogicalXor,
                TokenKind::Xor => BinaryOp::LogicalXor,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_comparison()?;
            expr = Expr::Binary {
                op,
                lhs: Box::new(expr),
                rhs: Box::new(rhs),
            };
        }
        Ok(expr)
    }

    fn parse_comparison(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_addition()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Equal => BinaryOp::Equal,
                TokenKind::NotEqual => BinaryOp::NotEqual,
                TokenKind::Less => BinaryOp::Less,
                TokenKind::LessEqual => BinaryOp::LessEqual,
                TokenKind::Greater => BinaryOp::Greater,
                TokenKind::GreaterEqual => BinaryOp::GreaterEqual,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_addition()?;
            expr = Expr::Binary {
                op,
                lhs: Box::new(expr),
                rhs: Box::new(rhs),
            };
        }
        Ok(expr)
    }

    fn parse_addition(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_multiplication()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Subtract,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_multiplication()?;
            expr = Expr::Binary {
                op,
                lhs: Box::new(expr),
                rhs: Box::new(rhs),
            };
        }
        Ok(expr)
    }

    fn parse_multiplication(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_unary()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Star => BinaryOp::Multiply,
                TokenKind::Slash => BinaryOp::Divide,
                TokenKind::Div => BinaryOp::Div,
                TokenKind::Mod => BinaryOp::Mod,
                _ => break,
            };
            self.advance();
            let rhs = self.parse_unary()?;
            expr = Expr::Binary {
                op,
                lhs: Box::new(expr),
                rhs: Box::new(rhs),
            };
        }
        Ok(expr)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        match self.peek_kind().clone() {
            TokenKind::Minus => {
                self.advance();
                let operand = self.parse_unary()?;
                // Optimize: if operand is an int literal, negate it directly
                match operand {
                    Expr::IntLiteral(n) => Ok(Expr::IntLiteral(-n)),
                    Expr::FloatLiteral(n) => Ok(Expr::FloatLiteral(-n)),
                    _ => Ok(Expr::Unary {
                        op: UnaryOp::Negate,
                        operand: Box::new(operand),
                    }),
                }
            }
            TokenKind::Bang | TokenKind::Not => {
                self.advance();
                let operand = self.parse_unary()?;
                Ok(Expr::Unary {
                    op: UnaryOp::Not,
                    operand: Box::new(operand),
                })
            }
            TokenKind::Tilde => {
                self.advance();
                let operand = self.parse_unary()?;
                Ok(Expr::Unary {
                    op: UnaryOp::BitNot,
                    operand: Box::new(operand),
                })
            }
            TokenKind::PlusPlus => {
                self.advance();
                let operand = self.parse_postfix()?;
                Ok(Expr::PreIncrement {
                    operand: Box::new(operand),
                })
            }
            TokenKind::MinusMinus => {
                self.advance();
                let operand = self.parse_postfix()?;
                Ok(Expr::PreDecrement {
                    operand: Box::new(operand),
                })
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek_kind() {
                TokenKind::Dot => {
                    self.advance();
                    let field = self.expect_identifier()?;
                    // Check for array access after dot
                    if matches!(self.peek_kind(), TokenKind::LBracket) {
                        self.advance();
                        let index1 = self.parse_expr()?;
                        if matches!(self.peek_kind(), TokenKind::Comma) {
                            self.advance();
                            let index2 = self.parse_expr()?;
                            self.expect(&TokenKind::RBracket)?;
                            expr = Expr::DotArray2dAccess {
                                object: Box::new(expr),
                                field,
                                index1: Box::new(index1),
                                index2: Box::new(index2),
                            };
                        } else {
                            self.expect(&TokenKind::RBracket)?;
                            expr = Expr::DotArrayAccess {
                                object: Box::new(expr),
                                field,
                                index: Box::new(index1),
                            };
                        }
                    } else if matches!(self.peek_kind(), TokenKind::LParen) {
                        // Method call
                        self.advance();
                        let args = self.parse_args()?;
                        self.expect(&TokenKind::RParen)?;
                        expr = Expr::MethodCall {
                            object: Box::new(expr),
                            method: field,
                            args,
                        };
                    } else {
                        expr = Expr::DotAccess {
                            object: Box::new(expr),
                            field,
                        };
                    }
                }
                TokenKind::LBracket => {
                    self.advance();
                    // Check for DS map accessor: [? key], [| key], [@ key]
                    if matches!(self.peek_kind(), TokenKind::Question) {
                        self.advance(); // consume ?
                        let key = self.parse_expr()?;
                        self.expect(&TokenKind::RBracket)?;
                        expr = Expr::DsMapAccess {
                            map: Box::new(expr),
                            key: Box::new(key),
                        };
                    } else if matches!(self.peek_kind(), TokenKind::Pipe) {
                        // ds_list accessor [| key] - treat as DsMapAccess for now
                        self.advance(); // consume |
                        let key = self.parse_expr()?;
                        self.expect(&TokenKind::RBracket)?;
                        expr = Expr::DsMapAccess {
                            map: Box::new(expr),
                            key: Box::new(key),
                        };
                    } else if matches!(self.peek_kind(), TokenKind::Ampersand) {
                        // ds_grid accessor [& x, y] - treat as DsMapAccess for now
                        self.advance(); // consume &
                        let key = self.parse_expr()?;
                        // For grid access [& x, y], there may be a second index
                        if matches!(self.peek_kind(), TokenKind::Comma) {
                            self.advance();
                            let _key2 = self.parse_expr()?;
                        }
                        self.expect(&TokenKind::RBracket)?;
                        expr = Expr::DsMapAccess {
                            map: Box::new(expr),
                            key: Box::new(key),
                        };
                    } else {
                        let index1 = self.parse_expr()?;
                        if matches!(self.peek_kind(), TokenKind::Comma) {
                            self.advance();
                            let index2 = self.parse_expr()?;
                            self.expect(&TokenKind::RBracket)?;
                            expr = Expr::Array2dAccess {
                                array: Box::new(expr),
                                index1: Box::new(index1),
                                index2: Box::new(index2),
                            };
                        } else {
                            self.expect(&TokenKind::RBracket)?;
                            expr = Expr::ArrayAccess {
                                array: Box::new(expr),
                                index: Box::new(index1),
                            };
                        }
                    }
                }
                TokenKind::LParen => {
                    // Function call on a plain identifier
                    if let Expr::Variable { name } = &expr {
                        let name = name.clone();
                        self.advance();
                        let args = self.parse_args()?;
                        self.expect(&TokenKind::RParen)?;
                        expr = Expr::FunctionCall { name, args };
                    } else {
                        break;
                    }
                }
                TokenKind::PlusPlus => {
                    self.advance();
                    expr = Expr::PostIncrement {
                        operand: Box::new(expr),
                    };
                }
                TokenKind::MinusMinus => {
                    self.advance();
                    expr = Expr::PostDecrement {
                        operand: Box::new(expr),
                    };
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_args(&mut self) -> Result<Vec<Expr>, ParseError> {
        let mut args = Vec::new();
        if matches!(self.peek_kind(), TokenKind::RParen) {
            return Ok(args);
        }
        args.push(self.parse_expr()?);
        while matches!(self.peek_kind(), TokenKind::Comma) {
            self.advance();
            args.push(self.parse_expr()?);
        }
        Ok(args)
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        self.skip_comments();
        let kind = self.peek().kind.clone();
        let expr = match kind {
            TokenKind::IntLiteral(n) => {
                self.advance();
                Expr::IntLiteral(n)
            }
            TokenKind::FloatLiteral(n) => {
                self.advance();
                Expr::FloatLiteral(n)
            }
            TokenKind::StringLiteral(s) => {
                self.advance();
                Expr::StringLiteral(s)
            }
            TokenKind::True => {
                self.advance();
                Expr::True
            }
            TokenKind::False => {
                self.advance();
                Expr::False
            }
            TokenKind::Undefined => {
                self.advance();
                Expr::Undefined
            }
            TokenKind::Noone => {
                self.advance();
                Expr::Noone
            }
            TokenKind::Self_ => {
                self.advance();
                Expr::SelfId
            }
            TokenKind::Other => {
                self.advance();
                Expr::OtherId
            }
            TokenKind::All => {
                self.advance();
                Expr::AllId
            }
            TokenKind::Global => {
                self.advance();
                Expr::GlobalId
            }
            TokenKind::Identifier(name) => {
                self.advance();
                // Check if this is an enum access: identifier.identifier
                if matches!(self.peek_kind(), TokenKind::Dot) {
                    // Peek ahead to see if it's Name.Member pattern
                    // We need to distinguish enum access from variable.dotaccess
                    // Heuristic: if the first identifier starts with an uppercase letter,
                    // it's likely an enum. But we can't be sure.
                    // For YYC decompiled output, enum access appears as ENUM.member
                    // We'll handle this in postfix (dot) parsing.
                }
                Expr::Variable { name }
            }
            TokenKind::LParen => {
                self.advance();
                let expr = self.parse_expr()?;
                self.expect(&TokenKind::RParen)?;
                expr
            }
            TokenKind::LBracket => {
                // Array literal: [] or [expr, expr, ...]
                self.advance();
                let mut elements = Vec::new();
                if !matches!(self.peek_kind(), TokenKind::RBracket) {
                    elements.push(self.parse_expr()?);
                    while matches!(self.peek_kind(), TokenKind::Comma) {
                        self.advance();
                        elements.push(self.parse_expr()?);
                    }
                }
                self.expect(&TokenKind::RBracket)?;
                Expr::ArrayLiteral { elements }
            }
            _ => {
                return Err(ParseError {
                    message: format!("Expected expression, got {}", self.peek().kind),
                    line: self.peek_line(),
                })
            }
        };
        Ok(expr)
    }
}

/// Convenience function to parse GML source into an AST.
pub fn parse(source: &str) -> Result<Program, ParseError> {
    let tokens = crate::lexer::tokenize(source).map_err(|e| ParseError {
        message: e,
        line: 0,
    })?;
    Parser::new(tokens).parse()
}
