//! Lowers one IR function to a WebAssembly function body.
//!
//! Control flow: the labels of a function body (all at its top level) split it into
//! segments, each placed after the `end` of one `block`, the first label's block
//! innermost. A goto forward is a `br` to the block that ends at its label. A goto backward
//! stores the label's number in a selector local and branches to a `loop` around all the
//! blocks, whose first instruction is a `br_table` on the selector; this is correct for
//! any goto graph, and functions without backward gotos get no loop. `musttail` calls are
//! `return_call`. A `switch` is one `br_table` over blocks that end where its arms begin.

use std::collections::HashMap;

use wasm_encoder::{BlockType, Function, InstructionSink, MemArg, MemArgTarget, ValType};

use crate::error::{Error, ErrorKind};
use crate::ir::{
    Address, BinOp, Call, CmpOp, Expr, ExprKind, LabelId, LocalId, Place, Stmt, Switch, Symbol,
    Update,
};
use crate::link::DataPlace;
use crate::types::{IntKind, VType, align_up};

/// The alignment Emscripten keeps `__stack_pointer` at.
const STACK_ALIGN: u32 = 16;

/// What a call site needs to know about its callee.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Callee {
    pub index: u32,
    pub ret: VType,
    pub imported: bool,
}

/// Module-wide indices the code generator resolves names with.
#[derive(Debug)]
pub(crate) struct Resolver<'p> {
    pub functions: HashMap<&'p str, Callee>,
    pub data: &'p HashMap<String, DataPlace>,
    /// Global index of `__memory_base`.
    pub memory_base: u32,
    /// Global index of `__stack_pointer`, when some function needs it.
    pub stack_pointer: Option<u32>,
    /// Global index of the first `GOT.mem` import.
    pub got_mem_base: u32,
    pub strings: &'p [Vec<Option<u32>>],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Frame {
    Plain,
    Label(LabelId),
    Dispatch,
    Break,
    Continue,
    /// A `do { } while (0)` block, where `break` and `continue` both leave.
    BreakOrContinue,
}

fn val_type(ty: VType) -> Option<ValType> {
    match ty {
        VType::Void => None,
        VType::Int(kind) if kind.is_wide() => Some(ValType::I64),
        VType::Int(_) | VType::Ptr => Some(ValType::I32),
    }
}

fn mem_arg(offset: u64, align: u32) -> MemArg {
    MemArg {
        offset,
        align,
        target: MemArgTarget::Memory(0),
        ordering: None,
    }
}

/// The integer kind a value of `ty` behaves as in arithmetic; pointers are unsigned.
fn int_kind(ty: VType) -> IntKind {
    match ty {
        VType::Int(kind) => kind,
        VType::Ptr | VType::Void => IntKind::U32,
    }
}

struct Generator<'r, 'p> {
    resolver: &'r Resolver<'p>,
    unit: usize,
    local_vtypes: &'r [VType],
    name: &'r str,
    code: Vec<u8>,
    params: u32,
    local_map: Vec<Option<u32>>,
    local_types: Vec<ValType>,
    free: [Vec<u32>; 2],
    scopes: Vec<Vec<u32>>,
    frames: Vec<Frame>,
    label_position: Vec<usize>,
    dispatch_slot: Vec<Option<u32>>,
    selector: Option<u32>,
    segment: usize,
}

/// Generates the body of `function`, which comes from unit `unit`.
///
/// Returns an error naming the function for a callee or symbol the resolver does not know,
/// which would be a bug in the linker.
pub(crate) fn function_body(
    resolver: &Resolver<'_>,
    unit: usize,
    function: &crate::ir::Function,
) -> Result<Function, Error> {
    let params = function.signature.params.len();
    let mut generator = Generator {
        resolver,
        unit,
        local_vtypes: &function.locals,
        name: &function.c_name,
        code: Vec::with_capacity(256),
        params: params as u32,
        local_map: vec![None; function.locals.len()],
        local_types: Vec::new(),
        free: [Vec::new(), Vec::new()],
        scopes: vec![Vec::new()],
        frames: Vec::new(),
        label_position: vec![0; function.labels as usize],
        dispatch_slot: vec![None; function.labels as usize],
        selector: None,
        segment: 0,
    };
    for (id, slot) in generator.local_map.iter_mut().enumerate().take(params) {
        *slot = Some(id as u32);
    }
    generator.body(&function.body)?;
    if function.signature.ret != VType::Void {
        generator.sink().unreachable();
    }
    generator.sink().end();
    let mut body = Function::new_with_locals_types(generator.local_types.iter().copied());
    body.raw(generator.code);
    Ok(body)
}

