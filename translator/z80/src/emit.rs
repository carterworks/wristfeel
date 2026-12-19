//! Z80 instruction emitters: one decoded instruction becomes C statements
//! (tools/z80/emit.py).

use std::collections::BTreeSet;

use crate::decode::{ALU, Insn};

const REG8: [&str; 7] = ["a", "b", "c", "d", "e", "h", "l"];

/// An instruction the emitters cannot turn into C; the message is the
/// Python `EmitError` text.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct EmitError {
    message: String,
}

impl EmitError {
    /// An error carrying `message`.
    pub fn new(message: String) -> EmitError {
        EmitError { message }
    }

    /// The message, as the Python prints it.
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// The result of an emitter step.
pub type EmitResult<T = ()> = Result<T, EmitError>;

/// Appends `line` with the four-space indent of an instruction body.
pub(crate) fn emit_line(lines: &mut Vec<String>, line: &str) {
    lines.push(format!("    {line}"));
}

/// The C test for a Z80 condition name.
///
/// # Errors
///
/// [`EmitError`] for a name that is not one of the eight conditions.
pub fn cond_expr(cond: &str) -> EmitResult<&'static str> {
    Ok(match cond {
        "nz" => "!(z->f & Z80_ZF)",
        "z" => "(z->f & Z80_ZF)",
        "nc" => "!(z->f & Z80_CF)",
        "c" => "(z->f & Z80_CF)",
        "po" => "!(z->f & Z80_PF)",
        "pe" => "(z->f & Z80_PF)",
        "p" => "!(z->f & Z80_SF)",
        "m" => "(z->f & Z80_SF)",
        _ => return Err(EmitError::new(format!("unknown condition {cond}"))),
    })
}

/// What a two-way transfer tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Test<'a> {
    /// A Z80 condition name such as "nz" (program.py's `cond_jump`).
    Condition(&'a str),
    /// A ready C expression such as `z->b != 0` (program.py's `branch_raw`).
    Expr(&'a str),
}

impl<'a> Test<'a> {
    /// The C expression of the test.
    ///
    /// # Errors
    ///
    /// [`EmitError`] for an unknown condition name.
    pub fn c_expr(self) -> EmitResult<&'a str> {
        match self {
            Test::Condition(cond) => cond_expr(cond),
            Test::Expr(expr) => Ok(expr),
        }
    }
}

/// A conditional transfer handed to a [`Flow`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Branch<'a> {
    /// What decides the transfer.
    pub test: Test<'a>,
    /// Where the taken path goes.
    pub target: u16,
    /// Cycles of the taken path.
    pub taken: i64,
    /// Cycles of the path that falls through.
    pub not_taken: i64,
    /// The value WZ takes on the taken path, if it changes there.
    pub wz: Option<u16>,
}

/// A repeating block instruction (`ldir` and the like) handed to a [`Flow`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repeat<'a> {
    /// The C expression that is true while the block repeats.
    pub condition: &'a str,
    /// The instruction's own address, where a repeat goes back to.
    pub target: u16,
    /// Cycles of the last iteration.
    pub base: i64,
    /// Extra cycles of an iteration that repeats.
    pub extra: i64,
    /// The value WZ takes when the block repeats.
    pub wz: Option<u16>,
}

/// How an instruction's control transfers become C: the whole-program flow or
/// the one-instruction test flow (tools/z80/program.py).  Every method appends
/// to `lines`; a method fails when the transfer cannot be translated, such as
/// a jump to an address that is not a translated instruction.
pub trait Flow {
    /// Falls through to the next instruction after `cost` cycles.
    ///
    /// # Errors
    ///
    /// [`EmitError`] when the flow cannot translate the transfer.
    fn finish(&mut self, lines: &mut Vec<String>, cost: i64) -> EmitResult;
    /// Jumps to `target` after `cost` cycles.
    ///
    /// # Errors
    ///
    /// [`EmitError`] when the flow cannot translate the transfer.
    fn jump(&mut self, lines: &mut Vec<String>, target: u16, cost: i64) -> EmitResult;
    /// Jumps when the branch's test holds, otherwise falls through.
    ///
    /// # Errors
    ///
    /// [`EmitError`] when the flow cannot translate the transfer.
    fn branch(&mut self, lines: &mut Vec<String>, branch: &Branch) -> EmitResult;
    /// Pushes `ret` and jumps to `target` after `cost` cycles.
    ///
    /// # Errors
    ///
    /// [`EmitError`] when the flow cannot translate the transfer.
    fn call(&mut self, lines: &mut Vec<String>, target: u16, ret: u16, cost: i64) -> EmitResult;
    /// Calls when the branch's test holds, pushing `ret`; otherwise falls
    /// through.
    ///
    /// # Errors
    ///
    /// [`EmitError`] when the flow cannot translate the transfer.
    fn cond_call(&mut self, lines: &mut Vec<String>, branch: &Branch, ret: u16) -> EmitResult;
    /// Returns to the popped address after `cost` cycles.
    ///
    /// # Errors
    ///
    /// [`EmitError`] when the flow cannot translate the transfer.
    fn ret(&mut self, lines: &mut Vec<String>, cost: i64) -> EmitResult;
    /// Returns when `cond` holds, otherwise falls through.
    ///
    /// # Errors
    ///
    /// [`EmitError`] when the flow cannot translate the transfer.
    fn cond_ret(
        &mut self,
        lines: &mut Vec<String>,
        cond: &str,
        taken: i64,
        not_taken: i64,
    ) -> EmitResult;
    /// An `rst`: pushes `ret` and goes to `target` after `cost` cycles.
    ///
    /// # Errors
    ///
    /// [`EmitError`] when the flow cannot translate the transfer.
    fn rst(&mut self, lines: &mut Vec<String>, target: u16, ret: u16, cost: i64) -> EmitResult;
    /// Jumps to the address the C expression `expr` computes.
    ///
    /// # Errors
    ///
    /// [`EmitError`] when the flow cannot translate the transfer.
    fn jump_indirect(&mut self, lines: &mut Vec<String>, expr: &str, cost: i64) -> EmitResult;
    /// Halts with the program counter at `next_addr`.
    ///
    /// # Errors
    ///
    /// [`EmitError`] when the flow cannot translate the transfer.
    fn halt(&mut self, lines: &mut Vec<String>, next_addr: u16, cost: i64) -> EmitResult;
    /// Repeats a block instruction while its condition holds.
    ///
    /// # Errors
    ///
    /// [`EmitError`] when the flow cannot translate the transfer.
    fn repeat(&mut self, lines: &mut Vec<String>, repeat: &Repeat) -> EmitResult;
}

