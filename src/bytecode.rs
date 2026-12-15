use std::cell::Cell;
use std::rc::Rc;

use num_bigint::BigInt;

use crate::ast::BinOp;
use crate::diag::{Pos, SourceMap};

#[derive(Clone, Debug)]
pub struct FunctionProto {
    pub name: String,
    pub params: Vec<Rc<str>>,
    /// Number of parameters that must be supplied. Defaults make the rest
    /// optional. A variadic parameter is not included in this count.
    pub required: usize,
    pub variadic: bool,
    pub code: Vec<Instr>,
    /// Whether this prototype creates closures and therefore needs its own
    /// prototype table while executing.
    pub has_closures: bool,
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
        self.params.get(i).map(|s| s.as_ref())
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
    BigInt(Rc<BigInt>),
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
    Range,
    RangeInclusive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnCode {
    Neg,
    Not,
    BitNot,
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
            BinOp::BitOr => BinCode::BitOr,
            BinOp::BitXor => BinCode::BitXor,
            BinOp::BitAnd => BinCode::BitAnd,
            BinOp::ShiftLeft => BinCode::ShiftLeft,
            BinOp::ShiftRight => BinCode::ShiftRight,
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
    /// Read a variable and apply a binary operator with a constant.
    GetBinaryConst(Rc<str>, BinCode, Const),
    /// Read two variables and apply a binary operator between them.
    GetBinaryVar(Rc<str>, Rc<str>, BinCode),
    /// Apply a binary operator with a constant to the value on the stack.
    BinaryConst(BinCode, Const),
    /// Read, update with a constant and assign an existing variable.
    SetBinaryConst(Rc<str>, BinCode, Const),
    /// Read a variable, update it with another variable and assign it.
    SetBinaryVar(Rc<str>, Rc<str>, BinCode),
    Define(Rc<str>),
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
    /// Call a named function with one argument computed from a variable and a
    /// constant (`f(x - 1)`). Resolves the callee before evaluating the
    /// argument, matching normal call order.
    CallNameBinaryConstArg(Rc<str>, Rc<str>, BinCode, Const),
    /// If `var op const` is truthy, return a variable. `None` means the
    /// returned variable is the same one used in the condition.
    /// This fuses the common `when var < const then return var end` shape.
    ReturnIfBinaryConst(Rc<str>, BinCode, Const, Option<Rc<str>>),
    /// Return the value of a variable without pushing it on the stack first.
    ReturnName(Rc<str>),
    /// Return a constant without pushing it on the stack first.
    ReturnConst(Const),
    /// Apply a binary operator to the two stack values and return the result.
    ReturnBinary(BinCode),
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
    /// Inline cache for variable access, encoded as `depth << 32 | index`.
    /// `NO_CACHE` means the cache is still empty.
    pub cache: Cell<u64>,
    /// Second inline cache for instructions that resolve two variables.
    pub cache2: Cell<u64>,
    /// Inline caches for the right-hand variable of fused two-variable ops.
    pub cache3: Cell<u64>,
    pub cache4: Cell<u64>,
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
