//! Parses and type-checks one preprocessed translation unit into the IR.
//!
//! The accepted language is the C the translator writes plus what the platform headers it
//! includes need: integer types up to 64 bits, pointers, arrays and structs in memory (no
//! struct values), file-scope objects with constant initializers, `static inline`
//! functions, the statements `if`/`else`, `while`, `do`/`while`, `for`, `return`, `goto`
//! with labels at the top level of a function body, `break` and `continue`, and
//! `__attribute__((musttail))` returns. Everything else is refused with its file, line and
//! function.

use std::collections::{BTreeSet, HashMap};

use crate::error::{Error, ErrorKind};
use crate::ir::{
    Address, BinOp, Call, CmpOp, DataObject, Expr, ExprKind, Function, FunctionDecl, LabelId,
    LocalId, Origin, Place, Relocation, Signature, Stmt, Switch, Symbol, Target, Unit, Update,
};
use crate::lex::{Token, TokenKind, unescape};
use crate::preprocess::Preprocessed;
use crate::types::{
    CType, Field, FuncType, IntKind, StructDef, StructId, VType, align_up, size_align,
};

/// Whether [`parse_unit`] keeps the statements of function bodies or only what linking
/// needs (signatures, callees, symbols), which bounds the memory of a first pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bodies {
    Keep,
    Drop,
}

/// Parses the preprocessed unit `pre`; `unit_index` makes the link names of its `static`
/// definitions unique.
pub(crate) fn parse_unit(
    pre: &Preprocessed<'_>,
    unit_index: usize,
    bodies: Bodies,
) -> Result<Unit, Error> {
    let mut parser = Parser::new(&pre.tokens, &pre.files, unit_index);
    parser.bodies = bodies;
    while parser.pos < parser.tokens.len() {
        parser.external_declaration()?;
    }
    parser.finish()
}

const BUILTIN_TYPEDEFS: [(&str, IntKind); 11] = [
    ("int8_t", IntKind::I8),
    ("uint8_t", IntKind::U8),
    ("int16_t", IntKind::I16),
    ("uint16_t", IntKind::U16),
    ("int32_t", IntKind::I32),
    ("uint32_t", IntKind::U32),
    ("int64_t", IntKind::I64),
    ("uint64_t", IntKind::U64),
    ("size_t", IntKind::U32),
    ("uintptr_t", IntKind::U32),
    ("intptr_t", IntKind::I32),
];

const POPCOUNT: &str = "__builtin_popcount";

/// The largest distance between the case values of one `switch` plus one: the length of
/// the `br_table` it becomes.
pub(crate) const SWITCH_SPAN: u64 = 1 << 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Storage {
    None,
    Static,
    Extern,
    Typedef,
}

#[derive(Debug, Clone)]
struct Specifiers {
    storage: Storage,
    noreturn: bool,
    ty: CType,
}

#[derive(Debug, Clone)]
enum GlobalKind {
    Function { noreturn: bool, defined: bool },
    Object { defined: bool },
}

#[derive(Debug, Clone)]
struct Global {
    ty: CType,
    link: String,
    kind: GlobalKind,
}

/// An expression as parsed, before lvalue conversion.
#[derive(Debug, Clone)]
enum Operand<'a> {
    Value(Expr, CType),
    Local(LocalId, CType),
    Memory(Address, CType),
    Function(&'a str),
    PopCount,
}

/// A parameter list: each parameter's name, if it has one, and type.
type Params<'a> = Vec<(Option<&'a str>, CType)>;

#[derive(Debug, Clone)]
struct Declarator<'a> {
    name: Option<Token<'a>>,
    ty: CType,
    params: Option<Params<'a>>,
}

enum Suffix<'a> {
    Array(Option<u32>),
    Function(Params<'a>, bool),
}

struct FnState<'a> {
    name: &'a str,
    ret: CType,
    scopes: Vec<Vec<(&'a str, LocalId, CType)>>,
    locals: Vec<VType>,
    labels: HashMap<&'a str, LabelId>,
    label_defined: Vec<bool>,
    label_first_use: Vec<Token<'a>>,
    callees: BTreeSet<String>,
    symbols: BTreeSet<Symbol>,
    loops: u32,
    switches: u32,
    uses_stack: bool,
}

struct Parser<'a, 'p> {
    tokens: &'p [Token<'a>],
    files: &'p [&'a str],
    pos: usize,
    unit_index: usize,
    typedefs: HashMap<&'a str, CType>,
    structs: Vec<StructDef>,
    struct_ids: HashMap<&'a str, StructId>,
    enum_constants: HashMap<&'a str, i64>,
    globals: HashMap<&'a str, Global>,
    declared: HashMap<String, usize>,
    string_ids: HashMap<Vec<u8>, u32>,
    unit: Unit,
    func: Option<FnState<'a>>,
    bodies: Bodies,
}

fn int(kind: IntKind) -> CType {
    CType::Int(kind)
}

fn ptr(to: CType) -> CType {
    CType::Pointer(Box::new(to))
}

fn binop_info(text: &str) -> Option<(u8, &'static str)> {
    Some(match text {
        "||" => (1, "||"),
        "&&" => (2, "&&"),
        "|" => (3, "|"),
        "^" => (4, "^"),
        "&" => (5, "&"),
        "==" => (6, "=="),
        "!=" => (6, "!="),
        "<" => (7, "<"),
        ">" => (7, ">"),
        "<=" => (7, "<="),
        ">=" => (7, ">="),
        "<<" => (8, "<<"),
        ">>" => (8, ">>"),
        "+" => (9, "+"),
        "-" => (9, "-"),
        "*" => (10, "*"),
        "/" => (10, "/"),
        "%" => (10, "%"),
        _ => return None,
    })
}

fn arith_op(text: &str) -> Option<BinOp> {
    Some(match text {
        "+" => BinOp::Add,
        "-" => BinOp::Sub,
        "*" => BinOp::Mul,
        "/" => BinOp::Div,
        "%" => BinOp::Rem,
        "&" => BinOp::And,
        "|" => BinOp::Or,
        "^" => BinOp::Xor,
        "<<" => BinOp::Shl,
        ">>" => BinOp::Shr,
        _ => return None,
    })
}

fn compare_op(text: &str) -> Option<CmpOp> {
    Some(match text {
        "==" => CmpOp::Eq,
        "!=" => CmpOp::Ne,
        "<" => CmpOp::Lt,
        "<=" => CmpOp::Le,
        ">" => CmpOp::Gt,
        ">=" => CmpOp::Ge,
        _ => return None,
    })
}

/// Converts an integer expression to `to`, folding constants.
pub(crate) fn convert_int(e: Expr, to: IntKind) -> Expr {
    if e.ty == VType::Int(to) {
        return e;
    }
    match e.as_const() {
        Some(value) => Expr::constant(value, to),
        None => Expr::new(ExprKind::Convert(Box::new(e)), VType::Int(to)),
    }
}

/// Folds `a op b` for constants of `kind`; `None` where C leaves the result undefined
/// (division by zero, overflowing division, out-of-range shifts) so the operation is kept.
pub(crate) fn fold_binary(op: BinOp, a: i64, b: i64, kind: IntKind) -> Option<i64> {
    let unsigned64 = kind == IntKind::U64;
    let value = match op {
        BinOp::Add => a.wrapping_add(b),
        BinOp::Sub => a.wrapping_sub(b),
        BinOp::Mul => a.wrapping_mul(b),
        BinOp::Div | BinOp::Rem if b == 0 => return None,
        BinOp::Div if unsigned64 => ((a as u64) / (b as u64)) as i64,
        BinOp::Rem if unsigned64 => ((a as u64) % (b as u64)) as i64,
        BinOp::Div if kind == IntKind::I32 => i64::from((a as i32).checked_div(b as i32)?),
        BinOp::Rem if kind == IntKind::I32 => i64::from((a as i32).checked_rem(b as i32)?),
        BinOp::Div => a.checked_div(b)?,
        BinOp::Rem => a.checked_rem(b)?,
        BinOp::And => a & b,
        BinOp::Or => a | b,
        BinOp::Xor => a ^ b,
        BinOp::Shl | BinOp::Shr if b < 0 || b >= i64::from(kind.bits()) => return None,
        BinOp::Shl => a.wrapping_shl(b as u32),
        BinOp::Shr if unsigned64 => ((a as u64) >> b) as i64,
        BinOp::Shr => a >> b,
    };
    Some(kind.normalize(value))
}

fn fold_compare(op: CmpOp, a: i64, b: i64, unsigned64: bool) -> bool {
    let ordering = if unsigned64 {
        (a as u64).cmp(&(b as u64))
    } else {
        a.cmp(&b)
    };
    match op {
        CmpOp::Eq => ordering.is_eq(),
        CmpOp::Ne => ordering.is_ne(),
        CmpOp::Lt => ordering.is_lt(),
        CmpOp::Le => ordering.is_le(),
        CmpOp::Gt => ordering.is_gt(),
        CmpOp::Ge => ordering.is_ge(),
    }
}

fn binary(op: BinOp, a: Expr, b: Expr, ty: VType) -> Expr {
    if let (Some(x), Some(y), VType::Int(kind)) = (a.as_const(), b.as_const(), ty)
        && let Some(value) = fold_binary(op, x, y, kind)
    {
        return Expr::new(ExprKind::Const(value), ty);
    }
    Expr::new(ExprKind::Binary(op, Box::new(a), Box::new(b)), ty)
}

fn compare(op: CmpOp, a: Expr, b: Expr) -> Expr {
    if let (Some(x), Some(y)) = (a.as_const(), b.as_const()) {
        let unsigned64 = a.ty == VType::Int(IntKind::U64);
        return Expr::constant(i64::from(fold_compare(op, x, y, unsigned64)), IntKind::I32);
    }
    Expr::new(
        ExprKind::Compare(op, Box::new(a), Box::new(b)),
        VType::Int(IntKind::I32),
    )
}

fn zero_of(ty: VType) -> Expr {
    match ty {
        VType::Int(kind) => Expr::constant(0, kind),
        VType::Ptr | VType::Void => Expr::new(ExprKind::Const(0), VType::Ptr),
    }
}

/// `e != 0` as an `int` 0 or 1.
fn truth(e: Expr) -> Expr {
    let zero = zero_of(e.ty);
    compare(CmpOp::Ne, e, zero)
}

fn pointer_of(address: Address) -> Expr {
    if address.offset == 0 {
        return address.base;
    }
    let offset = Expr::new(ExprKind::Const(address.offset), VType::Ptr);
    Expr::new(
        ExprKind::Binary(BinOp::Add, Box::new(address.base), Box::new(offset)),
        VType::Ptr,
    )
}

fn index_address(mut address: Address, index: Expr, size: u32) -> Address {
    if let Some(value) = index.as_const() {
        address.offset = address
            .offset
            .wrapping_add(value.wrapping_mul(i64::from(size)));
        return address;
    }
    let mut scaled = convert_int(index, IntKind::U32);
    if size != 1 {
        scaled = binary(
            BinOp::Mul,
            scaled,
            Expr::constant(i64::from(size), IntKind::U32),
            VType::Int(IntKind::U32),
        );
    }
    Address {
        base: Expr::new(
            ExprKind::Binary(BinOp::Add, Box::new(address.base), Box::new(scaled)),
            VType::Ptr,
        ),
        offset: address.offset,
    }
}

