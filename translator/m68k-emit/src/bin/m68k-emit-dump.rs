use std::env;
use std::fs;
use std::io::{self, BufRead, BufWriter, Write};
use std::process::ExitCode;

use m68k_core::{EA, Extra, Image, Insn, Mode, Op, decode};
use m68k_emit::{
    CValue, Ctx, FAMILY_NAMES, Flow, TestFlow, emit_insn, family_of, is_supported_op, py_hex,
    supported, u32_literal,
};

const USAGE: &str = "usage: m68k-emit-dump cases < HEX_ENCODINGS\n\
       m68k-emit-dump opcodes ADDRESSES PATTERNS\n\
       m68k-emit-dump rom ROM [BASE:FILE ...]\n\
       m68k-emit-dump synthetic < INSNS\n\
       m68k-emit-dump registry < OP_NAMES";

const SEPARATOR: char = '\u{1f}';
const CASE_BASE: usize = 0x1000;

/// Mirrors HookFlow in tests/translator/check_m68k_emit.py: TestFlow with
/// every hook overridden, so the parity check also sees whether each hook is
/// called with an int or a C expression and in which order.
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
        let addr = py_hex(ctx.insn.addr, 6);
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
        Ok(lines) => lines.join(&SEPARATOR.to_string()),
        Err(error) => format!("E:{}:{}", error.kind(), error.message()),
    }
}

fn write_insn(out: &mut impl Write, insn: &Insn) -> io::Result<()> {
    writeln!(out, "{}", emitted(insn, &mut TestFlow))?;
    writeln!(out, "{}", emitted(insn, &mut HookFlow(TestFlow)))
}

fn io_error(error: io::Error) -> String {
    error.to_string()
}

fn parse_int(text: &str) -> Result<i64, String> {
    let value = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => i64::from_str_radix(hex, 16),
        None => text.parse(),
    };
    value.map_err(|error| format!("bad number {text:?}: {error}"))
}

fn parse_list(text: &str) -> Result<Vec<i64>, String> {
    text.split(',')
        .filter(|item| !item.is_empty())
        .map(parse_int)
        .collect()
}

fn parse_hex_bytes(text: &str) -> Result<Vec<u8>, String> {
    if !text.len().is_multiple_of(2) {
        return Err(format!("odd hex length {}", text.len()));
    }
    (0..text.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&text[index..index + 2], 16)
                .map_err(|error| format!("bad hex: {error}"))
        })
        .collect()
}

fn cases(out: &mut impl Write) -> Result<(), String> {
    for line in io::stdin().lock().lines() {
        let line = line.map_err(io_error)?;
        let data = parse_hex_bytes(line.trim())?;
        let mut buffer = vec![0u8; CASE_BASE + data.len() + 8];
        buffer[CASE_BASE..CASE_BASE + data.len()].copy_from_slice(&data);
        write_insn(out, &decode(&buffer, CASE_BASE as i64)).map_err(io_error)?;
    }
    Ok(())
}

fn parse_operand(text: &str) -> Result<Option<EA>, String> {
    if text == "None" {
        return Ok(None);
    }
    let fields: Vec<&str> = text.split(',').collect();
    let [mode, reg, disp, xreg, xareg, xlong, value] = fields[..] else {
        return Err(format!("bad operand {text:?}"));
    };
    let number = |field: &str| parse_int(field);
    Ok(Some(EA {
        mode: Mode::from_name(mode).ok_or_else(|| format!("bad mode {mode:?}"))?,
        reg: number(reg)? as u8,
        disp: number(disp)? as i32,
        xreg: number(xreg)? as u8,
        xareg: number(xareg)? != 0,
        xlong: number(xlong)? != 0,
        value: number(value)? as u32,
    }))
}

