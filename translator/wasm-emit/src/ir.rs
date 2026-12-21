//! The typed intermediate form the parser produces and the code generator consumes.
//!
//! Every C conversion is explicit (`Convert`), every operand of an arithmetic or comparison
//! node already has the node's operation type, and every name is resolved: locals to
//! [`LocalId`]s, globals to link names.

use crate::types::{IntKind, VType};

/// A local variable or parameter of one function.
pub(crate) type LocalId = u32;
/// A label of one function, in order of definition.
pub(crate) type LabelId = u32;

/// A reference to an object in linear memory whose address is only known at link time.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Symbol {
    /// A data object by link name.
    Data(String),
    /// A string literal by its index in the unit's string table.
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

/// A typed expression.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Expr {
    pub kind: ExprKind,
    pub ty: VType,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ExprKind {
    /// An integer constant, normalized to the expression's type (see [`IntKind::normalize`]).
    Const(i64),
    Local(LocalId),
    Load(Box<Address>),
    /// The address of a data object or string literal.
    Symbol(Symbol),
    /// The operand converted to this expression's type.
    Convert(Box<Expr>),
    Neg(Box<Expr>),
    BitNot(Box<Expr>),
    /// Logical not; the result is an `int` 0 or 1.
    Not(Box<Expr>),
    /// Both operands have this expression's type, except the right operand of a shift,
    /// which keeps its own promoted type.
    Binary(BinOp, Box<Expr>, Box<Expr>),
    /// Both operands have the same type; the result is an `int` 0 or 1.
    Compare(CmpOp, Box<Expr>, Box<Expr>),
    LogicalAnd(Box<Expr>, Box<Expr>),
    LogicalOr(Box<Expr>, Box<Expr>),
    /// Both arms have this expression's type.
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(Box<Call>),
    PopCount(Box<Expr>),
    /// The value is already converted to the place's type; the result is the stored value.
    Assign(Box<Place>, Box<Expr>),
    Update(Box<Update>),
    /// An expression evaluated for its effects (`(void)e`).
    Discard(Box<Expr>),
}

/// A memory address: a pointer-valued base plus a constant byte offset.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Address {
    pub base: Expr,
    pub offset: i64,
}

/// An object that can be assigned.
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

/// A compound assignment or increment: `place = (place op rhs)` computed in `op_ty`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Update {
    pub place: Place,
    pub op: BinOp,
    pub op_ty: IntKind,
    /// Already converted to `op_ty`, or the promoted count of a shift.
    pub rhs: Expr,
    /// Whether the expression's value is the value before the update (postfix `++`/`--`).
    pub yields_old: bool,
}

/// A direct call.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Call {
    pub callee: String,
    /// Already converted to the parameter types.
    pub args: Vec<Expr>,
    /// The arguments after the parameters of a variadic callee, already promoted. They are
    /// passed the Emscripten way: stored in a 16-byte aligned area below `__stack_pointer`,
    /// whose address is the callee's last wasm parameter.
    pub varargs: Vec<Expr>,
    pub noreturn: bool,
}

/// A statement.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Stmt {
    Expr(Expr),
    /// A local declaration with its optional initial value.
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
    /// `__attribute__((musttail)) return f(...);`
    TailCall(Call),
    Goto(LabelId),
    /// Only at the top level of a function body.
    Label(LabelId),
    Break,
    Continue,
    /// `switch`: the arm a case value enters, in source order; control falls from one arm
    /// into the next, and `break` leaves the switch.
    Switch(Box<Switch>),
}

/// A `switch` statement whose case labels are all at the top level of its body.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Switch {
    /// The controlling value, promoted.
    pub value: Expr,
    /// Each case value (of the value's type) and the index of the arm it enters.
    pub cases: Vec<(i64, usize)>,
    /// The arm `default` enters; without one, unmatched values skip the switch.
    pub default: Option<usize>,
    pub arms: Vec<Vec<Stmt>>,
}

impl Switch {
    /// The smallest case value and the distance from it to the largest (0 and 0 without
    /// cases), in the order of the value's type.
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

/// The source position of a function, for errors found after parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Origin {
    pub file: String,
    pub line: u32,
}

/// The wasm-level signature of a function.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Signature {
    pub params: Vec<VType>,
    pub ret: VType,
}

/// A function definition.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Function {
    pub name: String,
    /// The C name, for errors.
    pub c_name: String,
    /// External linkage: exported from the module.
    pub external: bool,
    pub signature: Signature,
    /// The types of all locals; the parameters come first.
    pub locals: Vec<VType>,
    pub body: Vec<Stmt>,
    pub labels: u32,
    pub origin: Origin,
    /// The functions this one calls, by link name.
    pub callees: Vec<String>,
    /// The data objects and strings it refers to.
    pub symbols: Vec<Symbol>,
    /// Whether it calls a variadic function, which needs `__stack_pointer`.
    pub uses_stack: bool,
}

/// What a pointer in a data object's initializer points to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    /// A function, by link name: the pointer holds its table index.
    Function(String),
    /// A data object or string literal: the pointer holds its address.
    Data(Symbol),
}

/// A pointer in a data object, at `offset`, whose value is only known at load time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Relocation {
    pub offset: u32,
    pub target: Target,
}

/// A data object definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DataObject {
    pub name: String,
    pub external: bool,
    pub align: u32,
    pub bytes: Vec<u8>,
    pub relocations: Vec<Relocation>,
    pub origin: Origin,
}

/// A declaration of a function the unit uses, for imports and consistency checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FunctionDecl {
    pub name: String,
    pub signature: Signature,
    pub origin: Origin,
}

/// Everything one translation unit contributes to the module.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Unit {
    pub functions: Vec<Function>,
    pub data: Vec<DataObject>,
    /// Declarations of every function named in the unit, defined or not.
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
        match self.kind {
            ExprKind::Const(value) => Some(value),
            _ => None,
        }
    }

    /// Whether evaluating the expression can have no effect and cannot trap, so it may be
    /// evaluated when C would not (both arms of a `select`).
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_are_normalized() {
        let value = Expr::constant(-1, IntKind::U16);

        assert_eq!(value.as_const(), Some(0xFFFF));
        assert_eq!(value.ty, VType::Int(IntKind::U16));
    }

    #[test]
    fn speculation_excludes_effects_traps_and_loads() {
        let local = Expr::new(ExprKind::Local(0), VType::Int(IntKind::U32));
        let one = Expr::constant(1, IntKind::U32);
        let sum = Expr::new(
            ExprKind::Binary(BinOp::Add, Box::new(local.clone()), Box::new(one.clone())),
            VType::Int(IntKind::U32),
        );
        let quotient = Expr::new(
            ExprKind::Binary(BinOp::Div, Box::new(local.clone()), Box::new(one)),
            VType::Int(IntKind::U32),
        );
        let load = Expr::new(
            ExprKind::Load(Box::new(Address {
                base: local,
                offset: 0,
            })),
            VType::Int(IntKind::U32),
        );

        assert!(sum.is_speculatable());
        assert!(!quotient.is_speculatable());
        assert!(!load.is_speculatable());
        assert_eq!(Place::Local(0, VType::Ptr).ty(), VType::Ptr);
    }
}
