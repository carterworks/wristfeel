//! Prints what m68k-emit emits for streams of instructions, one result per
//! line, for `tests/translator/check_m68k_emit.py` to compare with the Python
//! emitter. Each instruction gives two lines: its output under `TestFlow`
//! and under `HookFlow`. A result is the emitted lines joined by U+001F, or
//! `E:<kind>:<message>` for an error.

use std::env;
use std::fs;
use std::io::{self, BufRead, BufWriter, Write};

use anyhow::{Context, Result, bail};
use m68k_core::{EA, Extra, Image, Insn, Mode, Op, decode};
use m68k_emit::{
    CValue, Ctx, Family, Flow, TestFlow, emit_insn, is_supported_op, py_hex, supported, u32_literal,
};

const USAGE: &str = "usage: m68k-emit-dump cases < HEX_ENCODINGS\n\
       m68k-emit-dump opcodes ADDRESSES PATTERNS\n\
       m68k-emit-dump rom ROM [BASE:FILE ...]\n\
       m68k-emit-dump synthetic < INSNS\n\
       m68k-emit-dump registry < OP_NAMES";

const SEPARATOR: &str = "\u{1f}";
const CASE_BASE: usize = 0x1000;
const ADDRESS_SPACE: usize = 0x100_0000;

/// TestFlow with every hook overridden, mirrored by `HookFlow` in the check
/// script, so that the comparison also sees whether each hook is called, in
/// which order, and with an int or a C expression.
#[derive(Debug, Clone, Copy, Default)]
struct HookFlow(TestFlow);

fn value_kind(value: &CValue) -> &'static str {
    match value {
        CValue::Int(_) => "int",
        CValue::Expr(_) => "expr",
    }
}

impl Flow for HookFlow {
    fn add_extra_cycles(&mut self, ctx: &mut Ctx<'_>, amount: CValue) {
        ctx.emit(format!("EXTRA[{}]({amount});", value_kind(&amount)));
    }

    fn pc_relative(&self, value: i64) -> i64 {
        (value & 0xFF_FFFF) | 0xFF00_0000
    }

    fn after_sr_write(&mut self, ctx: &mut Ctx<'_>, next_pc: CValue) {
        let next_pc = match next_pc {
            CValue::Int(value) => u32_literal(self.pc_relative(value)),
            CValue::Expr(text) => text,
        };
        ctx.emit(format!(
            "if (c->irq > c->imask && m68k_irq_in_insn(c, {next_pc})) return;"
        ));
    }

    fn refresh_skip(&mut self, ctx: &mut Ctx<'_>, busy_mclk: CValue, condition: Option<&str>) {
        let call = format!(
            "m68k_refresh_skip[{}](c, {busy_mclk});",
            value_kind(&busy_mclk)
        );
        match condition {
            None => ctx.emit(call),
            Some(condition) => ctx.emit(format!("if ({condition}) {call}")),
        }
    }

    fn goto(&mut self, ctx: &mut Ctx<'_>, target: i64) {
        self.0.goto(ctx, target);
    }

    fn branch_if(&mut self, ctx: &mut Ctx<'_>, cond_c_expr: &str, target: i64) {
        self.0.branch_if(ctx, cond_c_expr, target);
    }

    fn call(&mut self, ctx: &mut Ctx<'_>, target: i64, return_addr: i64) {
        self.0.call(ctx, target, return_addr);
    }

    fn call_indirect(&mut self, ctx: &mut Ctx<'_>, addr_c_expr: &str, return_addr: i64) {
        self.0.call_indirect(ctx, addr_c_expr, return_addr);
    }

    fn jump_indirect(&mut self, ctx: &mut Ctx<'_>, addr_c_expr: &str) {
        self.0.jump_indirect(ctx, addr_c_expr);
    }

    fn ret(&mut self, ctx: &mut Ctx<'_>, addr_c_expr: &str) {
        self.0.ret(ctx, addr_c_expr);
    }

    fn trap(&mut self, ctx: &mut Ctx<'_>, reason: &str) {
        let mark = ctx.new_local("trap");
        let addr = py_hex(ctx.insn().addr, 6);
        ctx.emit(format!(
            "m68k_trap(c, 0x{addr}u, \"{reason}\"); /* {mark} */"
        ));
    }

    fn fallthrough(&mut self, ctx: &mut Ctx<'_>) {
        self.0.fallthrough(ctx);
    }
}

fn emitted(insn: &Insn, flow: &mut dyn Flow) -> String {
    match emit_insn(insn, flow) {
        Ok(lines) => lines.join(SEPARATOR),
        Err(error) => format!("E:{}:{error}", error.kind()),
    }
}

fn write_insn(out: &mut impl Write, insn: &Insn) -> Result<()> {
    writeln!(out, "{}", emitted(insn, &mut TestFlow))?;
    writeln!(out, "{}", emitted(insn, &mut HookFlow::default()))?;
    Ok(())
}