fn visit_gotos(stmts: &[Stmt], found: &mut impl FnMut(LabelId)) {
    for stmt in stmts {
        match stmt {
            Stmt::Goto(label) => found(*label),
            Stmt::Block(body) | Stmt::While(_, body) | Stmt::DoWhile(body, _) => {
                visit_gotos(body, found)
            }
            Stmt::Switch(switch) => {
                for arm in &switch.arms {
                    visit_gotos(arm, found);
                }
            }
            Stmt::If(_, then, otherwise) => {
                visit_gotos(then, found);
                visit_gotos(otherwise, found);
            }
            Stmt::For { init, body, .. } => {
                visit_gotos(init, found);
                visit_gotos(body, found);
            }
            Stmt::Expr(_)
            | Stmt::Local(..)
            | Stmt::Return(_)
            | Stmt::TailCall(_)
            | Stmt::Label(_)
            | Stmt::Break
            | Stmt::Continue => {}
        }
    }
}

/// Whether `stmts` contain a `continue`, or with `breaks` a `break`, that leaves them (not
/// one belonging to a nested loop or switch).
fn has_loop_exit(stmts: &[Stmt], breaks: bool) -> bool {
    stmts.iter().any(|stmt| match stmt {
        Stmt::Break => breaks,
        Stmt::Continue => true,
        Stmt::Block(body) => has_loop_exit(body, breaks),
        Stmt::If(_, then, otherwise) => {
            has_loop_exit(then, breaks) || has_loop_exit(otherwise, breaks)
        }
        Stmt::Switch(switch) => switch.arms.iter().any(|arm| has_loop_exit(arm, false)),
        _ => false,
    })
}