struct Ctx<'a> {
    insn: &'a Insn,
    flow: &'a mut dyn Flow,
    mutable: &'a BTreeSet<i64>,
    lines: Vec<String>,
    count: usize,
}

impl Ctx<'_> {
    fn emit(&mut self, line: &str) {
        emit_line(&mut self.lines, line);
    }

    fn new_name(&mut self, hint: &str) -> String {
        let name = format!("{hint}{}", self.count);
        self.count += 1;
        name
    }

    fn finish(&mut self, cost: i64) -> EmitResult {
        self.flow.finish(&mut self.lines, cost)
    }

    fn jump(&mut self, target: u16, cost: i64) -> EmitResult {
        self.flow.jump(&mut self.lines, target, cost)
    }

    fn branch(&mut self, branch: Branch) -> EmitResult {
        self.flow.branch(&mut self.lines, &branch)
    }

    fn call(&mut self, target: u16, ret: u16, cost: i64) -> EmitResult {
        self.flow.call(&mut self.lines, target, ret, cost)
    }

    fn cond_call(&mut self, branch: Branch, ret: u16) -> EmitResult {
        self.flow.cond_call(&mut self.lines, &branch, ret)
    }

    fn ret(&mut self, cost: i64) -> EmitResult {
        self.flow.ret(&mut self.lines, cost)
    }

    fn cond_ret(&mut self, cond: &str, taken: i64, not_taken: i64) -> EmitResult {
        self.flow.cond_ret(&mut self.lines, cond, taken, not_taken)
    }

    fn rst(&mut self, target: u16, ret: u16, cost: i64) -> EmitResult {
        self.flow.rst(&mut self.lines, target, ret, cost)
    }

    fn jump_indirect(&mut self, expr: &str, cost: i64) -> EmitResult {
        self.flow.jump_indirect(&mut self.lines, expr, cost)
    }

    fn halt(&mut self, next_addr: u16, cost: i64) -> EmitResult {
        self.flow.halt(&mut self.lines, next_addr, cost)
    }

    fn repeat(&mut self, repeat: Repeat) -> EmitResult {
        self.flow.repeat(&mut self.lines, &repeat)
    }
}

const INDEXED: [&str; 2] = ["(ix+d)", "(iy+d)"];

fn is_indexed(name: &str) -> bool {
    INDEXED.contains(&name)
}

fn reg_lvalue(name: &str) -> EmitResult<String> {
    if REG8.contains(&name) {
        return Ok(format!("z->{name}"));
    }
    Err(EmitError::new(format!("not an 8-bit register: {name}")))
}

fn pair_expr(name: &str) -> EmitResult<String> {
    Ok(match name {
        "bc" => "z80_get_bc(z)",
        "de" => "z80_get_de(z)",
        "hl" => "z80_get_hl(z)",
        "af" => "z80_get_af(z)",
        "ix" => "z->ix",
        "iy" => "z->iy",
        "sp" => "z->sp",
        _ => return Err(EmitError::new(format!("not a register pair: {name}"))),
    }
    .to_string())
}

fn set_pair(ctx: &mut Ctx, name: &str, expr: &str) {
    match name {
        "ix" | "iy" | "sp" => ctx.emit(&format!("z->{name} = {expr};")),
        _ => ctx.emit(&format!("z80_set_{name}(z, {expr});")),
    }
}

fn operand_addr(ctx: &Ctx, offset: i64) -> i64 {
    (ctx.insn.addr as i64 + offset) & 0xFFFF
}

fn imm8_expr(ctx: &Ctx, offset: i64) -> String {
    let addr = operand_addr(ctx, offset);
    if ctx.mutable.contains(&addr) {
        return format!("z80_read8(z, 0x{addr:04X})");
    }
    format!("0x{:02X}", ctx.insn.imm.unwrap_or(0))
}

fn imm16_expr(ctx: &Ctx, offset: i64) -> String {
    let low = operand_addr(ctx, offset);
    let high = (low + 1) & 0xFFFF;
    if ctx.mutable.contains(&low) || ctx.mutable.contains(&high) {
        return format!(
            "(uint16_t)(z80_read8(z, 0x{low:04X}) | (z80_read8(z, 0x{high:04X}) << 8))"
        );
    }
    format!("0x{:04X}", ctx.insn.imm.unwrap_or(0))
}

fn disp_expr(ctx: &Ctx, offset: i64) -> String {
    let addr = operand_addr(ctx, offset);
    if ctx.mutable.contains(&addr) {
        return format!("(int8_t)z80_read8(z, 0x{addr:04X})");
    }
    format!("{}", ctx.insn.disp.unwrap_or(0))
}

fn ea_expr(ctx: &Ctx, name: &str) -> EmitResult<String> {
    Ok(match name {
        "(hl)" => "z80_get_hl(z)".to_string(),
        "(bc)" => "z80_get_bc(z)".to_string(),
        "(de)" => "z80_get_de(z)".to_string(),
        "(ix+d)" => format!("(uint16_t)(z->ix + {})", disp_expr(ctx, 2)),
        "(iy+d)" => format!("(uint16_t)(z->iy + {})", disp_expr(ctx, 2)),
        _ => return Err(EmitError::new(format!("not a memory operand: {name}"))),
    })
}

fn read_operand(ctx: &mut Ctx, name: &str) -> EmitResult<String> {
    if REG8.contains(&name) {
        return reg_lvalue(name);
    }
    if name == "n" {
        return Ok(imm8_expr(ctx, 1));
    }
    if is_indexed(name) {
        let addr = ctx.new_name("ea");
        let ea = ea_expr(ctx, name)?;
        ctx.emit(&format!("uint16_t {addr} = {ea};"));
        ctx.emit(&format!("z->wz = {addr};"));
        return Ok(format!("z80_read8(z, {addr})"));
    }
    Ok(format!("z80_read8(z, {})", ea_expr(ctx, name)?))
}

