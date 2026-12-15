use std::rc::Rc;

use num_bigint::BigInt;

use crate::diag::Pos;

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub stmts: Vec<Stmt>,
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub pos: Pos,
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    Fn {
        name: String,
        params: Vec<Param>,
        body: Vec<Stmt>,
    },
    Define {
        target: Pattern,
        value: Expr,
    },
    Assign {
        target: Expr,
        op: AssignOp,
        value: Expr,
    },
    Expr(Expr),
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    For {
        pattern: Pattern,
        iter: Expr,
        body: Vec<Stmt>,
    },
    Return(Option<Expr>),
    Break,
    Continue,
    /// A declaration marked with `export`. Namespaced imports expose it;
    /// with a plain textual `use` it behaves like the inner statement.
    Export(Box<Stmt>),
    /// Compile-time module include. The loader expands it before compilation.
    /// A built-in namespace can be bound to a shorter name with `use x as y`.
    Use {
        path: String,
        alias: Option<String>,
    },
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub pos: Pos,
}

impl Expr {
    pub fn new(kind: ExprKind, pos: Pos) -> Self {
        Self { kind, pos }
    }
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Lit(Lit),
    /// A string containing interpolation holes.
    Interp(Vec<InterpPart>),
    List(Vec<Expr>),
    Map(Vec<(String, Expr)>),
    Ident(String),
    Lambda {
        params: Vec<Param>,
        body: Vec<Stmt>,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    OptionalCall {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    Index {
        obj: Box<Expr>,
        index: Box<Expr>,
    },
    OptionalIndex {
        obj: Box<Expr>,
        index: Box<Expr>,
    },
    Field {
        obj: Box<Expr>,
        name: String,
    },
    OptionalField {
        obj: Box<Expr>,
        name: String,
    },
    Unary {
        op: UnOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    When {
        branches: Vec<WhenBranch>,
        otherwise: Option<Vec<Stmt>>,
    },
    Match {
        subject: Box<Expr>,
        cases: Vec<MatchCase>,
        otherwise: Option<Vec<Stmt>>,
    },
}

#[derive(Clone, Debug)]
pub struct WhenBranch {
    pub cond: Expr,
    pub body: Vec<Stmt>,
}

#[derive(Clone, Debug)]
pub struct MatchCase {
    pub pattern: Pattern,
    pub guard: Option<Expr>,
    pub body: Vec<Stmt>,
}

#[derive(Clone, Debug)]
pub enum InterpPart {
    Text(String),
    Expr(Expr),
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    pub default: Option<Expr>,
    pub variadic: bool,
}

#[derive(Clone, Debug)]
pub struct Pattern {
    pub kind: PatternKind,
    pub pos: Pos,
}

impl Pattern {
    pub fn new(kind: PatternKind, pos: Pos) -> Self {
        Self { kind, pos }
    }
}

#[derive(Clone, Debug)]
pub enum PatternKind {
    Wildcard,
    Bind(String),
    Lit(Lit),
    List {
        items: Vec<Pattern>,
        rest: Option<Box<Pattern>>,
    },
    Map {
        entries: Vec<(String, Pattern)>,
    },
}

#[derive(Clone, Debug)]
pub enum Lit {
    Nil,
    Bool(bool),
    Int(i64),
    BigInt(Rc<BigInt>),
    Float(f64),
    Text(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    FloorDiv,
    Mod,
    Pow,
    BitOr,
    BitXor,
    BitAnd,
    ShiftLeft,
    ShiftRight,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    In,
    And,
    Or,
    Coalesce,
    Range,
    RangeInclusive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
    BitNot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignOp {
    Set,
    Add,
    Sub,
    Mul,
    Div,
    FloorDiv,
    Mod,
    Pow,
    BitOr,
    BitXor,
    BitAnd,
    ShiftLeft,
    ShiftRight,
}