impl Generator<'_, '_> {
    fn sink(&mut self) -> InstructionSink<'_> {
        InstructionSink::new(&mut self.code)
    }

    fn error(&self, message: impl Into<String>) -> Error {
        Error::general(ErrorKind::Invalid, message).in_function(self.name)
    }

    fn depth(&self, frame: usize) -> u32 {
        (self.frames.len() - 1 - frame) as u32
    }

    fn innermost(&self, wanted: Frame) -> Result<u32, Error> {
        let index = self
            .frames
            .iter()
            .rposition(|f| {
                *f == wanted
                    || (*f == Frame::BreakOrContinue
                        && matches!(wanted, Frame::Break | Frame::Continue))
            })
            .ok_or_else(|| self.error("branch target not open"))?;
        Ok(self.depth(index))
    }

    fn open(&mut self, frame: Frame, kind: BlockType, is_loop: bool) {
        if is_loop {
            self.sink().loop_(kind);
        } else {
            self.sink().block(kind);
        }
        self.frames.push(frame);
    }

    fn close(&mut self) {
        self.sink().end();
        self.frames.pop();
    }

    // ---- locals -------------------------------------------------------------------------

    fn temp(&mut self, ty: ValType) -> u32 {
        let class = usize::from(ty == ValType::I64);
        let index = match self.free[class].pop() {
            Some(index) => index,
            None => {
                self.local_types.push(ty);
                self.params + self.local_types.len() as u32 - 1
            }
        };
        if let Some(scope) = self.scopes.last_mut() {
            scope.push(index);
        }
        index
    }

    fn release_scope(&mut self) {
        if let Some(scope) = self.scopes.pop() {
            for index in scope {
                let ty = self.local_types[(index - self.params) as usize];
                self.free[usize::from(ty == ValType::I64)].push(index);
            }
        }
    }

    fn local(&self, id: LocalId) -> Result<u32, Error> {
        self.local_map
            .get(id as usize)
            .copied()
            .flatten()
            .ok_or_else(|| self.error(format!("local {id} used before its declaration")))
    }

    // ---- statements ---------------------------------------------------------------------

    fn body(&mut self, body: &[Stmt]) -> Result<(), Error> {
        let mut segments: Vec<&[Stmt]> = Vec::new();
        let mut start = 0;
        let mut order: Vec<LabelId> = Vec::new();
        for (index, stmt) in body.iter().enumerate() {
            if let Stmt::Label(label) = stmt {
                segments.push(&body[start..index]);
                start = index + 1;
                order.push(*label);
                self.label_position[*label as usize] = order.len();
            }
        }
        segments.push(&body[start..]);
        let mut backward = Vec::new();
        for (position, segment) in segments.iter().enumerate() {
            visit_gotos(segment, &mut |label| {
                if self.label_position[label as usize] <= position && !backward.contains(&label) {
                    backward.push(label);
                }
            });
        }
        if !backward.is_empty() {
            self.selector = Some(self.temp(ValType::I32));
            self.open(Frame::Dispatch, BlockType::Empty, true);
        }
        for label in order.iter().rev() {
            self.open(Frame::Label(*label), BlockType::Empty, false);
        }
        if let Some(selector) = self.selector {
            self.open(Frame::Plain, BlockType::Empty, false);
            let mut targets = vec![0];
            for (slot, label) in backward.iter().enumerate() {
                self.dispatch_slot[*label as usize] = Some(slot as u32 + 1);
                let frame = self
                    .frames
                    .iter()
                    .rposition(|f| *f == Frame::Label(*label))
                    .ok_or_else(|| self.error("label frame missing"))?;
                targets.push(self.depth(frame));
            }
            let mut sink = InstructionSink::new(&mut self.code);
            sink.local_get(selector);
            sink.br_table(targets, 0);
            self.close();
        }
        for (position, segment) in segments.iter().enumerate() {
            if position > 0 {
                self.close();
            }
            self.segment = position;
            for stmt in *segment {
                self.stmt(stmt)?;
            }
        }
        if self.selector.is_some() {
            self.close();
        }
        Ok(())
    }

    fn scoped(&mut self, stmts: &[Stmt]) -> Result<(), Error> {
        self.scopes.push(Vec::new());
        for stmt in stmts {
            self.stmt(stmt)?;
        }
        self.release_scope();
        Ok(())
    }

    fn goto(&mut self, label: LabelId) -> Result<(), Error> {
        let position = self.label_position[label as usize];
        if position > self.segment {
            let depth = self.innermost(Frame::Label(label))?;
            self.sink().br(depth);
            return Ok(());
        }
        let (Some(selector), Some(slot)) = (self.selector, self.dispatch_slot[label as usize])
        else {
            return Err(self.error("backward goto without dispatch"));
        };
        let depth = self.innermost(Frame::Dispatch)?;
        let mut sink = self.sink();
        sink.i32_const(slot as i32).local_set(selector).br(depth);
        Ok(())
    }

    fn stmt(&mut self, stmt: &Stmt) -> Result<(), Error> {
        match stmt {
            Stmt::Expr(expr) => self.discard(expr),
            Stmt::Local(id, init) => {
                let ty = val_type(self.local_type(*id)?).ok_or_else(|| self.error("void local"))?;
                let index = self.temp(ty);
                self.local_map[*id as usize] = Some(index);
                if let Some(init) = init {
                    self.expr(init)?;
                    self.sink().local_set(index);
                }
                Ok(())
            }
            Stmt::Block(body) => self.scoped(body),
            Stmt::If(cond, then, otherwise) => self.if_stmt(cond, then, otherwise),
            Stmt::While(cond, body) => {
                if cond.as_const() == Some(0) {
                    return Ok(());
                }
                self.open(Frame::Break, BlockType::Empty, false);
                self.open(Frame::Continue, BlockType::Empty, true);
                if cond.as_const().is_none() {
                    self.cond(cond)?;
                    self.sink().i32_eqz().br_if(1);
                }
                self.scoped(body)?;
                self.sink().br(0);
                self.close();
                self.close();
                Ok(())
            }
            Stmt::DoWhile(body, cond) => self.do_while(body, cond),
            Stmt::For {
                init,
                cond,
                step,
                body,
            } => {
                self.scopes.push(Vec::new());
                for stmt in init {
                    self.stmt(stmt)?;
                }
                self.open(Frame::Break, BlockType::Empty, false);
                self.open(Frame::Plain, BlockType::Empty, true);
                if let Some(cond) = cond {
                    self.cond(cond)?;
                    self.sink().i32_eqz().br_if(1);
                }
                self.open(Frame::Continue, BlockType::Empty, false);
                self.scoped(body)?;
                self.close();
                if let Some(step) = step {
                    self.discard(step)?;
                }
                self.sink().br(0);
                self.close();
                self.close();
                self.release_scope();
                Ok(())
            }
            Stmt::Return(value) => {
                if let Some(value) = value {
                    if value.ty == VType::Void {
                        self.discard(value)?;
                    } else {
                        self.expr(value)?;
                    }
                }
                self.sink().return_();
                Ok(())
            }
            Stmt::TailCall(call) => {
                if !call.varargs.is_empty() {
                    return Err(self.error("tail call with variadic arguments"));
                }
                let callee = self.callee(&call.callee)?;
                for arg in &call.args {
                    self.expr(arg)?;
                }
                self.sink().return_call(callee.index);
                Ok(())
            }
            Stmt::Goto(label) => self.goto(*label),
            Stmt::Label(_) => Err(self.error("label inside a nested statement")),
            Stmt::Break => {
                let depth = self.innermost(Frame::Break)?;
                self.sink().br(depth);
                Ok(())
            }
            Stmt::Continue => {
                let depth = self.innermost(Frame::Continue)?;
                self.sink().br(depth);
                Ok(())
            }
            Stmt::Switch(switch) => self.switch(switch),
        }
    }

    /// Lowers a switch: inside a block that `break` leaves, one block per arm, the first
    /// arm's innermost; a `br_table` on the value minus the smallest case leaves the block
    /// that ends where the selected arm begins, and each arm falls into the next. The arms
    /// share one scope, as in C, where a declaration in one arm is visible in the next.
    fn switch(&mut self, switch: &Switch) -> Result<(), Error> {
        let arms = switch.arms.len() as u32;
        let (min, span) = switch.range();
        let length = if switch.cases.is_empty() { 0 } else { span + 1 };
        let length = u32::try_from(length).map_err(|_| self.error("switch span too large"))?;
        let default = switch.default.map_or(arms, |arm| arm as u32);
        let mut targets = vec![default; length as usize];
        for (value, arm) in &switch.cases {
            let index = value.wrapping_sub(min) as u64 as usize;
            if let Some(target) = targets.get_mut(index) {
                *target = *arm as u32;
            }
        }
        self.open(Frame::Break, BlockType::Empty, false);
        for _ in 0..arms {
            self.open(Frame::Plain, BlockType::Empty, false);
        }
        self.scopes.push(Vec::new());
        self.expr(&switch.value)?;
        if switch.value.ty.is_wide() {
            let offset = self.temp(ValType::I64);
            let mut sink = self.sink();
            sink.i64_const(min)
                .i64_sub()
                .local_tee(offset)
                .i32_wrap_i64()
                .i32_const(length as i32)
                .local_get(offset)
                .i64_const(i64::from(length))
                .i64_lt_u()
                .select();
        } else if min != 0 {
            self.sink().i32_const(min as i32).i32_sub();
        }
        self.release_scope();
        self.sink().br_table(targets, default);
        self.scopes.push(Vec::new());
        for arm in &switch.arms {
            self.close();
            for stmt in arm {
                self.stmt(stmt)?;
            }
        }
        self.release_scope();
        self.close();
        Ok(())
    }

    fn local_type(&self, id: LocalId) -> Result<VType, Error> {
        self.local_vtypes
            .get(id as usize)
            .copied()
            .ok_or_else(|| self.error(format!("local {id} is not declared")))
    }

    fn if_stmt(&mut self, cond: &Expr, then: &[Stmt], otherwise: &[Stmt]) -> Result<(), Error> {
        if let Some(value) = cond.as_const() {
            return self.scoped(if value != 0 { then } else { otherwise });
        }
        if let ([Stmt::Goto(label)], []) = (then, otherwise)
            && self.label_position[*label as usize] > self.segment
        {
            self.cond(cond)?;
            let depth = self.innermost(Frame::Label(*label))?;
            self.sink().br_if(depth);
            return Ok(());
        }
        self.cond(cond)?;
        self.sink().if_(BlockType::Empty);
        self.frames.push(Frame::Plain);
        self.scoped(then)?;
        if !otherwise.is_empty() {
            self.sink().else_();
            self.scoped(otherwise)?;
        }
        self.close();
        Ok(())
    }

    fn do_while(&mut self, body: &[Stmt], cond: &Expr) -> Result<(), Error> {
        let exits = has_loop_exit(body, true);
        if cond.as_const() == Some(0) {
            if !exits {
                return self.scoped(body);
            }
            self.open(Frame::BreakOrContinue, BlockType::Empty, false);
            self.scoped(body)?;
            self.close();
            return Ok(());
        }
        self.open(Frame::Break, BlockType::Empty, false);
        self.open(Frame::Plain, BlockType::Empty, true);
        self.open(Frame::Continue, BlockType::Empty, false);
        self.scoped(body)?;
        self.close();
        if cond.as_const().is_some() {
            self.sink().br(0);
        } else {
            self.cond(cond)?;
            self.sink().br_if(0);
        }
        self.close();
        self.close();
        Ok(())
    }

    // ---- expressions --------------------------------------------------------------------

    fn callee(&self, name: &str) -> Result<Callee, Error> {
        self.resolver
            .functions
            .get(name)
            .copied()
            .ok_or_else(|| self.error(format!("{name} has no function index")))
    }

    /// Pushes the address of a symbol.
    fn symbol(&mut self, symbol: &Symbol) -> Result<(), Error> {
        match self.symbol_place(symbol)? {
            DataPlace::Internal(offset) => {
                let memory_base = self.resolver.memory_base;
                let mut sink = self.sink();
                sink.global_get(memory_base);
                if offset != 0 {
                    sink.i32_const(offset as i32).i32_add();
                }
            }
            DataPlace::Got(index) => {
                let global = self.resolver.got_mem_base + index;
                self.sink().global_get(global);
            }
        }
        Ok(())
    }

    fn symbol_place(&self, symbol: &Symbol) -> Result<DataPlace, Error> {
        match symbol {
            Symbol::Data(name) => self
                .resolver
                .data
                .get(name)
                .copied()
                .ok_or_else(|| self.error(format!("{name} has no address"))),
            Symbol::Str(id) => self
                .resolver
                .strings
                .get(self.unit)
                .and_then(|s| s.get(*id as usize))
                .copied()
                .flatten()
                .map(DataPlace::Internal)
                .ok_or_else(|| self.error(format!("string {id} has no address"))),
        }
    }

    /// Pushes the base of an address and returns the constant offset for the memory access.
    fn address(&mut self, address: &Address) -> Result<u64, Error> {
        let mut offset = address.offset;
        match &address.base.kind {
            ExprKind::Symbol(symbol)
                if matches!(self.symbol_place(symbol)?, DataPlace::Internal(_)) =>
            {
                if let DataPlace::Internal(at) = self.symbol_place(symbol)? {
                    offset += i64::from(at);
                }
                let memory_base = self.resolver.memory_base;
                self.sink().global_get(memory_base);
            }
            ExprKind::Binary(BinOp::Add, base, constant)
                if constant
                    .as_const()
                    .is_some_and(|c| c >= 0 && c <= i64::from(i32::MAX))
                    && base.ty == VType::Ptr =>
            {
                offset += constant.as_const().unwrap_or(0);
                self.expr(base)?;
            }
            _ => self.expr(&address.base)?,
        }
        if (0..=i64::from(i32::MAX)).contains(&offset) {
            return Ok(offset as u64);
        }
        self.sink().i32_const(offset as i32).i32_add();
        Ok(0)
    }

    fn load(&mut self, ty: VType, offset: u64) {
        let mut sink = self.sink();
        match ty {
            VType::Int(IntKind::U8) => sink.i32_load8_u(mem_arg(offset, 0)),
            VType::Int(IntKind::I8) => sink.i32_load8_s(mem_arg(offset, 0)),
            VType::Int(IntKind::U16) => sink.i32_load16_u(mem_arg(offset, 1)),
            VType::Int(IntKind::I16) => sink.i32_load16_s(mem_arg(offset, 1)),
            VType::Int(IntKind::I32 | IntKind::U32) | VType::Ptr => {
                sink.i32_load(mem_arg(offset, 2))
            }
            VType::Int(IntKind::I64 | IntKind::U64) => sink.i64_load(mem_arg(offset, 3)),
            VType::Void => sink.unreachable(),
        };
    }

    fn store(&mut self, ty: VType, offset: u64) {
        let mut sink = self.sink();
        match ty {
            VType::Int(IntKind::U8 | IntKind::I8) => sink.i32_store8(mem_arg(offset, 0)),
            VType::Int(IntKind::U16 | IntKind::I16) => sink.i32_store16(mem_arg(offset, 1)),
            VType::Int(IntKind::I32 | IntKind::U32) | VType::Ptr => {
                sink.i32_store(mem_arg(offset, 2))
            }
            VType::Int(IntKind::I64 | IntKind::U64) => sink.i64_store(mem_arg(offset, 3)),
            VType::Void => sink.unreachable(),
        };
    }

    /// Converts the value on the stack from `from` to `to`.
    fn convert(&mut self, from: VType, to: VType) {
        let from_kind = int_kind(from);
        let to_kind = int_kind(to);
        if from_kind == to_kind {
            return;
        }
        let mut sink = self.sink();
        if to_kind.is_wide() {
            if !from_kind.is_wide() {
                if from_kind.signed() {
                    sink.i64_extend_i32_s();
                } else {
                    sink.i64_extend_i32_u();
                }
            }
            return;
        }
        let mut current = from_kind;
        if from_kind.is_wide() {
            sink.i32_wrap_i64();
            current = IntKind::U32;
        }
        let fits = current.bits() < to_kind.bits() && (!current.signed() || to_kind.signed());
        if to_kind.bits() == 32 || fits {
            return;
        }
        match to_kind {
            IntKind::U8 => sink.i32_const(0xFF).i32_and(),
            IntKind::I8 => sink.i32_extend8_s(),
            IntKind::U16 => sink.i32_const(0xFFFF).i32_and(),
            IntKind::I16 => sink.i32_extend16_s(),
            _ => &mut sink,
        };
    }

    fn constant(&mut self, value: i64, ty: VType) {
        if ty.is_wide() {
            self.sink().i64_const(value);
        } else {
            self.sink().i32_const(value as i32);
        }
    }

    /// Pushes an `i32` that is non-zero exactly when `expr` is true.
    fn cond(&mut self, expr: &Expr) -> Result<(), Error> {
        self.expr(expr)?;
        if expr.ty.is_wide() {
            self.sink().i64_eqz().i32_eqz();
        }
        Ok(())
    }

    /// Pushes `expr != 0` as 0 or 1.
    fn boolean(&mut self, expr: &Expr) -> Result<(), Error> {
        let exact = matches!(
            expr.kind,
            ExprKind::Compare(..)
                | ExprKind::Not(_)
                | ExprKind::LogicalAnd(..)
                | ExprKind::LogicalOr(..)
        ) || matches!(expr.as_const(), Some(0 | 1));
        if exact && !expr.ty.is_wide() {
            return self.expr(expr);
        }
        self.expr(expr)?;
        if expr.ty.is_wide() {
            self.sink().i64_const(0).i64_ne();
        } else {
            self.sink().i32_const(0).i32_ne();
        }
        Ok(())
    }

    /// Evaluates `expr` for its effects only.
    fn discard(&mut self, expr: &Expr) -> Result<(), Error> {
        match &expr.kind {
            ExprKind::Assign(place, value) => self.assign(place, value, false),
            ExprKind::Update(update) => self.update(update, false),
            ExprKind::Discard(inner) => self.discard(inner),
            ExprKind::Const(_) | ExprKind::Local(_) | ExprKind::Symbol(_) => Ok(()),
            ExprKind::Call(call) => {
                self.call(call)?;
                if expr.ty != VType::Void && !call.noreturn {
                    self.sink().drop();
                }
                Ok(())
            }
            _ => {
                self.expr(expr)?;
                if expr.ty != VType::Void {
                    self.sink().drop();
                }
                Ok(())
            }
        }
    }

    fn call(&mut self, call: &Call) -> Result<(), Error> {
        let callee = self.callee(&call.callee)?;
        let area = if call.varargs.is_empty() {
            for arg in &call.args {
                self.expr(arg)?;
            }
            None
        } else {
            Some(self.variadic_arguments(call)?)
        };
        self.sink().call(callee.index);
        if let Some((area, size)) = area
            && !call.noreturn
        {
            let stack_pointer = self.stack_pointer()?;
            self.sink()
                .local_get(area)
                .i32_const(size as i32)
                .i32_add()
                .global_set(stack_pointer);
        }
        if area.is_some() {
            self.release_scope();
        }
        if callee.imported
            && let VType::Int(kind) = callee.ret
            && kind.bits() < 32
        {
            self.convert(VType::Int(IntKind::U32), callee.ret);
        }
        if call.noreturn {
            self.sink().unreachable();
        }
        Ok(())
    }

    fn stack_pointer(&self) -> Result<u32, Error> {
        self.resolver
            .stack_pointer
            .ok_or_else(|| self.error("a variadic call without __stack_pointer"))
    }

    /// Evaluates the arguments of a variadic call left to right, stores the variadic ones in
    /// an area taken from the stack the way clang lays out a `va_list` on wasm32, and
    /// leaves the fixed arguments and the area's address on the stack. Opens a scope that
    /// the caller releases; returns the area's local and size.
    fn variadic_arguments(&mut self, call: &Call) -> Result<(u32, u32), Error> {
        let stack_pointer = self.stack_pointer()?;
        self.scopes.push(Vec::new());
        let mut fixed = Vec::with_capacity(call.args.len());
        for arg in &call.args {
            self.expr(arg)?;
            let ty = val_type(arg.ty).ok_or_else(|| self.error("void argument"))?;
            let local = self.temp(ty);
            self.sink().local_set(local);
            fixed.push(local);
        }
        let mut stored = Vec::with_capacity(call.varargs.len());
        let mut size = 0u32;
        for arg in &call.varargs {
            self.expr(arg)?;
            let ty = val_type(arg.ty).ok_or_else(|| self.error("void argument"))?;
            let local = self.temp(ty);
            self.sink().local_set(local);
            let bytes = if ty == ValType::I64 { 8 } else { 4 };
            let offset = align_up(size, bytes);
            stored.push((local, arg.ty, offset));
            size = offset + bytes;
        }
        let size = align_up(size, STACK_ALIGN);
        let area = self.temp(ValType::I32);
        self.sink()
            .global_get(stack_pointer)
            .i32_const(size as i32)
            .i32_sub()
            .local_tee(area)
            .global_set(stack_pointer);
        for (local, ty, offset) in stored {
            self.sink().local_get(area).local_get(local);
            self.store(ty, u64::from(offset));
        }
        for local in fixed {
            self.sink().local_get(local);
        }
        self.sink().local_get(area);
        Ok((area, size))
    }

    fn assign(&mut self, place: &Place, value: &Expr, keep: bool) -> Result<(), Error> {
        match place {
            Place::Local(id, _) => {
                let index = self.local(*id)?;
                self.expr(value)?;
                if keep {
                    self.sink().local_tee(index);
                } else {
                    self.sink().local_set(index);
                }
            }
            Place::Memory(address, ty) => {
                let offset = self.address(address)?;
                self.expr(value)?;
                let kept = if keep { Some(self.keep(*ty)?) } else { None };
                self.store(*ty, offset);
                if let Some(local) = kept {
                    self.sink().local_get(local);
                }
            }
        }
        Ok(())
    }

    /// Tees the top of the stack into a fresh temporary and returns it.
    fn keep(&mut self, ty: VType) -> Result<u32, Error> {
        let val = val_type(ty).ok_or_else(|| self.error("void value"))?;
        let local = self.temp(val);
        self.sink().local_tee(local);
        Ok(local)
    }

    fn update(&mut self, update: &Update, keep: bool) -> Result<(), Error> {
        let ty = update.place.ty();
        let op_ty = VType::Int(update.op_ty);
        self.scopes.push(Vec::new());
        let mut old = None;
        let (offset, place_local) = match &update.place {
            Place::Local(id, _) => {
                let index = self.local(*id)?;
                self.sink().local_get(index);
                (0, Some(index))
            }
            Place::Memory(address, _) => {
                let offset = self.address(address)?;
                let base = self.temp(ValType::I32);
                self.sink().local_tee(base).local_get(base);
                self.load(ty, offset);
                (offset, None)
            }
        };
        if keep && update.yields_old {
            old = Some(self.keep(ty)?);
        }
        self.convert(ty, op_ty);
        self.expr(&update.rhs)?;
        self.binary_op(update.op, op_ty, update.rhs.ty);
        self.convert(op_ty, ty);
        let new = if keep && !update.yields_old {
            Some(self.keep(ty)?)
        } else {
            None
        };
        match place_local {
            Some(index) => {
                self.sink().local_set(index);
            }
            None => self.store(ty, offset),
        }
        if let Some(local) = old.or(new) {
            self.sink().local_get(local);
        }
        self.release_scope();
        Ok(())
    }

    fn binary_op(&mut self, op: BinOp, ty: VType, rhs_ty: VType) {
        let kind = int_kind(ty);
        let signed = kind.signed();
        let wide = kind.is_wide();
        if matches!(op, BinOp::Shl | BinOp::Shr) {
            match (wide, rhs_ty.is_wide()) {
                (true, false) => {
                    self.sink().i64_extend_i32_u();
                }
                (false, true) => {
                    self.sink().i32_wrap_i64();
                }
                _ => {}
            }
        }
        let mut sink = self.sink();
        match (op, wide) {
            (BinOp::Add, false) => sink.i32_add(),
            (BinOp::Add, true) => sink.i64_add(),
            (BinOp::Sub, false) => sink.i32_sub(),
            (BinOp::Sub, true) => sink.i64_sub(),
            (BinOp::Mul, false) => sink.i32_mul(),
            (BinOp::Mul, true) => sink.i64_mul(),
            (BinOp::Div, false) if signed => sink.i32_div_s(),
            (BinOp::Div, false) => sink.i32_div_u(),
            (BinOp::Div, true) if signed => sink.i64_div_s(),
            (BinOp::Div, true) => sink.i64_div_u(),
            (BinOp::Rem, false) if signed => sink.i32_rem_s(),
            (BinOp::Rem, false) => sink.i32_rem_u(),
            (BinOp::Rem, true) if signed => sink.i64_rem_s(),
            (BinOp::Rem, true) => sink.i64_rem_u(),
            (BinOp::And, false) => sink.i32_and(),
            (BinOp::And, true) => sink.i64_and(),
            (BinOp::Or, false) => sink.i32_or(),
            (BinOp::Or, true) => sink.i64_or(),
            (BinOp::Xor, false) => sink.i32_xor(),
            (BinOp::Xor, true) => sink.i64_xor(),
            (BinOp::Shl, false) => sink.i32_shl(),
            (BinOp::Shl, true) => sink.i64_shl(),
            (BinOp::Shr, false) if signed => sink.i32_shr_s(),
            (BinOp::Shr, false) => sink.i32_shr_u(),
            (BinOp::Shr, true) if signed => sink.i64_shr_s(),
            (BinOp::Shr, true) => sink.i64_shr_u(),
        };
    }

    fn compare_op(&mut self, op: CmpOp, ty: VType) {
        let kind = int_kind(ty);
        let signed = kind.signed();
        let mut sink = self.sink();
        match (op, kind.is_wide()) {
            (CmpOp::Eq, false) => sink.i32_eq(),
            (CmpOp::Ne, false) => sink.i32_ne(),
            (CmpOp::Lt, false) if signed => sink.i32_lt_s(),
            (CmpOp::Lt, false) => sink.i32_lt_u(),
            (CmpOp::Le, false) if signed => sink.i32_le_s(),
            (CmpOp::Le, false) => sink.i32_le_u(),
            (CmpOp::Gt, false) if signed => sink.i32_gt_s(),
            (CmpOp::Gt, false) => sink.i32_gt_u(),
            (CmpOp::Ge, false) if signed => sink.i32_ge_s(),
            (CmpOp::Ge, false) => sink.i32_ge_u(),
            (CmpOp::Eq, true) => sink.i64_eq(),
            (CmpOp::Ne, true) => sink.i64_ne(),
            (CmpOp::Lt, true) if signed => sink.i64_lt_s(),
            (CmpOp::Lt, true) => sink.i64_lt_u(),
            (CmpOp::Le, true) if signed => sink.i64_le_s(),
            (CmpOp::Le, true) => sink.i64_le_u(),
            (CmpOp::Gt, true) if signed => sink.i64_gt_s(),
            (CmpOp::Gt, true) => sink.i64_gt_u(),
            (CmpOp::Ge, true) if signed => sink.i64_ge_s(),
            (CmpOp::Ge, true) => sink.i64_ge_u(),
        };
    }

    /// Pushes the value of `expr` (nothing for a `void` expression).
    fn expr(&mut self, expr: &Expr) -> Result<(), Error> {
        match &expr.kind {
            ExprKind::Const(value) => self.constant(*value, expr.ty),
            ExprKind::Local(id) => {
                let index = self.local(*id)?;
                self.sink().local_get(index);
            }
            ExprKind::Load(address) => {
                let offset = self.address(address)?;
                self.load(expr.ty, offset);
            }
            ExprKind::Symbol(symbol) => self.symbol(symbol)?,
            ExprKind::Convert(inner) => {
                self.expr(inner)?;
                self.convert(inner.ty, expr.ty);
            }
            ExprKind::Neg(inner) => {
                self.constant(0, expr.ty);
                self.expr(inner)?;
                self.binary_op(BinOp::Sub, expr.ty, inner.ty);
            }
            ExprKind::BitNot(inner) => {
                self.expr(inner)?;
                self.constant(-1, expr.ty);
                self.binary_op(BinOp::Xor, expr.ty, expr.ty);
            }
            ExprKind::Not(inner) => {
                self.expr(inner)?;
                if inner.ty.is_wide() {
                    self.sink().i64_eqz();
                } else {
                    self.sink().i32_eqz();
                }
            }
            ExprKind::Binary(op, a, b) => {
                self.expr(a)?;
                self.expr(b)?;
                self.binary_op(*op, expr.ty, b.ty);
            }
            ExprKind::Compare(op, a, b) => {
                self.expr(a)?;
                if matches!(op, CmpOp::Eq) && b.as_const() == Some(0) {
                    if a.ty.is_wide() {
                        self.sink().i64_eqz();
                    } else {
                        self.sink().i32_eqz();
                    }
                } else {
                    self.expr(b)?;
                    self.compare_op(*op, a.ty);
                }
            }
            ExprKind::LogicalAnd(a, b) | ExprKind::LogicalOr(a, b) => {
                let is_and = matches!(expr.kind, ExprKind::LogicalAnd(..));
                if b.is_speculatable() {
                    self.boolean(a)?;
                    self.boolean(b)?;
                    if is_and {
                        self.sink().i32_and();
                    } else {
                        self.sink().i32_or();
                    }
                } else {
                    self.cond(a)?;
                    self.sink().if_(BlockType::Result(ValType::I32));
                    self.frames.push(Frame::Plain);
                    if is_and {
                        self.boolean(b)?;
                        self.sink().else_().i32_const(0);
                    } else {
                        self.sink().i32_const(1).else_();
                        self.boolean(b)?;
                    }
                    self.close();
                }
            }
            ExprKind::Cond(c, a, b) => {
                let ty = val_type(expr.ty).ok_or_else(|| self.error("void conditional"))?;
                if a.is_speculatable() && b.is_speculatable() {
                    self.expr(a)?;
                    self.expr(b)?;
                    self.cond(c)?;
                    self.sink().select();
                } else {
                    self.cond(c)?;
                    self.sink().if_(BlockType::Result(ty));
                    self.frames.push(Frame::Plain);
                    self.expr(a)?;
                    self.sink().else_();
                    self.expr(b)?;
                    self.close();
                }
            }
            ExprKind::Call(call) => self.call(call)?,
            ExprKind::PopCount(inner) => {
                self.expr(inner)?;
                self.sink().i32_popcnt();
            }
            ExprKind::Assign(place, value) => self.assign(place, value, true)?,
            ExprKind::Update(update) => self.update(update, true)?,
            ExprKind::Discard(inner) => self.discard(inner)?,
        }
        Ok(())
    }
}