impl<'a, 'p> Parser<'a, 'p> {
    fn new(tokens: &'p [Token<'a>], files: &'p [&'a str], unit_index: usize) -> Self {
        let typedefs = BUILTIN_TYPEDEFS
            .iter()
            .map(|(name, kind)| (*name, int(*kind)))
            .collect();
        let mut globals = HashMap::new();
        let void_ptr = ptr(CType::Void);
        globals.insert(
            "memcmp",
            Global {
                ty: CType::Function(Box::new(FuncType {
                    ret: int(IntKind::I32),
                    params: vec![void_ptr.clone(), void_ptr, int(IntKind::U32)],
                    variadic: false,
                })),
                link: "memcmp".into(),
                kind: GlobalKind::Function {
                    noreturn: false,
                    defined: false,
                },
            },
        );
        Parser {
            tokens,
            files,
            pos: 0,
            unit_index,
            typedefs,
            structs: Vec::new(),
            struct_ids: HashMap::new(),
            enum_constants: HashMap::new(),
            globals,
            declared: HashMap::new(),
            string_ids: HashMap::new(),
            unit: Unit::default(),
            func: None,
            bodies: Bodies::Keep,
        }
    }

    fn finish(self) -> Result<Unit, Error> {
        Ok(self.unit)
    }

    // ---- tokens and errors -------------------------------------------------------------

    fn peek(&self) -> Option<Token<'a>> {
        self.tokens.get(self.pos).copied()
    }

    fn peek_text(&self) -> &'a str {
        self.tokens.get(self.pos).map_or("", |t| t.text)
    }

    fn peek_at(&self, ahead: usize) -> &'a str {
        self.tokens.get(self.pos + ahead).map_or("", |t| t.text)
    }

    fn here(&self) -> Token<'a> {
        self.tokens
            .get(self.pos)
            .or(self.tokens.last())
            .copied()
            .unwrap_or(Token {
                kind: TokenKind::Punct,
                text: "",
                file: 0,
                line: 0,
                bol: false,
                space: false,
            })
    }

    fn next(&mut self) -> Result<Token<'a>, Error> {
        let token = self.peek().ok_or_else(|| {
            self.error_at(ErrorKind::Invalid, self.here(), "unexpected end of file")
        })?;
        self.pos += 1;
        Ok(token)
    }

    fn eat(&mut self, text: &str) -> bool {
        if self.peek_text() == text && self.peek().is_some_and(|t| t.kind != TokenKind::Str) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, text: &str) -> Result<Token<'a>, Error> {
        let token = self.here();
        if self.eat(text) {
            Ok(token)
        } else {
            Err(self.error_at(
                ErrorKind::Invalid,
                token,
                format!("expected {text:?}, found {:?}", token.text),
            ))
        }
    }

    fn ident(&mut self) -> Result<Token<'a>, Error> {
        let token = self.next()?;
        if token.kind == TokenKind::Ident {
            Ok(token)
        } else {
            Err(self.error_at(
                ErrorKind::Invalid,
                token,
                format!("expected a name, found {:?}", token.text),
            ))
        }
    }

    fn error_at(&self, kind: ErrorKind, token: Token<'a>, message: impl Into<String>) -> Error {
        let file = self
            .files
            .get(usize::from(token.file))
            .copied()
            .unwrap_or("?");
        let error = Error::at(kind, file, token.line, message);
        match &self.func {
            Some(state) => error.in_function(state.name),
            None => error,
        }
    }

    fn refuse(&self, token: Token<'a>, what: impl Into<String>) -> Error {
        self.error_at(ErrorKind::Unsupported, token, what)
    }

    fn invalid(&self, token: Token<'a>, what: impl Into<String>) -> Error {
        self.error_at(ErrorKind::Invalid, token, what)
    }

    fn origin(&self, token: Token<'a>) -> Origin {
        Origin {
            file: self
                .files
                .get(usize::from(token.file))
                .copied()
                .unwrap_or("?")
                .to_owned(),
            line: token.line,
        }
    }

    // ---- declarations ------------------------------------------------------------------

    fn starts_type(&self) -> bool {
        let Some(token) = self.peek() else {
            return false;
        };
        if token.kind != TokenKind::Ident {
            return false;
        }
        matches!(
            token.text,
            "void"
                | "char"
                | "short"
                | "int"
                | "long"
                | "signed"
                | "unsigned"
                | "struct"
                | "const"
                | "volatile"
                | "static"
                | "extern"
                | "typedef"
                | "inline"
                | "_Noreturn"
                | "union"
                | "enum"
                | "float"
                | "double"
                | "_Bool"
                | "register"
                | "auto"
        ) || (self.typedefs.contains_key(token.text) && !self.is_local(token.text))
            || (token.text == "__attribute__" && self.peek_at_type_after_attribute())
    }

    fn peek_at_type_after_attribute(&self) -> bool {
        let mut index = self.pos + 1;
        let mut nesting = 0usize;
        while let Some(token) = self.tokens.get(index) {
            index += 1;
            match token.text {
                "(" => nesting += 1,
                ")" => {
                    nesting = nesting.saturating_sub(1);
                    if nesting == 0 {
                        break;
                    }
                }
                _ => {}
            }
        }
        self.tokens.get(index).is_some_and(|t| t.text != "return")
    }

    fn is_local(&self, name: &str) -> bool {
        self.func.as_ref().is_some_and(|f| {
            f.scopes
                .iter()
                .any(|s| s.iter().any(|(n, _, _)| *n == name))
        })
    }

    fn attributes(&mut self) -> Result<Vec<(&'a str, Token<'a>)>, Error> {
        self.expect("__attribute__")?;
        self.expect("(")?;
        self.expect("(")?;
        let mut names = Vec::new();
        loop {
            let name = self.ident()?;
            if self.peek_text() == "(" {
                return Err(self.refuse(name, format!("attribute {} with arguments", name.text)));
            }
            names.push((name.text, name));
            if !self.eat(",") {
                break;
            }
        }
        self.expect(")")?;
        self.expect(")")?;
        Ok(names)
    }

    fn specifiers(&mut self) -> Result<Specifiers, Error> {
        let start = self.here();
        let mut storage = Storage::None;
        let mut noreturn = false;
        let mut words: Vec<&str> = Vec::new();
        let mut base: Option<CType> = None;
        loop {
            let token = self.here();
            match token.text {
                "typedef" | "extern" | "static" if token.kind == TokenKind::Ident => {
                    if storage != Storage::None {
                        return Err(self.invalid(token, "two storage classes"));
                    }
                    storage = match token.text {
                        "typedef" => Storage::Typedef,
                        "extern" => Storage::Extern,
                        _ => Storage::Static,
                    };
                    self.pos += 1;
                }
                "inline" | "const" => self.pos += 1,
                "_Noreturn" => {
                    noreturn = true;
                    self.pos += 1;
                }
                "__attribute__" => {
                    for (name, at) in self.attributes()? {
                        match name {
                            "noreturn" => noreturn = true,
                            "warn_unused_result" | "unused" => {}
                            other => return Err(self.refuse(at, format!("attribute {other}"))),
                        }
                    }
                }
                "void" | "char" | "short" | "int" | "long" | "signed" | "unsigned" => {
                    words.push(token.text);
                    self.pos += 1;
                }
                "struct" => {
                    if base.is_some() || !words.is_empty() {
                        return Err(self.invalid(token, "two types in one declaration"));
                    }
                    base = Some(self.struct_specifier()?);
                }
                "enum" => {
                    if base.is_some() || !words.is_empty() {
                        return Err(self.invalid(token, "two types in one declaration"));
                    }
                    base = Some(self.enum_definition()?);
                }
                "volatile" | "union" | "float" | "double" | "_Bool" | "register" | "auto"
                | "restrict" | "_Thread_local" | "_Atomic" => {
                    return Err(self.refuse(token, format!("{} declarations", token.text)));
                }
                name if token.kind == TokenKind::Ident
                    && base.is_none()
                    && words.is_empty()
                    && self.typedefs.contains_key(name)
                    && !self.is_local(name) =>
                {
                    base = self.typedefs.get(name).cloned();
                    self.pos += 1;
                }
                _ => break,
            }
        }
        let ty = match (base, words.is_empty()) {
            (Some(ty), true) => ty,
            (Some(_), false) => return Err(self.invalid(start, "two types in one declaration")),
            (None, true) => {
                return Err(self.invalid(start, format!("expected a type, found {:?}", start.text)));
            }
            (None, false) => self.basic_type(&words, start)?,
        };
        Ok(Specifiers {
            storage,
            noreturn,
            ty,
        })
    }

    fn basic_type(&self, words: &[&str], at: Token<'a>) -> Result<CType, Error> {
        let count = |w: &str| words.iter().filter(|x| **x == w).count();
        let unsigned = count("unsigned");
        let signed = count("signed");
        let longs = count("long");
        if unsigned + signed > 1
            || count("int") > 1
            || count("char") + count("short") + count("void") > 1
        {
            return Err(self.invalid(at, "malformed type"));
        }
        if count("void") == 1 {
            return if words.len() == 1 {
                Ok(CType::Void)
            } else {
                Err(self.invalid(at, "malformed type"))
            };
        }
        let kind = if count("char") == 1 {
            if unsigned == 1 {
                IntKind::U8
            } else {
                IntKind::I8
            }
        } else if count("short") == 1 {
            if unsigned == 1 {
                IntKind::U16
            } else {
                IntKind::I16
            }
        } else {
            match (longs, unsigned == 1) {
                (0 | 1, false) => IntKind::I32,
                (0 | 1, true) => IntKind::U32,
                (2, false) => IntKind::I64,
                (2, true) => IntKind::U64,
                _ => return Err(self.invalid(at, "malformed type")),
            }
        };
        Ok(int(kind))
    }

    fn struct_specifier(&mut self) -> Result<CType, Error> {
        self.expect("struct")?;
        let name = self.ident()?;
        let id = match self.struct_ids.get(name.text) {
            Some(id) => *id,
            None => {
                let id = StructId(
                    u32::try_from(self.structs.len())
                        .map_err(|_| self.invalid(name, "too many structs"))?,
                );
                self.structs.push(StructDef {
                    name: name.text.into(),
                    fields: None,
                    size: 0,
                    align: 1,
                });
                self.struct_ids.insert(name.text, id);
                id
            }
        };
        if !self.eat("{") {
            return Ok(CType::Struct(id));
        }
        let index = usize::try_from(id.0).map_err(|_| self.invalid(name, "struct table"))?;
        if self.structs[index].fields.is_some() {
            return Err(self.invalid(name, format!("struct {} defined twice", name.text)));
        }
        let mut fields = Vec::new();
        let mut offset = 0u32;
        let mut align = 1u32;
        while !self.eat("}") {
            let specifiers = self.specifiers()?;
            if specifiers.storage != Storage::None {
                return Err(self.invalid(name, "storage class on a struct member"));
            }
            loop {
                let declarator = self.declarator(specifiers.ty.clone(), false)?;
                let member = declarator
                    .name
                    .ok_or_else(|| self.invalid(name, "unnamed member"))?;
                let (size, member_align) = size_align(&declarator.ty, &self.structs)
                    .ok_or_else(|| self.refuse(member, "member of incomplete type"))?;
                offset = align_up(offset, member_align);
                fields.push(Field {
                    name: member.text.into(),
                    ty: declarator.ty,
                    offset,
                });
                offset = offset
                    .checked_add(size)
                    .ok_or_else(|| self.invalid(member, "struct too large"))?;
                align = align.max(member_align);
                if !self.eat(",") {
                    break;
                }
            }
            self.expect(";")?;
        }
        let def = &mut self.structs[index];
        def.size = align_up(offset, align);
        def.align = align;
        def.fields = Some(fields);
        Ok(CType::Struct(id))
    }

    /// Parses `enum [tag] { NAME [= value], ... }` and defines its constants, which have
    /// type `int`. Only the definition itself is accepted: an object or member of enum type
    /// would take the enum's implementation-defined underlying type.
    fn enum_definition(&mut self) -> Result<CType, Error> {
        let at = self.expect("enum")?;
        if self.peek().is_some_and(|t| t.kind == TokenKind::Ident) {
            self.pos += 1;
        }
        if !self.eat("{") {
            return Err(self.refuse(at, "enum types"));
        }
        let mut next = 0i64;
        while !self.eat("}") {
            let name = self.ident()?;
            if self.eat("=") {
                next = self.constant_expression()?;
            }
            if i32::try_from(next).is_err() {
                return Err(self.refuse(name, "an enum constant that does not fit in int"));
            }
            if self.enum_constants.insert(name.text, next).is_some()
                || self.globals.contains_key(name.text)
            {
                return Err(self.invalid(name, format!("{} redefined", name.text)));
            }
            next += 1;
            if !self.eat(",") {
                self.expect("}")?;
                break;
            }
        }
        if self.peek_text() != ";" {
            return Err(self.refuse(self.here(), "objects and members of enum type"));
        }
        Ok(int(IntKind::I32))
    }

    fn pointers(&mut self, mut ty: CType) -> Result<CType, Error> {
        while self.eat("*") {
            ty = ptr(ty);
            while self.eat("const") {}
            if self.peek_text() == "volatile" || self.peek_text() == "restrict" {
                return Err(self.refuse(self.here(), format!("{} pointers", self.peek_text())));
            }
        }
        Ok(ty)
    }

    /// Parses a declarator. A parenthesized one is accepted only in the form `(* name)` or
    /// `(*)`, the declarator of a pointer to a function or array.
    fn declarator(&mut self, base: CType, abstract_ok: bool) -> Result<Declarator<'a>, Error> {
        let mut ty = self.pointers(base)?;
        let token = self.here();
        let mut inner_pointers = 0;
        let mut inner_name = None;
        if token.text == "(" && self.peek_at(1) == "*" {
            self.pos += 1;
            while self.eat("*") {
                inner_pointers += 1;
                while self.eat("const") {}
            }
            let name = self.here();
            if name.kind == TokenKind::Ident {
                self.pos += 1;
                inner_name = Some(name);
            } else if !abstract_ok {
                return Err(self.invalid(name, format!("expected a name, found {:?}", name.text)));
            }
            if self.peek_text() != ")" {
                return Err(self.refuse(self.here(), "this parenthesized declarator"));
            }
            self.pos += 1;
        }
        let parenthesized = inner_pointers > 0;
        let name = if parenthesized {
            inner_name
        } else if token.kind == TokenKind::Ident && !self.starts_type() {
            self.pos += 1;
            Some(token)
        } else if token.text == "(" && !abstract_ok {
            return Err(self.refuse(token, "parenthesized declarators"));
        } else {
            None
        };
        if name.is_none() && !abstract_ok {
            return Err(self.invalid(token, format!("expected a name, found {:?}", token.text)));
        }
        let mut suffixes = Vec::new();
        loop {
            if self.eat("[") {
                if self.eat("]") {
                    suffixes.push(Suffix::Array(None));
                    continue;
                }
                let at = self.here();
                let size = self.constant_expression()?;
                let size =
                    u32::try_from(size).map_err(|_| self.invalid(at, "array size out of range"))?;
                self.expect("]")?;
                suffixes.push(Suffix::Array(Some(size)));
            } else if self.peek_text() == "(" && (name.is_some() || abstract_ok || parenthesized) {
                self.pos += 1;
                let (list, variadic) = self.parameters()?;
                suffixes.push(Suffix::Function(list, variadic));
            } else {
                break;
            }
        }
        let mut params = None;
        for (position, suffix) in suffixes.into_iter().enumerate().rev() {
            ty = match suffix {
                Suffix::Array(size) => CType::Array(Box::new(ty), size),
                Suffix::Function(list, variadic) => {
                    let function = FuncType {
                        ret: ty,
                        params: list.iter().map(|(_, t)| t.clone()).collect(),
                        variadic,
                    };
                    if position == 0 && !parenthesized {
                        params = Some(list);
                    }
                    CType::Function(Box::new(function))
                }
            };
        }
        for _ in 0..inner_pointers {
            ty = ptr(ty);
        }
        Ok(Declarator { name, ty, params })
    }

    /// Parses a parameter list after its `(`; returns the parameters and whether `...`
    /// ends the list.
    fn parameters(&mut self) -> Result<(Params<'a>, bool), Error> {
        let mut params = Vec::new();
        if self.eat(")") {
            return Ok((params, false));
        }
        if self.peek_text() == "void" && self.peek_at(1) == ")" {
            self.pos += 2;
            return Ok((params, false));
        }
        loop {
            if self.peek_text() == "..." {
                let at = self.here();
                self.pos += 1;
                if params.is_empty() {
                    return Err(self.invalid(at, "... without a parameter before it"));
                }
                self.expect(")")?;
                return Ok((params, true));
            }
            let at = self.here();
            let specifiers = self.specifiers()?;
            if specifiers.storage != Storage::None {
                return Err(self.invalid(at, "storage class on a parameter"));
            }
            let declarator = self.declarator(specifiers.ty, true)?;
            let ty = match declarator.ty {
                CType::Array(element, _) => CType::Pointer(element),
                CType::Function(f) => ptr(CType::Function(f)),
                CType::Void => return Err(self.invalid(at, "void parameter")),
                other => other,
            };
            params.push((declarator.name.map(|t| t.text), ty));
            if self.eat(")") {
                return Ok((params, false));
            }
            self.expect(",")?;
        }
    }

    fn type_name(&mut self) -> Result<CType, Error> {
        let at = self.here();
        let specifiers = self.specifiers()?;
        if specifiers.storage != Storage::None {
            return Err(self.invalid(at, "storage class in a type name"));
        }
        let declarator = self.declarator(specifiers.ty, true)?;
        if let Some(name) = declarator.name {
            return Err(self.invalid(name, "a type name has no declarator name"));
        }
        Ok(declarator.ty)
    }

    fn link_name(&self, name: &str, at: Token<'a>, internal: bool) -> String {
        if internal && at.file == 0 {
            format!("{name}@{}", self.unit_index)
        } else {
            name.to_owned()
        }
    }

    fn external_declaration(&mut self) -> Result<(), Error> {
        let start = self.here();
        if start.text == ";" {
            self.pos += 1;
            return Ok(());
        }
        let specifiers = self.specifiers()?;
        if self.eat(";") {
            return Ok(());
        }
        let mut first = true;
        loop {
            let declarator = self.declarator(specifiers.ty.clone(), false)?;
            let name = declarator
                .name
                .ok_or_else(|| self.invalid(start, "declaration without a name"))?;
            if specifiers.storage == Storage::Typedef {
                self.typedefs.insert(name.text, declarator.ty);
            } else if let CType::Function(function) = &declarator.ty {
                let function = (**function).clone();
                self.declare_function(name, &function, &specifiers, false)?;
                if first && self.peek_text() == "{" {
                    let params = declarator.params.unwrap_or_default();
                    return self.function_definition(name, function, params, &specifiers);
                }
            } else {
                self.object_declaration(name, declarator.ty, &specifiers)?;
            }
            first = false;
            if !self.eat(",") {
                break;
            }
        }
        self.expect(";")?;
        Ok(())
    }

    fn signature(&self, function: &FuncType) -> Signature {
        let mut params: Vec<VType> = function.params.iter().map(CType::vtype).collect();
        if function.variadic {
            params.push(VType::Ptr);
        }
        Signature {
            params,
            ret: function.ret.vtype(),
        }
    }

    fn declare_function(
        &mut self,
        name: Token<'a>,
        function: &FuncType,
        specifiers: &Specifiers,
        defining: bool,
    ) -> Result<(), Error> {
        let ty = CType::Function(Box::new(function.clone()));
        let internal = specifiers.storage == Storage::Static;
        match self.globals.get_mut(name.text) {
            Some(existing) => {
                let GlobalKind::Function { noreturn, defined } = &mut existing.kind else {
                    return Err(
                        self.invalid(name, format!("{} redeclared as a function", name.text))
                    );
                };
                if existing.ty != ty {
                    return Err(self.invalid(name, format!("conflicting types for {}", name.text)));
                }
                if defining && *defined {
                    return Err(self.invalid(name, format!("{} defined twice", name.text)));
                }
                *noreturn |= specifiers.noreturn;
                *defined |= defining;
            }
            None => {
                let link = self.link_name(name.text, name, internal);
                self.globals.insert(
                    name.text,
                    Global {
                        ty,
                        link,
                        kind: GlobalKind::Function {
                            noreturn: specifiers.noreturn,
                            defined: defining,
                        },
                    },
                );
            }
        }
        Ok(())
    }

    fn note_function_use(&mut self, name: &str, at: Token<'a>) -> Result<(), Error> {
        let (link, ty) = self
            .globals
            .get(name)
            .map(|g| (g.link.clone(), g.ty.clone()))
            .ok_or_else(|| self.invalid(at, format!("{name} is not declared")))?;
        if self.declared.contains_key(&link) {
            return Ok(());
        }
        let CType::Function(function) = ty else {
            return Err(self.invalid(at, format!("{name} is not a function")));
        };
        let signature = self.signature(&function);
        self.declared
            .insert(link.clone(), self.unit.declarations.len());
        self.unit.declarations.push(FunctionDecl {
            name: link,
            signature,
            origin: self.origin(at),
        });
        Ok(())
    }

    fn object_declaration(
        &mut self,
        name: Token<'a>,
        ty: CType,
        specifiers: &Specifiers,
    ) -> Result<(), Error> {
        let defining = self.peek_text() == "=";
        if !defining && specifiers.storage != Storage::Extern {
            return Err(self.refuse(
                name,
                format!("{} is defined without an initializer", name.text),
            ));
        }
        if defining && specifiers.storage == Storage::Extern {
            return Err(self.refuse(name, "extern definitions"));
        }
        let internal = specifiers.storage == Storage::Static;
        match self.globals.get(name.text) {
            Some(existing) => {
                let GlobalKind::Object { defined } = existing.kind else {
                    return Err(
                        self.invalid(name, format!("{} redeclared as an object", name.text))
                    );
                };
                if defined && defining {
                    return Err(self.invalid(name, format!("{} defined twice", name.text)));
                }
                if !compatible_objects(&existing.ty, &ty) {
                    return Err(self.invalid(name, format!("conflicting types for {}", name.text)));
                }
            }
            None => {
                let link = self.link_name(name.text, name, internal);
                self.globals.insert(
                    name.text,
                    Global {
                        ty: ty.clone(),
                        link,
                        kind: GlobalKind::Object { defined: false },
                    },
                );
            }
        }
        if !defining {
            return Ok(());
        }
        self.expect("=")?;
        let mut bytes = Vec::new();
        let mut relocations = Vec::new();
        let ty = self.initializer(&ty, &mut bytes, 0, &mut relocations)?;
        let (size, align) = size_align(&ty, &self.structs)
            .ok_or_else(|| self.invalid(name, "object of incomplete type"))?;
        bytes.resize(
            usize::try_from(size).map_err(|_| self.invalid(name, "object too large"))?,
            0,
        );
        let origin = self.origin(name);
        let global = self
            .globals
            .get_mut(name.text)
            .ok_or_else(|| Error::general(ErrorKind::Invalid, "global vanished"))?;
        global.ty = ty;
        global.kind = GlobalKind::Object { defined: true };
        let link = global.link.clone();
        self.unit.data.push(DataObject {
            name: link,
            external: !internal,
            align,
            bytes,
            relocations,
            origin,
        });
        Ok(())
    }

    /// Parses an initializer for `ty` into `bytes` at `offset`; returns the completed type
    /// (an array of unknown size gets its element count).
    fn initializer(
        &mut self,
        ty: &CType,
        bytes: &mut Vec<u8>,
        offset: u32,
        relocations: &mut Vec<Relocation>,
    ) -> Result<CType, Error> {
        let at = self.here();
        match ty {
            CType::Array(element, size) => {
                self.expect("{")?;
                let (element_size, _) = size_align(element, &self.structs)
                    .ok_or_else(|| self.invalid(at, "array of incomplete type"))?;
                let mut count = 0u32;
                while !self.eat("}") {
                    if size.is_some_and(|s| count >= s) {
                        return Err(self.invalid(self.here(), "too many initializers"));
                    }
                    let element_offset = count
                        .checked_mul(element_size)
                        .and_then(|o| o.checked_add(offset))
                        .ok_or_else(|| self.invalid(at, "object too large"))?;
                    self.initializer(element, bytes, element_offset, relocations)?;
                    count += 1;
                    if !self.eat(",") {
                        self.expect("}")?;
                        break;
                    }
                }
                Ok(CType::Array(element.clone(), Some(size.unwrap_or(count))))
            }
            CType::Struct(id) => {
                self.expect("{")?;
                let fields = self
                    .structs
                    .get(usize::try_from(id.0).unwrap_or(usize::MAX))
                    .and_then(|s| s.fields.clone())
                    .ok_or_else(|| self.invalid(at, "initializer for an incomplete struct"))?;
                let mut index = 0;
                while !self.eat("}") {
                    if self.eat(".") {
                        let member = self.ident()?;
                        index = fields
                            .iter()
                            .position(|f| f.name == member.text)
                            .ok_or_else(|| {
                                self.invalid(member, format!("no member {}", member.text))
                            })?;
                        self.expect("=")?;
                    } else if self.peek_text() == "[" {
                        return Err(self.refuse(self.here(), "array designators"));
                    }
                    let field = fields
                        .get(index)
                        .ok_or_else(|| self.invalid(self.here(), "too many initializers"))?;
                    self.initializer(&field.ty, bytes, offset + field.offset, relocations)?;
                    index += 1;
                    if !self.eat(",") {
                        self.expect("}")?;
                        break;
                    }
                }
                Ok(ty.clone())
            }
            CType::Int(kind) => {
                let value = self.constant_expression_of(*kind)?;
                write_bytes(bytes, offset, &value.to_le_bytes()[..kind.bytes() as usize]);
                Ok(ty.clone())
            }
            CType::Pointer(_) if self.peek().is_some_and(|t| t.kind == TokenKind::Number) => {
                if self.constant_expression()? != 0 {
                    return Err(self.refuse(at, "pointer initializers other than an address"));
                }
                write_bytes(bytes, offset, &[0; 4]);
                Ok(ty.clone())
            }
            CType::Pointer(target) if matches!(**target, CType::Function(_)) => {
                self.eat("&");
                let name = self.ident()?;
                let link = match self.globals.get(name.text) {
                    Some(Global {
                        link,
                        kind: GlobalKind::Function { .. },
                        ..
                    }) => link.clone(),
                    _ => {
                        return Err(self.refuse(
                            name,
                            "function pointer initializer that is not a function name",
                        ));
                    }
                };
                self.note_function_use(name.text, name)?;
                write_bytes(bytes, offset, &[0; 4]);
                relocations.push(Relocation {
                    offset,
                    target: Target::Function(link),
                });
                Ok(ty.clone())
            }
            CType::Pointer(_) => {
                let symbol = self.address_constant(at)?;
                write_bytes(bytes, offset, &[0; 4]);
                relocations.push(Relocation {
                    offset,
                    target: Target::Data(symbol),
                });
                Ok(ty.clone())
            }
            CType::Void | CType::Function(_) => Err(self.refuse(at, "initializer of this type")),
        }
    }

    /// Parses the initializer of a data pointer: the name of an array, `&` and the name of
    /// an object, or a string literal.
    fn address_constant(&mut self, at: Token<'a>) -> Result<Symbol, Error> {
        let token = self.next()?;
        if token.kind == TokenKind::Str {
            self.pos -= 1;
            return match self.primary()? {
                Operand::Memory(Address { base, offset: 0 }, _) => match base.kind {
                    ExprKind::Symbol(symbol) => Ok(symbol),
                    _ => Err(self.invalid(at, "string literal without an address")),
                },
                _ => Err(self.invalid(at, "string literal without an address")),
            };
        }
        let (name, addressed) = if token.text == "&" {
            (self.ident()?, true)
        } else {
            (token, false)
        };
        match self.globals.get(name.text) {
            Some(Global {
                link,
                ty,
                kind: GlobalKind::Object { .. },
            }) if addressed || matches!(ty, CType::Array(..)) => {
                if matches!(self.peek_text(), "," | "}") {
                    Ok(Symbol::Data(link.clone()))
                } else {
                    Err(self.refuse(self.here(), "pointer initializers other than an address"))
                }
            }
            _ => Err(self.refuse(
                name,
                "pointer initializers other than an array, &object or string",
            )),
        }
    }

    fn constant_expression(&mut self) -> Result<i64, Error> {
        let at = self.here();
        let operand = self.conditional()?;
        let (expr, _) = self.value(operand, at)?;
        expr.as_const()
            .ok_or_else(|| self.refuse(at, "a non-constant initializer"))
    }

    fn constant_expression_of(&mut self, kind: IntKind) -> Result<i64, Error> {
        let at = self.here();
        let operand = self.conditional()?;
        let (expr, ty) = self.value(operand, at)?;
        let expr = self.convert(expr, &ty, &int(kind), at)?;
        expr.as_const()
            .ok_or_else(|| self.refuse(at, "a non-constant initializer"))
    }

    // ---- functions and statements ------------------------------------------------------

    fn function_definition(
        &mut self,
        name: Token<'a>,
        function: FuncType,
        params: Params<'a>,
        specifiers: &Specifiers,
    ) -> Result<(), Error> {
        if function.variadic {
            return Err(self.refuse(name, "definitions of variadic functions"));
        }
        self.declare_function(name, &function, specifiers, true)?;
        let link = self
            .globals
            .get(name.text)
            .map(|g| g.link.clone())
            .unwrap_or_default();
        let mut state = FnState {
            name: name.text,
            ret: function.ret.clone(),
            scopes: vec![Vec::new()],
            locals: Vec::new(),
            labels: HashMap::new(),
            label_defined: Vec::new(),
            label_first_use: Vec::new(),
            callees: BTreeSet::new(),
            symbols: BTreeSet::new(),
            loops: 0,
            switches: 0,
            uses_stack: false,
        };
        for (param, ty) in &params {
            let param =
                param.ok_or_else(|| self.invalid(name, "unnamed parameter in a definition"))?;
            let id = state.locals.len() as LocalId;
            state.locals.push(ty.vtype());
            state.scopes[0].push((param, id, ty.clone()));
        }
        self.func = Some(state);
        self.expect("{")?;
        let mut body = Vec::new();
        while !self.eat("}") {
            self.block_item(&mut body, true)?;
        }
        let state = self
            .func
            .take()
            .ok_or_else(|| Error::general(ErrorKind::Invalid, "function state lost"))?;
        if let Some(index) = state.label_defined.iter().position(|d| !d) {
            let at = state.label_first_use[index];
            self.func = Some(state);
            return Err(self.invalid(at, "goto to a label that is not defined"));
        }
        let signature = self.signature(&function);
        if self.bodies == Bodies::Drop {
            body = Vec::new();
        }
        self.unit.functions.push(Function {
            name: link,
            c_name: name.text.to_owned(),
            external: specifiers.storage != Storage::Static,
            signature,
            locals: state.locals,
            body,
            labels: state.label_defined.len() as u32,
            origin: self.origin(name),
            callees: state.callees.into_iter().collect(),
            symbols: state.symbols.into_iter().collect(),
            uses_stack: state.uses_stack,
        });
        Ok(())
    }

    fn state(&mut self) -> Result<&mut FnState<'a>, Error> {
        let at = self.here();
        match self.func.as_mut() {
            Some(state) => Ok(state),
            None => Err(Error::at(
                ErrorKind::Unsupported,
                "?",
                at.line,
                "code outside a function",
            )),
        }
    }

    fn new_local(&mut self, name: &'a str, ty: CType) -> Result<LocalId, Error> {
        let state = self.state()?;
        let id = state.locals.len() as LocalId;
        state.locals.push(ty.vtype());
        if let Some(scope) = state.scopes.last_mut() {
            scope.push((name, id, ty));
        }
        Ok(id)
    }

    fn push_scope(&mut self) -> Result<(), Error> {
        self.state()?.scopes.push(Vec::new());
        Ok(())
    }

    fn pop_scope(&mut self) -> Result<(), Error> {
        self.state()?.scopes.pop();
        Ok(())
    }

    fn block_item(&mut self, out: &mut Vec<Stmt>, top: bool) -> Result<(), Error> {
        if self.starts_type() {
            self.local_declaration(out)
        } else {
            self.statement(out, top)
        }
    }

    fn local_declaration(&mut self, out: &mut Vec<Stmt>) -> Result<(), Error> {
        let at = self.here();
        let specifiers = self.specifiers()?;
        if specifiers.storage != Storage::None {
            return Err(self.refuse(at, "storage class on a local declaration"));
        }
        loop {
            let declarator = self.declarator(specifiers.ty.clone(), false)?;
            let name = declarator
                .name
                .ok_or_else(|| self.invalid(at, "declaration without a name"))?;
            if !matches!(declarator.ty, CType::Int(_) | CType::Pointer(_)) {
                return Err(self.refuse(name, "local variables that are not integers or pointers"));
            }
            let id = self.new_local(name.text, declarator.ty.clone())?;
            let init = if self.eat("=") {
                let at = self.here();
                let operand = self.assignment()?;
                let (value, ty) = self.value(operand, at)?;
                Some(self.convert(value, &ty, &declarator.ty, at)?)
            } else {
                None
            };
            out.push(Stmt::Local(id, init));
            if !self.eat(",") {
                break;
            }
        }
        self.expect(";")?;
        Ok(())
    }

    fn sub_statement(&mut self) -> Result<Vec<Stmt>, Error> {
        let mut out = Vec::new();
        self.push_scope()?;
        self.statement(&mut out, false)?;
        self.pop_scope()?;
        Ok(out)
    }

    fn condition(&mut self) -> Result<Expr, Error> {
        self.expect("(")?;
        let at = self.here();
        let operand = self.expression()?;
        let (expr, ty) = self.value(operand, at)?;
        if !matches!(ty, CType::Int(_)) && !ty.is_pointer_like() {
            return Err(self.invalid(at, "condition is not a scalar"));
        }
        self.expect(")")?;
        Ok(expr)
    }

    fn label_id(&mut self, name: Token<'a>) -> Result<LabelId, Error> {
        let state = self.state()?;
        if let Some(id) = state.labels.get(name.text) {
            return Ok(*id);
        }
        let id = state.label_defined.len() as LabelId;
        state.labels.insert(name.text, id);
        state.label_defined.push(false);
        state.label_first_use.push(name);
        Ok(id)
    }

    fn statement(&mut self, out: &mut Vec<Stmt>, top: bool) -> Result<(), Error> {
        let token = self.here();
        if token.kind == TokenKind::Ident
            && self.peek_at(1) == ":"
            && !matches!(token.text, "default" | "case")
        {
            if !top {
                return Err(self.refuse(token, "a label inside a nested statement"));
            }
            self.pos += 2;
            let id = self.label_id(token)?;
            let state = self.state()?;
            if state.label_defined[id as usize] {
                return Err(self.invalid(token, format!("label {} defined twice", token.text)));
            }
            state.label_defined[id as usize] = true;
            out.push(Stmt::Label(id));
            return self.statement(out, top);
        }
        if token.kind == TokenKind::Str {
            return self.expression_statement(out);
        }
        match token.text {
            "{" => {
                self.pos += 1;
                self.push_scope()?;
                let mut body = Vec::new();
                while !self.eat("}") {
                    self.block_item(&mut body, false)?;
                }
                self.pop_scope()?;
                out.push(Stmt::Block(body));
            }
            ";" => self.pos += 1,
            "if" => {
                self.pos += 1;
                let cond = self.condition()?;
                let then = self.sub_statement()?;
                let otherwise = if self.eat("else") {
                    self.sub_statement()?
                } else {
                    Vec::new()
                };
                out.push(Stmt::If(cond, then, otherwise));
            }
            "while" => {
                self.pos += 1;
                let cond = self.condition()?;
                self.state()?.loops += 1;
                let body = self.sub_statement()?;
                self.state()?.loops -= 1;
                out.push(Stmt::While(cond, body));
            }
            "do" => {
                self.pos += 1;
                self.state()?.loops += 1;
                let body = self.sub_statement()?;
                self.state()?.loops -= 1;
                self.expect("while")?;
                let cond = self.condition()?;
                self.expect(";")?;
                out.push(Stmt::DoWhile(body, cond));
            }
            "for" => self.for_statement(out)?,
            "return" => {
                self.pos += 1;
                let value = self.return_value(token)?;
                out.push(Stmt::Return(value));
            }
            "goto" => {
                self.pos += 1;
                let name = self.ident()?;
                self.expect(";")?;
                let id = self.label_id(name)?;
                out.push(Stmt::Goto(id));
            }
            "break" | "continue" => {
                self.pos += 1;
                self.expect(";")?;
                let state = self.state()?;
                let targets = if token.text == "break" {
                    state.loops + state.switches
                } else {
                    state.loops
                };
                if targets == 0 {
                    return Err(self.invalid(token, format!("{} outside a loop", token.text)));
                }
                out.push(if token.text == "break" {
                    Stmt::Break
                } else {
                    Stmt::Continue
                });
            }
            "__attribute__" => {
                let attributes = self.attributes()?;
                match attributes.as_slice() {
                    [("musttail", _)] => {}
                    _ => return Err(self.refuse(token, "statement attributes other than musttail")),
                }
                let at = self.expect("return")?;
                let Some(value) = self.return_value(at)? else {
                    return Err(self.invalid(at, "musttail return without a call"));
                };
                match value.kind {
                    ExprKind::Call(call) if !call.varargs.is_empty() => {
                        return Err(self.refuse(at, "musttail calls of variadic functions"));
                    }
                    ExprKind::Call(call) => out.push(Stmt::TailCall(*call)),
                    _ => {
                        return Err(
                            self.invalid(at, "musttail return of something other than a call")
                        );
                    }
                }
            }
            "switch" => self.switch_statement(out)?,
            "case" | "default" => {
                return Err(self.refuse(
                    token,
                    format!(
                        "a {} label outside the top level of a switch body",
                        token.text
                    ),
                ));
            }
            "asm" | "__asm__" => {
                return Err(self.refuse(token, format!("{} statements", token.text)));
            }
            _ => self.expression_statement(out)?,
        }
        Ok(())
    }

    /// Parses a `switch` whose `case` and `default` labels are all at the top level of its
    /// body, and whose case values lie within [`SWITCH_SPAN`] of each other, so that one
    /// `br_table` dispatches it.
    fn switch_statement(&mut self, out: &mut Vec<Stmt>) -> Result<(), Error> {
        let at = self.expect("switch")?;
        let value_at = self.here();
        let value = self.condition()?;
        let kind = match value.ty {
            VType::Int(kind) => kind.promote(),
            _ => return Err(self.invalid(value_at, "switch on something that is not an integer")),
        };
        let value = convert_int(value, kind);
        self.expect("{")?;
        self.push_scope()?;
        self.state()?.switches += 1;
        let mut cases: Vec<(i64, usize)> = Vec::new();
        let mut default = None;
        let mut arms: Vec<Vec<Stmt>> = Vec::new();
        while !self.eat("}") {
            let token = self.here();
            if token.text == "case" && token.kind == TokenKind::Ident {
                self.pos += 1;
                let case = self.constant_expression_of(kind)?;
                self.expect(":")?;
                if cases.iter().any(|(v, _)| *v == case) {
                    return Err(self.invalid(token, "duplicate case value"));
                }
                cases.push((case, arms.len()));
                arms.push(Vec::new());
            } else if token.text == "default" && self.peek_at(1) == ":" {
                self.pos += 2;
                if default.is_some() {
                    return Err(self.invalid(token, "two default labels"));
                }
                default = Some(arms.len());
                arms.push(Vec::new());
            } else {
                let Some(arm) = arms.last_mut() else {
                    return Err(self.refuse(token, "statements before the first case label"));
                };
                let mut stmts = std::mem::take(arm);
                self.block_item(&mut stmts, false)?;
                if let Some(arm) = arms.last_mut() {
                    *arm = stmts;
                }
            }
        }
        self.state()?.switches -= 1;
        self.pop_scope()?;
        let switch = Switch {
            value,
            cases,
            default,
            arms,
        };
        if switch.range().1 >= SWITCH_SPAN {
            return Err(self.refuse(
                at,
                format!("a switch whose case values span {SWITCH_SPAN} or more"),
            ));
        }
        out.push(Stmt::Switch(Box::new(switch)));
        Ok(())
    }

    fn expression_statement(&mut self, out: &mut Vec<Stmt>) -> Result<(), Error> {
        let at = self.here();
        let operand = self.expression()?;
        let expr = match operand {
            Operand::Value(e, _) => e,
            other => self.value(other, at)?.0,
        };
        self.expect(";")?;
        out.push(Stmt::Expr(expr));
        Ok(())
    }

    fn return_value(&mut self, at: Token<'a>) -> Result<Option<Expr>, Error> {
        if self.eat(";") {
            if self.state()?.ret != CType::Void {
                return Err(
                    self.invalid(at, "return without a value in a function returning a value")
                );
            }
            return Ok(None);
        }
        let value_at = self.here();
        let operand = self.expression()?;
        let (value, ty) = self.value(operand, value_at)?;
        self.expect(";")?;
        let ret = self.state()?.ret.clone();
        if ret == CType::Void {
            if ty != CType::Void {
                return Err(self.invalid(at, "return with a value in a void function"));
            }
            return Ok(Some(value));
        }
        Ok(Some(self.convert(value, &ty, &ret, value_at)?))
    }

    fn for_statement(&mut self, out: &mut Vec<Stmt>) -> Result<(), Error> {
        self.expect("for")?;
        self.expect("(")?;
        self.push_scope()?;
        let mut init = Vec::new();
        if self.starts_type() {
            self.local_declaration(&mut init)?;
        } else if !self.eat(";") {
            self.expression_statement(&mut init)?;
        }
        let cond = if self.peek_text() == ";" {
            None
        } else {
            let at = self.here();
            let operand = self.expression()?;
            Some(self.value(operand, at)?.0)
        };
        self.expect(";")?;
        let step = if self.peek_text() == ")" {
            None
        } else {
            let at = self.here();
            let operand = self.expression()?;
            Some(self.value(operand, at)?.0)
        };
        self.expect(")")?;
        self.state()?.loops += 1;
        let body = self.sub_statement()?;
        self.state()?.loops -= 1;
        self.pop_scope()?;
        out.push(Stmt::For {
            init,
            cond,
            step,
            body,
        });
        Ok(())
    }

    // ---- expressions -------------------------------------------------------------------

    fn expression(&mut self) -> Result<Operand<'a>, Error> {
        let operand = self.assignment()?;
        if self.peek_text() == "," {
            return Err(self.refuse(self.here(), "the comma operator"));
        }
        Ok(operand)
    }

    fn assignment(&mut self) -> Result<Operand<'a>, Error> {
        let at = self.here();
        let lhs = self.conditional()?;
        let op_token = self.here();
        let op = match op_token.text {
            "=" => None,
            "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>=" => {
                arith_op(&op_token.text[..op_token.text.len() - 1])
            }
            _ => return Ok(lhs),
        };
        if op_token.kind != TokenKind::Punct {
            return Ok(lhs);
        }
        self.pos += 1;
        let rhs_at = self.here();
        let rhs = self.assignment()?;
        let (place, place_ty) = self.place(lhs, at)?;
        let (value, value_ty) = self.value(rhs, rhs_at)?;
        let Some(op) = op else {
            let value = self.convert(value, &value_ty, &place_ty, rhs_at)?;
            let ty = place.ty();
            return Ok(Operand::Value(
                Expr::new(ExprKind::Assign(Box::new(place), Box::new(value)), ty),
                place_ty,
            ));
        };
        self.update(place, place_ty, op, value, value_ty, false, op_token)
    }

    #[allow(clippy::too_many_arguments)]
    fn update(
        &mut self,
        place: Place,
        place_ty: CType,
        op: BinOp,
        rhs: Expr,
        rhs_ty: CType,
        yields_old: bool,
        at: Token<'a>,
    ) -> Result<Operand<'a>, Error> {
        let (Some(target), Some(source)) = (place_ty.int(), rhs_ty.int()) else {
            return Err(self.refuse(at, "compound assignment of a pointer"));
        };
        let (op_ty, rhs) = if matches!(op, BinOp::Shl | BinOp::Shr) {
            (target.promote(), convert_int(rhs, source.promote()))
        } else {
            let common = IntKind::common(target, source);
            (common, convert_int(rhs, common))
        };
        let ty = place.ty();
        let update = Update {
            place,
            op,
            op_ty,
            rhs,
            yields_old,
        };
        Ok(Operand::Value(
            Expr::new(ExprKind::Update(Box::new(update)), ty),
            place_ty,
        ))
    }

    fn place(&self, operand: Operand<'a>, at: Token<'a>) -> Result<(Place, CType), Error> {
        match operand {
            Operand::Local(id, ty) => Ok((Place::Local(id, ty.vtype()), ty)),
            Operand::Memory(address, ty) if matches!(ty, CType::Int(_) | CType::Pointer(_)) => {
                let vtype = ty.vtype();
                Ok((Place::Memory(address, vtype), ty))
            }
            Operand::Memory(..) => Err(self.refuse(at, "assignment of an array or struct")),
            Operand::Value(..) | Operand::Function(_) | Operand::PopCount => {
                Err(self.invalid(at, "assignment to something that is not an lvalue"))
            }
        }
    }

    fn conditional(&mut self) -> Result<Operand<'a>, Error> {
        let at = self.here();
        let cond = self.binary(1)?;
        if !self.eat("?") {
            return Ok(cond);
        }
        let (cond, _) = self.value(cond, at)?;
        let then_at = self.here();
        let then = self.expression()?;
        self.expect(":")?;
        let else_at = self.here();
        let otherwise = self.conditional()?;
        let (then, then_ty) = self.value(then, then_at)?;
        let (otherwise, else_ty) = self.value(otherwise, else_at)?;
        let (Some(a), Some(b)) = (then_ty.int(), else_ty.int()) else {
            return Err(self.refuse(at, "conditional expression of non-integer type"));
        };
        let common = IntKind::common(a, b);
        let then = convert_int(then, common);
        let otherwise = convert_int(otherwise, common);
        let expr = match cond.as_const() {
            Some(0) => otherwise,
            Some(_) => then,
            None => Expr::new(
                ExprKind::Cond(Box::new(cond), Box::new(then), Box::new(otherwise)),
                VType::Int(common),
            ),
        };
        Ok(Operand::Value(expr, int(common)))
    }

    fn binary(&mut self, min_precedence: u8) -> Result<Operand<'a>, Error> {
        let at = self.here();
        let mut lhs = self.cast()?;
        loop {
            let token = self.here();
            if token.kind != TokenKind::Punct {
                break;
            }
            let Some((precedence, op)) = binop_info(token.text) else {
                break;
            };
            if precedence < min_precedence {
                break;
            }
            self.pos += 1;
            let rhs_at = self.here();
            let rhs = self.binary(precedence + 1)?;
            let (a, a_ty) = self.value(lhs, at)?;
            let (b, b_ty) = self.value(rhs, rhs_at)?;
            let (expr, ty) = self.binary_operation(op, a, a_ty, b, b_ty, token)?;
            lhs = Operand::Value(expr, ty);
        }
        Ok(lhs)
    }

    fn binary_operation(
        &self,
        op: &str,
        a: Expr,
        a_ty: CType,
        b: Expr,
        b_ty: CType,
        at: Token<'a>,
    ) -> Result<(Expr, CType), Error> {
        let scalar = |t: &CType| matches!(t, CType::Int(_)) || t.is_pointer_like();
        if op == "&&" || op == "||" {
            if !scalar(&a_ty) || !scalar(&b_ty) {
                return Err(self.invalid(at, format!("operand of {op} is not a scalar")));
            }
            let is_and = op == "&&";
            let expr = match (a.as_const(), is_and) {
                (Some(0), true) => Expr::constant(0, IntKind::I32),
                (Some(0), false) | (Some(_), true) => truth(b),
                (Some(_), false) => Expr::constant(1, IntKind::I32),
                (None, _) => {
                    let kind = if is_and {
                        ExprKind::LogicalAnd(Box::new(a), Box::new(b))
                    } else {
                        ExprKind::LogicalOr(Box::new(a), Box::new(b))
                    };
                    Expr::new(kind, VType::Int(IntKind::I32))
                }
            };
            return Ok((expr, int(IntKind::I32)));
        }
        if let Some(cmp) = compare_op(op) {
            return match (a_ty.int(), b_ty.int()) {
                (Some(x), Some(y)) => {
                    let common = IntKind::common(x, y);
                    Ok((
                        compare(cmp, convert_int(a, common), convert_int(b, common)),
                        int(IntKind::I32),
                    ))
                }
                (None, None) if a_ty.is_pointer_like() && b_ty.is_pointer_like() => {
                    Ok((compare(cmp, a, b), int(IntKind::I32)))
                }
                (None, Some(_)) if a_ty.is_pointer_like() && b.as_const() == Some(0) => {
                    Ok((compare(cmp, a, zero_of(VType::Ptr)), int(IntKind::I32)))
                }
                (Some(_), None) if b_ty.is_pointer_like() && a.as_const() == Some(0) => {
                    Ok((compare(cmp, zero_of(VType::Ptr), b), int(IntKind::I32)))
                }
                _ => Err(self.refuse(
                    at,
                    format!("comparison of a pointer with an integer ({op})"),
                )),
            };
        }
        let Some(binop) = arith_op(op) else {
            return Err(self.invalid(at, format!("operator {op}")));
        };
        match (a_ty.int(), b_ty.int()) {
            (Some(x), Some(y)) => {
                if matches!(binop, BinOp::Shl | BinOp::Shr) {
                    let kind = x.promote();
                    let expr = binary(
                        binop,
                        convert_int(a, kind),
                        convert_int(b, y.promote()),
                        VType::Int(kind),
                    );
                    return Ok((expr, int(kind)));
                }
                let common = IntKind::common(x, y);
                Ok((
                    binary(
                        binop,
                        convert_int(a, common),
                        convert_int(b, common),
                        VType::Int(common),
                    ),
                    int(common),
                ))
            }
            (None, Some(_)) if matches!(binop, BinOp::Add | BinOp::Sub) => {
                let CType::Pointer(target) = &a_ty else {
                    return Err(self.refuse(at, "arithmetic on this pointer"));
                };
                let (size, _) = size_align(target, &self.structs).ok_or_else(|| {
                    self.invalid(at, "arithmetic on a pointer to an incomplete type")
                })?;
                let index = if binop == BinOp::Sub {
                    Expr::new(ExprKind::Neg(Box::new(b)), b_ty.vtype())
                } else {
                    b
                };
                let address = index_address(Address { base: a, offset: 0 }, index, size);
                Ok((pointer_of(address), a_ty))
            }
            _ => Err(self.refuse(at, format!("operator {op} on pointers"))),
        }
    }

    fn cast(&mut self) -> Result<Operand<'a>, Error> {
        if self.peek_text() == "(" {
            let saved = self.pos;
            self.pos += 1;
            if self.starts_type() {
                let at = self.here();
                let ty = self.type_name()?;
                self.expect(")")?;
                if self.peek_text() == "{" {
                    return Err(self.refuse(at, "compound literals"));
                }
                let operand_at = self.here();
                let operand = self.cast()?;
                let (value, from) = self.value(operand, operand_at)?;
                let value = self.convert(value, &from, &ty, at)?;
                return Ok(Operand::Value(value, ty));
            }
            self.pos = saved;
        }
        self.unary()
    }

    fn unary(&mut self) -> Result<Operand<'a>, Error> {
        let token = self.here();
        if token.kind != TokenKind::Punct && token.text != "sizeof" {
            return self.postfix();
        }
        match token.text {
            "-" | "+" | "~" | "!" => {
                self.pos += 1;
                let operand_at = self.here();
                let operand = self.cast()?;
                let (value, ty) = self.value(operand, operand_at)?;
                if token.text == "!" {
                    if !matches!(ty, CType::Int(_)) && !ty.is_pointer_like() {
                        return Err(self.invalid(token, "! of a non-scalar"));
                    }
                    let expr = match value.as_const() {
                        Some(v) => Expr::constant(i64::from(v == 0), IntKind::I32),
                        None => Expr::new(ExprKind::Not(Box::new(value)), VType::Int(IntKind::I32)),
                    };
                    return Ok(Operand::Value(expr, int(IntKind::I32)));
                }
                let kind = ty
                    .int()
                    .ok_or_else(|| {
                        self.refuse(token, format!("unary {} of a pointer", token.text))
                    })?
                    .promote();
                let value = convert_int(value, kind);
                let expr = match (token.text, value.as_const()) {
                    ("+", _) => value,
                    ("-", Some(v)) => Expr::constant(v.wrapping_neg(), kind),
                    ("~", Some(v)) => Expr::constant(!v, kind),
                    ("-", None) => Expr::new(ExprKind::Neg(Box::new(value)), VType::Int(kind)),
                    _ => Expr::new(ExprKind::BitNot(Box::new(value)), VType::Int(kind)),
                };
                Ok(Operand::Value(expr, int(kind)))
            }
            "&" => {
                self.pos += 1;
                let operand = self.cast()?;
                match operand {
                    Operand::Memory(address, ty) => {
                        Ok(Operand::Value(pointer_of(address), ptr(ty)))
                    }
                    _ => Err(self.refuse(token, "address of something that is not in memory")),
                }
            }
            "*" => {
                self.pos += 1;
                let operand_at = self.here();
                let operand = self.cast()?;
                let (value, ty) = self.value(operand, operand_at)?;
                match ty {
                    CType::Pointer(target)
                        if !matches!(*target, CType::Void | CType::Function(_)) =>
                    {
                        Ok(Operand::Memory(
                            Address {
                                base: value,
                                offset: 0,
                            },
                            *target,
                        ))
                    }
                    _ => Err(self.refuse(token, "dereference of this type")),
                }
            }
            "++" | "--" => {
                self.pos += 1;
                let operand_at = self.here();
                let operand = self.unary()?;
                self.increment(operand, token, operand_at, false)
            }
            "sizeof" => {
                self.pos += 1;
                let ty = if self.peek_text() == "(" && {
                    let saved = self.pos;
                    self.pos += 1;
                    let is_type = self.starts_type();
                    self.pos = saved;
                    is_type
                } {
                    self.pos += 1;
                    let ty = self.type_name()?;
                    self.expect(")")?;
                    ty
                } else {
                    match self.unary()? {
                        Operand::Value(_, ty) | Operand::Local(_, ty) | Operand::Memory(_, ty) => {
                            ty
                        }
                        Operand::Function(_) | Operand::PopCount => {
                            return Err(self.invalid(token, "sizeof of a function"));
                        }
                    }
                };
                let (size, _) = size_align(&ty, &self.structs)
                    .ok_or_else(|| self.invalid(token, "sizeof of an incomplete type"))?;
                Ok(Operand::Value(
                    Expr::constant(i64::from(size), IntKind::U32),
                    int(IntKind::U32),
                ))
            }
            _ => self.postfix(),
        }
    }

    fn increment(
        &mut self,
        operand: Operand<'a>,
        token: Token<'a>,
        at: Token<'a>,
        postfix: bool,
    ) -> Result<Operand<'a>, Error> {
        let (place, ty) = self.place(operand, at)?;
        let op = if token.text == "++" {
            BinOp::Add
        } else {
            BinOp::Sub
        };
        self.update(
            place,
            ty,
            op,
            Expr::constant(1, IntKind::I32),
            int(IntKind::I32),
            postfix,
            token,
        )
    }

    fn postfix(&mut self) -> Result<Operand<'a>, Error> {
        let at = self.here();
        let mut operand = self.primary()?;
        loop {
            let token = self.here();
            if token.kind != TokenKind::Punct {
                break;
            }
            operand = match token.text {
                "[" => {
                    self.pos += 1;
                    let index_at = self.here();
                    let index = self.expression()?;
                    self.expect("]")?;
                    let (index, index_ty) = self.value(index, index_at)?;
                    if index_ty.int().is_none() {
                        return Err(self.refuse(index_at, "an index that is not an integer"));
                    }
                    let (address, element) = match operand {
                        Operand::Memory(address, CType::Array(element, _)) => (address, *element),
                        other => match self.value(other, at)? {
                            (base, CType::Pointer(element)) => {
                                (Address { base, offset: 0 }, *element)
                            }
                            _ => {
                                return Err(self.invalid(
                                    token,
                                    "subscript of something that is not an array or pointer",
                                ));
                            }
                        },
                    };
                    let (size, _) = size_align(&element, &self.structs)
                        .ok_or_else(|| self.invalid(token, "subscript of an incomplete type"))?;
                    Operand::Memory(index_address(address, index, size), element)
                }
                "(" => {
                    self.pos += 1;
                    self.call(operand, at)?
                }
                "->" | "." => {
                    self.pos += 1;
                    let member = self.ident()?;
                    let (address, id) = match (token.text, operand) {
                        ("->", other) => match self.value(other, at)? {
                            (base, CType::Pointer(target)) => match *target {
                                CType::Struct(id) => (Address { base, offset: 0 }, id),
                                _ => {
                                    return Err(self.invalid(
                                        token,
                                        "-> on a pointer to something that is not a struct",
                                    ));
                                }
                            },
                            _ => {
                                return Err(
                                    self.invalid(token, "-> on something that is not a pointer")
                                );
                            }
                        },
                        (_, Operand::Memory(address, CType::Struct(id))) => (address, id),
                        _ => {
                            return Err(
                                self.refuse(token, ". on something that is not a struct in memory")
                            );
                        }
                    };
                    let field = self
                        .structs
                        .get(id.0 as usize)
                        .and_then(|s| s.fields.as_ref())
                        .and_then(|fields| fields.iter().find(|f| f.name == member.text))
                        .cloned()
                        .ok_or_else(|| {
                            self.invalid(member, format!("no member {}", member.text))
                        })?;
                    let address = Address {
                        base: address.base,
                        offset: address.offset + i64::from(field.offset),
                    };
                    Operand::Memory(address, field.ty)
                }
                "++" | "--" => {
                    self.pos += 1;
                    self.increment(operand, token, at, true)?
                }
                _ => break,
            };
        }
        Ok(operand)
    }

    fn call(&mut self, callee: Operand<'a>, at: Token<'a>) -> Result<Operand<'a>, Error> {
        let mut args = Vec::new();
        if !self.eat(")") {
            loop {
                let arg_at = self.here();
                let arg = self.assignment()?;
                args.push((self.value(arg, arg_at)?, arg_at));
                if self.eat(")") {
                    break;
                }
                self.expect(",")?;
            }
        }
        let name = match callee {
            Operand::Function(name) => name,
            Operand::PopCount => {
                let [((value, ty), arg_at)] = <[_; 1]>::try_from(args)
                    .map_err(|_| self.invalid(at, "__builtin_popcount takes one argument"))?;
                let value = self.convert(value, &ty, &int(IntKind::U32), arg_at)?;
                let expr = match value.as_const() {
                    Some(v) => Expr::constant(i64::from((v as u32).count_ones()), IntKind::I32),
                    None => Expr::new(
                        ExprKind::PopCount(Box::new(value)),
                        VType::Int(IntKind::I32),
                    ),
                };
                return Ok(Operand::Value(expr, int(IntKind::I32)));
            }
            _ => return Err(self.refuse(at, "calls through pointers")),
        };
        let global = self
            .globals
            .get(name)
            .cloned()
            .ok_or_else(|| self.invalid(at, format!("{name} is not declared")))?;
        let link = global.link.clone();
        let (CType::Function(function), GlobalKind::Function { noreturn, .. }) =
            (&global.ty, &global.kind)
        else {
            return Err(self.invalid(at, format!("{link} is not a function")));
        };
        let fixed = function.params.len();
        if args.len() < fixed || (args.len() > fixed && !function.variadic) {
            return Err(self.invalid(
                at,
                format!("{link} takes {fixed} arguments, got {}", args.len()),
            ));
        }
        let mut converted = Vec::with_capacity(fixed);
        let mut varargs = Vec::new();
        for (index, ((value, ty), arg_at)) in args.into_iter().enumerate() {
            match function.params.get(index) {
                Some(param) => converted.push(self.convert(value, &ty, param, arg_at)?),
                None => varargs.push(match ty {
                    CType::Int(kind) => convert_int(value, kind.promote()),
                    _ if ty.is_pointer_like() => value,
                    _ => return Err(self.refuse(arg_at, "a variadic argument of this type")),
                }),
            }
        }
        self.note_function_use(name, at)?;
        let state = self.state()?;
        state.callees.insert(link.clone());
        state.uses_stack |= function.variadic;
        let call = Call {
            callee: link,
            args: converted,
            varargs,
            noreturn: *noreturn,
        };
        Ok(Operand::Value(
            Expr::new(ExprKind::Call(Box::new(call)), function.ret.vtype()),
            function.ret.clone(),
        ))
    }

    fn primary(&mut self) -> Result<Operand<'a>, Error> {
        let token = self.next()?;
        match token.kind {
            TokenKind::Number => {
                let (value, kind) = parse_number(token.text)
                    .ok_or_else(|| self.refuse(token, format!("number {}", token.text)))?;
                Ok(Operand::Value(Expr::constant(value, kind), int(kind)))
            }
            TokenKind::Char => {
                let body = &token.text[1..token.text.len() - 1];
                match unescape(body).as_deref() {
                    Some([byte]) => Ok(Operand::Value(
                        Expr::constant(i64::from(*byte as i8), IntKind::I32),
                        int(IntKind::I32),
                    )),
                    _ => Err(self.refuse(token, "character constant")),
                }
            }
            TokenKind::Str => {
                let mut bytes = unescape(&token.text[1..token.text.len() - 1])
                    .ok_or_else(|| self.refuse(token, "string escape"))?;
                while let Some(next) = self.peek().filter(|t| t.kind == TokenKind::Str) {
                    self.pos += 1;
                    bytes.extend(
                        unescape(&next.text[1..next.text.len() - 1])
                            .ok_or_else(|| self.refuse(next, "string escape"))?,
                    );
                }
                let length = u32::try_from(bytes.len() + 1)
                    .map_err(|_| self.invalid(token, "string too long"))?;
                let id = match self.string_ids.get(&bytes) {
                    Some(id) => *id,
                    None => {
                        let id = self.unit.strings.len() as u32;
                        self.string_ids.insert(bytes.clone(), id);
                        self.unit.strings.push(bytes);
                        id
                    }
                };
                if let Ok(state) = self.state() {
                    state.symbols.insert(Symbol::Str(id));
                }
                let base = Expr::new(ExprKind::Symbol(Symbol::Str(id)), VType::Ptr);
                Ok(Operand::Memory(
                    Address { base, offset: 0 },
                    CType::Array(Box::new(int(IntKind::I8)), Some(length)),
                ))
            }
            TokenKind::Punct if token.text == "(" => {
                let operand = self.expression()?;
                self.expect(")")?;
                Ok(operand)
            }
            TokenKind::Ident => self.identifier(token),
            TokenKind::Punct => Err(self.invalid(token, format!("unexpected {:?}", token.text))),
        }
    }

    fn identifier(&mut self, token: Token<'a>) -> Result<Operand<'a>, Error> {
        if let Some(state) = &self.func {
            for scope in state.scopes.iter().rev() {
                if let Some((_, id, ty)) = scope.iter().rev().find(|(n, _, _)| *n == token.text) {
                    return Ok(Operand::Local(*id, ty.clone()));
                }
            }
        }
        if let Some(value) = self.enum_constants.get(token.text) {
            return Ok(Operand::Value(
                Expr::constant(*value, IntKind::I32),
                int(IntKind::I32),
            ));
        }
        match self.globals.get(token.text).cloned() {
            Some(Global {
                kind: GlobalKind::Function { .. },
                ..
            }) => Ok(Operand::Function(token.text)),
            Some(Global {
                link,
                ty,
                kind: GlobalKind::Object { .. },
            }) => {
                let symbol = Symbol::Data(link);
                if let Ok(state) = self.state() {
                    state.symbols.insert(symbol.clone());
                }
                let base = Expr::new(ExprKind::Symbol(symbol), VType::Ptr);
                Ok(Operand::Memory(Address { base, offset: 0 }, ty))
            }
            None if token.text == POPCOUNT => Ok(Operand::PopCount),
            None if matches!(
                token.text,
                "sizeof" | "if" | "else" | "while" | "for" | "do" | "return" | "goto"
            ) =>
            {
                Err(self.invalid(token, format!("unexpected {}", token.text)))
            }
            None => Err(self.invalid(token, format!("{} is not declared", token.text))),
        }
    }

    /// Converts an operand to an rvalue: loads lvalues, decays arrays.
    fn value(&self, operand: Operand<'a>, at: Token<'a>) -> Result<(Expr, CType), Error> {
        match operand {
            Operand::Value(expr, ty) => Ok((expr, ty)),
            Operand::Local(id, ty) => Ok((Expr::new(ExprKind::Local(id), ty.vtype()), ty)),
            Operand::Memory(address, ty) => match ty {
                CType::Int(_) | CType::Pointer(_) => {
                    let vtype = ty.vtype();
                    Ok((Expr::new(ExprKind::Load(Box::new(address)), vtype), ty))
                }
                CType::Array(element, _) => Ok((pointer_of(address), CType::Pointer(element))),
                CType::Struct(_) | CType::Void | CType::Function(_) => {
                    Err(self.refuse(at, "struct or void values"))
                }
            },
            Operand::Function(_) | Operand::PopCount => {
                Err(self.refuse(at, "function addresses in expressions"))
            }
        }
    }

    /// Converts a value as by assignment to `to`.
    fn convert(&self, value: Expr, from: &CType, to: &CType, at: Token<'a>) -> Result<Expr, Error> {
        match (from, to) {
            (_, CType::Void) => Ok(Expr::new(ExprKind::Discard(Box::new(value)), VType::Void)),
            (CType::Int(_), CType::Int(kind)) => Ok(convert_int(value, *kind)),
            (CType::Int(_), CType::Pointer(_)) if value.as_const() == Some(0) => {
                Ok(Expr::new(ExprKind::Const(0), VType::Ptr))
            }
            (CType::Pointer(_), CType::Pointer(_)) => Ok(value),
            _ => Err(self.refuse(at, "conversion between these types")),
        }
    }
}