fn write_operand(ctx: &mut Ctx, name: &str, value: &str) -> EmitResult {
    if REG8.contains(&name) {
        let target = reg_lvalue(name)?;
        ctx.emit(&format!("{target} = {value};"));
        return Ok(());
    }
    if is_indexed(name) {
        let addr = ctx.new_name("ea");
        let ea = ea_expr(ctx, name)?;
        ctx.emit(&format!("uint16_t {addr} = {ea};"));
        ctx.emit(&format!("z->wz = {addr};"));
        ctx.emit(&format!("z80_write8(z, {addr}, {value});"));
        return Ok(());
    }
    let ea = ea_expr(ctx, name)?;
    ctx.emit(&format!("z80_write8(z, {ea}, {value});"));
    Ok(())
}

fn rmw(ctx: &mut Ctx, name: &str, transform: &str) -> EmitResult {
    if REG8.contains(&name) {
        let reg = reg_lvalue(name)?;
        ctx.emit(&format!("{reg} = {transform}(z, {reg});"));
        return Ok(());
    }
    let addr = ctx.new_name("ea");
    let value = ctx.new_name("v");
    let ea = ea_expr(ctx, name)?;
    ctx.emit(&format!("uint16_t {addr} = {ea};"));
    if is_indexed(name) {
        ctx.emit(&format!("z->wz = {addr};"));
    }
    ctx.emit(&format!("uint8_t {value} = z80_read8(z, {addr});"));
    ctx.emit(&format!("z80_write8(z, {addr}, {transform}(z, {value}));"));
    Ok(())
}

fn rmw_mask(ctx: &mut Ctx, name: &str, op: &str, mask: &str) -> EmitResult {
    if REG8.contains(&name) {
        let reg = reg_lvalue(name)?;
        ctx.emit(&format!("{reg} = (uint8_t)({reg} {op} {mask});"));
        return Ok(());
    }
    let addr = ctx.new_name("ea");
    let value = ctx.new_name("v");
    let ea = ea_expr(ctx, name)?;
    ctx.emit(&format!("uint16_t {addr} = {ea};"));
    if is_indexed(name) {
        ctx.emit(&format!("z->wz = {addr};"));
    }
    ctx.emit(&format!("uint8_t {value} = z80_read8(z, {addr});"));
    ctx.emit(&format!(
        "z80_write8(z, {addr}, (uint8_t)({value} {op} {mask}));"
    ));
    Ok(())
}

fn emit_nop(ctx: &mut Ctx) -> EmitResult {
    ctx.finish(ctx.insn.cost)
}

fn emit_halt(ctx: &mut Ctx) -> EmitResult {
    ctx.halt(ctx.insn.next_addr(), ctx.insn.cost)
}

fn emit_di(ctx: &mut Ctx) -> EmitResult {
    ctx.emit("z->iff1 = 0;");
    ctx.emit("z->iff2 = 0;");
    ctx.finish(ctx.insn.cost)
}

fn emit_ei(ctx: &mut Ctx) -> EmitResult {
    ctx.emit("z->iff1 = 1;");
    ctx.emit("z->iff2 = 1;");
    ctx.emit("z->ei_delay = 1;");
    ctx.finish(ctx.insn.cost)
}

fn emit_im(ctx: &mut Ctx) -> EmitResult {
    ctx.emit(&format!("z->im = {};", ctx.insn.imm.unwrap_or(0)));
    ctx.finish(ctx.insn.cost)
}

fn emit_ex_af(ctx: &mut Ctx) -> EmitResult {
    ctx.emit("uint8_t t = z->a;");
    ctx.emit("z->a = z->a2;");
    ctx.emit("z->a2 = t;");
    ctx.emit("t = z->f;");
    ctx.emit("z->f = z->f2;");
    ctx.emit("z->f2 = t;");
    ctx.finish(ctx.insn.cost)
}

fn emit_exx(ctx: &mut Ctx) -> EmitResult {
    for (first, second) in [
        ("b", "b2"),
        ("c", "c2"),
        ("d", "d2"),
        ("e", "e2"),
        ("h", "h2"),
        ("l", "l2"),
    ] {
        ctx.emit(&format!("uint8_t t{first} = z->{first};"));
        ctx.emit(&format!("z->{first} = z->{second};"));
        ctx.emit(&format!("z->{second} = t{first};"));
    }
    ctx.finish(ctx.insn.cost)
}

fn emit_ld(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    if insn.src == "n" {
        let value = imm8_expr(ctx, if is_indexed(insn.dst) { 3 } else { 1 });
        write_operand(ctx, insn.dst, &value)?;
    } else {
        let value = read_operand(ctx, insn.src)?;
        write_operand(ctx, insn.dst, &value)?;
    }
    ctx.finish(insn.cost)
}

fn emit_ld16(ctx: &mut Ctx) -> EmitResult {
    let value = imm16_expr(ctx, ctx.insn.length as i64 - 2);
    set_pair(ctx, ctx.insn.dst, &value);
    ctx.finish(ctx.insn.cost)
}

fn emit_ld16_mem(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let addr = ctx.new_name("addr");
    let imm = imm16_expr(ctx, insn.length as i64 - 2);
    ctx.emit(&format!("uint16_t {addr} = {imm};"));
    if insn.dst == "(nn)" {
        let value = pair_expr(insn.src)?;
        ctx.emit(&format!("z80_write16(z, {addr}, {value});"));
    } else {
        set_pair(ctx, insn.dst, &format!("z80_read16(z, {addr})"));
    }
    ctx.emit(&format!("z->wz = (uint16_t)({addr} + 1);"));
    ctx.finish(insn.cost)
}

