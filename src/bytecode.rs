use std::rc::Rc;

use crate::ast::BinOp;
use crate::diag::{Pos, SourceMap};

pub const MAGIC: &[u8; 8] = b"SENION01";
pub const FORMAT_VERSION: u32 = 1;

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
    MakeRange { inclusive: bool },
    Index,
    SetIndex,
    Field(String),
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

// ---------------------------------------------------------------------------
// Binary artifact format
// ---------------------------------------------------------------------------

pub fn encode(image: &ProgramImage) -> Vec<u8> {
    let mut w = Writer::default();
    w.bytes.extend_from_slice(MAGIC);
    w.u32(FORMAT_VERSION);
    w.u32(image.sources.files.len() as u32);
    for f in &image.sources.files {
        w.str(&f.name);
        w.str(&f.text);
    }
    w.u32(image.root as u32);
    w.u32(image.protos.len() as u32);
    for p in &image.protos {
        w.str(&p.name);
        w.u32(p.params.len() as u32);
        for param in &p.params {
            w.str(param);
        }
        w.u32(p.required as u32);
        w.u8(p.variadic as u8);
        w.pos(p.pos);
        w.u32(p.code.len() as u32);
        for instr in &p.code {
            w.pos(instr.pos);
            w.op(&instr.op);
        }
    }
    w.bytes
}

pub fn decode(bytes: &[u8]) -> Result<ProgramImage, String> {
    let mut r = Reader::new(bytes);
    let magic = r.take(MAGIC.len())?;
    if magic != MAGIC {
        return Err("not a Senion bytecode file (bad magic header)".into());
    }
    let version = r.u32()?;
    if version != FORMAT_VERSION {
        return Err(format!(
            "bytecode format version {version} is not supported (this sen supports {FORMAT_VERSION})"
        ));
    }
    let source_count = r.count("sources")?;
    let mut sources = SourceMap::default();
    for _ in 0..source_count {
        let name = r.string()?;
        let text = r.string()?;
        sources.files.push(crate::diag::SourceFile { name, text });
    }
    let root = r.u32()? as usize;
    let proto_count = r.count("functions")?;
    let mut protos = Vec::with_capacity(proto_count);
    for _ in 0..proto_count {
        let name = r.string()?;
        let param_count = r.count("parameters")?;
        let mut params = Vec::with_capacity(param_count);
        for _ in 0..param_count {
            params.push(r.string()?);
        }
        let required = r.u32()? as usize;
        let variadic = r.u8()? != 0;
        let pos = r.pos()?;
        let code_len = r.count("instructions")?;
        let mut code = Vec::with_capacity(code_len);
        for _ in 0..code_len {
            let pos = r.pos()?;
            let op = r.op()?;
            code.push(Instr { op, pos });
        }
        if required > params.len() {
            return Err("invalid bytecode: required parameters exceed parameter list".into());
        }
        protos.push(Rc::new(FunctionProto {
            name,
            params,
            required,
            variadic,
            code,
            pos,
        }));
    }
    if root >= protos.len() {
        return Err("invalid bytecode: root function is out of range".into());
    }
    Ok(ProgramImage {
        sources,
        protos,
        root,
    })
}

