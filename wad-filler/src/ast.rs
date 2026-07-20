// SPDX-License-Identifier: GPL-3.0-only
//! AST node types for GML.

use std::fmt;

/// A top-level program (list of statements).
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub stmts: Vec<Stmt>,
}

/// A statement.
#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    /// Variable declaration: `var x = 1, y = 2;`
    VarDecl {
        names: Vec<(String, Option<Expr>)>,
    },

    /// Globalvar declaration: `globalvar x;`
    GlobalvarDecl {
        names: Vec<String>,
    },

    /// Assignment: `x = 5` or `x += 3`
    Assign {
        target: Expr,
        op: AssignOp,
        value: Expr,
    },

    /// Expression statement (usually a function call).
    ExprStmt {
        expr: Expr,
    },

    /// `if (cond) { then } else { else }`
    If {
        cond: Expr,
        then_branch: Box<Stmt>,
        else_branch: Option<Box<Stmt>>,
    },

    /// `while (cond) { body }`
    While {
        cond: Expr,
        body: Box<Stmt>,
    },

    /// `for (init; cond; update) { body }`
    For {
        init: Option<Box<Stmt>>,
        cond: Option<Expr>,
        update: Option<Box<Stmt>>,
        body: Box<Stmt>,
    },

    /// `repeat (count) { body }`
    Repeat {
        count: Expr,
        body: Box<Stmt>,
    },

    /// `do { body } until (cond)`
    DoUntil {
        body: Box<Stmt>,
        cond: Expr,
    },

    /// `with (expr) { body }`
    With {
        expr: Expr,
        body: Box<Stmt>,
    },

    /// `switch (expr) { cases... }`
    Switch {
        expr: Expr,
        cases: Vec<SwitchCase>,
    },

    /// `break`
    Break,

    /// `continue`
    Continue,

    /// `return expr` or `return`
    Return {
        value: Option<Expr>,
    },

    /// `exit`
    Exit,

    /// Block: `{ stmt1; stmt2; }`
    Block {
        stmts: Vec<Stmt>,
    },

    /// Empty statement (lone semicolon)
    Empty,

    /// Enum declaration: `enum Name { member1, member2, ... }`
    EnumDecl {
        name: String,
        members: Vec<String>,
    },

    /// Function declaration: `function name(...) { body }`
    FuncDecl {
        name: String,
        body: Box<Stmt>,
    },
}

/// A switch case arm.
#[derive(Debug, Clone, PartialEq)]
pub struct SwitchCase {
    /// None for `default`
    pub value: Option<Expr>,
    pub body: Vec<Stmt>,
}

/// Assignment operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Assign,     // =
    PlusAssign,  // +=
    MinusAssign, // -=
    StarAssign,  // *=
    SlashAssign, // /=
    PercentAssign, // %=
    AmpAssign,   // &=
    PipeAssign,  // |=
    CaretAssign, // ^=
}