fn parse_int(text: &str) -> Result<i64> {
    let value = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => i64::from_str_radix(hex, 16),
        None => text.parse(),
    };
    value.with_context(|| format!("bad number {text:?}"))
}

fn parse_list(text: &str) -> Result<Vec<i64>> {
    text.split(',')
        .filter(|item| !item.is_empty())
        .map(parse_int)
        .collect()
}

fn parse_hex_bytes(text: &str) -> Result<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        bail!("odd hex length {}", text.len());
    }
    (0..text.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&text[index..index + 2], 16)
                .with_context(|| format!("bad hex {text:?}"))
        })
        .collect()
}

fn cases(out: &mut impl Write) -> Result<()> {
    for line in io::stdin().lock().lines() {
        let line = line.context("reading stdin")?;
        let data = parse_hex_bytes(line.trim())?;
        let mut buffer = vec![0u8; CASE_BASE + data.len() + 8];
        buffer[CASE_BASE..CASE_BASE + data.len()].copy_from_slice(&data);
        write_insn(out, &decode(&buffer, CASE_BASE as i64))?;
    }
    Ok(())
}

fn parse_operand(text: &str) -> Result<Option<EA>> {
    if text == "None" {
        return Ok(None);
    }
    let fields: Vec<&str> = text.split(',').collect();
    let [mode, reg, disp, xreg, xareg, xlong, value] = fields[..] else {
        bail!("bad operand {text:?}");
    };
    Ok(Some(EA {
        mode: Mode::from_name(mode).with_context(|| format!("bad mode {mode:?}"))?,
        reg: u8::try_from(parse_int(reg)?)?,
        disp: i32::try_from(parse_int(disp)?)?,
        xreg: u8::try_from(parse_int(xreg)?)?,
        xareg: parse_int(xareg)? != 0,
        xlong: parse_int(xlong)? != 0,
        value: u32::try_from(parse_int(value)?)?,
    }))
}

fn synthetic_insn(line: &str) -> Result<Insn> {
    let fields: Vec<&str> = line.split('|').collect();
    let [op, size, src, dst, cond, target, flag] = fields[..] else {
        bail!("bad synthetic line {line:?}");
    };
    let op = Op::from_name(op).with_context(|| format!("bad op {op:?}"))?;
    let size = u8::try_from(parse_int(size)?)?;
    let flag = parse_int(flag)? != 0;
    let register_count = match size {
        1 => 1,
        2 => 2,
        _ => 3,
    };
    Ok(Insn {
        size,
        src: parse_operand(src)?,
        dst: parse_operand(dst)?,
        cond: Some(u8::try_from(parse_int(cond)?)?),
        target: Some(parse_int(target)?),
        extra: Extra {
            to_mem: Some(flag),
            regs: Some([0, 9, 15][..register_count].to_vec()),
            vector: Some(5),
            disp: Some(-8),
            to_usp: Some(flag),
        },
        ..Insn::new(0x2000, 4, op)
    })
}

fn synthetic(out: &mut impl Write) -> Result<()> {
    for line in io::stdin().lock().lines() {
        let line = line.context("reading stdin")?;
        write_insn(out, &synthetic_insn(&line)?)?;
    }
    Ok(())
}

fn opcodes(arguments: &[String], out: &mut impl Write) -> Result<()> {
    let [addresses, patterns] = arguments else {
        bail!("{USAGE}");
    };
    let addresses = parse_list(addresses)?
        .into_iter()
        .map(usize::try_from)
        .collect::<Result<Vec<_>, _>>()?;
    if addresses.is_empty() {
        bail!("no addresses");
    }
    let patterns: Vec<Vec<i64>> = patterns.split(';').map(parse_list).collect::<Result<_>>()?;
    let mut flat = vec![0u8; ADDRESS_SPACE];
    for word in 0..=u16::MAX {
        for (index, pattern) in patterns.iter().enumerate() {
            let address = addresses[(usize::from(word) + index) % addresses.len()];
            let mut data = word.to_be_bytes().to_vec();
            for &value in pattern {
                data.extend_from_slice(&u16::try_from(value)?.to_be_bytes());
            }
            let end = (address + data.len()).min(flat.len());
            flat[address..end].copy_from_slice(&data[..end - address]);
            write_insn(out, &decode(&flat, address as i64))?;
        }
    }
    Ok(())
}

