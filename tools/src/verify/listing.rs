//! Instructions as text.

use ristar_translator::{EA, Insn, Mode};

const CONDITIONS: [&str; 16] = [
    "t", "f", "hi", "ls", "cc", "cs", "ne", "eq", "vc", "vs", "pl", "mi", "ge", "lt", "gt", "le",
];

pub fn register(number: u8) -> String {
    match number {
        0..8 => format!("d{number}"),
        _ => format!("a{}", number - 8),
    }
}

fn operand(operand: &EA) -> String {
    let EA {
        reg, disp, value, ..
    } = *operand;
    let index = register(operand.xreg + 8 * u8::from(operand.xareg));
    let index = format!("{index}.{}", if operand.xlong { "l" } else { "w" });
    match operand.mode {
        Mode::Dreg => format!("d{reg}"),
        Mode::Areg => format!("a{reg}"),
        Mode::Ind => format!("(a{reg})"),
        Mode::Postinc => format!("(a{reg})+"),
        Mode::Predec => format!("-(a{reg})"),
        Mode::Disp => format!("{disp}(a{reg})"),
        Mode::Index => format!("{disp}(a{reg},{index})"),
        Mode::Pcindex => format!("${value:06X}(pc,{index})"),
        Mode::Imm => format!("#${value:X}"),
        Mode::Absw | Mode::Absl | Mode::Pcdisp => format!("${:06X}", value & 0xFF_FFFF),
    }
}

pub fn text(insn: &Insn) -> String {
    let size = match insn.size {
        1 => ".b",
        2 => ".w",
        4 => ".l",
        _ => "",
    };
    let condition = insn.cond.map(|cond| CONDITIONS[usize::from(cond)]);
    let condition = condition.map_or_else(String::new, |name| format!(" {name}"));
    let mut operands: Vec<String> = insn.src.iter().chain(&insn.dst).map(operand).collect();
    operands.extend(insn.extra.regs.iter().flatten().copied().map(register));
    operands.extend(insn.target.map(|target| format!("${target:06X}")));
    format!("{}{size}{condition} {}", insn.op.name(), operands.join(","))
}