/// An expression.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// Integer literal.
    IntLiteral(i64),

    /// Float literal.
    FloatLiteral(f64),

    /// String literal.
    StringLiteral(String),

    /// `true`
    True,

    /// `false`
    False,

    /// `undefined`
    Undefined,

    /// `noone` (-4)
    Noone,

    /// `self` (-1)
    SelfId,

    /// `other` (-2)
    OtherId,

    /// `all` (-3)
    AllId,

    /// `global` (-5)
    GlobalId,

    /// Variable reference.
    Variable {
        name: String,
    },

    /// Dotted access: `inst.variable`
    DotAccess {
        object: Box<Expr>,
        field: String,
    },

    /// Array access: `arr[index]`
    ArrayAccess {
        array: Box<Expr>,
        index: Box<Expr>,
    },

    /// 2D array access: `arr[index1, index2]`
    Array2dAccess {
        array: Box<Expr>,
        index1: Box<Expr>,
        index2: Box<Expr>,
    },

    /// Dotted array access: `inst.arr[index]`
    DotArrayAccess {
        object: Box<Expr>,
        field: String,
        index: Box<Expr>,
    },

    /// Dotted 2D array access: `inst.arr[i1, i2]`
    DotArray2dAccess {
        object: Box<Expr>,
        field: String,
        index1: Box<Expr>,
        index2: Box<Expr>,
    },

    /// Function call: `func(arg1, arg2, ...)`
    FunctionCall {
        name: String,
        args: Vec<Expr>,
    },

    /// Method call on object: `inst.func(args...)`
    MethodCall {
        object: Box<Expr>,
        method: String,
        args: Vec<Expr>,
    },

    /// Binary operation.
    Binary {
        op: BinaryOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },

    /// Unary operation.
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },

    /// Pre-increment: `++x`
    PreIncrement {
        operand: Box<Expr>,
    },

    /// Pre-decrement: `--x`
    PreDecrement {
        operand: Box<Expr>,
    },

    /// Post-increment: `x++`
    PostIncrement {
        operand: Box<Expr>,
    },

    /// Post-decrement: `x--`
    PostDecrement {
        operand: Box<Expr>,
    },

    /// Ternary: `cond ? then : else`
    Ternary {
        cond: Box<Expr>,
        then_expr: Box<Expr>,
        else_expr: Box<Expr>,
    },

    /// Parenthesized expression (already unwrapped by parser).
    Paren(Box<Expr>),

    /// Enum access: `enum_name.member` (treated as a constant integer).
    EnumAccess {
        enum_name: String,
        member: String,
    },

    /// Negation of expression in with context: `with (-1) { ... }`
    /// This is just a negative integer in parentheses.
    NegatedLiteral(i64),

    /// Array literal: `[a, b, c]`
    ArrayLiteral {
        elements: Vec<Expr>,
    },

    /// DS map accessor: `map[? key]`
    DsMapAccess {
        map: Box<Expr>,
        key: Box<Expr>,
    },
}

/// Binary operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,        // +
    Subtract,   // -
    Multiply,   // *
    Divide,     // /
    Div,        // div
    Mod,        // mod
    BitAnd,     // &
    BitOr,      // |
    BitXor,     // ^
    ShiftLeft,  // <<
    ShiftRight, // >>
    Equal,      // ==
    NotEqual,   // !=
    Less,       // <
    LessEqual,  // <=
    Greater,    // >
    GreaterEqual, // >=
    LogicalAnd, // &&
    LogicalOr,  // ||
    LogicalXor, // ^^
}

/// Unary operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Negate, // -
    Not,    // ! or not
    BitNot, // ~
}

impl fmt::Display for AssignOp {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Assign => write!(f, "="),
            Self::PlusAssign => write!(f, "+="),
            Self::MinusAssign => write!(f, "-="),
            Self::StarAssign => write!(f, "*="),
            Self::SlashAssign => write!(f, "/="),
            Self::PercentAssign => write!(f, "%="),
            Self::AmpAssign => write!(f, "&="),
            Self::PipeAssign => write!(f, "|="),
            Self::CaretAssign => write!(f, "^="),
        }
    }
}

impl fmt::Display for BinaryOp {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Add => write!(f, "+"),
            Self::Subtract => write!(f, "-"),
            Self::Multiply => write!(f, "*"),
            Self::Divide => write!(f, "/"),
            Self::Div => write!(f, "div"),
            Self::Mod => write!(f, "mod"),
            Self::BitAnd => write!(f, "&"),
            Self::BitOr => write!(f, "|"),
            Self::BitXor => write!(f, "^"),
            Self::ShiftLeft => write!(f, "<<"),
            Self::ShiftRight => write!(f, ">>"),
            Self::Equal => write!(f, "=="),
            Self::NotEqual => write!(f, "!="),
            Self::Less => write!(f, "<"),
            Self::LessEqual => write!(f, "<="),
            Self::Greater => write!(f, ">"),
            Self::GreaterEqual => write!(f, ">="),
            Self::LogicalAnd => write!(f, "&&"),
            Self::LogicalOr => write!(f, "||"),
            Self::LogicalXor => write!(f, "^^"),
        }
    }
}