fn emit_ld_mem_a(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let pair_of = |name: &str| {
        if name == "(bc)" {
            "z80_get_bc(z)"
        } else {
            "z80_get_de(z)"
        }
    };
    if insn.src == "(bc)" || insn.src == "(de)" {
        let pair = pair_of(insn.src);
        let addr = ctx.new_name("addr");
        ctx.emit(&format!("uint16_t {addr} = {pair};"));
        let reg = reg_lvalue(insn.dst)?;
        ctx.emit(&format!("{reg} = z80_read8(z, {addr});"));
        ctx.emit(&format!("z->wz = (uint16_t)({addr} + 1);"));
    } else if insn.dst == "(bc)" || insn.dst == "(de)" {
        let pair = pair_of(insn.dst);
        ctx.emit(&format!(
            "z->wz = (uint16_t)((z->a << 8) | (({pair} + 1) & 0xFF));"
        ));
        ctx.emit(&format!("z80_write8(z, {pair}, z->a);"));
    } else if insn.dst == "(nn)" {
        let addr = ctx.new_name("addr");
        let imm = imm16_expr(ctx, insn.length as i64 - 2);
        ctx.emit(&format!("uint16_t {addr} = {imm};"));
        ctx.emit(&format!("z80_write8(z, {addr}, z->a);"));
        ctx.emit(&format!(
            "z->wz = (uint16_t)((z->a << 8) | (({addr} + 1) & 0xFF));"
        ));
    } else {
        let addr = ctx.new_name("addr");
        let imm = imm16_expr(ctx, insn.length as i64 - 2);
        ctx.emit(&format!("uint16_t {addr} = {imm};"));
        let reg = reg_lvalue(insn.dst)?;
        ctx.emit(&format!("{reg} = z80_read8(z, {addr});"));
        ctx.emit(&format!("z->wz = (uint16_t)({addr} + 1);"));
    }
    ctx.finish(insn.cost)
}

fn emit_ld_sp_hl(ctx: &mut Ctx) -> EmitResult {
    let value = pair_expr(ctx.insn.src)?;
    ctx.emit(&format!("z->sp = {value};"));
    ctx.finish(ctx.insn.cost)
}

fn emit_ld_special(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let flags = "z->f = (uint8_t)((z->f & Z80_CF) | z80_szxy(z->a) | (z->iff2 ? Z80_PF : 0));";
    if insn.dst == "i" {
        ctx.emit("z->i = z->a;");
    } else if insn.dst == "r" {
        ctx.emit("z->r = z->a;");
    } else if insn.src == "i" {
        ctx.emit("z->a = z->i;");
        ctx.emit(flags);
    } else {
        ctx.emit("z->a = z->r;");
        ctx.emit(flags);
    }
    ctx.finish(insn.cost)
}

fn emit_inc(ctx: &mut Ctx) -> EmitResult {
    rmw(ctx, ctx.insn.dst, "z80_inc8")?;
    ctx.finish(ctx.insn.cost)
}

fn emit_dec(ctx: &mut Ctx) -> EmitResult {
    rmw(ctx, ctx.insn.dst, "z80_dec8")?;
    ctx.finish(ctx.insn.cost)
}

fn emit_inc16(ctx: &mut Ctx) -> EmitResult {
    let value = format!("(uint16_t)({} + 1)", pair_expr(ctx.insn.dst)?);
    set_pair(ctx, ctx.insn.dst, &value);
    ctx.finish(ctx.insn.cost)
}

fn emit_dec16(ctx: &mut Ctx) -> EmitResult {
    let value = format!("(uint16_t)({} - 1)", pair_expr(ctx.insn.dst)?);
    set_pair(ctx, ctx.insn.dst, &value);
    ctx.finish(ctx.insn.cost)
}

fn emit_add16(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let value = ctx.new_name("v");
    let dst = pair_expr(insn.dst)?;
    ctx.emit(&format!("uint16_t {value} = {dst};"));
    let src = pair_expr(insn.src)?;
    set_pair(ctx, insn.dst, &format!("z80_add16(z, {value}, {src})"));
    ctx.emit(&format!("z->wz = (uint16_t)({value} + 1);"));
    ctx.finish(insn.cost)
}

fn emit_hl_carry16(ctx: &mut Ctx, helper: &str) -> EmitResult {
    let value = ctx.new_name("v");
    ctx.emit(&format!("uint16_t {value} = z80_get_hl(z);"));
    let src = pair_expr(ctx.insn.src)?;
    ctx.emit(&format!("z80_set_hl(z, {helper}(z, {value}, {src}));"));
    ctx.emit(&format!("z->wz = (uint16_t)({value} + 1);"));
    ctx.finish(ctx.insn.cost)
}

fn emit_adc16(ctx: &mut Ctx) -> EmitResult {
    emit_hl_carry16(ctx, "z80_adc16")
}

fn emit_sbc16(ctx: &mut Ctx) -> EmitResult {
    emit_hl_carry16(ctx, "z80_sbc16")
}

fn alu_helper(op: &str, value: &str) -> String {
    match op {
        "add" => format!("z80_add8(z, z->a, {value}, 0)"),
        "adc" => format!("z80_add8(z, z->a, {value}, z->f & Z80_CF)"),
        "sub" => format!("z80_sub8(z, z->a, {value}, 0)"),
        "sbc" => format!("z80_sub8(z, z->a, {value}, z->f & Z80_CF)"),
        "and" => format!("z80_and8(z, z->a, {value})"),
        "xor" => format!("z80_xor8(z, z->a, {value})"),
        _ => format!("z80_or8(z, z->a, {value})"),
    }
}

fn emit_alu(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let value = read_operand(ctx, insn.src)?;
    if insn.op == "cp" {
        ctx.emit(&format!("z80_cp8(z, z->a, {value});"));
    } else {
        ctx.emit(&format!("z->a = {};", alu_helper(insn.op, &value)));
    }
    ctx.finish(insn.cost)
}

fn emit_rot(ctx: &mut Ctx) -> EmitResult {
    ctx.emit(&format!("z80_{}(z);", ctx.insn.op));
    ctx.finish(ctx.insn.cost)
}

fn emit_cb_rot(ctx: &mut Ctx) -> EmitResult {
    rmw(ctx, ctx.insn.dst, &format!("z80_{}", ctx.insn.op))?;
    ctx.finish(ctx.insn.cost)
}

fn emit_bit(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let bit = insn.bit.unwrap_or(0);
    if is_indexed(insn.dst) {
        let addr = ctx.new_name("ea");
        let value = ctx.new_name("v");
        let ea = ea_expr(ctx, insn.dst)?;
        ctx.emit(&format!("uint16_t {addr} = {ea};"));
        ctx.emit(&format!("z->wz = {addr};"));
        ctx.emit(&format!("uint8_t {value} = z80_read8(z, {addr});"));
        ctx.emit(&format!(
            "z80_bit(z, {value}, {bit}, (uint8_t)({addr} >> 8));"
        ));
    } else if insn.dst == "(hl)" {
        ctx.emit("uint8_t v = z80_read8(z, z80_get_hl(z));");
        ctx.emit(&format!("z80_bit(z, v, {bit}, (uint8_t)(z->wz >> 8));"));
    } else {
        let name = reg_lvalue(insn.dst)?;
        ctx.emit(&format!("z80_bit(z, {name}, {bit}, {name});"));
    }
    ctx.finish(insn.cost)
}

