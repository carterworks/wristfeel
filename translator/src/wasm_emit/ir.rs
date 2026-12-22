use crate::wasm_emit::types::{IntKind, VType};

pub(crate) type LocalId = u32;
pub(crate) type LabelId = u32;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Symbol {
    Data(String),
    Str(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    And,
    Or,
    Xor,
    Shl,
    Shr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Expr {
    pub kind: ExprKind,
    pub ty: VType,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ExprKind {
    Const(i64),
    Local(LocalId),
    Load(Box<Address>),
    Symbol(Symbol),
    Convert(Box<Expr>),
    Neg(Box<Expr>),
    BitNot(Box<Expr>),
    Not(Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Compare(CmpOp, Box<Expr>, Box<Expr>),
    LogicalAnd(Box<Expr>, Box<Expr>),
    LogicalOr(Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(Box<Call>),
    PopCount(Box<Expr>),
    Assign(Box<Place>, Box<Expr>),
    Update(Box<Update>),
    Discard(Box<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Address {
    pub base: Expr,
    pub offset: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Place {
    Local(LocalId, VType),
    Memory(Address, VType),
}

impl Place {
    pub fn ty(&self) -> VType {
        match self {
            Place::Local(_, ty) | Place::Memory(_, ty) => *ty,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Update {
    pub place: Place,
    pub op: BinOp,
    pub op_ty: IntKind,
    pub rhs: Expr,
    pub yields_old: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Call {
    pub callee: String,
    pub args: Vec<Expr>,
    pub varargs: Vec<Expr>,
    pub noreturn: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Stmt {
    Expr(Expr),
    Local(LocalId, Option<Expr>),
    Block(Vec<Stmt>),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    While(Expr, Vec<Stmt>),
    DoWhile(Vec<Stmt>, Expr),
    For {
        init: Vec<Stmt>,
        cond: Option<Expr>,
        step: Option<Expr>,
        body: Vec<Stmt>,
    },
    Return(Option<Expr>),
    TailCall(Call),
    Goto(LabelId),
    Label(LabelId),
    Break,
    Continue,
    Switch(Box<Switch>),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Switch {
    pub value: Expr,
    pub cases: Vec<(i64, usize)>,
    pub default: Option<usize>,
    pub arms: Vec<Vec<Stmt>>,
}

impl Switch {
    pub fn range(&self) -> (i64, u64) {
        let unsigned = matches!(self.value.ty, VType::Int(kind) if !kind.signed());
        let key = |value: i64| {
            if unsigned {
                value as u64
            } else {
                (value as u64) ^ (1 << 63)
            }
        };
        let min = self.cases.iter().map(|(v, _)| *v).min_by_key(|v| key(*v));
        let max = self.cases.iter().map(|(v, _)| *v).max_by_key(|v| key(*v));
        match (min, max) {
            (Some(min), Some(max)) => (min, key(max) - key(min)),
            _ => (0, 0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Origin {
    pub file: String,
    pub line: u32,
}

impl std::fmt::Display for Origin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.file, self.line)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Signature {
    pub params: Vec<VType>,
    pub ret: VType,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Function {
    pub name: String,
    pub c_name: String,
    pub external: bool,
    pub signature: Signature,
    pub locals: Vec<VType>,
    pub body: Vec<Stmt>,
    pub labels: u32,
    pub origin: Origin,
    pub callees: Vec<String>,
    pub symbols: Vec<Symbol>,
    pub uses_stack: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    Function(String),
    Data(Symbol),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Relocation {
    pub offset: u32,
    pub target: Target,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DataObject {
    pub name: String,
    pub external: bool,
    pub align: u32,
    pub bytes: Vec<u8>,
    pub relocations: Vec<Relocation>,
    pub origin: Origin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FunctionDecl {
    pub name: String,
    pub signature: Signature,
    pub origin: Origin,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Unit {
    pub functions: Vec<Function>,
    pub data: Vec<DataObject>,
    pub declarations: Vec<FunctionDecl>,
    pub strings: Vec<Vec<u8>>,
}

impl Expr {
    pub fn new(kind: ExprKind, ty: VType) -> Self {
        Expr { kind, ty }
    }

    pub fn constant(value: i64, kind: IntKind) -> Self {
        Expr::new(ExprKind::Const(kind.normalize(value)), VType::Int(kind))
    }

    pub fn as_const(&self) -> Option<i64> {
        if let ExprKind::Const(value) = self.kind {
            Some(value)
        } else {
            None
        }
    }

    pub fn is_speculatable(&self) -> bool {
        match &self.kind {
            ExprKind::Const(_) | ExprKind::Local(_) | ExprKind::Symbol(_) => true,
            ExprKind::Convert(e) | ExprKind::Neg(e) | ExprKind::BitNot(e) | ExprKind::Not(e) => {
                e.is_speculatable()
            }
            ExprKind::PopCount(e) => e.is_speculatable(),
            ExprKind::Binary(op, a, b) => {
                !matches!(op, BinOp::Div | BinOp::Rem) && a.is_speculatable() && b.is_speculatable()
            }
            ExprKind::Compare(_, a, b) | ExprKind::LogicalAnd(a, b) | ExprKind::LogicalOr(a, b) => {
                a.is_speculatable() && b.is_speculatable()
            }
            ExprKind::Cond(c, a, b) => {
                c.is_speculatable() && a.is_speculatable() && b.is_speculatable()
            }
            ExprKind::Load(_)
            | ExprKind::Call(_)
            | ExprKind::Assign(..)
            | ExprKind::Update(_)
            | ExprKind::Discard(_) => false,
        }
    }
}