fn compatible_objects(a: &CType, b: &CType) -> bool {
    match (a, b) {
        (CType::Array(x, None), CType::Array(y, _))
        | (CType::Array(x, _), CType::Array(y, None)) => x == y,
        _ => a == b,
    }
}

fn write_bytes(bytes: &mut Vec<u8>, offset: u32, value: &[u8]) {
    let start = offset as usize;
    let end = start + value.len();
    if bytes.len() < end {
        bytes.resize(end, 0);
    }
    bytes[start..end].copy_from_slice(value);
}

/// Parses an integer constant and gives it its C type on wasm32.
pub(crate) fn parse_number(text: &str) -> Option<(i64, IntKind)> {
    let suffix_start = text.find(['u', 'U', 'l', 'L']).unwrap_or(text.len());
    let (digits, suffix) = text.split_at(suffix_start);
    let suffix = suffix.to_ascii_lowercase();
    let (unsigned, longs) = match suffix.as_str() {
        "" => (false, 0),
        "u" => (true, 0),
        "l" => (false, 1),
        "ul" | "lu" => (true, 1),
        "ll" => (false, 2),
        "ull" | "llu" => (true, 2),
        _ => return None,
    };
    let (radix, body) = if let Some(hex) = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        (16, hex)
    } else if digits.len() > 1 && digits.starts_with('0') {
        (8, &digits[1..])
    } else {
        (10, digits)
    };
    let value = u64::from_str_radix(body, radix).ok()?;
    let candidates: &[IntKind] = match (unsigned, longs, radix == 10) {
        (false, 0 | 1, true) => &[IntKind::I32, IntKind::I64],
        (false, 0 | 1, false) => &[IntKind::I32, IntKind::U32, IntKind::I64, IntKind::U64],
        (true, 0 | 1, _) => &[IntKind::U32, IntKind::U64],
        (false, _, true) => &[IntKind::I64],
        (false, _, false) => &[IntKind::I64, IntKind::U64],
        (true, _, _) => &[IntKind::U64],
    };
    let kind = candidates.iter().copied().find(|kind| {
        let max = match kind {
            IntKind::I32 => i32::MAX as u64,
            IntKind::U32 => u64::from(u32::MAX),
            IntKind::I64 => i64::MAX as u64,
            _ => u64::MAX,
        };
        value <= max
    })?;
    Some((kind.normalize(value as i64), kind))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::preprocess::preprocess;

    fn parse(source: &str) -> Result<Unit, Error> {
        let headers = BTreeMap::new();
        let pre = preprocess(&headers, "unit.c", source)?;
        parse_unit(&pre, 7, Bodies::Keep)
    }

    fn first_body(source: &str) -> Vec<Stmt> {
        parse(source).unwrap().functions.remove(0).body
    }

    #[test]
    fn numbers_get_their_c_types() {
        assert_eq!(parse_number("28"), Some((28, IntKind::I32)));
        assert_eq!(
            parse_number("0xFFFFFFFFu"),
            Some((0xFFFF_FFFF, IntKind::U32))
        );
        assert_eq!(
            parse_number("0xFFFFFFFF"),
            Some((0xFFFF_FFFF, IntKind::U32))
        );
        assert_eq!(
            parse_number("4294967295"),
            Some((0xFFFF_FFFF, IntKind::I64))
        );
        assert_eq!(
            parse_number("0x00FFFFFFFFFFFFFFull"),
            Some((0x00FF_FFFF_FFFF_FFFF, IntKind::U64))
        );
        assert_eq!(parse_number("12ll"), Some((12, IntKind::I64)));
        assert_eq!(parse_number("017"), Some((15, IntKind::I32)));
        assert_eq!(parse_number("1.5"), None);
        assert_eq!(parse_number("1q"), None);
    }

    #[test]
    fn folding_follows_c_rules() {
        assert_eq!(
            fold_binary(BinOp::Sub, 0, 1, IntKind::U32),
            Some(0xFFFF_FFFF)
        );
        assert_eq!(fold_binary(BinOp::Div, -7, 2, IntKind::I32), Some(-3));
        assert_eq!(fold_binary(BinOp::Rem, -7, 2, IntKind::I32), Some(-1));
        assert_eq!(fold_binary(BinOp::Div, 1, 0, IntKind::U32), None);
        assert_eq!(
            fold_binary(BinOp::Div, i64::from(i32::MIN), -1, IntKind::I32),
            None
        );
        assert_eq!(fold_binary(BinOp::Shl, 1, 32, IntKind::U32), None);
        assert_eq!(fold_binary(BinOp::Shr, -8, 1, IntKind::I32), Some(-4));
        assert_eq!(fold_binary(BinOp::Shr, -8, 60, IntKind::U64), Some(15));
        assert_eq!(
            fold_binary(BinOp::Div, -2, 3, IntKind::U64),
            Some(((u64::MAX - 1) / 3) as i64)
        );
    }

    #[test]
    fn mixed_signedness_compares_unsigned() {
        let body = first_body("int f(int a, unsigned b) { return a < b; }");

        let Stmt::Return(Some(expr)) = &body[0] else {
            panic!("{body:?}")
        };
        let ExprKind::Compare(CmpOp::Lt, a, b) = &expr.kind else {
            panic!("{expr:?}")
        };
        assert_eq!(a.ty, VType::Int(IntKind::U32));
        assert_eq!(b.ty, VType::Int(IntKind::U32));
    }

    #[test]
    fn struct_members_resolve_to_offsets() {
        let source = "struct s { unsigned char x; unsigned d[4]; long long w; };\n\
                      void f(struct s *p) { p->d[2] = p->x; p->w = 1; }";
        let body = first_body(source);

        let Stmt::Expr(Expr {
            kind: ExprKind::Assign(place, _),
            ..
        }) = &body[0]
        else {
            panic!()
        };
        let Place::Memory(address, VType::Int(IntKind::U32)) = &**place else {
            panic!("{place:?}")
        };
        assert_eq!(address.offset, 12);
        let Stmt::Expr(Expr {
            kind: ExprKind::Assign(place, value),
            ..
        }) = &body[1]
        else {
            panic!()
        };
        let Place::Memory(address, _) = &**place else {
            panic!()
        };
        assert_eq!(address.offset, 24);
        assert_eq!(value.as_const(), Some(1));
    }

    #[test]
    fn labels_and_gotos() {
        let body = first_body("void f(void) { L1: ; goto L2; L2: goto L1; }");

        assert_eq!(
            body,
            [Stmt::Label(0), Stmt::Goto(1), Stmt::Label(1), Stmt::Goto(0)]
        );
    }

    #[test]
    fn musttail_returns_become_tail_calls() {
        let source = "void g(int x); void f(void) { __attribute__((musttail)) return g(3); }";
        let unit = parse(source).unwrap();

        let Stmt::TailCall(call) = &unit.functions[0].body[0] else {
            panic!()
        };
        assert_eq!(call.callee, "g");
        assert_eq!(unit.functions[0].callees, ["g"]);
        assert_eq!(unit.declarations[0].name, "g");
    }

    #[test]
    fn statics_in_the_unit_get_unique_link_names() {
        let unit =
            parse("static const unsigned char t[2] = {1, 2};\nstatic int h(void) { return t[1]; }")
                .unwrap();

        assert_eq!(unit.data[0].name, "t@7");
        assert_eq!(unit.functions[0].name, "h@7");
        assert!(!unit.functions[0].external);
        assert_eq!(unit.functions[0].symbols, [Symbol::Data("t@7".into())]);
    }

    #[test]
    fn initializers_with_function_pointers_and_sizeof() {
        let source = "typedef void fn(int x); void a(int x); void b(int x);\n\
                      struct e { unsigned addr; fn *f; };\n\
                      const struct e tab[] = { { 1u, a }, { 2u, b }, };\n\
                      const unsigned len = sizeof tab / sizeof tab[0];";
        let unit = parse(source).unwrap();

        assert_eq!(
            unit.data[0].bytes,
            [1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            unit.data[0].relocations,
            [
                Relocation {
                    offset: 4,
                    target: Target::Function("a".into())
                },
                Relocation {
                    offset: 12,
                    target: Target::Function("b".into())
                }
            ]
        );
        assert_eq!(unit.data[1].bytes, [2, 0, 0, 0]);
    }

    #[test]
    fn conditional_folds_constant_conditions() {
        let body = first_body("unsigned f(int x) { return 1 ? x : 2u; }");

        let Stmt::Return(Some(expr)) = &body[0] else {
            panic!()
        };
        assert_eq!(expr.ty, VType::Int(IntKind::U32));
        assert!(matches!(expr.kind, ExprKind::Convert(_)));
    }

    #[test]
    fn refusals_name_function_and_line() {
        let cases = [
            (
                "void f(int x) {\n switch (x) { case 0: case 65536: ; } }",
                2,
                "span",
            ),
            (
                "void f(int x) { switch (x) { case 1: { case 2: ; } } }",
                1,
                "case label",
            ),
            (
                "void f(int x) { switch (x) { x = 1; } }",
                1,
                "before the first",
            ),
            ("enum e x;", 1, "enum types"),
            ("enum { A } x;", 1, "enum type"),
            ("void f(int x, ...) { }", 1, "variadic"),
            ("int (x) = 1;", 1, "parenthesized"),
            (
                "struct s { int a[2]; };\nconst struct s v = { [0] = 1 };",
                2,
                "designators",
            ),
            (
                "const unsigned char a[2] = { 1, 2 };\nconst unsigned char *p = a + 1;",
                2,
                "address",
            ),
            (
                "void t(int x, ...);\nvoid f(int x) {\n __attribute__((musttail)) return t(x, 1); }",
                3,
                "variadic",
            ),
            ("void f(void) { { L: ; } }", 1, "label inside"),
            ("float x;", 1, "float"),
            ("void f(int x) { x = (x, 1); }", 1, "comma"),
            ("int g;", 1, "without an initializer"),
            ("void f(int *p) { p += 1; }", 1, "pointer"),
        ];
        for (source, line, text) in cases {
            let error = parse(source).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Unsupported, "{source}: {error}");
            assert_eq!(error.line(), line, "{source}");
            assert!(error.message().contains(text), "{source}: {error}");
        }
        let error = parse("void f(void) {\n\n return y; }").unwrap_err();
        assert_eq!((error.function(), error.line()), (Some("f"), 3));
    }

    #[test]
    fn invalid_programs_are_rejected() {
        for source in [
            "void f(void) { goto L; }",
            "void f(void) { break; }",
            "int f(void) { return; }",
            "void f(int a); void f(unsigned a);",
            "void f(void) { 1 = 2; }",
            "void f(void) {} void f(void) {}",
            "void f(int x) { switch (x) { case 1: continue; } }",
            "void f(int x) { switch (x) { case 1: case 1: ; } }",
            "void f(int x) { switch (x) { default: default: ; } }",
            "void t(int x, ...); void f(void) { t(); }",
            "void f(void) { int x = (A); } enum { A };",
        ] {
            assert_eq!(
                parse(source).unwrap_err().kind(),
                ErrorKind::Invalid,
                "{source}"
            );
        }
    }

    #[test]
    fn compound_assignment_and_increment() {
        let body = first_body("void f(unsigned char *p) { int i = 0; *p += 300; i++; }");

        let Stmt::Expr(Expr {
            kind: ExprKind::Update(update),
            ty,
        }) = &body[1]
        else {
            panic!()
        };
        assert_eq!(*ty, VType::Int(IntKind::U8));
        assert_eq!(update.op_ty, IntKind::I32);
        assert_eq!(update.rhs.as_const(), Some(300));
        let Stmt::Expr(Expr {
            kind: ExprKind::Update(update),
            ..
        }) = &body[2]
        else {
            panic!()
        };
        assert!(update.yields_old);
    }

    #[test]
    fn switch_arms_cases_and_breaks() {
        let body = first_body(
            "void f(unsigned char x) { while (1) { switch (x) {\n\
             case 3: x = 1; case 1: break; default: continue; case 0x102: ; } } }",
        );

        let Stmt::While(_, body) = &body[0] else {
            panic!()
        };
        let [Stmt::Block(body)] = body.as_slice() else {
            panic!()
        };
        let Stmt::Switch(switch) = &body[0] else {
            panic!()
        };
        assert_eq!(switch.value.ty, VType::Int(IntKind::I32));
        assert_eq!(switch.cases, [(3, 0), (1, 1), (0x102, 3)]);
        assert_eq!(switch.default, Some(2));
        assert_eq!(switch.arms[1], [Stmt::Break]);
        assert_eq!(switch.arms[2], [Stmt::Continue]);
        assert_eq!(switch.range(), (1, 0x101));
    }

    #[test]
    fn switch_ranges_follow_the_value_type() {
        let signed = first_body("void f(int x) { switch (x) { case -2: case 5: ; } }");
        let unsigned = first_body(
            "void f(unsigned x) { switch (x) { case 0xFFFFFFFEu: case 0xFFFF0000u: ; } }",
        );

        let (Stmt::Switch(signed), Stmt::Switch(unsigned)) = (&signed[0], &unsigned[0]) else {
            panic!()
        };
        assert_eq!(signed.range(), (-2, 7));
        assert_eq!(unsigned.range(), (0xFFFF_0000, 0xFFFE));
    }

    #[test]
    fn pointers_compare_with_null_pointer_constants() {
        let body = first_body("int f(const char *p) { return (p != 0) + (0 == p); }");

        let Stmt::Return(Some(expr)) = &body[0] else {
            panic!()
        };
        let ExprKind::Binary(BinOp::Add, a, b) = &expr.kind else {
            panic!()
        };
        let (ExprKind::Compare(CmpOp::Ne, _, zero), ExprKind::Compare(CmpOp::Eq, other, _)) =
            (&a.kind, &b.kind)
        else {
            panic!()
        };
        assert_eq!(zero.ty, VType::Ptr);
        assert_eq!(other.ty, VType::Ptr);
        assert!(parse("int f(const char *p) { return p == 1; }").is_err());
    }

    #[test]
    fn enum_constants_are_ints() {
        let body = first_body(
            "enum { A = 0x01, B, C = A | 0x10 };\nunsigned f(void) { return B + C + (unsigned)A; }",
        );

        let Stmt::Return(Some(expr)) = &body[0] else {
            panic!()
        };
        assert_eq!(expr.as_const(), Some(2 + 0x11 + 1));
    }

    #[test]
    fn variadic_calls_promote_their_extra_arguments() {
        let unit = parse(
            "_Noreturn void trap(int z, const char *fmt, ...);\n\
             void f(unsigned short pc, long long big) { trap(1, \"at %d\", pc, big); }",
        )
        .unwrap();

        let Stmt::Expr(Expr {
            kind: ExprKind::Call(call),
            ..
        }) = &unit.functions[0].body[0]
        else {
            panic!()
        };
        assert!(call.noreturn && unit.functions[0].uses_stack);
        assert_eq!(call.args.len(), 2);
        let types: Vec<VType> = call.varargs.iter().map(|e| e.ty).collect();
        assert_eq!(types, [VType::Int(IntKind::I32), VType::Int(IntKind::I64)]);
        assert_eq!(
            unit.declarations[0].signature.params,
            [VType::Int(IntKind::I32), VType::Ptr, VType::Ptr]
        );
    }

    #[test]
    fn function_pointer_members_designators_and_data_pointers() {
        let unit = parse(
            "struct z; struct range { unsigned short a, b; };\n\
             struct image { unsigned short base; const unsigned char *bytes;\n\
             const struct range *ranges; void (*run)(struct z *); const char *name; };\n\
             static const unsigned char bytes[3] = { 1, 2, 3 };\n\
             static const struct range ranges[] = { { 1, 2 } };\n\
             void run(struct z *z);\n\
             const struct image image = { .base = 7, .bytes = bytes, .ranges = &ranges,\n\
             .run = run, .name = \"n\" };\n\
             void run(struct z *z) { }",
        )
        .unwrap();

        let image = &unit.data[2];
        assert_eq!(image.bytes.len(), 20);
        assert_eq!(&image.bytes[..2], [7, 0]);
        assert_eq!(
            image.relocations,
            [
                Relocation {
                    offset: 4,
                    target: Target::Data(Symbol::Data("bytes@7".into()))
                },
                Relocation {
                    offset: 8,
                    target: Target::Data(Symbol::Data("ranges@7".into()))
                },
                Relocation {
                    offset: 12,
                    target: Target::Function("run".into())
                },
                Relocation {
                    offset: 16,
                    target: Target::Data(Symbol::Str(0))
                },
            ]
        );
    }

    #[test]
    fn popcount_and_strings() {
        let source = "void t(const char *s); int f(unsigned x) { t(\"ab\" \"c\"); t(\"abc\"); return __builtin_popcount(x) + __builtin_popcount(7u); }";
        let unit = parse(source).unwrap();

        assert_eq!(unit.strings, [b"abc".to_vec()]);
        let Stmt::Return(Some(expr)) = &unit.functions[0].body[2] else {
            panic!()
        };
        let ExprKind::Binary(BinOp::Add, a, b) = &expr.kind else {
            panic!()
        };
        assert!(matches!(a.kind, ExprKind::PopCount(_)));
        assert_eq!(b.as_const(), Some(3));
    }
}
