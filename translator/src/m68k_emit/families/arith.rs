use crate::m68k_core::{Insn, Mode};

use crate::m68k_emit::emit::{
    Ctx, FlagInputs, Flow, Operand, Size, dst, ea_preload_addr, ea_read_modify, ea_write, flag_add,
    flag_cmp, flag_sub, mask_result, materialize, materialize_expression, sign_extend_word, size,
    src,
};
use crate::text::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Add,
    Subtract,
}

impl Direction {
    fn operator(self) -> &'static str {
        match self {
            Direction::Add => "+",
            Direction::Subtract => "-",
        }
    }
}

fn flags(ctx: &mut Ctx<'_>, direction: Direction, inputs: &FlagInputs<'_>) {
    match direction {
        Direction::Add => flag_add(ctx, inputs),
        Direction::Subtract => flag_sub(ctx, inputs),
    }
}

fn binary(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    insn: &Insn,
    direction: Direction,
) -> Result<(), Error> {
    let size = size(insn)?;
    let destination = Operand::new(dst(insn)?, size);
    let source = materialize(ctx, flow, Operand::new(src(insn)?, size), None, "src")?;
    let addr = ea_preload_addr(ctx, flow, destination)?;
    let value = materialize(ctx, flow, destination, addr.as_deref(), "dst")?;
    let expression = match direction {
        Direction::Add => format!("{source} + {value}"),
        Direction::Subtract => format!("{value} - {source}"),
    };
    let res = mask_result(ctx, &expression, size, "res");
    let inputs = FlagInputs {
        src: &source,
        dst: &value,
        result: &res,
        size,
        extend: None,
        accumulate: false,
    };
    flags(ctx, direction, &inputs);
    ea_write(ctx, flow, destination, &res, addr.as_deref())
}

fn address_binary(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    insn: &Insn,
    direction: Direction,
) -> Result<(), Error> {
    let size = size(insn)?;
    let mut source = materialize(ctx, flow, Operand::new(src(insn)?, size), None, "src")?;
    if size == Size::Word {
        source = sign_extend_word(ctx, &source, "src");
    }
    let operator = direction.operator();
    let reg = dst(insn)?.reg;
    ctx.emit(format!("c->a[{reg}] = c->a[{reg}] {operator} {source};"));
    Ok(())
}

fn quick(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    insn: &Insn,
    direction: Direction,
) -> Result<(), Error> {
    let count = src(insn)?.value;
    let destination = dst(insn)?;
    let operator = direction.operator();
    if destination.mode == Mode::Areg {
        ctx.emit(format!("c->a[{}] {operator}= {count}u;", destination.reg));
        return Ok(());
    }
    let size = size(insn)?;
    let destination = Operand::new(destination, size);
    let addr = ea_preload_addr(ctx, flow, destination)?;
    let value = materialize(ctx, flow, destination, addr.as_deref(), "dst")?;
    let literal = format!("{count}u");
    let res = mask_result(ctx, &format!("{value} {operator} {literal}"), size, "res");
    let inputs = FlagInputs {
        src: &literal,
        dst: &value,
        result: &res,
        size,
        extend: None,
        accumulate: false,
    };
    flags(ctx, direction, &inputs);
    ea_write(ctx, flow, destination, &res, addr.as_deref())
}

fn extended(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    insn: &Insn,
    direction: Direction,
) -> Result<(), Error> {
    let size = size(insn)?;
    let destination = Operand::new(dst(insn)?, size);
    let extend = materialize_expression(ctx, "c->x", "x");
    let source = materialize(ctx, flow, Operand::new(src(insn)?, size), None, "src")?;
    let addr = ea_preload_addr(ctx, flow, destination)?;
    let value = materialize(ctx, flow, destination, addr.as_deref(), "dst")?;
    let expression = match direction {
        Direction::Add => format!("{source} + {value} + {extend}"),
        Direction::Subtract => format!("{value} - {source} - {extend}"),
    };
    let res = mask_result(ctx, &expression, size, "res");
    let inputs = FlagInputs {
        src: &source,
        dst: &value,
        result: &res,
        size,
        extend: Some(&extend),
        accumulate: true,
    };
    flags(ctx, direction, &inputs);
    ea_write(ctx, flow, destination, &res, addr.as_deref())
}