fn emit_res(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    rmw_mask(
        ctx,
        insn.dst,
        "&",
        &format!("~(1u << {})", insn.bit.unwrap_or(0)),
    )?;
    ctx.finish(insn.cost)
}

fn emit_set(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    rmw_mask(
        ctx,
        insn.dst,
        "|",
        &format!("(1u << {})", insn.bit.unwrap_or(0)),
    )?;
    ctx.finish(insn.cost)
}

fn emit_jp(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let target = insn.target.unwrap_or(0);
    if let Some(cond) = insn.cond {
        ctx.emit(&format!("z->wz = 0x{target:04X};"));
        ctx.branch(Branch {
            test: Test::Condition(cond),
            target,
            taken: insn.cost,
            not_taken: insn.cost,
            wz: None,
        })
    } else if insn.dst == "(hl)" {
        ctx.jump_indirect("z80_get_hl(z)", 4)
    } else if insn.dst == "(ix)" {
        ctx.jump_indirect("z->ix", 8)
    } else if insn.dst == "(iy)" {
        ctx.jump_indirect("z->iy", 8)
    } else {
        ctx.emit(&format!("z->wz = 0x{target:04X};"));
        ctx.jump(target, 10)
    }
}

fn emit_jr(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let target = insn.target.unwrap_or(0);
    if let Some(cond) = insn.cond {
        ctx.branch(Branch {
            test: Test::Condition(cond),
            target,
            taken: insn.cost_taken.unwrap_or(0),
            not_taken: insn.cost,
            wz: Some(target),
        })
    } else {
        ctx.emit(&format!("z->wz = 0x{target:04X};"));
        ctx.jump(target, insn.cost)
    }
}

fn emit_djnz(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let target = insn.target.unwrap_or(0);
    ctx.emit("z->b--;");
    ctx.branch(Branch {
        test: Test::Expr("z->b != 0"),
        target,
        taken: insn.cost_taken.unwrap_or(0),
        not_taken: insn.cost,
        wz: Some(target),
    })
}

fn emit_call(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let target = insn.target.unwrap_or(0);
    ctx.emit(&format!("z->wz = 0x{target:04X};"));
    if let Some(cond) = insn.cond {
        let branch = Branch {
            test: Test::Condition(cond),
            target,
            taken: insn.cost_taken.unwrap_or(0),
            not_taken: insn.cost,
            wz: None,
        };
        ctx.cond_call(branch, insn.next_addr())
    } else {
        ctx.call(target, insn.next_addr(), insn.cost)
    }
}

fn emit_ret(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    if let Some(cond) = insn.cond {
        ctx.cond_ret(cond, insn.cost_taken.unwrap_or(0), insn.cost)
    } else {
        ctx.ret(insn.cost)
    }
}

fn emit_reti(ctx: &mut Ctx) -> EmitResult {
    ctx.emit("z->iff1 = z->iff2;");
    ctx.ret(ctx.insn.cost)
}

fn emit_rst(ctx: &mut Ctx) -> EmitResult {
    let target = ctx.insn.target.unwrap_or(0);
    ctx.emit(&format!("z->wz = 0x{target:04X};"));
    ctx.rst(target, ctx.insn.next_addr(), ctx.insn.cost)
}

fn emit_push(ctx: &mut Ctx) -> EmitResult {
    let value = pair_expr(ctx.insn.dst)?;
    ctx.emit(&format!("z80_push16(z, {value});"));
    ctx.finish(ctx.insn.cost)
}

fn emit_pop(ctx: &mut Ctx) -> EmitResult {
    set_pair(ctx, ctx.insn.dst, "z80_pop16(z)");
    ctx.finish(ctx.insn.cost)
}

fn emit_ex(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    if insn.dst == "(sp)" {
        let addr = ctx.new_name("sp");
        let value = ctx.new_name("v");
        ctx.emit(&format!("uint16_t {addr} = z->sp;"));
        ctx.emit(&format!("uint16_t {value} = z80_read16(z, {addr});"));
        let pair = pair_expr(insn.src)?;
        ctx.emit(&format!("z80_write16(z, {addr}, {pair});"));
        set_pair(ctx, insn.src, &value);
        ctx.emit(&format!("z->wz = {value};"));
    } else {
        let first = pair_expr(insn.dst)?;
        let second = pair_expr(insn.src)?;
        ctx.emit(&format!("uint16_t t = {first};"));
        set_pair(ctx, insn.dst, &second);
        set_pair(ctx, insn.src, "t");
    }
    ctx.finish(insn.cost)
}

fn emit_in(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let port = ctx.new_name("port");
    if insn.src == "(n)" {
        let imm = imm8_expr(ctx, 1);
        ctx.emit(&format!(
            "uint16_t {port} = (uint16_t)((z->a << 8) | {imm});"
        ));
        ctx.emit(&format!("z->a = z80_in(z, {port});"));
    } else {
        ctx.emit(&format!("uint16_t {port} = z80_get_bc(z);"));
        let reg = reg_lvalue(insn.dst)?;
        ctx.emit(&format!("{reg} = z80_in8(z, z80_in(z, {port}));"));
    }
    ctx.emit(&format!("z->wz = (uint16_t)({port} + 1);"));
    ctx.finish(insn.cost)
}

fn emit_out(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let port = ctx.new_name("port");
    if insn.dst == "(n)" {
        let imm = imm8_expr(ctx, 1);
        ctx.emit(&format!(
            "uint16_t {port} = (uint16_t)((z->a << 8) | {imm});"
        ));
        ctx.emit(&format!("z80_out(z, {port}, z->a);"));
        ctx.emit(&format!(
            "z->wz = (uint16_t)((z->a << 8) | (({port} + 1) & 0xFF));"
        ));
    } else {
        ctx.emit(&format!("uint16_t {port} = z80_get_bc(z);"));
        let reg = reg_lvalue(insn.src)?;
        ctx.emit(&format!("z80_out(z, {port}, {reg});"));
        ctx.emit(&format!("z->wz = (uint16_t)({port} + 1);"));
    }
    ctx.finish(insn.cost)
}