#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    fn u8(&mut self, n: u8) {
        self.bytes.push(n);
    }
    fn u16(&mut self, n: u16) {
        self.bytes.extend_from_slice(&n.to_le_bytes());
    }
    fn u32(&mut self, n: u32) {
        self.bytes.extend_from_slice(&n.to_le_bytes());
    }
    fn i64(&mut self, n: i64) {
        self.bytes.extend_from_slice(&n.to_le_bytes());
    }
    fn f64(&mut self, n: f64) {
        self.bytes.extend_from_slice(&n.to_le_bytes());
    }
    fn str(&mut self, s: &str) {
        self.u32(s.len() as u32);
        self.bytes.extend_from_slice(s.as_bytes());
    }
    fn pos(&mut self, pos: Pos) {
        self.u16(pos.file);
        self.u32(pos.line);
    }
    fn op(&mut self, op: &Op) {
        match op {
            Op::Lit(c) => {
                self.u8(0);
                match c {
                    Const::Nil => self.u8(0),
                    Const::Bool(b) => {
                        self.u8(1);
                        self.u8(*b as u8);
                    }
                    Const::Int(n) => {
                        self.u8(2);
                        self.i64(*n);
                    }
                    Const::Float(f) => {
                        self.u8(3);
                        self.f64(*f);
                    }
                    Const::Text(s) => {
                        self.u8(4);
                        self.str(s);
                    }
                }
            }
            Op::Get(s) => {
                self.u8(1);
                self.str(s);
            }
            Op::Define(s) => {
                self.u8(2);
                self.str(s);
            }
            Op::Set(s) => {
                self.u8(3);
                self.str(s);
            }
            Op::Pop => self.u8(4),
            Op::MakeList(n) => {
                self.u8(5);
                self.u32(*n as u32);
            }
            Op::MakeMap(keys) => {
                self.u8(6);
                self.u32(keys.len() as u32);
                for k in keys {
                    self.str(k);
                }
            }
            Op::MakeRange { inclusive } => {
                self.u8(7);
                self.u8(*inclusive as u8);
            }
            Op::Index => self.u8(8),
            Op::SetIndex => self.u8(9),
            Op::Field(s) => {
                self.u8(10);
                self.str(s);
            }
            Op::SetField(s) => {
                self.u8(11);
                self.str(s);
            }
            Op::Unary(u) => {
                self.u8(12);
                self.u8(match u {
                    UnCode::Neg => 0,
                    UnCode::Not => 1,
                });
            }
            Op::Binary(b) => {
                self.u8(13);
                self.u8(match b {
                    BinCode::Add => 0,
                    BinCode::Sub => 1,
                    BinCode::Mul => 2,
                    BinCode::Div => 3,
                    BinCode::FloorDiv => 4,
                    BinCode::Mod => 5,
                    BinCode::Pow => 6,
                    BinCode::Eq => 7,
                    BinCode::Ne => 8,
                    BinCode::Lt => 9,
                    BinCode::Le => 10,
                    BinCode::Gt => 11,
                    BinCode::Ge => 12,
                    BinCode::In => 13,
                    BinCode::Range => 14,
                    BinCode::RangeInclusive => 15,
                });
            }
            Op::Jump(a) => {
                self.u8(14);
                self.u32(*a as u32);
            }
            Op::JumpIfFalse(a) => {
                self.u8(15);
                self.u32(*a as u32);
            }
            Op::Call(n) => {
                self.u8(16);
                self.u32(*n as u32);
            }
            Op::Return => self.u8(17),
            Op::MakeClosure(i) => {
                self.u8(18);
                self.u32(*i as u32);
            }
            Op::IterInit => self.u8(19),
            Op::IterNext(a) => {
                self.u8(20);
                self.u32(*a as u32);
            }
            Op::EnterScope => self.u8(21),
            Op::ExitScope => self.u8(22),
            Op::HasArg(i) => {
                self.u8(23);
                self.u32(*i as u32);
            }
            Op::IndexConst(i) => {
                self.u8(24);
                self.u32(*i as u32);
            }
            Op::Len => self.u8(25),
            Op::HasKey(s) => {
                self.u8(26);
                self.str(s);
            }
            Op::CheckType(t) => {
                self.u8(27);
                self.u8(match t {
                    TypeTag::List => 0,
                    TypeTag::Map => 1,
                });
            }
            Op::ListRest(i) => {
                self.u8(28);
                self.u32(*i as u32);
            }
            Op::Dup => self.u8(29),
            Op::BindPat(p) => {
                self.u8(30);
                self.pat(p);
            }
            Op::TryPat(p, fail) => {
                self.u8(31);
                self.pat(p);
                self.u32(*fail as u32);
            }
            Op::Fail(msg) => {
                self.u8(32);
                self.str(msg);
            }
            Op::JumpIfNotNil(a) => {
                self.u8(33);
                self.u32(*a as u32);
            }
            Op::ToText => self.u8(34),
        }
    }

    fn pat(&mut self, pat: &Pat) {
        match pat {
            Pat::Wildcard => self.u8(0),
            Pat::Bind(name) => {
                self.u8(1);
                self.str(name);
            }
            Pat::Lit(c) => {
                self.u8(2);
                self.const_value(c);
            }
            Pat::List { items, rest } => {
                self.u8(3);
                self.u32(items.len() as u32);
                for item in items {
                    self.pat(item);
                }
                match rest {
                    Some(p) => {
                        self.u8(1);
                        self.pat(p);
                    }
                    None => self.u8(0),
                }
            }
            Pat::Map { entries } => {
                self.u8(4);
                self.u32(entries.len() as u32);
                for (key, p) in entries {
                    self.str(key);
                    self.pat(p);
                }
            }
        }
    }

    fn const_value(&mut self, c: &Const) {
        match c {
            Const::Nil => self.u8(0),
            Const::Bool(b) => {
                self.u8(1);
                self.u8(*b as u8);
            }
            Const::Int(n) => {
                self.u8(2);
                self.i64(*n);
            }
            Const::Float(f) => {
                self.u8(3);
                self.f64(*f);
            }
            Const::Text(s) => {
                self.u8(4);
                self.str(s);
            }
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    i: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, i: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.i + n > self.bytes.len() {
            return Err("truncated bytecode file".into());
        }
        let s = &self.bytes[self.i..self.i + n];
        self.i += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn i64(&mut self) -> Result<i64, String> {
        let b = self.take(8)?;
        Ok(i64::from_le_bytes(b.try_into().unwrap()))
    }
    fn f64(&mut self) -> Result<f64, String> {
        let b = self.take(8)?;
        Ok(f64::from_le_bytes(b.try_into().unwrap()))
    }
    fn count(&mut self, what: &str) -> Result<usize, String> {
        let n = self.u32()? as usize;
        if n > 10_000_000 {
            return Err(format!("invalid bytecode: unreasonable {what} count"));
        }
        Ok(n)
    }
    fn string(&mut self) -> Result<String, String> {
        let len = self.count("string length")?;
        if len > self.bytes.len() - self.i {
            return Err("truncated bytecode string".into());
        }
        let b = self.take(len)?;
        String::from_utf8(b.to_vec()).map_err(|_| "bytecode contains invalid UTF-8".into())
    }
    fn str(&mut self) -> Result<String, String> {
        self.string()
    }
    fn pos(&mut self) -> Result<Pos, String> {
        Ok(Pos {
            file: self.u16()?,
            line: self.u32()?,
        })
    }
    fn op(&mut self) -> Result<Op, String> {
        let tag = self.u8()?;
        Ok(match tag {
            0 => {
                let c = match self.u8()? {
                    0 => Const::Nil,
                    1 => Const::Bool(self.u8()? != 0),
                    2 => Const::Int(self.i64()?),
                    3 => Const::Float(self.f64()?),
                    4 => Const::Text(self.str()?),
                    _ => return Err("invalid constant tag in bytecode".into()),
                };
                Op::Lit(c)
            }
            1 => Op::Get(self.str()?),
            2 => Op::Define(self.str()?),
            3 => Op::Set(self.str()?),
            4 => Op::Pop,
            5 => Op::MakeList(self.u32()? as usize),
            6 => {
                let n = self.count("map keys")?;
                let mut keys = Vec::with_capacity(n);
                for _ in 0..n {
                    keys.push(self.str()?);
                }
                Op::MakeMap(keys)
            }
            7 => Op::MakeRange {
                inclusive: self.u8()? != 0,
            },
            8 => Op::Index,
            9 => Op::SetIndex,
            10 => Op::Field(self.str()?),
            11 => Op::SetField(self.str()?),
            12 => Op::Unary(match self.u8()? {
                0 => UnCode::Neg,
                1 => UnCode::Not,
                _ => return Err("invalid unary operator in bytecode".into()),
            }),
            13 => Op::Binary(match self.u8()? {
                0 => BinCode::Add,
                1 => BinCode::Sub,
                2 => BinCode::Mul,
                3 => BinCode::Div,
                4 => BinCode::FloorDiv,
                5 => BinCode::Mod,
                6 => BinCode::Pow,
                7 => BinCode::Eq,
                8 => BinCode::Ne,
                9 => BinCode::Lt,
                10 => BinCode::Le,
                11 => BinCode::Gt,
                12 => BinCode::Ge,
                13 => BinCode::In,
                14 => BinCode::Range,
                15 => BinCode::RangeInclusive,
                _ => return Err("invalid binary operator in bytecode".into()),
            }),
            14 => Op::Jump(self.u32()? as usize),
            15 => Op::JumpIfFalse(self.u32()? as usize),
            16 => Op::Call(self.u32()? as usize),
            17 => Op::Return,
            18 => Op::MakeClosure(self.u32()? as usize),
            19 => Op::IterInit,
            20 => Op::IterNext(self.u32()? as usize),
            21 => Op::EnterScope,
            22 => Op::ExitScope,
            23 => Op::HasArg(self.u32()? as usize),
            24 => Op::IndexConst(self.u32()? as usize),
            25 => Op::Len,
            26 => Op::HasKey(self.str()?),
            27 => Op::CheckType(match self.u8()? {
                0 => TypeTag::List,
                1 => TypeTag::Map,
                _ => return Err("invalid type tag in bytecode".into()),
            }),
            28 => Op::ListRest(self.u32()? as usize),
            29 => Op::Dup,
            30 => Op::BindPat(self.pat()?),
            31 => {
                let pat = self.pat()?;
                let fail = self.u32()? as usize;
                Op::TryPat(pat, fail)
            }
            32 => Op::Fail(self.str()?),
            33 => Op::JumpIfNotNil(self.u32()? as usize),
            34 => Op::ToText,
            _ => return Err("invalid instruction in bytecode".into()),
        })
    }

    fn pat(&mut self) -> Result<Pat, String> {
        Ok(match self.u8()? {
            0 => Pat::Wildcard,
            1 => Pat::Bind(self.str()?),
            2 => Pat::Lit(self.const_value()?),
            3 => {
                let n = self.count("pattern items")?;
                let mut items = Vec::with_capacity(n);
                for _ in 0..n {
                    items.push(self.pat()?);
                }
                let rest = if self.u8()? != 0 {
                    Some(Box::new(self.pat()?))
                } else {
                    None
                };
                Pat::List { items, rest }
            }
            4 => {
                let n = self.count("pattern entries")?;
                let mut entries = Vec::with_capacity(n);
                for _ in 0..n {
                    let key = self.str()?;
                    entries.push((key, self.pat()?));
                }
                Pat::Map { entries }
            }
            _ => return Err("invalid pattern in bytecode".into()),
        })
    }

    fn const_value(&mut self) -> Result<Const, String> {
        Ok(match self.u8()? {
            0 => Const::Nil,
            1 => Const::Bool(self.u8()? != 0),
            2 => Const::Int(self.i64()?),
            3 => Const::Float(self.f64()?),
            4 => Const::Text(self.str()?),
            _ => return Err("invalid constant tag in bytecode".into()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Pos;

    #[test]
    fn artifact_round_trip() {
        let proto = FunctionProto {
            name: "main".into(),
            params: vec!["a".into()],
            required: 0,
            variadic: false,
            pos: Pos { file: 0, line: 1 },
            code: vec![
                Instr {
                    op: Op::Lit(Const::Int(42)),
                    pos: Pos { file: 0, line: 1 },
                },
                Instr {
                    op: Op::Return,
                    pos: Pos { file: 0, line: 1 },
                },
            ],
        };
        let mut sources = SourceMap::default();
        sources.add("test.sen", "42");
        let image = ProgramImage {
            sources,
            protos: vec![Rc::new(proto)],
            root: 0,
        };
        let bytes = encode(&image);
        let decoded = decode(&bytes).unwrap();
        assert_eq!(decoded.protos.len(), 1);
        assert_eq!(decoded.root, 0);
    }
}