pub(crate) fn emit_add(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    binary(ctx, flow, insn, Direction::Add)
}

pub(crate) fn emit_sub(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    binary(ctx, flow, insn, Direction::Subtract)
}

pub(crate) fn emit_adda(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    address_binary(ctx, flow, insn, Direction::Add)
}

pub(crate) fn emit_suba(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    address_binary(ctx, flow, insn, Direction::Subtract)
}

pub(crate) fn emit_addi(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    binary(ctx, flow, insn, Direction::Add)
}

pub(crate) fn emit_subi(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    binary(ctx, flow, insn, Direction::Subtract)
}

pub(crate) fn emit_addq(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    quick(ctx, flow, insn, Direction::Add)
}

pub(crate) fn emit_subq(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    quick(ctx, flow, insn, Direction::Subtract)
}

pub(crate) fn emit_addx(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    extended(ctx, flow, insn, Direction::Add)
}

fn compare(ctx: &mut Ctx<'_>, flow: &dyn Flow, insn: &Insn) -> Result<(), Error> {
    let size = size(insn)?;
    let source = materialize(ctx, flow, Operand::new(src(insn)?, size), None, "src")?;
    let value = materialize(ctx, flow, Operand::new(dst(insn)?, size), None, "dst")?;
    let res = mask_result(ctx, &format!("{value} - {source}"), size, "res");
    flag_cmp(ctx, &source, &value, &res, size);
    Ok(())
}

pub(crate) fn emit_cmp(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    compare(ctx, flow, insn)
}

pub(crate) fn emit_cmpa(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    let size = size(insn)?;
    let mut source = materialize(ctx, flow, Operand::new(src(insn)?, size), None, "src")?;
    if size == Size::Word {
        source = sign_extend_word(ctx, &source, "src");
    }
    let value = materialize_expression(ctx, &format!("c->a[{}]", dst(insn)?.reg), "dst");
    let res = mask_result(ctx, &format!("{value} - {source}"), Size::Long, "res");
    flag_cmp(ctx, &source, &value, &res, Size::Long);
    Ok(())
}

pub(crate) fn emit_cmpi(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    let size = size(insn)?;
    let destination = Operand::new(dst(insn)?, size);
    let source = materialize(ctx, flow, Operand::new(src(insn)?, size), None, "src")?;
    let addr = ea_preload_addr(ctx, flow, destination)?;
    let value = materialize(ctx, flow, destination, addr.as_deref(), "dst")?;
    let res = mask_result(ctx, &format!("{value} - {source}"), size, "res");
    flag_cmp(ctx, &source, &value, &res, size);
    Ok(())
}

fn negate(ctx: &mut Ctx<'_>, flow: &dyn Flow, insn: &Insn, extended: bool) -> Result<(), Error> {
    let size = size(insn)?;
    let destination = Operand::new(dst(insn)?, size);
    let extend = extended.then(|| materialize_expression(ctx, "c->x", "x"));
    let (addr, load) = ea_read_modify(ctx, flow, destination)?;
    let value = materialize_expression(ctx, &load, "src");
    let expression = match &extend {
        Some(extend) => format!("0u - {value} - {extend}"),
        None => format!("0u - {value}"),
    };
    let res = mask_result(ctx, &expression, size, "res");
    let inputs = FlagInputs {
        src: &value,
        dst: "0u",
        result: &res,
        size,
        extend: extend.as_deref(),
        accumulate: extended,
    };
    flag_sub(ctx, &inputs);
    ea_write(ctx, flow, destination, &res, addr.as_deref())
}

pub(crate) fn emit_neg(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    negate(ctx, flow, insn, false)
}
