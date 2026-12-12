use std::rc::Rc;

use crate::ast::BinOp;
use crate::diag::{Pos, SourceMap};

#[derive(Clone, Debug)]
pub struct FunctionProto {
    pub name: String,
    pub params: Vec<String>,
    /// Number of parameters that must be supplied. Defaults make the rest
    /// optional. A variadic parameter is not included in this count.
    pub required: usize,
    pub variadic: bool,
    pub code: Vec<Instr>,
    pub pos: Pos,
}

impl FunctionProto {
    pub fn fixed_params(&self) -> usize {
        if self.variadic {
            self.params.len().saturating_sub(1)
        } else {
            self.params.len()
        }
    }

    pub fn param(&self, i: usize) -> Option<&str> {
        self.params.get(i).map(|s| s.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeTag {
    List,
    Map,
}

#[derive(Clone, Debug)]
pub enum Const {
    Nil,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinCode {
    Add,
    Sub,
    Mul,
    Div,
    FloorDiv,
    Mod,
    Pow,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    In,
    Range,
    RangeInclusive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnCode {
    Neg,
    Not,
}

impl BinCode {
    pub fn from_ast(op: BinOp) -> Option<Self> {
        Some(match op {
            BinOp::Add => BinCode::Add,
            BinOp::Sub => BinCode::Sub,
            BinOp::Mul => BinCode::Mul,
            BinOp::Div => BinCode::Div,
            BinOp::FloorDiv => BinCode::FloorDiv,
            BinOp::Mod => BinCode::Mod,
            BinOp::Pow => BinCode::Pow,
            BinOp::Eq => BinCode::Eq,
            BinOp::Ne => BinCode::Ne,
            BinOp::Lt => BinCode::Lt,
            BinOp::Le => BinCode::Le,
            BinOp::Gt => BinCode::Gt,
            BinOp::Ge => BinCode::Ge,
            BinOp::In => BinCode::In,
            BinOp::Range => BinCode::Range,
            BinOp::RangeInclusive => BinCode::RangeInclusive,
            // Short-circuit operators are compiled with jumps.
            BinOp::And | BinOp::Or | BinOp::Coalesce => return None,
        })
    }
}

#[derive(Clone, Debug)]
pub enum Pat {
    Wildcard,
    Bind(String),
    Lit(Const),
    List {
        items: Vec<Pat>,
        rest: Option<Box<Pat>>,
    },
    Map {
        entries: Vec<(String, Pat)>,
    },
}

#[derive(Clone, Debug)]
pub enum Op {
    Lit(Const),
    Get(String),
    Define(String),
    Set(String),
    Pop,
    MakeList(usize),
    MakeMap(Vec<String>),
    MakeRange {
        inclusive: bool,
    },
    Index,
    IndexOpt,
    SetIndex,
    Field(String),
    FieldOpt(String),
    SetField(String),
    Unary(UnCode),
    Binary(BinCode),
    Jump(usize),
    JumpIfFalse(usize),
    Call(usize),
    Return,
    MakeClosure(usize),
    IterInit,
    /// If the iterator on top of the stack is exhausted, jump. Otherwise push
    /// the next value.
    IterNext(usize),
    EnterScope,
    ExitScope,
    /// Push whether a call argument at this index exists.
    HasArg(usize),
    IndexConst(usize),
    Len,
    HasKey(String),
    CheckType(TypeTag),
    ListRest(usize),
    Dup,
    /// If the top of stack is not nil, jump (leaving the value); otherwise pop it.
    JumpIfNotNil(usize),
    /// Convert the top of stack to text using display conversion.
    ToText,
    /// Pop a value and fail if it does not match the pattern.
    BindPat(Pat),
    /// Pop a value and test it. On success bind pattern variables and continue;
    /// on failure jump to the target.
    TryPat(Pat, usize),
    /// Abort execution with a message.
    Fail(String),
}

#[derive(Clone, Debug)]
pub struct Instr {
    pub op: Op,
    pub pos: Pos,
}

#[derive(Clone, Debug)]
pub struct ProgramImage {
    pub sources: SourceMap,
    pub protos: Vec<Rc<FunctionProto>>,
    pub root: usize,
}

impl ProgramImage {
    pub fn proto(&self, index: usize) -> Option<Rc<FunctionProto>> {
        self.protos.get(index).cloned()
    }
}