fn rom(arguments: &[String], out: &mut impl Write) -> Result<()> {
    let Some((path, specs)) = arguments.split_first() else {
        bail!("{USAGE}");
    };
    let data = fs::read(path).with_context(|| format!("reading {path}"))?;
    let mut image = Image::from_rom(&data).map_err(|error| anyhow::anyhow!(error.message))?;
    let mut ranges = vec![(0i64, data.len())];
    for spec in specs {
        let (base, file) = spec
            .split_once(':')
            .with_context(|| format!("bad segment {spec:?}"))?;
        let base = i64::from_str_radix(base, 16).with_context(|| format!("bad base {base:?}"))?;
        let bytes = fs::read(file).with_context(|| format!("reading {file}"))?;
        image
            .add_segment(base, &bytes, file)
            .map_err(|error| anyhow::anyhow!(error.message))?;
        ranges.push((base, bytes.len()));
    }
    for (base, length) in ranges {
        for addr in (base..base + length as i64).step_by(2) {
            write_insn(out, &decode(&image.flat, addr))?;
        }
    }
    Ok(())
}

fn python_bool(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

fn registry(out: &mut impl Write) -> Result<()> {
    let names: Vec<&str> = Family::ALL.iter().map(|family| family.name()).collect();
    writeln!(out, "{}", names.join(","))?;
    for line in io::stdin().lock().lines() {
        let name = line.context("reading stdin")?;
        let op = Op::from_name(&name);
        writeln!(
            out,
            "{}|{}|{}|{}",
            name,
            python_bool(is_supported_op(&name)),
            op.map_or("None", |op| python_bool(supported(&Insn::new(0, 2, op)))),
            op.map_or("None", |op| Family::of(op).name())
        )?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let stdout = io::stdout();
    let mut out = BufWriter::with_capacity(1 << 20, stdout.lock());
    let Some((command, rest)) = arguments.split_first() else {
        bail!("{USAGE}");
    };
    match (command.as_str(), rest.is_empty()) {
        ("cases", true) => cases(&mut out)?,
        ("synthetic", true) => synthetic(&mut out)?,
        ("registry", true) => registry(&mut out)?,
        ("opcodes", _) => opcodes(rest, &mut out)?,
        ("rom", _) => rom(rest, &mut out)?,
        _ => bail!("{USAGE}"),
    }
    out.flush().context("writing stdout")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_numbers_lists_and_hex() {
        assert_eq!(parse_int("0x1F").expect("hex"), 31);
        assert_eq!(parse_int("-8").expect("decimal"), -8);
        assert!(parse_int("x").is_err());
        assert_eq!(parse_list("1,0x10,").expect("list"), [1, 16]);
        assert_eq!(parse_hex_bytes("4e71").expect("hex bytes"), [0x4E, 0x71]);
        assert!(parse_hex_bytes("4e7").is_err());
    }

    #[test]
    fn parses_synthetic_operands_and_instructions() {
        assert_eq!(parse_operand("None").expect("none"), None);
        let operand = parse_operand("index,2,-8,3,1,0,4660")
            .expect("operand")
            .expect("some operand");
        assert_eq!(
            (operand.mode, operand.disp, operand.xareg, operand.value),
            (Mode::Index, -8, true, 4660)
        );
        assert!(parse_operand("index,2").is_err());
        let insn =
            synthetic_insn("movem|2|None|predec,7,-8,3,1,1,0|6|16723968|1").expect("instruction");
        assert_eq!(insn.op, Op::Movem);
        assert_eq!(insn.extra.regs.as_deref(), Some(&[0, 9][..]));
        assert_eq!(insn.extra.to_mem, Some(true));
        assert_eq!(insn.target, Some(0xFF3000));
    }

    #[test]
    fn emitted_joins_lines_or_reports_the_error() {
        let nop = Insn::new(0, 2, Op::Nop);
        assert_eq!(
            emitted(&nop, &mut TestFlow),
            "{\u{1f}  c->pc = 0x00000002u;\u{1f}}"
        );
        let mut lea = Insn::new(0, 2, Op::Lea);
        lea.src = Some(EA::with_reg(Mode::Dreg, 0));
        lea.dst = Some(EA::with_reg(Mode::Areg, 0));
        assert_eq!(
            emitted(&lea, &mut TestFlow),
            "E:Unsupported:no address for mode 'dreg'"
        );
    }

    #[test]
    fn hook_flow_marks_ints_and_expressions() {
        let insn = Insn::new(0x2000, 2, Op::Nop);
        let mut ctx = Ctx::for_insn(&insn);
        let mut flow = HookFlow::default();
        flow.add_extra_cycles(&mut ctx, CValue::Int(2));
        flow.refresh_skip(&mut ctx, CValue::from("14 * n0"), Some("n0 != 0"));
        flow.after_sr_write(&mut ctx, CValue::Int(0x2004));
        flow.trap(&mut ctx, "chk");
        assert_eq!(
            ctx.lines(),
            [
                "EXTRA[int](2);",
                "if (n0 != 0) m68k_refresh_skip[expr](c, 14 * n0);",
                "if (c->irq > c->imask && m68k_irq_in_insn(c, 0xFF002004u)) return;",
                "m68k_trap(c, 0x002000u, \"chk\"); /* trap0 */",
            ]
        );
        assert_eq!(value_kind(&CValue::Int(0)), "int");
        assert_eq!(python_bool(false), "False");
    }
}
