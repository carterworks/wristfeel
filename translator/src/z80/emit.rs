use std::collections::BTreeSet;

use crate::text::Error;
use crate::z80::decode::{ALU, Insn};

const REG8: [&str; 7] = ["a", "b", "c", "d", "e", "h", "l"];

pub type EmitResult<T = ()> = Result<T, Error>;

const CARRY: u8 = 0x01;
const PARITY: u8 = 0x04;
const ZERO: u8 = 0x40;
const SIGN: u8 = 0x80;
const HALF_CARRY: u8 = 0x10;
/// Two bits without a meaning, which most operations copy from their result.
const COPIED: u8 = 0x28;

/// The flags for each result of a logical operation. The driver polls the sound chip with one, too often for a
/// call to a function.
pub fn logic_flags() -> [u8; 256] {
    std::array::from_fn(|result| {
        let result = result as u8;
        let zero = if result == 0 { ZERO } else { 0 };
        let parity = if result.count_ones().is_multiple_of(2) {
            PARITY
        } else {
            0
        };
        result & (SIGN | COPIED) | zero | parity
    })
}

fn cond_expr(cond: &str) -> EmitResult<String> {
    let (flag, not) = match cond {
        "nz" => (ZERO, "!"),
        "z" => (ZERO, ""),
        "nc" => (CARRY, "!"),
        "c" => (CARRY, ""),
        "po" => (PARITY, "!"),
        "pe" => (PARITY, ""),
        "p" => (SIGN, "!"),
        "m" => (SIGN, ""),
        _ => return Err(Error::new(format!("unknown condition {cond}"))),
    };
    Ok(format!("{not}(z->f & 0x{flag:02X})"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Branch<'a> {
    test: &'a str,
    target: u16,
    taken: i64,
    not_taken: i64,
    wz: Option<u16>,
}

struct Ctx<'a> {
    insn: &'a Insn,
    /// Every translated address.
    labels: &'a BTreeSet<i64>,
    mutable: &'a BTreeSet<i64>,
    lines: Vec<String>,
    count: usize,
    /// The cycles every path through the instruction costs, charged once at its start.
    base: i64,
    costs: Vec<i64>,
}

impl Ctx<'_> {
    fn emit(&mut self, line: &str) {
        self.lines.push(format!("    {line}"));
    }

    fn new_name(&mut self, hint: &str) -> String {
        let name = format!("{hint}{}", self.count);
        self.count += 1;
        name
    }

    fn add_cycles(&mut self, cost: i64, indent: &str) {
        if cost != 0 {
            self.emit(&format!("{indent}z->cycles += {cost};"));
        }
    }

    fn charge(&mut self, cost: i64, indent: &str) {
        self.costs.push(cost);
        self.add_cycles(cost - self.base, indent);
    }

    fn require(&self, target: u16, what: &str) -> EmitResult {
        if self.labels.contains(&i64::from(target)) {
            return Ok(());
        }
        let message = format!("{what} {target:04X}, which is not a translated instruction");
        Err(Error::new(message))
    }

    fn finish(&mut self, cost: i64) -> EmitResult {
        self.charge(cost, "");
        Ok(())
    }

    fn goto(&mut self, target: u16, indent: &str) {
        self.emit(&format!("{indent}z->pc = 0x{target:04X};"));
        self.emit(&format!("{indent}goto L_{target:04X};"));
    }

    fn jump(&mut self, target: u16, cost: i64) -> EmitResult {
        self.require(target, "jump to")?;
        self.charge(cost, "");
        self.goto(target, "");
        Ok(())
    }

    fn branch(&mut self, branch: Branch) -> EmitResult {
        self.require(branch.target, "branch to")?;
        self.emit(&format!("if ({}) {{", branch.test));
        if let Some(wz) = branch.wz {
            self.emit(&format!("    z->wz = 0x{wz:04X};"));
        }
        self.charge(branch.taken, "    ");
        self.goto(branch.target, "    ");
        self.emit("}");
        self.charge(branch.not_taken, "");
        Ok(())
    }

    fn call(&mut self, target: u16, ret: u16, cost: i64) -> EmitResult {
        self.require(target, "call to")?;
        for byte in ret.to_be_bytes() {
            self.emit("z->sp--;");
            self.emit(&format!("z80_write8(z, z->sp, 0x{byte:02X});"));
        }
        self.charge(cost, "");
        self.goto(target, "");
        Ok(())
    }

    fn return_from_call(&mut self, indent: &str) {
        for line in [
            "uint8_t low = z80_read8(z, z->sp);",
            "z->sp++;",
            "z->pc = (uint16_t)(low | (z80_read8(z, z->sp) << 8));",
            "z->sp++;",
            "z->wz = z->pc;",
        ] {
            self.emit(&format!("{indent}{line}"));
        }
    }

    fn ret(&mut self, cost: i64) -> EmitResult {
        self.return_from_call("");
        self.charge(cost, "");
        self.emit("return;");
        Ok(())
    }

    fn cond_ret(&mut self, cond: &str, taken: i64, not_taken: i64) -> EmitResult {
        self.emit(&format!("if ({}) {{", cond_expr(cond)?));
        self.return_from_call("    ");
        self.charge(taken, "    ");
        self.emit("    return;");
        self.emit("}");
        self.charge(not_taken, "");
        Ok(())
    }

    /// Runs the instruction again until BC is zero.
    fn repeat(&mut self, target: u16, cost: i64, cost_repeat: i64) -> EmitResult {
        self.require(target, "repeat to")?;
        self.charge(cost, "");
        self.emit("if ((z->b | z->c) != 0) {");
        self.emit(&format!("    z->wz = 0x{:04X};", target.wrapping_add(1)));
        self.add_cycles(cost_repeat - cost, "    ");
        self.emit(&format!("    goto L_{target:04X};"));
        self.emit("}");
        Ok(())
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
    Err(Error::new(format!("not an 8-bit register: {name}")))
}

const BC: &str = "(uint16_t)((z->b << 8) | z->c)";
const DE: &str = "(uint16_t)((z->d << 8) | z->e)";
const HL: &str = "(uint16_t)((z->h << 8) | z->l)";

fn pair_expr(name: &str) -> EmitResult<&'static str> {
    Ok(match name {
        "bc" => BC,
        "de" => DE,
        "hl" => HL,
        "ix" => "z->ix",
        "iy" => "z->iy",
        "sp" => "z->sp",
        _ => return Err(Error::new(format!("not a register pair: {name}"))),
    })
}