fn emit_neg(ctx: &mut Ctx) -> EmitResult {
    ctx.emit("z->a = z80_neg8(z, z->a);");
    ctx.finish(ctx.insn.cost)
}

fn emit_rrd(ctx: &mut Ctx) -> EmitResult {
    ctx.emit("z80_rrd(z, z80_get_hl(z));");
    ctx.emit("z->wz = (uint16_t)(z80_get_hl(z) + 1);");
    ctx.finish(ctx.insn.cost)
}

fn emit_rld(ctx: &mut Ctx) -> EmitResult {
    ctx.emit("z80_rld(z, z80_get_hl(z));");
    ctx.emit("z->wz = (uint16_t)(z80_get_hl(z) + 1);");
    ctx.finish(ctx.insn.cost)
}

fn block_base(name: &str) -> &str {
    match name {
        "ldir" => "ldi",
        "lddr" => "ldd",
        "cpir" => "cpi",
        "cpdr" => "cpd",
        "inir" => "ini",
        "indr" => "ind",
        "otir" => "outi",
        "otdr" => "outd",
        _ => name,
    }
}

fn block_step(ctx: &mut Ctx, name: &str, direction: i16) -> EmitResult<&'static str> {
    let name = block_base(name);
    let hl = ctx.new_name("hl");
    let de = ctx.new_name("de");
    let value = ctx.new_name("v");
    match name {
        "ldi" | "ldd" => {
            ctx.emit(&format!("uint16_t {hl} = z80_get_hl(z);"));
            ctx.emit(&format!("uint16_t {de} = z80_get_de(z);"));
            ctx.emit(&format!("uint8_t {value} = z80_read8(z, {hl});"));
            ctx.emit(&format!("z80_write8(z, {de}, {value});"));
            ctx.emit(&format!("z80_set_hl(z, (uint16_t)({hl} + {direction}));"));
            ctx.emit(&format!("z80_set_de(z, (uint16_t)({de} + {direction}));"));
            ctx.emit("z80_set_bc(z, (uint16_t)(z80_get_bc(z) - 1));");
            ctx.emit(&format!("z80_ldi_flags(z, {value}, z80_get_bc(z));"));
            Ok("z80_get_bc(z) != 0")
        }
        "cpi" | "cpd" => {
            ctx.emit(&format!("uint16_t {hl} = z80_get_hl(z);"));
            ctx.emit(&format!("uint8_t {value} = z80_read8(z, {hl});"));
            ctx.emit(&format!("z80_set_hl(z, (uint16_t)({hl} + {direction}));"));
            ctx.emit("z80_set_bc(z, (uint16_t)(z80_get_bc(z) - 1));");
            ctx.emit(&format!("z80_cpi_flags(z, {value}, z80_get_bc(z));"));
            ctx.emit(&format!("z->wz = (uint16_t)(z->wz + {direction});"));
            Ok("!(z->f & Z80_ZF) && z80_get_bc(z) != 0")
        }
        "ini" | "ind" => {
            ctx.emit(&format!("uint8_t {value} = z80_in(z, z80_get_bc(z));"));
            ctx.emit(&format!("z80_write8(z, z80_get_hl(z), {value});"));
            ctx.emit(&format!("z->wz = (uint16_t)(z80_get_bc(z) + {direction});"));
            ctx.emit("z->b--;");
            ctx.emit(&format!(
                "z80_set_hl(z, (uint16_t)(z80_get_hl(z) + {direction}));"
            ));
            ctx.emit(&format!(
                "z80_io_flags(z, {value}, z->b, (uint8_t)(z->c + {direction}));"
            ));
            Ok("z->b != 0")
        }
        "outi" | "outd" => {
            ctx.emit(&format!("uint16_t {hl} = z80_get_hl(z);"));
            ctx.emit(&format!("uint8_t {value} = z80_read8(z, {hl});"));
            ctx.emit("z->b--;");
            ctx.emit(&format!("z80_out(z, z80_get_bc(z), {value});"));
            ctx.emit(&format!("z->wz = (uint16_t)(z80_get_bc(z) + {direction});"));
            ctx.emit(&format!("z80_set_hl(z, (uint16_t)({hl} + {direction}));"));
            ctx.emit(&format!(
                "z80_io_flags(z, {value}, z->b, (uint8_t)z80_get_hl(z));"
            ));
            Ok("z->b != 0")
        }
        _ => Err(EmitError::new(format!("unknown block instruction {name}"))),
    }
}

fn emit_block(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let condition = block_step(ctx, insn.dst, insn.disp.unwrap_or(0))?;
    match insn.cost_repeat {
        Some(cost_repeat) => ctx.repeat(Repeat {
            condition,
            target: insn.addr,
            base: insn.cost,
            extra: cost_repeat - insn.cost,
            wz: Some(insn.addr.wrapping_add(1)),
        }),
        None => ctx.finish(insn.cost),
    }
}

fn emit_daa(ctx: &mut Ctx) -> EmitResult {
    ctx.emit("z80_daa(z);");
    ctx.finish(ctx.insn.cost)
}

fn emit_cpl(ctx: &mut Ctx) -> EmitResult {
    ctx.emit("z->a = (uint8_t)~z->a;");
    ctx.emit(
        "z->f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | Z80_PF | Z80_CF)) | (z->a & (Z80_XF | Z80_YF)) | Z80_HF | Z80_NF);",
    );
    ctx.finish(ctx.insn.cost)
}

fn emit_scf(ctx: &mut Ctx) -> EmitResult {
    ctx.emit(
        "z->f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | Z80_PF)) | ((z->f | z->a) & (Z80_XF | Z80_YF)) | Z80_CF);",
    );
    ctx.finish(ctx.insn.cost)
}

fn emit_ccf(ctx: &mut Ctx) -> EmitResult {
    ctx.emit("uint8_t c = z->f & Z80_CF;");
    ctx.emit(
        "z->f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | Z80_PF)) | ((z->f | z->a) & (Z80_XF | Z80_YF)) | (c ? Z80_HF : Z80_CF));",
    );
    ctx.finish(ctx.insn.cost)
}