fn synthetic_insn(line: &str) -> Result<Insn, String> {
    let fields: Vec<&str> = line.split('|').collect();
    let [op, size, src, dst, cond, target, flag] = fields[..] else {
        return Err(format!("bad synthetic line {line:?}"));
    };
    let op = Op::from_name(op).ok_or_else(|| format!("bad op {op:?}"))?;
    let size = parse_int(size)? as u8;
    let flag = parse_int(flag)? != 0;
    let size_index = match size {
        1 => 0,
        2 => 1,
        _ => 2,
    };
    Ok(Insn {
        size,
        src: parse_operand(src)?,
        dst: parse_operand(dst)?,
        cond: Some(parse_int(cond)? as u8),
        target: Some(parse_int(target)?),
        extra: Extra {
            to_mem: Some(flag),
            regs: Some([0, 9, 15][..=size_index].to_vec()),
            vector: Some(5),
            disp: Some(-8),
            to_usp: Some(flag),
        },
        ..Insn::new(0x2000, 4, op)
    })
}

fn synthetic(out: &mut impl Write) -> Result<(), String> {
    for line in io::stdin().lock().lines() {
        let line = line.map_err(io_error)?;
        write_insn(out, &synthetic_insn(&line)?).map_err(io_error)?;
    }
    Ok(())
}

fn opcodes(arguments: &[String], out: &mut impl Write) -> Result<(), String> {
    let [addresses, patterns] = arguments else {
        return Err(USAGE.to_string());
    };
    let addresses = parse_list(addresses)?;
    let patterns: Vec<Vec<i64>> = patterns
        .split(';')
        .map(parse_list)
        .collect::<Result<_, _>>()?;
    let mut flat = vec![0u8; 0x100_0000];
    for word in 0..0x10000usize {
        for (index, pattern) in patterns.iter().enumerate() {
            let address = addresses[(word + index) % addresses.len()] as usize;
            let mut data = (word as u16).to_be_bytes().to_vec();
            for &value in pattern {
                data.extend_from_slice(&(value as u16).to_be_bytes());
            }
            let end = (address + data.len()).min(flat.len());
            flat[address..end].copy_from_slice(&data[..end - address]);
            write_insn(out, &decode(&flat, address as i64)).map_err(io_error)?;
        }
    }
    Ok(())
}

fn rom(arguments: &[String], out: &mut impl Write) -> Result<(), String> {
    let Some((path, specs)) = arguments.split_first() else {
        return Err(USAGE.to_string());
    };
    let data = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    let mut image = Image::from_rom(&data).map_err(|error| error.message)?;
    let mut ranges = vec![(0i64, data.len())];
    for spec in specs {
        let (base, file) = spec
            .split_once(':')
            .ok_or_else(|| format!("bad segment {spec:?}"))?;
        let base = i64::from_str_radix(base, 16).map_err(|error| error.to_string())?;
        let bytes = fs::read(file).map_err(|error| format!("{file}: {error}"))?;
        image
            .add_segment(base, &bytes, file)
            .map_err(|error| error.message)?;
        ranges.push((base, bytes.len()));
    }
    for (base, length) in ranges {
        for addr in (base..base + length as i64).step_by(2) {
            write_insn(out, &decode(&image.flat, addr)).map_err(io_error)?;
        }
    }
    Ok(())
}

fn python_bool(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

fn registry(out: &mut impl Write) -> Result<(), String> {
    writeln!(out, "{}", FAMILY_NAMES.join(",")).map_err(io_error)?;
    for line in io::stdin().lock().lines() {
        let name = line.map_err(io_error)?;
        let insn_supported = Op::from_name(&name).map(|op| supported(&Insn::new(0, 2, op)));
        writeln!(
            out,
            "{}|{}|{}|{}",
            name,
            python_bool(is_supported_op(&name)),
            insn_supported.map_or("None", python_bool),
            family_of(&name).unwrap_or("None")
        )
        .map_err(io_error)?;
    }
    Ok(())
}

fn run(arguments: &[String]) -> Result<(), String> {
    let stdout = io::stdout();
    let mut out = BufWriter::with_capacity(1 << 20, stdout.lock());
    match arguments.split_first() {
        Some((command, rest)) => match command.as_str() {
            "cases" if rest.is_empty() => cases(&mut out),
            "opcodes" => opcodes(rest, &mut out),
            "rom" => rom(rest, &mut out),
            "synthetic" if rest.is_empty() => synthetic(&mut out),
            "registry" if rest.is_empty() => registry(&mut out),
            _ => Err(USAGE.to_string()),
        },
        None => Err(USAGE.to_string()),
    }?;
    out.flush().map_err(io_error)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("m68k-emit-dump: {message}");
            ExitCode::FAILURE
        }
    }
}