fn set_pair(ctx: &mut Ctx, name: &str, expr: &str) {
    let ("bc" | "de" | "hl") = name else {
        ctx.emit(&format!("z->{name} = {expr};"));
        return;
    };
    let (high, low) = name.split_at(1);
    let pair = ctx.new_name("pair");
    ctx.emit(&format!("uint16_t {pair} = {expr};"));
    ctx.emit(&format!("z->{high} = (uint8_t)({pair} >> 8);"));
    ctx.emit(&format!("z->{low} = (uint8_t){pair};"));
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
        "(hl)" => HL.to_string(),
        "(bc)" => BC.to_string(),
        "(de)" => DE.to_string(),
        "(ix+d)" => format!("(uint16_t)(z->ix + {})", disp_expr(ctx, 2)),
        "(iy+d)" => format!("(uint16_t)(z->iy + {})", disp_expr(ctx, 2)),
        _ => return Err(Error::new(format!("not a memory operand: {name}"))),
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

fn emit_di(ctx: &mut Ctx) -> EmitResult {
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

fn emit_ld_mem_a(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    if insn.src == "(bc)" || insn.src == "(de)" {
        let pair = if insn.src == "(bc)" { BC } else { DE };
        let addr = ctx.new_name("addr");
        ctx.emit(&format!("uint16_t {addr} = {pair};"));
        let reg = reg_lvalue(insn.dst)?;
        ctx.emit(&format!("{reg} = z80_read8(z, {addr});"));
        ctx.emit(&format!("z->wz = (uint16_t)({addr} + 1);"));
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

fn emit_alu(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let value = read_operand(ctx, insn.src)?;
    let carry = format!("z->f & 0x{CARRY:02X}");
    let mut logic = |operator, more_flags: &str| {
        ctx.emit(&format!("z->a = (uint8_t)(z->a {operator} {value});"));
        ctx.emit(&format!("z->f = logic_flags[z->a]{more_flags};"));
    };
    match insn.op {
        "and" => logic("&", &format!(" | 0x{HALF_CARRY:02X}")),
        "xor" => logic("^", ""),
        "or" => logic("|", ""),
        "cp" => ctx.emit(&format!("z80_cp8(z, z->a, {value});")),
        "add" => ctx.emit(&format!("z->a = z80_add8(z, z->a, {value}, 0);")),
        "adc" => ctx.emit(&format!("z->a = z80_add8(z, z->a, {value}, {carry});")),
        "sub" => ctx.emit(&format!("z->a = z80_sub8(z, z->a, {value}, 0);")),
        _ => ctx.emit(&format!("z->a = z80_sub8(z, z->a, {value}, {carry});")),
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
    if insn.dst == "(hl)" {
        ctx.emit(&format!("uint8_t v = z80_read8(z, {HL});"));
        ctx.emit(&format!("z80_bit(z, v, {bit}, (uint8_t)(z->wz >> 8));"));
    } else {
        let name = reg_lvalue(insn.dst)?;
        ctx.emit(&format!("z80_bit(z, {name}, {bit}, {name});"));
    }
    ctx.finish(insn.cost)
}

fn emit_jp(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let target = insn.target.unwrap_or(0);
    if let Some(cond) = insn.cond {
        ctx.emit(&format!("z->wz = 0x{target:04X};"));
        ctx.branch(Branch {
            test: &cond_expr(cond)?,
            target,
            taken: insn.cost,
            not_taken: insn.cost,
            wz: None,
        })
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
            test: &cond_expr(cond)?,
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

fn emit_call(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let target = insn.target.unwrap_or(0);
    ctx.emit(&format!("z->wz = 0x{target:04X};"));
    ctx.call(target, insn.next_addr(), insn.cost)
}

fn emit_ret(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    if let Some(cond) = insn.cond {
        ctx.cond_ret(cond, insn.cost_taken.unwrap_or(0), insn.cost)
    } else {
        ctx.ret(insn.cost)
    }
}

fn emit_ldir(ctx: &mut Ctx) -> EmitResult {
    let insn = ctx.insn;
    let hl = ctx.new_name("hl");
    let de = ctx.new_name("de");
    let value = ctx.new_name("v");
    ctx.emit(&format!("uint16_t {hl} = {HL};"));
    ctx.emit(&format!("uint16_t {de} = {DE};"));
    ctx.emit(&format!("uint8_t {value} = z80_read8(z, {hl});"));
    ctx.emit(&format!("z80_write8(z, {de}, {value});"));
    set_pair(ctx, "hl", &format!("(uint16_t)({hl} + 1)"));
    set_pair(ctx, "de", &format!("(uint16_t)({de} + 1)"));
    set_pair(ctx, "bc", &format!("(uint16_t)({BC} - 1)"));
    ctx.emit(&format!("z80_ldi_flags(z, {value}, {BC});"));
    ctx.repeat(insn.addr, insn.cost, insn.cost_repeat.unwrap_or(0))
}

type Handler = fn(&mut Ctx) -> EmitResult;

fn handler(op: &str) -> Option<Handler> {
    if ALU.contains(&op) {
        return Some(emit_alu);
    }
    Some(match op {
        "di" => emit_di,
        "ex_af" => emit_ex_af,
        "exx" => emit_exx,
        "ld" => emit_ld,
        "ld16" => emit_ld16,
        "ld_mem_a" => emit_ld_mem_a,
        "inc" => emit_inc,
        "dec" => emit_dec,
        "inc16" => emit_inc16,
        "dec16" => emit_dec16,
        "add16" => emit_add16,
        "rrca" | "rla" | "rra" => emit_rot,
        "rl" => emit_cb_rot,
        "bit" => emit_bit,
        "jp" => emit_jp,
        "jr" => emit_jr,
        "call" => emit_call,
        "ret" => emit_ret,
        "ldir" => emit_ldir,
        _ => return None,
    })
}

/// The C statements of one instruction.
pub fn emit_instruction(
    insn: &Insn,
    labels: &BTreeSet<i64>,
    mutable: &BTreeSet<i64>,
) -> EmitResult<Vec<String>> {
    let handler =
        handler(insn.op).ok_or_else(|| Error::new(format!("no emitter for {}", insn.op)))?;
    let emit_with = |base| {
        let mut ctx = Ctx {
            insn,
            labels,
            mutable,
            lines: Vec::new(),
            count: 0,
            base,
            costs: Vec::new(),
        };
        ctx.add_cycles(base, "");
        handler(&mut ctx)?;
        Ok((ctx.lines, ctx.costs))
    };
    let (_, costs) = emit_with(0)?;
    let base = costs.into_iter().min().unwrap_or_default();
    emit_with(base).map(|(lines, _)| lines)
}