type Handler = fn(&mut Ctx) -> EmitResult;

fn handler(op: &str) -> Option<Handler> {
    if ALU.contains(&op) {
        return Some(emit_alu);
    }
    Some(match op {
        "nop" => emit_nop,
        "halt" => emit_halt,
        "di" => emit_di,
        "ei" => emit_ei,
        "im" => emit_im,
        "ex_af" => emit_ex_af,
        "exx" => emit_exx,
        "ld" => emit_ld,
        "ld16" => emit_ld16,
        "ld16_mem" => emit_ld16_mem,
        "ld_mem_a" => emit_ld_mem_a,
        "ld_sp_hl" => emit_ld_sp_hl,
        "ld_special" => emit_ld_special,
        "inc" => emit_inc,
        "dec" => emit_dec,
        "inc16" => emit_inc16,
        "dec16" => emit_dec16,
        "add16" => emit_add16,
        "adc16" => emit_adc16,
        "sbc16" => emit_sbc16,
        "rlca" | "rrca" | "rla" | "rra" => emit_rot,
        "rlc" | "rrc" | "rl" | "rr" | "sla" | "sra" | "srl" => emit_cb_rot,
        "bit" => emit_bit,
        "res" => emit_res,
        "set" => emit_set,
        "jp" => emit_jp,
        "jr" => emit_jr,
        "djnz" => emit_djnz,
        "call" => emit_call,
        "ret" => emit_ret,
        "reti" | "retn" => emit_reti,
        "rst" => emit_rst,
        "push" => emit_push,
        "pop" => emit_pop,
        "ex" => emit_ex,
        "in" => emit_in,
        "out" => emit_out,
        "neg" => emit_neg,
        "rrd" => emit_rrd,
        "rld" => emit_rld,
        "block" => emit_block,
        "daa" => emit_daa,
        "cpl" => emit_cpl,
        "scf" => emit_scf,
        "ccf" => emit_ccf,
        _ => return None,
    })
}

/// The C statements of one instruction, as emit.py's `emit`: an R-register
/// step, the body, and the transfers `flow` writes.  `mutable` holds the
/// addresses self-modifying code writes; operands there are read at run time.
///
/// # Errors
///
/// [`EmitError`] for an operation with no emitter or a transfer `flow`
/// refuses.
pub fn emit_instruction(
    insn: &Insn,
    flow: &mut dyn Flow,
    mutable: &BTreeSet<i64>,
) -> EmitResult<Vec<String>> {
    let Some(handler) = handler(insn.op) else {
        return Err(EmitError::new(format!("no emitter for {}", insn.op)));
    };
    let mut ctx = Ctx {
        insn,
        flow,
        mutable,
        lines: Vec::new(),
        count: 0,
    };
    ctx.emit(&format!("z80_inc_r(z, {});", insn.m1));
    handler(&mut ctx)?;
    Ok(ctx.lines)
}

/// Offsets of operand bytes a self-modifying write may change, in the order
/// the Python dict holds them.
pub fn operand_byte_offsets(insn: &Insn) -> Vec<(i64, &'static str)> {
    let op = insn.op;
    let length = insn.length as i64;
    let dst_indexed = is_indexed(insn.dst);
    let src_indexed = is_indexed(insn.src);
    let is_alu = ALU.contains(&op);
    let imm16 = vec![(length - 2, "imm"), (length - 1, "imm")];
    match op {
        "ld" => {
            if insn.src == "n" {
                if dst_indexed {
                    vec![(2, "disp"), (3, "imm")]
                } else {
                    vec![(1, "imm")]
                }
            } else if src_indexed || dst_indexed {
                vec![(2, "disp")]
            } else {
                vec![]
            }
        }
        "ld16" | "ld16_mem" => imm16,
        "ld_mem_a" => {
            if insn.dst == "(nn)" || insn.src == "(nn)" {
                imm16
            } else {
                vec![]
            }
        }
        "inc" | "dec" if dst_indexed => vec![(2, "disp")],
        _ if is_alu && src_indexed => vec![(2, "disp")],
        _ if is_alu && insn.src == "n" => vec![(1, "imm")],
        "in" | "out" => vec![(1, "imm")],
        "jp" | "call" if (insn.dst.is_empty() && insn.cond.is_none()) || insn.cond.is_some() => {
            vec![(1, "imm"), (2, "imm")]
        }
        "jr" | "djnz" => vec![(1, "disp")],
        "bit" | "res" | "set" if dst_indexed => vec![(2, "disp")],
        "rlc" | "rrc" | "rl" | "rr" | "sla" | "sra" | "srl" if dst_indexed => vec![(2, "disp")],
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::decode;

    fn offsets(text: &str) -> Vec<(i64, &'static str)> {
        let data: Vec<u8> = text
            .split(' ')
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect();
        operand_byte_offsets(&decode(&data, 0, 0).unwrap())
    }

    #[test]
    fn operand_offsets_match_tests_z80_fixes() {
        let imm16 = |at| vec![(at, "imm"), (at + 1, "imm")];
        assert_eq!(offsets("ED 43 34 12"), imm16(2));
        assert_eq!(offsets("ED 4B 34 12"), imm16(2));
        for text in ["02", "0A", "12", "1A"] {
            assert_eq!(offsets(text), vec![]);
        }
        for text in ["32 34 12", "3A 34 12", "22 34 12", "2A 34 12"] {
            assert_eq!(offsets(text), imm16(1));
        }
        assert_eq!(offsets("DD 21 34 12"), imm16(2));
        assert_eq!(offsets("DD 22 34 12"), imm16(2));
        assert_eq!(offsets("DD 70 05"), vec![(2, "disp")]);
        assert_eq!(offsets("DD 36 05 66"), vec![(2, "disp"), (3, "imm")]);
        assert_eq!(offsets("ED 78"), vec![(1, "imm")]);
        assert_eq!(offsets("E9"), vec![]);
    }
}

#[cfg(test)]
mod flow_tests {
    use super::*;
    use crate::decode::decode;

    /// Records the transfers an emitter hands to its flow.
    #[derive(Default)]
    struct Recorder {
        calls: Vec<String>,
    }

    impl Flow for Recorder {
        fn finish(&mut self, _: &mut Vec<String>, cost: i64) -> EmitResult {
            self.calls.push(format!("finish {cost}"));
            Ok(())
        }
        fn jump(&mut self, _: &mut Vec<String>, target: u16, cost: i64) -> EmitResult {
            self.calls.push(format!("jump {target:04X} {cost}"));
            Ok(())
        }
        fn branch(&mut self, _: &mut Vec<String>, branch: &Branch) -> EmitResult {
            self.calls.push(format!("branch {branch:?}"));
            Ok(())
        }
        fn call(&mut self, _: &mut Vec<String>, target: u16, ret: u16, cost: i64) -> EmitResult {
            self.calls
                .push(format!("call {target:04X} {ret:04X} {cost}"));
            Ok(())
        }
        fn cond_call(&mut self, _: &mut Vec<String>, branch: &Branch, ret: u16) -> EmitResult {
            self.calls.push(format!("cond_call {branch:?} {ret:04X}"));
            Ok(())
        }
        fn ret(&mut self, _: &mut Vec<String>, cost: i64) -> EmitResult {
            self.calls.push(format!("ret {cost}"));
            Ok(())
        }
        fn cond_ret(
            &mut self,
            _: &mut Vec<String>,
            cond: &str,
            taken: i64,
            not_taken: i64,
        ) -> EmitResult {
            self.calls
                .push(format!("cond_ret {cond} {taken} {not_taken}"));
            Ok(())
        }
        fn rst(&mut self, _: &mut Vec<String>, target: u16, ret: u16, cost: i64) -> EmitResult {
            self.calls
                .push(format!("rst {target:04X} {ret:04X} {cost}"));
            Ok(())
        }
        fn jump_indirect(&mut self, _: &mut Vec<String>, expr: &str, cost: i64) -> EmitResult {
            self.calls.push(format!("jump_indirect {expr} {cost}"));
            Ok(())
        }
        fn halt(&mut self, _: &mut Vec<String>, next_addr: u16, cost: i64) -> EmitResult {
            self.calls.push(format!("halt {next_addr:04X} {cost}"));
            Ok(())
        }
        fn repeat(&mut self, _: &mut Vec<String>, repeat: &Repeat) -> EmitResult {
            self.calls.push(format!("repeat {repeat:?}"));
            Ok(())
        }
    }

    fn emitted(bytes: &[u8], mutable: &BTreeSet<i64>) -> (Vec<String>, Vec<String>) {
        let insn = decode(bytes, 0x100, 0x100).unwrap();
        let mut recorder = Recorder::default();
        let lines = emit_instruction(&insn, &mut recorder, mutable).unwrap();
        (lines, recorder.calls)
    }

    #[test]
    fn djnz_decrements_b_and_branches_on_an_expression() {
        // Arrange
        let bytes = [0x10, 0xFE];

        // Act
        let (lines, calls) = emitted(&bytes, &BTreeSet::new());

        // Assert
        assert_eq!(lines, ["    z80_inc_r(z, 1);", "    z->b--;"]);
        assert_eq!(
            calls,
            [format!(
                "branch {:?}",
                Branch {
                    test: Test::Expr("z->b != 0"),
                    target: 0x100,
                    taken: 13,
                    not_taken: 8,
                    wz: Some(0x100),
                }
            )]
        );
    }

    #[test]
    fn transfers_reach_the_flow_with_their_costs() {
        // Arrange
        let cases: [(&[u8], &str); 6] = [
            (&[0xC9], "ret 10"),
            (&[0xC8], "cond_ret z 11 5"),
            (&[0xFF], "rst 0038 0101 11"),
            (&[0xE9], "jump_indirect z80_get_hl(z) 4"),
            (&[0x76], "halt 0101 4"),
            (&[0xCD, 0x00, 0x02], "call 0200 0103 17"),
        ];

        // Act
        let calls: Vec<String> = cases
            .iter()
            .map(|(bytes, _)| emitted(bytes, &BTreeSet::new()).1.join("|"))
            .collect();

        // Assert
        let expected: Vec<&str> = cases.iter().map(|(_, call)| *call).collect();
        assert_eq!(calls, expected);
    }

    #[test]
    fn mutable_immediates_are_read_at_run_time() {
        // Arrange
        let mutable = BTreeSet::from([0x102]);

        // Act
        let (lines, _) = emitted(&[0x21, 0x34, 0x12], &mutable);

        // Assert
        assert_eq!(
            lines[1],
            "    z80_set_hl(z, (uint16_t)(z80_read8(z, 0x0101) | (z80_read8(z, 0x0102) << 8)));"
        );
    }

    #[test]
    fn repeating_blocks_hand_their_extra_cost_to_the_flow() {
        // Arrange
        let ldir = [0xED, 0xB0];

        // Act
        let (_, calls) = emitted(&ldir, &BTreeSet::new());

        // Assert
        let repeat = Repeat {
            condition: "z80_get_bc(z) != 0",
            target: 0x100,
            base: 16,
            extra: 5,
            wz: Some(0x101),
        };
        assert_eq!(calls, [format!("repeat {repeat:?}")]);
    }

    #[test]
    fn conditions_and_tests_become_c() {
        // Arrange
        let names = ["nz", "z", "nc", "c", "po", "pe", "p", "m"];

        // Act
        let exprs: Vec<&str> = names.iter().map(|name| cond_expr(name).unwrap()).collect();

        // Assert
        assert_eq!(exprs[0], "!(z->f & Z80_ZF)");
        assert_eq!(exprs[7], "(z->f & Z80_SF)");
        assert_eq!(Test::Condition("pe").c_expr().unwrap(), "(z->f & Z80_PF)");
        assert_eq!(Test::Expr("x").c_expr().unwrap(), "x");
        assert_eq!(
            cond_expr("q").unwrap_err(),
            EmitError::new("unknown condition q".to_string())
        );
    }

    #[test]
    fn helpers_refuse_operands_they_do_not_know() {
        // Arrange
        let names = ["x", "(hl)"];

        // Act
        let register = reg_lvalue(names[0]).unwrap_err();
        let pair = pair_expr(names[1]).unwrap_err();

        // Assert
        assert_eq!(register.message(), "not an 8-bit register: x");
        assert_eq!(pair.message(), "not a register pair: (hl)");
        assert_eq!(reg_lvalue("a").unwrap(), "z->a");
    }
}
